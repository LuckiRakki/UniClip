// SPDX-License-Identifier: GPL-3.0-only
//! Import from Medal: finds Medal's clips folder (Videos\Medal by default, a folder per game)
//! and copies, moves or indexes its clips. Duplicates are skipped by size plus a quick hash.
//! Clips that only exist in Medal's cloud can't be reached and aren't attempted.

use std::collections::HashSet;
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
}

/// Medal's default clips folder, if it exists.
pub fn default_dir() -> Option<PathBuf> {
    let dir = PathBuf::from(std::env::var("USERPROFILE").ok()?).join("Videos").join("Medal");
    dir.is_dir().then_some(dir)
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
pub fn import(root: &Path, clips_dir: &Path, mode: Mode, mut progress: impl FnMut(&Progress)) -> Progress {
    let files = files(root);
    let mut pr = Progress { total: files.len(), ..Default::default() };
    if mode == Mode::Leave {
        pr.done = pr.total;
        pr.imported = pr.total;
        progress(&pr);
        return pr;
    }
    let mut log = std::fs::create_dir_all(clips_dir).and_then(|_| std::fs::OpenOptions::new().create(true).append(true).open(clips_dir.join(IMPORTS_FILE)));
    for (game, src) in files {
        pr.current = rel(root, &src);
        let folder = clips_dir.join(&game);
        let result = (|| -> std::io::Result<bool> {
            let key = quick_hash(&src)?;
            if already_there(&folder, key) {
                return Ok(false);
            }
            std::fs::create_dir_all(&folder)?;
            let name = src.file_name().unwrap();
            let mut dest = folder.join(name);
            if dest.exists() {
                // Same name, different clip: keep both.
                let stem = src.file_stem().unwrap().to_string_lossy();
                let ext = src.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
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

        let first = import(&medal, &clips, Mode::Copy, |_| {});
        assert_eq!((first.imported, first.duplicates, first.failed), (2, 0, 0));
        assert!(clips.join("Valorant").join("ace.mp4").exists());
        assert!(clips.join("Other").join("loose.mp4").exists());
        assert!(imported(&clips).contains("Valorant/ace.mp4"));

        let again = import(&medal, &clips, Mode::Copy, |_| {});
        assert_eq!((again.imported, again.duplicates), (0, 2));

        let lib = crate::library::scan(&clips, &base.join("thumbs"), &[]);
        assert!(lib.iter().all(|c| c.source == "medal"));
        let _ = std::fs::remove_dir_all(&base);
    }
}
