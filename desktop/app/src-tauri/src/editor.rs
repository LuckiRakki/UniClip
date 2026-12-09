// SPDX-License-Identifier: GPL-3.0-only
//! The clip editor's backend: saving trims and compressing for Discord, in the background.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use uniclip_engine::edit::{self, Edit, Mode};

/// Set to stop the running export.
pub static CANCEL: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);

#[derive(Deserialize)]
pub struct EditIn {
    start: f64,
    end: f64,
    gains: Vec<f32>,
    crop: Option<[u32; 4]>,
    speed: f64,
}

/// Progress for the open clip screen: `progress` 0..1, then `done` (the new file) or `error`.
#[derive(Clone, Serialize, Default)]
struct Update {
    progress: f64,
    done: Option<PathBuf>,
    size: Option<u64>,
    /// Bulk compress: how many files were copied.
    count: Option<usize>,
    error: Option<String>,
}

/// "copy" (lossless, keyframe cut), "precise" (re-encoded, frame-exact) or "discord"
/// (re-encoded to land under `target_mb`, copied to the clipboard).
#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Copy,
    Precise,
    Discord,
}

pub fn export(app: AppHandle, path: PathBuf, e: EditIn, kind: Kind, target_mb: u32, overwrite: bool, encoders: Vec<String>) -> Result<(), String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("another export is still running".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let compressed = app.path().app_data_dir().map_err(|e| e.to_string())?.join("Compressed");
    std::thread::Builder::new()
        .name("uniclip-export".into())
        .spawn(move || {
            let r = run(&app, &path, e, kind, target_mb, overwrite, &encoders, &compressed, &|p| p, true);
            RUNNING.store(false, Ordering::SeqCst);
            let u = match r {
                Ok(out) => Update { progress: 1.0, size: std::fs::metadata(&out).ok().map(|m| m.len()), done: Some(out), ..Default::default() },
                Err(e) => Update { error: Some(e), ..Default::default() },
            };
            let _ = app.emit("export", u);
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Compresses whole clips one after another for Discord and copies them all to the clipboard.
pub fn compress_many(app: AppHandle, paths: Vec<PathBuf>, target_mb: u32, encoders: Vec<String>) -> Result<(), String> {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return Err("another export is still running".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let compressed = app.path().app_data_dir().map_err(|e| e.to_string())?.join("Compressed");
    std::thread::Builder::new()
        .name("uniclip-export".into())
        .spawn(move || {
            let n = paths.len().max(1) as f64;
            let mut outs = Vec::new();
            let mut err = None;
            for (i, p) in paths.iter().enumerate() {
                let whole = EditIn { start: 0.0, end: f64::MAX, gains: Vec::new(), crop: None, speed: 1.0 };
                match run(&app, p, whole, Kind::Discord, target_mb, false, &encoders, &compressed, &|x| (i as f64 + x) / n, false) {
                    Ok(o) => outs.push(o),
                    Err(e) => {
                        err = Some(format!("{}: {e}", p.file_stem().unwrap_or_default().to_string_lossy()));
                        break;
                    }
                }
            }
            let refs: Vec<&Path> = outs.iter().map(|p| p.as_path()).collect();
            let r = if refs.is_empty() { Ok(()) } else { copy_files_to_clipboard(&refs) };
            RUNNING.store(false, Ordering::SeqCst);
            let u = match err.or(r.err()) {
                None => Update { progress: 1.0, size: Some(outs.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum()), count: Some(outs.len()), done: outs.first().cloned(), ..Default::default() },
                Some(e) => Update { error: Some(e), count: Some(outs.len()), ..Default::default() },
            };
            let _ = app.emit("export", u);
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

#[allow(clippy::too_many_arguments)]
fn run(app: &AppHandle, path: &Path, e: EditIn, kind: Kind, target_mb: u32, overwrite: bool, encoders: &[String], compressed: &Path, scale: &dyn Fn(f64) -> f64, clipboard: bool) -> Result<PathBuf, String> {
    let info = edit::probe(path)?;
    let end = if info.duration > 0.0 { e.end.min(info.duration) } else { e.end };
    let edit = Edit { start: e.start.max(0.0), end, gains: e.gains, crop: e.crop, speed: e.speed };
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let out = match kind {
        Kind::Discord => {
            std::fs::create_dir_all(compressed).map_err(|e| e.to_string())?;
            unique(compressed, &format!("{stem} (Discord)"))
        }
        _ if overwrite => path.with_extension("uniclip-tmp.mp4"),
        _ => unique(path.parent().unwrap_or(Path::new(".")), &format!("{stem} (Trim)")),
    };
    let mut progress = |p: f64| {
        let _ = app.emit("export", Update { progress: scale(p), ..Default::default() });
    };
    // Every encoder the capture settings allow, then Windows' own as a last resort.
    let mut names: Vec<String> = encoders.to_vec();
    names.push("h264_mf".into());
    let encode = |mode: &dyn Fn(&str) -> Mode, progress: &mut dyn FnMut(f64)| -> Result<(), String> {
        let mut last = String::new();
        for n in &names {
            match edit::export(path, &out, &edit, &mode(n), progress, &CANCEL) {
                Ok(()) => return Ok(()),
                Err(e) if CANCEL.load(Ordering::Relaxed) => return Err(e),
                Err(e) => last = e,
            }
        }
        Err(last)
    };

    match kind {
        Kind::Copy => edit::export(path, &out, &edit, &Mode::Copy, &mut progress, &CANCEL)?,
        Kind::Precise => {
            let kbps = info.kbps.max(8000);
            encode(&|n| Mode::Encode { encoder: n.into(), video_kbps: kbps, audio_kbps: 192, max_height: 0, max_fps: 0, mix_audio: false }, &mut progress)?
        }
        Kind::Discord => {
            let target = target_mb.max(1) as u64 * 1_000_000;
            let secs = (edit.end - edit.start) / edit.speed.clamp(0.25, 2.0);
            let height = edit.crop.map_or(info.height, |c| c[3].min(info.height));
            let mut plan = edit::compress_plan(target, secs, height, info.fps);
            // Hardware encoders can overshoot a little: aim lower and retry if the file is still too big.
            for _ in 0..3 {
                let p = plan.clone();
                encode(&|n| Mode::Encode { encoder: n.into(), video_kbps: p.video_kbps, audio_kbps: p.audio_kbps, max_height: p.height, max_fps: p.fps, mix_audio: true }, &mut progress)?;
                let size = std::fs::metadata(&out).map_err(|e| e.to_string())?.len();
                if size <= target {
                    break;
                }
                plan.video_kbps = (plan.video_kbps as f64 * target as f64 / size as f64 * 0.92) as u32;
            }
            let size = std::fs::metadata(&out).map_err(|e| e.to_string())?.len();
            if size > target {
                return Err(format!("couldn't get it under {target_mb} MB; try a shorter trim"));
            }
            if clipboard {
                copy_files_to_clipboard(&[&out])?;
            }
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            crate::state(app).meta.count(path, Some(now));
        }
    }
    if overwrite && kind != Kind::Discord {
        // Replace the original only once the new file is complete.
        std::fs::rename(&out, path).map_err(|e| format!("replacing the original: {e}"))?;
        return Ok(path.to_path_buf());
    }
    Ok(out)
}

/// `<dir>\<name>.mp4`, or `<name> 2.mp4` and so on if taken.
fn unique(dir: &Path, name: &str) -> PathBuf {
    let mut p = dir.join(format!("{name}.mp4"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{name} {n}.mp4"));
        n += 1;
    }
    p
}

/// Puts files on the clipboard the way Explorer's Copy does, so Ctrl+V in Discord attaches them.
pub fn copy_files_to_clipboard(files: &[&Path]) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    use windows::Win32::System::Ole::CF_HDROP;
    use windows::Win32::UI::Shell::DROPFILES;

    // DROPFILES, then the paths as UTF-16, each NUL-terminated, with one more NUL at the end.
    let mut wide: Vec<u16> = Vec::new();
    for f in files {
        wide.extend(f.as_os_str().encode_wide());
        wide.push(0);
    }
    wide.push(0);
    let header = std::mem::size_of::<DROPFILES>();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, header + wide.len() * 2).map_err(|e| e.to_string())?;
        let ptr = GlobalLock(mem) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(Some(mem));
            return Err("clipboard memory".into());
        }
        let df = DROPFILES { pFiles: header as u32, fWide: true.into(), ..Default::default() };
        std::ptr::write_unaligned(ptr as *mut DROPFILES, df);
        std::ptr::copy_nonoverlapping(wide.as_ptr() as *const u8, ptr.add(header), wide.len() * 2);
        let _ = GlobalUnlock(mem);
        OpenClipboard(None).map_err(|e| format!("clipboard busy: {e}"))?;
        let _ = EmptyClipboard();
        let r = SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(mem.0)));
        let _ = CloseClipboard();
        if let Err(e) = r {
            let _ = GlobalFree(Some(HGLOBAL(mem.0)));
            return Err(e.to_string());
        }
    }
    Ok(())
}
