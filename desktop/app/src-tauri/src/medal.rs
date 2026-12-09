// SPDX-License-Identifier: GPL-3.0-only
//! Import from Medal: finds Medal's clips folder (Videos\Medal by default, a folder per game)
//! and copies, moves or indexes its clips. Duplicates are skipped by size plus a quick hash.
//! Clips that only exist in Medal's cloud can't be reached and aren't attempted.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

/// Copied or moved Medal clips, one path per line relative to the clips folder.
const IMPORTS_FILE: &str = ".medal-imports.txt";
/// Folder names that hold clips but aren't games.
const NOT_GAMES: [&str; 6] = ["medal", "clips", "screenshots", "recordings", "editor", "highlights"];

#[derive(Clone, Serialize)]
pub struct Found {
    pub dir: PathBuf,
    pub count: usize,
    pub games: usize,
    pub size: u64,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Copy,
    Move,
    Leave,
}

#[derive(Clone, Default, Serialize)]
pub struct Progress {
    pub done: usize,
    pub total: usize,
    pub imported: usize,
    pub duplicates: usize,
    pub failed: usize,
    pub current: String,
    /// Clips that kept their Medal title or favorite.
    pub titles: usize,
    pub favorites: usize,
    /// Where favorited clips ended up, for the caller to mark in the library file.
    #[serde(skip)]
    pub fav_paths: Vec<PathBuf>,
}

/// Medal's clips folder: the one set in Medal's settings, else Videos\Medal.
pub fn default_dir() -> Option<PathBuf> {
    let set = read_db(|db| {
        let v: Vec<u8> = db.query_row("SELECT value FROM key_values WHERE key = 'ClipFolder'", [], |r| r.get(0))?;
        Ok(folder_value(&v))
    })
    .flatten();
    let videos = std::env::var("USERPROFILE").ok().map(|h| PathBuf::from(h).join("Videos").join("Medal"));
    set.into_iter().chain(videos).find(|d| d.is_dir())
}

// ---- Medal's library database (best effort) ----
// %APPDATA%\Medal\medal-<user id>.db is SQLite. Each clip is a row in `contents` with its
// video_path and a metadata blob in Medal's own undocumented encoding: a tag byte whose low
// nibble is 7 marks a string with its length in the high nibble (0xC7: length in the next
// byte), 0x01 is true and 0x02 false. Only the title and isFavorited are read; anything that
// doesn't decode cleanly is skipped. The database is copied first, so Medal is never touched.

/// What Medal knows about one clip.
#[derive(Debug, Default, PartialEq)]
pub struct Info {
    /// A title the user typed; Medal's automatic "Game 11/25/2023 4:41:11 PM" titles are left out.
    pub title: Option<String>,
    pub fav: bool,
}

/// Clip info from Medal's database, keyed by lowercase video path. Empty if it can't be read.
pub fn library() -> HashMap<String, Info> {
    read_db(|db| {
        let mut q = db.prepare("SELECT video_path, metadata FROM contents WHERE video_path IS NOT NULL")?;
        let rows = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Vec<u8>>(1)?)))?;
        Ok(rows.flatten().map(|(p, m)| (p.to_lowercase(), decode(&m))).filter(|(_, i)| *i != Info::default()).collect())
    })
    .unwrap_or_default()
}

