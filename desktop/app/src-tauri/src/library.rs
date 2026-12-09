// SPDX-License-Identifier: GPL-3.0-only
//! The clip library: the clips folder on disk (one subfolder per game) plus cached thumbnails.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Serialize;

const VIDEO_EXTS: [&str; 3] = ["mp4", "mkv", "mov"];
const IMAGE_EXTS: [&str; 3] = ["png", "jpg", "jpeg"];

fn ext_in(p: &Path, exts: &[&str]) -> bool {
    p.extension().and_then(|x| x.to_str()).is_some_and(|x| exts.contains(&x.to_ascii_lowercase().as_str()))
}

#[derive(Clone, Serialize)]
pub struct Clip {
    pub path: PathBuf,
    /// "clip" or "shot" (a screenshot).
    pub kind: &'static str,
    /// The game folder the clip is in ("Fortnite", "Desktop"); "Other" for loose files.
    pub game: String,
    pub title: String,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: u64,
    /// Filled in once the thumbnail exists.
    pub duration: Option<f64>,
    pub thumb: Option<PathBuf>,
}

/// Every video and screenshot in `dir` and its direct subfolders, newest first.
pub fn scan(dir: &Path, thumbs: &Path) -> Vec<Clip> {
    let mut clips = Vec::new();
    let mut visit = |folder: &Path, game: &str| {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let (is_video, is_shot) = (ext_in(&p, &VIDEO_EXTS), ext_in(&p, &IMAGE_EXTS));
            let Ok(meta) = e.metadata() else { continue };
            if !(is_video || is_shot) || !meta.is_file() {
                continue;
            }
            let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
            let mut clip = Clip {
                title: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
                game: game.to_string(),
                size: meta.len(),
                modified,
                duration: None,
                thumb: is_shot.then(|| p.clone()),
                kind: if is_shot { "shot" } else { "clip" },
                path: p,
            };
            let (png, dur) = cache_paths(thumbs, &clip);
            if is_video && png.exists() {
                clip.thumb = Some(png);
                clip.duration = std::fs::read_to_string(dur).ok().and_then(|s| s.trim().parse().ok());
            }
            clips.push(clip);
        }
    };
    visit(dir, "Other");
    if let Ok(entries) = std::fs::read_dir(dir) {
        for e in entries.flatten() {
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                visit(&e.path(), &e.file_name().to_string_lossy());
            }
        }
    }
    clips.sort_by(|a, b| b.modified.cmp(&a.modified));
    clips
}

/// Thumbnail and duration files for a clip; the name changes when the file does.
fn cache_paths(thumbs: &Path, c: &Clip) -> (PathBuf, PathBuf) {
    let mut h = DefaultHasher::new();
    (&c.path, c.size, c.modified).hash(&mut h);
    let key = format!("{:016x}", h.finish());
    (thumbs.join(format!("{key}.png")), thumbs.join(format!("{key}.txt")))
}

/// Makes the thumbnail for `clip` and returns it with its duration filled in.
pub fn make_thumb(thumbs: &Path, mut clip: Clip) -> Result<Clip, String> {
    std::fs::create_dir_all(thumbs).map_err(|e| e.to_string())?;
    let (png, dur) = cache_paths(thumbs, &clip);
    let secs = uniclip_engine::thumbnail(&clip.path, &png)?;
    let _ = std::fs::write(dur, format!("{secs:.2}"));
    clip.thumb = Some(png);
    clip.duration = Some(secs);
    Ok(clip)
}

/// True if `path` is a video or screenshot inside the clips folder (the only files the UI may open).
pub fn is_clip(dir: &Path, path: &Path) -> bool {
    let (Ok(dir), Ok(path)) = (dir.canonicalize(), path.canonicalize()) else { return false };
    path.starts_with(dir) && (ext_in(&path, &VIDEO_EXTS) || ext_in(&path, &IMAGE_EXTS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_game_folders_and_guards_paths() {
        let dir = std::env::temp_dir().join("uniclip-library-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Fortnite")).unwrap();
        std::fs::write(dir.join("Fortnite").join("Fortnite - 1.mp4"), b"x").unwrap();
        std::fs::write(dir.join("loose.MP4"), b"xy").unwrap();
        std::fs::write(dir.join("notes.txt"), b"no").unwrap();
        std::fs::write(dir.join("Fortnite").join("Fortnite - 2.png"), b"p").unwrap();
        let clips = scan(&dir, &dir.join("thumbs"));
        let mut games: Vec<_> = clips.iter().map(|c| (c.game.as_str(), c.title.as_str())).collect();
        games.sort();
        assert_eq!(games, [("Fortnite", "Fortnite - 1"), ("Fortnite", "Fortnite - 2"), ("Other", "loose")]);
        let shot = clips.iter().find(|c| c.kind == "shot").unwrap();
        assert_eq!(shot.thumb.as_deref(), Some(shot.path.as_path()));
        assert!(is_clip(&dir, &dir.join("Fortnite").join("Fortnite - 1.mp4")));
        assert!(!is_clip(&dir, &dir.join("notes.txt")));
        assert!(!is_clip(&dir.join("Fortnite"), &dir.join("loose.MP4")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
