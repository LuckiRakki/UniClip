// SPDX-License-Identifier: GPL-3.0-only
//! The clip library: the clips folder on disk (one subfolder per game) plus cached thumbnails.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use std::os::windows::ffi::OsStrExt;

use serde::Serialize;
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::core::PCWSTR;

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
    /// "uniclip", or "medal" for clips imported or indexed from Medal.
    pub source: &'static str,
    /// The game folder the clip is in ("Fortnite", "Desktop"); "Other" for loose files.
    pub game: String,
    pub title: String,
    pub size: u64,
    /// Seconds since 1970.
    pub modified: u64,
    /// Filled in once the thumbnail exists.
    pub duration: Option<f64>,
    pub thumb: Option<PathBuf>,
    /// Hover-preview strip: PREVIEW_FRAMES small frames side by side.
    pub preview: Option<PathBuf>,
    /// The clip's color as "#rrggbb", for the viewer's tinted background.
    pub tint: Option<String>,
    /// Favorite, tags, collections and markers, from the library file.
    #[serde(flatten)]
    pub meta: crate::meta::ClipMeta,
}

/// One library entry for the file at `p`, or None if it isn't a video or image.
fn entry(p: PathBuf, game: &str, source: &'static str, thumbs: &Path) -> Option<Clip> {
    let (is_video, is_shot) = (ext_in(&p, &VIDEO_EXTS), ext_in(&p, &IMAGE_EXTS));
    let meta = std::fs::metadata(&p).ok()?;
    if !(is_video || is_shot) || !meta.is_file() {
        return None;
    }
    let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let mut clip = Clip {
        title: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        game: game.to_string(),
        size: meta.len(),
        modified,
        duration: None,
        thumb: is_shot.then(|| p.clone()),
        preview: None,
        tint: None,
        kind: if is_shot { "shot" } else { "clip" },
        source,
        path: p,
        meta: Default::default(),
    };
    let (png, info) = cache_paths(thumbs, &clip);
    if is_video && png.exists() {
        clip.thumb = Some(png);
        // Two lines: duration, then "#tint" or "none". Files from before previews have only the first.
        let text = std::fs::read_to_string(info).unwrap_or_default();
        let mut lines = text.lines();
        clip.duration = lines.next().and_then(|s| s.trim().parse().ok());
        if let Some(t) = lines.next().filter(|t| t.starts_with('#')) {
            clip.tint = Some(t.trim().to_string());
            clip.preview = Some(strip_path(&clip.thumb.clone().unwrap()));
        } else if text.lines().count() < 2 {
            clip.thumb = None; // made again, now with the preview strip
        }
    }
    Some(clip)
}

/// Every video and screenshot in `dir` and its direct subfolders, plus everything indexed in
/// place under `extra` (Medal folders), newest first.
pub fn scan(dir: &Path, thumbs: &Path, extra: &[PathBuf]) -> Vec<Clip> {
    let imported = crate::medal::imported(dir);
    let mut clips = Vec::new();
    let mut visit = |folder: &Path, game: &str| {
        let Ok(entries) = std::fs::read_dir(folder) else { return };
        for e in entries.flatten() {
            let p = e.path();
            let source = if imported.contains(&crate::medal::rel(dir, &p)) { "medal" } else { "uniclip" };
            clips.extend(entry(p, game, source, thumbs));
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
    for root in extra {
        for (game, p) in crate::medal::files(root) {
            clips.extend(entry(p, &game, "medal", thumbs));
        }
    }
    clips.sort_by(|a, b| b.modified.cmp(&a.modified));
    clips
}

/// Sends files to the Recycle Bin, so a mistaken delete can be undone from there.
pub fn recycle(paths: &[PathBuf]) -> Result<(), String> {
    use windows::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW, SHFileOperationW};
    // A list of NUL-terminated paths ending with an extra NUL.
    let mut from: Vec<u16> = Vec::new();
    for p in paths {
        from.extend(p.as_os_str().encode_wide());
        from.push(0);
    }
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI).0 as u16,
        ..Default::default()
    };
    let r = unsafe { SHFileOperationW(&mut op) };
    if r != 0 || op.fAnyOperationsAborted.as_bool() { Err(format!("couldn't move to the Recycle Bin (error {r})")) } else { Ok(()) }
}

/// Free bytes on the drive holding `dir` (or its nearest existing parent).
pub fn free_bytes(dir: &Path) -> Option<u64> {
    let existing = dir.ancestors().find(|p| p.exists())?;
    let wide: Vec<u16> = existing.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0u64;
    unsafe { GetDiskFreeSpaceExW(PCWSTR(wide.as_ptr()), Some(&mut free), None, None) }.ok()?;
    Some(free)
}