fn read_db<T>(f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>) -> Option<T> {
    let dir = PathBuf::from(std::env::var("APPDATA").ok()?).join("Medal");
    // The signed-in user's database; the guest one holds nothing useful.
    let db = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("medal-") && n.ends_with(".db") && n != "medal-guest.db"))
        .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())?;
    let tmp = std::env::temp_dir().join(format!("uniclip-medal-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).ok()?;
    let copy = tmp.join("medal.db");
    let result = (|| {
        std::fs::copy(&db, &copy).ok()?;
        // Recent changes live in the write-ahead log; SQLite folds it in when it opens the copy.
        let _ = std::fs::copy(db.with_extension("db-wal"), tmp.join("medal.db-wal"));
        let conn = rusqlite::Connection::open(&copy).ok()?;
        f(&conn).map_err(|e| eprintln!("medal db: {e}")).ok()
    })();
    let _ = std::fs::remove_dir_all(&tmp);
    result
}

fn decode(m: &[u8]) -> Info {
    let title = after_key(m, b"Wtitle").and_then(|i| string_at(m, i)).filter(|t| !t.trim().is_empty() && !auto_title(t));
    let fav = after_key(m, b"isFavorited").is_some_and(|i| m.get(i) == Some(&0x01));
    Info { title: title.map(|t| t.trim().to_string()), fav }
}

/// Index just past the first `key` in `m`.
fn after_key(m: &[u8], key: &[u8]) -> Option<usize> {
    m.windows(key.len()).position(|w| w == key).map(|i| i + key.len())
}

fn string_at(m: &[u8], i: usize) -> Option<String> {
    let tag = *m.get(i)?;
    let (len, start) = match tag {
        0xC7 => (*m.get(i + 1)? as usize, i + 2),
        t if t & 0x0F == 7 && t >> 4 < 0xC => ((t >> 4) as usize, i + 1),
        _ => return None,
    };
    String::from_utf8(m.get(start..start + len)?.to_vec()).ok()
}

/// Medal names new clips "<game> <M/D/YYYY> <h:mm:ss> AM|PM".
fn auto_title(t: &str) -> bool {
    let w: Vec<&str> = t.rsplitn(4, ' ').collect();
    w.len() == 4 && (w[0] == "AM" || w[0] == "PM") && w[1].matches(':').count() == 2 && w[2].matches('/').count() == 2
}

/// The ClipFolder setting: a tag byte, then the path with JSON-style escaped backslashes.
fn folder_value(v: &[u8]) -> Option<PathBuf> {
    let s = std::str::from_utf8(v.get(1..)?).ok()?.replace("\\\\", "\\");
    (!s.is_empty()).then(|| PathBuf::from(s))
}

/// A title as a file name: Windows-reserved characters removed, at most 120 characters.
fn file_title(t: &str) -> String {
    let s: String = t.chars().filter(|c| !r#"<>:"/\|?*"#.contains(*c) && !c.is_control()).take(120).collect();
    s.trim().trim_end_matches('.').to_string()
}

pub fn find(dir: &Path) -> Found {
    let files = files(dir);
    let games: HashSet<&str> = files.iter().map(|(g, _)| g.as_str()).collect();
    let size = files.iter().filter_map(|(_, p)| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    Found { dir: dir.to_path_buf(), count: files.len(), games: games.len(), size }
}

/// Every video under `root` (up to 4 folders deep) with the game it belongs to.
pub fn files(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![(root.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && depth < 4 {
                stack.push((p, depth + 1));
            } else if t.is_file() && is_video(&p) {
                out.push((game_of(root, &p), p));
            }
        }
    }
    out
}

fn is_video(p: &Path) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| ["mp4", "mkv", "mov"].contains(&x.to_ascii_lowercase().as_str()))
}

/// The nearest parent folder that names a game ("Valorant" in Medal\Clips\Valorant\x.mp4).
fn game_of(root: &Path, p: &Path) -> String {
    p.ancestors()
        .skip(1)
        .take_while(|a| *a != root)
        .filter_map(|a| a.file_name()?.to_str())
        .find(|n| !NOT_GAMES.contains(&n.to_ascii_lowercase().as_str()))
        .map_or("Other".into(), crate::games::folder_name)
}

/// File size plus a hash of its first and last 64 KB: enough to spot the same clip twice.
fn quick_hash(p: &Path) -> std::io::Result<(u64, u64)> {
    let mut f = std::fs::File::open(p)?;
    let len = f.metadata()?.len();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut buf = vec![0u8; 65536];
    let n = f.read(&mut buf)?;
    buf[..n].hash(&mut h);
    if len > 65536 {
        f.seek(SeekFrom::End(-(65536.min(len as i64 - 65536))))?;
        let n = f.read(&mut buf)?;
        buf[..n].hash(&mut h);
    }
    Ok((len, h.finish()))
}

/// `p` relative to `dir` with forward slashes, the form kept in the imports file.
pub fn rel(dir: &Path, p: &Path) -> String {
    p.strip_prefix(dir).unwrap_or(p).to_string_lossy().replace('\\', "/")
}

pub fn imported(clips_dir: &Path) -> HashSet<String> {
    std::fs::read_to_string(clips_dir.join(IMPORTS_FILE)).map(|s| s.lines().map(String::from).collect()).unwrap_or_default()
}

/// True if a file with the same size and quick hash is already in `folder`.
fn already_there(folder: &Path, key: (u64, u64)) -> bool {
    let Ok(entries) = std::fs::read_dir(folder) else { return false };
    entries.flatten().any(|e| e.metadata().is_ok_and(|m| m.len() == key.0) && quick_hash(&e.path()).is_ok_and(|k| k == key))
}

/// Copies or moves every clip under `root` into `clips_dir\<game>\`. `Leave` touches no files:
/// the caller indexes `root` instead. `progress` is called after each file.
/// `info` is Medal's own data (from [`library`]): a custom title names the copied file, and
/// favorites are listed in `fav_paths`. In place, titles are left alone (no renaming Medal's files).
pub fn import(root: &Path, clips_dir: &Path, mode: Mode, info: &HashMap<String, Info>, mut progress: impl FnMut(&Progress)) -> Progress {
    let files = files(root);
    let mut pr = Progress { total: files.len(), ..Default::default() };
    if mode == Mode::Leave {
        pr.done = pr.total;
        pr.imported = pr.total;
        pr.fav_paths = files.iter().filter(|(_, p)| info.get(&p.to_string_lossy().to_lowercase()).is_some_and(|i| i.fav)).map(|(_, p)| p.clone()).collect();
        pr.favorites = pr.fav_paths.len();
        progress(&pr);
        return pr;
    }
    let mut log = std::fs::create_dir_all(clips_dir).and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(clips_dir.join(IMPORTS_FILE)));
    for (game, src) in files {
        pr.current = rel(root, &src);
        let medal = info.get(&src.to_string_lossy().to_lowercase());
        let title = medal.and_then(|m| m.title.as_deref()).map(file_title).filter(|t| !t.is_empty());
        let folder = clips_dir.join(&game);
        let result = (|| -> std::io::Result<bool> {
            let key = quick_hash(&src)?;
            if already_there(&folder, key) {
                return Ok(false);
            }
            std::fs::create_dir_all(&folder)?;
            let ext = src.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
            let stem = title.clone().unwrap_or_else(|| src.file_stem().unwrap().to_string_lossy().into_owned());
            let mut dest = folder.join(format!("{stem}.{ext}"));
            if dest.exists() {
                // Same name, different clip: keep both.
                dest = (2..).map(|i| folder.join(format!("{stem} ({i}).{ext}"))).find(|d| !d.exists()).unwrap();
            }
            if mode == Mode::Move && std::fs::rename(&src, &dest).is_ok() {
                // same drive: done
            } else {
                std::fs::copy(&src, &dest)?;
                if mode == Mode::Move {
                    std::fs::remove_file(&src)?;
                }
            }
            if let Ok(f) = log.as_mut() {
                writeln!(f, "{}", rel(clips_dir, &dest))?;
            }
            pr.titles += title.is_some() as usize;
            if medal.is_some_and(|m| m.fav) {
                pr.fav_paths.push(dest);
            }
            Ok(true)
        })();
        match result {
            Ok(true) => pr.imported += 1,
            Ok(false) => pr.duplicates += 1,
            Err(e) => {
                eprintln!("medal import {}: {e}", src.display());
                pr.failed += 1;
            }
        }
        pr.done += 1;
        progress(&pr);
    }
    pr.current.clear();
    pr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_once_and_tags() {
        let base = std::env::temp_dir().join("uniclip-medal-test");
        let _ = std::fs::remove_dir_all(&base);
        let medal = base.join("Medal");
        let clips = base.join("UniClip");
        std::fs::create_dir_all(medal.join("Clips").join("Valorant")).unwrap();
        std::fs::write(medal.join("Clips").join("Valorant").join("ace.mp4"), b"valorant clip").unwrap();
        std::fs::write(medal.join("loose.mp4"), b"loose clip").unwrap();
        std::fs::write(medal.join("notes.txt"), b"skip").unwrap();

        let found = find(&medal);
        assert_eq!((found.count, found.games), (2, 2));

        let first = import(&medal, &clips, Mode::Copy, &HashMap::new(), |_| {});
        assert_eq!((first.imported, first.duplicates, first.failed), (2, 0, 0));
        assert!(clips.join("Valorant").join("ace.mp4").exists());
        assert!(clips.join("Other").join("loose.mp4").exists());
        assert!(imported(&clips).contains("Valorant/ace.mp4"));

        let again = import(&medal, &clips, Mode::Copy, &HashMap::new(), |_| {});
        assert_eq!((again.imported, again.duplicates), (0, 2));

        let lib = crate::library::scan(&clips, &base.join("thumbs"), &[]);
        assert!(lib.iter().all(|c| c.source == "medal"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reads_medal_titles_and_favorites() {
        // Shaped like a real row: title first, isFavorited further in.
        let mut m = vec![0xDC, 0x12, 0xE1];
        m.extend(b"Wtitle\xC7\x0eAce on Haven!!");
        m.extend(b"\xB7isFavorited\x01\xB7contentSize");
        assert_eq!(decode(&m), Info { title: Some("Ace on Haven!!".into()), fav: true });

        let mut auto = vec![0xDC, 0x12, 0xE1];
        let t = "Fortnite 11/25/2023 4:41:11 PM";
        auto.extend(b"Wtitle\xC7");
        auto.push(t.len() as u8);
        auto.extend(t.as_bytes());
        auto.extend(b"\xB7isFavorited\x02");
        assert_eq!(decode(&auto), Info::default());

        // Short string form: length in the high nibble.
        assert_eq!(string_at(b"\x37abc", 0).as_deref(), Some("abc"));
        assert_eq!(string_at(b"\x07", 0).as_deref(), Some(""));
        assert_eq!(folder_value(&[&[0xB8u8][..], br"G:\\Medal\\"].concat()), Some(PathBuf::from(r"G:\Medal\")));
        assert_eq!(file_title("Ace: 1v4?  "), "Ace 1v4");
    }
}
