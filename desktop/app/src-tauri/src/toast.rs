// SPDX-License-Identifier: GPL-3.0-only
//! "Clip Saved" toast with Open and Compress. It never draws over a game: while a game (or any
//! exclusive-fullscreen app) is in front, a Windows notification is used instead. With the
//! window open it shows inside the window; otherwise a small window appears top right and is
//! destroyed again, so it costs nothing afterwards.

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder};

const LABEL: &str = "toast";
const SIZE: (f64, f64) = (380.0, 128.0);
/// The page closes itself after a few seconds; this is the backstop (a compress can run long).
const MAX_LIFE: Duration = Duration::from_secs(180);
/// Counts toast windows, so a backstop timer only closes its own.
static SHOWN: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Serialize)]
pub struct Saved {
    path: String,
    title: String,
    game: String,
    duration: f64,
    size: u64,
}

fn game_in_front() -> bool {
    crate::games::foreground_game().is_some() || crate::overlay::exclusive_fullscreen()
}

pub fn clip_saved(app: &AppHandle, path: &Path, recording: bool) {
    let title = path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let heading = if recording { "Recording Saved" } else { "Clip Saved" };
    if game_in_front() {
        crate::notify::show(heading, &title);
        return;
    }
    let saved = Saved {
        path: path.display().to_string(),
        game: path.parent().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        duration: uniclip_engine::edit::probe(path).map_or(0.0, |i| i.duration),
        size: std::fs::metadata(path).map_or(0, |m| m.len()),
        title,
    };
    // The window is open and on screen: show it there, no extra window.
    if let Some(w) = app.get_webview_window("main")
        && w.is_visible().unwrap_or(false)
        && !w.is_minimized().unwrap_or(true)
    {
        let _ = app.emit_to("main", "toast", saved);
        return;
    }
    if let Some(old) = app.get_webview_window(LABEL) {
        let _ = old.destroy();
    }
    let json = serde_json::to_string(&saved).unwrap_or_default();
    let url = format!("index.html#toast?d={}", crate::overlay::encode(&json));
    let Ok(w) = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(url.into()))
        .title("UniClip")
        .inner_size(SIZE.0, SIZE.1)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false)
        .build()
    else {
        crate::notify::show(heading, &saved.title);
        return;
    };
    let scale = w.scale_factor().unwrap_or(1.0);
    if let Ok(Some(m)) = app.primary_monitor() {
        let wa = m.work_area();
        let margin = (20.0 * scale) as i32;
        let _ = w.set_position(PhysicalPosition::new(wa.position.x + wa.size.width as i32 - (SIZE.0 * scale) as i32 - margin, wa.position.y + margin));
    }
    let _ = w.show();
    let me = SHOWN.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(MAX_LIFE);
        if SHOWN.load(Ordering::SeqCst) == me {
            close(&app);
        }
    });
}

pub fn close(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(LABEL) {
        let _ = w.destroy();
    }
}