/// Below this much free space, new clips may fail to save.
pub const LOW_FREE: u64 = 5_000_000_000;

/// The warning to show, if any: a nearly full drive first, then going over the size limit.
pub fn storage_warning(used: u64, free: Option<u64>, cap_gb: u32) -> Option<String> {
    let gb = |b: u64| b as f64 / 1e9;
    match free {
        Some(f) if f < LOW_FREE => Some(format!("Only {:.1} GB free on the clips drive. New clips may not save.", gb(f))),
        _ if cap_gb > 0 && used > cap_gb as u64 * 1_000_000_000 => Some(format!("Clips use {:.1} GB, over your {cap_gb} GB limit. Delete or move some clips.", gb(used))),
        _ => None,
    }
}

/// Thumbnail and duration files for a clip; the name changes when the file does.
fn cache_paths(thumbs: &Path, c: &Clip) -> (PathBuf, PathBuf) {
    let mut h = DefaultHasher::new();
    (&c.path, c.size, c.modified).hash(&mut h);
    let key = format!("{:016x}", h.finish());
    (thumbs.join(format!("{key}.png")), thumbs.join(format!("{key}.txt")))
}

pub const PREVIEW_FRAMES: usize = 12;

fn strip_path(thumb: &Path) -> PathBuf {
    thumb.with_extension("strip.png")
}

/// Makes the thumbnail and hover-preview strip for `clip` and returns it with its duration and
/// tint filled in. A strip that can't be made is not tried again.
pub fn make_thumb(thumbs: &Path, mut clip: Clip) -> Result<Clip, String> {
    std::fs::create_dir_all(thumbs).map_err(|e| e.to_string())?;
    let (png, info) = cache_paths(thumbs, &clip);
    let secs = uniclip_engine::thumbnail(&clip.path, &png)?;
    let strip = strip_path(&png);
    let tint = uniclip_engine::preview_strip(&clip.path, &strip, PREVIEW_FRAMES).map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
    let _ = std::fs::write(info, format!("{secs:.2}\n{}", tint.as_deref().unwrap_or("none")));
    clip.thumb = Some(png);
    clip.duration = Some(secs);
    if let Ok(t) = tint {
        clip.tint = Some(t);
        clip.preview = Some(strip);
    }
    Ok(clip)
}

/// True if `path` is a video or screenshot inside the clips folder or an indexed folder
/// (the only files the UI may open).
pub fn is_clip(dirs: &[&Path], path: &Path) -> bool {
    let Ok(path) = path.canonicalize() else { return false };
    let inside = dirs.iter().any(|d| d.canonicalize().is_ok_and(|d| path.starts_with(d)));
    inside && (ext_in(&path, &VIDEO_EXTS) || ext_in(&path, &IMAGE_EXTS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_warnings() {
        assert_eq!(storage_warning(10, Some(LOW_FREE * 2), 0), None);
        assert!(storage_warning(10, Some(1_000_000_000), 0).unwrap().starts_with("Only 1.0 GB free"));
        assert!(storage_warning(3_000_000_000, Some(LOW_FREE * 2), 2).unwrap().contains("over your 2 GB limit"));
        assert_eq!(storage_warning(1_000_000_000, None, 2), None);
        assert!(free_bytes(&std::env::temp_dir().join("does-not-exist-yet")).is_some());
    }

    #[test]
    fn scans_game_folders_and_guards_paths() {
        let dir = std::env::temp_dir().join("uniclip-library-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Fortnite")).unwrap();
        std::fs::write(dir.join("Fortnite").join("Fortnite - 1.mp4"), b"x").unwrap();
        std::fs::write(dir.join("loose.MP4"), b"xy").unwrap();
        std::fs::write(dir.join("notes.txt"), b"no").unwrap();
        std::fs::write(dir.join("Fortnite").join("Fortnite - 2.png"), b"p").unwrap();
        let clips = scan(&dir, &dir.join("thumbs"), &[]);
        let mut games: Vec<_> = clips.iter().map(|c| (c.game.as_str(), c.title.as_str())).collect();
        games.sort();
        assert_eq!(games, [("Fortnite", "Fortnite - 1"), ("Fortnite", "Fortnite - 2"), ("Other", "loose")]);
        let shot = clips.iter().find(|c| c.kind == "shot").unwrap();
        assert_eq!(shot.thumb.as_deref(), Some(shot.path.as_path()));
        assert!(is_clip(&[&dir], &dir.join("Fortnite").join("Fortnite - 1.mp4")));
        assert!(!is_clip(&[&dir], &dir.join("notes.txt")));
        assert!(!is_clip(&[&dir.join("Fortnite")], &dir.join("loose.MP4")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
