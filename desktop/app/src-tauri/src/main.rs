// SPDX-License-Identifier: GPL-3.0-only
//! UniClip desktop app shell: tray, hotkey, settings, and the capture engine running in-process.
//! The window is created on demand and destroyed on close, so tray-only idle carries no WebView.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod games;
mod library;
mod editor;
mod medal;
mod meta;
mod notify;
mod overlay;
mod settings;
mod toast;
mod sound;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use games::Game;
use serde::Serialize;
use settings::{Hotkeys, Settings};
use tauri::menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use uniclip_engine::{Config, Engine, Event, Gain, Mode, Target};

/// How often the foreground window is checked for a game.
const WATCH_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Clone, Default, Serialize)]
struct Status {
    running: bool,
    paused: bool,
    /// What the buffer is capturing: a game name, "Desktop", or None.
    source: Option<String>,
    detail: Option<String>,
    last_clip: Option<String>,
    /// Mic muted by the hotkey (the track keeps running, silent).
    mic_muted: bool,
    /// Drive nearly full or clips over the size limit.
    storage_warning: Option<String>,
    /// A full recording is running (or will, once something is being captured).
    recording: bool,
    /// When it started, in seconds since 1970, for the timer in the window.
    recording_since: Option<u64>,
    /// Desktop clipping is recording black because a private app is in front.
    private: bool,
}

/// What the engine should be capturing.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    Nothing,
    Desktop,
    Game(Game),
}

struct AppState {
    engine: Mutex<Option<Engine>>,
    /// The source the running engine was started for.
    source: Mutex<Source>,
    status: Mutex<Status>,
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    /// Library thumbnail cache.
    thumbs_dir: PathBuf,
    meta: meta::Meta,
    /// Marker hotkey presses, matched to clips when they're saved.
    markers: Mutex<Vec<std::time::SystemTime>>,
    /// A clip the toast asked to open, for the window to pick up once it has loaded.
    pending_open: Mutex<Option<String>>,
    /// When the last Save Clip was pressed: the saved clip ends there.
    last_save: Mutex<Option<std::time::SystemTime>>,
    thumbs_running: AtomicBool,
    pause_item: CheckMenuItem<tauri::Wry>,
    desktop_item: CheckMenuItem<tauri::Wry>,
    save_item: tauri::menu::MenuItem<tauri::Wry>,
    /// Live audio volumes, shared with every engine this app starts.
    system_gain: Gain,
    mic_gain: Gain,
    discord_gain: Gain,
}

fn state(app: &AppHandle) -> tauri::State<'_, AppState> {
    app.state::<AppState>()
}

fn set_status(app: &AppHandle, f: impl FnOnce(&mut Status)) {
    let s = {
        let st = state(app);
        let mut s = st.status.lock().unwrap();
        f(&mut s);
        s.clone()
    };
    if let Some(tray) = app.tray_by_id("main") {
        let tip = match (s.running, s.paused, &s.source) {
            (true, _, Some(src)) => format!("UniClip: capturing {src} (Alt+F10 saves)"),
            (_, true, _) => "UniClip: paused".to_string(),
            (false, false, _) => format!("UniClip: {}", s.detail.as_deref().unwrap_or("waiting for a game")),
            _ => "UniClip".to_string(),
        };
        let _ = tray.set_tooltip(Some(tip));
    }
    let _ = app.emit("status", s);
}

fn on_engine_event(app: AppHandle) -> uniclip_engine::OnEvent {
    Arc::new(move |e| match e {
        Event::Saved(p) => {
            if state(&app).settings.lock().unwrap().save_sound {
                sound::play_saved();
            }
            let name = p.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            attach_markers(&app, &p);
            toast::clip_saved(&app, &p, name.ends_with("(Recording)"));
            set_status(&app, |s| s.last_clip = Some(p.display().to_string()));
            check_storage(&app);
        }
        Event::Screenshot(p) => {
            if state(&app).settings.lock().unwrap().save_sound {
                sound::play_saved();
            }
            set_status(&app, |s| s.last_clip = Some(p.display().to_string()));
            check_storage(&app);
        }
        Event::ScreenshotFailed(e) => {
            notify::show("Screenshot Not Saved", &e);
        }
        Event::SaveFailed(e) => {
            notify::show("Clip Not Saved", &e);
            set_status(&app, |s| s.detail = Some(format!("Clip save failed: {e}")));
        }
        Event::DriveBehind => set_status(&app, |s| s.detail = Some("Your drive can't keep up with the replay buffer. Try RAM mode or a lower bitrate.".into())),
        Event::Failed(e) => set_status(&app, |s| {
            s.running = false;
            s.detail = Some(e);
        }),
    })
}

/// Updates the storage warning; a new warning also shows as a notification once.
fn check_storage(app: &AppHandle) {
    let st = state(app);
    let (dir, cap) = {
        let s = st.settings.lock().unwrap();
        (s.clips_dir.clone(), s.storage_cap_gb)
    };
    // Only the clips folder counts toward the limit; indexed folders live elsewhere.
    let used: u64 = library::scan(&dir, &st.thumbs_dir, &[]).iter().map(|c| c.size).sum();
    let warning = library::storage_warning(used, library::free_bytes(&dir), cap);
    let old = st.status.lock().unwrap().storage_warning.clone();
    if warning != old {
        if let Some(w) = &warning {
            notify::show("UniClip Storage", w);
        }
        set_status(app, |s| s.storage_warning = warning);
    }
}

/// Stops the current engine and starts one for `source` (or none for Nothing).
fn switch_to(app: &AppHandle, source: Source) {
    stop_engine(app);
    let was = std::mem::replace(&mut *state(app).source.lock().unwrap(), source.clone());
    let settings = state(app).settings.lock().unwrap().clone();
    let (target, name) = match &source {
        Source::Nothing => {
            // Nothing to record any more: the recording ended with the engine.
            set_status(app, |s| {
                s.recording = false;
                s.recording_since = None;
                s.running = false;
                s.source = None;
                s.detail = Some("waiting for a game".into());
            });
            return;
        }
        Source::Desktop => (if settings.desktop_monitor == "mouse" { Target::MouseMonitor } else { Target::PrimaryMonitor }, "Desktop".to_string()),
        Source::Game(g) => {
            let folder = games::folder_name(&g.name);
            adopt_old_folder(&settings.clips_dir, &games::folder_name(&g.key), &folder);
            let icon = state(app).thumbs_dir.join("icons").join(format!("{folder}.png"));
            if !icon.exists() {
                let exe = g.exe.clone();
                std::thread::spawn(move || {
                    let _ = std::fs::create_dir_all(icon.parent().unwrap());
                    let _ = games::save_icon(&exe, &icon);
                });
            }
            (Target::Window(g.hwnd), folder)
        }
    };
    let mut last_err = String::from("no encoder configured");
    for encoder in settings.encoders() {
        let cfg = Config {
            target: target.clone(),
            mode: if settings.buffer_mode == "ram" { Mode::Ram } else { Mode::Disk },
            clip_secs: settings.clip_secs,
            fps: settings.fps,
            mbps: settings.mbps,
            max_height: settings.max_height,
            record: state(app).status.lock().unwrap().recording,
            encoder,
            // Clips\<Game>\<Game> - date time.mp4, Clips\Desktop\Desktop - date time.mp4
            out_dir: settings.clips_dir.join(&name),
            name: name.clone(),
            seg_dir: std::env::temp_dir().join("uniclip-segments"),
            system_audio: settings.system_audio,
            mic: settings.mic,
            discord: settings.discord_audio,
            system_gain: state(app).system_gain.clone(),
            mic_gain: state(app).mic_gain.clone(),
            discord_gain: state(app).discord_gain.clone(),
        };
        match Engine::start(cfg, on_engine_event(app.clone())) {
            Ok(engine) => {
                let detail = engine.description.clone();
                *state(app).engine.lock().unwrap() = Some(engine);
                let label = if let Source::Game(g) = &source { g.name.clone() } else { name.clone() };
                set_status(app, |s| {
                    s.running = true;
                    s.source = Some(label);
                    s.detail = Some(detail);
                });
                // Once per game launch, not on restarts for settings changes or retries.
                if let Source::Game(g) = &source {
                    let same = matches!(&was, Source::Game(o) if o.pid == g.pid);
                    if settings.game_overlay && !same {
                        overlay::show(app, g.hwnd, &format!("Clipping Is On · {}", g.name), &overlay_hint(&settings));
                    }
                }
                return;
            }
            Err(e) => last_err = e,
        }
    }
    set_status(app, |s| {
        s.running = false;
        s.source = None;
        s.detail = Some(last_err);
    });
}

fn stop_engine(app: &AppHandle) {
    // Take it out first: dropping joins the capture thread, whose events lock the state.
    let engine = state(app).engine.lock().unwrap().take();
    drop(engine);
}

/// Clips saved before a game got its proper name ("GarrysMod") move to the new folder
/// ("Garry's Mod") the first time, so the Library keeps one entry per game.
fn adopt_old_folder(clips_dir: &std::path::Path, old: &str, new: &str) {
    let (from, to) = (clips_dir.join(old), clips_dir.join(new));
    if old != new && from.is_dir() && !to.exists() {
        let _ = std::fs::rename(from, to);
    }
}

/// Renames a game everywhere: its clips folder now, and every clip saved for it later.
#[tauri::command(async)]
fn rename_game(app: AppHandle, old: String, new: String) -> Result<String, String> {
    let new = games::folder_name(new.trim());
    if new == "Other" || new == "Desktop" {
        return Err(format!("{new} is reserved, pick another name"));
    }
    let st = state(&app);
    let dir = st.settings.lock().unwrap().clips_dir.clone();
    let (from, to) = (dir.join(&old), dir.join(&new));
    if old == new || !from.is_dir() {
        return Err("that game has no clips folder".into());
    }
    if to.exists() {
        // Merging into a game that already has clips: move files one by one, never overwrite.
        for entry in std::fs::read_dir(&from).map_err(|e| e.to_string())?.flatten() {
            let target = to.join(entry.file_name());
            if !target.exists() {
                std::fs::rename(entry.path(), target).map_err(|e| e.to_string())?;
            }
        }
        let _ = std::fs::remove_dir(&from); // fails, harmlessly, if a same-named file stayed behind
    } else {
        std::fs::rename(&from, &to).map_err(|e| e.to_string())?;
    }
    st.meta.moved(&from, &to);
    let mut s = st.settings.lock().unwrap();
    for v in s.game_names.values_mut().filter(|v| **v == old) {
        *v = new.clone();
    }
    s.game_names.insert(old.clone(), new.clone());
    for p in s.pinned_games.iter_mut().filter(|p| **p == old) {
        *p = new.clone();
    }
    s.pinned_games.dedup();
    s.save(&st.settings_path).map_err(|e| e.to_string())?;
    drop(s);
    // The running buffer would keep saving into the old folder: restart it under the new name.
    let current = st.source.lock().unwrap().clone();
    if let Source::Game(mut g) = current {
        if games::folder_name(&g.name) == old {
            g.name = new.clone();
            switch_to(&app, Source::Game(g));
        }
    }
    Ok(new)
}

/// The Medal folder to offer: `dir` if given, else Medal's default; None if there's nothing to import.
#[tauri::command(async)]
fn medal_find(dir: Option<String>) -> Option<medal::Found> {
    let dir = dir.map(PathBuf::from).or_else(medal::default_dir)?;
    let found = medal::find(&dir);
    (found.count > 0).then_some(found)
}

#[tauri::command(async)]
fn medal_pick(app: AppHandle) -> Option<medal::Found> {
    let dir = app.dialog().file().blocking_pick_folder()?.into_path().ok()?;
    Some(medal::find(&dir))
}

/// Imports in the background; progress arrives as "medal" events, the last one with `finished`.
#[tauri::command]
fn medal_import(app: AppHandle, dir: String, mode: medal::Mode) {
    std::thread::spawn(move || {
        let root = PathBuf::from(dir);
        let clips_dir = state(&app).settings.lock().unwrap().clips_dir.clone();
        let emit = |p: &medal::Progress, finished: bool| {
            let _ = app.emit("medal", serde_json::json!({ "progress": p, "finished": finished }));
        };
        let result = medal::import(&root, &clips_dir, mode, |p| emit(p, false));
        if mode == medal::Mode::Leave {
            let st = state(&app);
            let mut s = st.settings.lock().unwrap();
            if !s.library_dirs.contains(&root) {
                s.library_dirs.push(root);
                let _ = s.save(&st.settings_path);
            }
            drop(s);
            allow_assets(&app);
        }
        check_storage(&app);
        emit(&result, true);
    });
}

/// What should be captured now: the current game while it runs, else a new foreground game,
/// else the desktop if Desktop clipping is on.
fn wanted_source(app: &AppHandle) -> Source {
    if let Source::Game(g) = &*state(app).source.lock().unwrap() {
        // Alt-tabbing away keeps the game; only quitting it ends its capture.
        if games::is_running(g.pid) && games::window_alive(g.hwnd) {
            return Source::Game(g.clone());
        }
    }
    if let Some(mut g) = games::foreground_game() {
        let st = state(app);
        let s = st.settings.lock().unwrap();
        if let Some(n) = s.game_names.get(&g.name).or_else(|| s.game_names.get(&g.key)) {
            g.name = n.clone();
        }
        return Source::Game(g);
    }
    if state(app).settings.lock().unwrap().desktop_clipping { Source::Desktop } else { Source::Nothing }
}

fn watch_games(app: AppHandle) {
    std::thread::spawn(move || loop {
        if !state(&app).status.lock().unwrap().paused {
            let want = wanted_source(&app);
            let (current, running) = (state(&app).source.lock().unwrap().clone(), state(&app).engine.lock().unwrap().is_some());
            // Also retry a source whose engine failed to start or stopped with an error.
            let failed = want != Source::Nothing && !state(&app).status.lock().unwrap().running;
            if want != current || (failed && running) {
                switch_to(&app, want);
            }
        }
        std::thread::sleep(WATCH_INTERVAL);
    });
}

/// Blanks Desktop clipping while an app from the privacy list is in front. Polls quickly so
/// little of the app ever reaches the buffer; games are captured by window, so they don't need it.
fn watch_privacy(app: AppHandle) {
    std::thread::spawn(move || loop {
        let st = state(&app);
        let desktop = *st.source.lock().unwrap() == Source::Desktop;
        let private = desktop && {
            let list = st.settings.lock().unwrap().privacy_apps.clone();
            !list.is_empty() && games::foreground_exe().is_some_and(|exe| list.iter().any(|a| a.eq_ignore_ascii_case(&exe)))
        };
        if let Some(e) = st.engine.lock().unwrap().as_ref() {
            e.set_private(private);
        }
        if st.status.lock().unwrap().private != private {
            set_status(&app, |s| s.private = private);
        }
        std::thread::sleep(Duration::from_millis(250));
    });
}

fn set_paused(app: &AppHandle, paused: bool) {
    state(app).status.lock().unwrap().paused = paused;
    if paused {
        stop_engine(app);
        *state(app).source.lock().unwrap() = Source::Nothing;
        set_status(app, |s| {
            s.running = false;
            s.source = None;
            s.detail = None;
            s.recording = false;
            s.recording_since = None;
        });
    } else {
        let want = wanted_source(app);
        switch_to(app, want);
    }
    let _ = state(app).pause_item.set_checked(paused);
}

fn set_desktop_clipping(app: &AppHandle, on: bool) {
    let st = state(app);
    let mut settings = st.settings.lock().unwrap();
    settings.desktop_clipping = on;
    let _ = settings.save(&st.settings_path);
    let _ = st.desktop_item.set_checked(on);
    // The game watcher picks up the change within a couple of seconds.
}

fn save_now(app: &AppHandle) {
    if let Some(e) = state(app).engine.lock().unwrap().as_ref() {
        *state(app).last_save.lock().unwrap() = Some(std::time::SystemTime::now());
        e.save_clip();
    }
}

fn set_recording(app: &AppHandle, on: bool) {
    let st = state(app);
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    set_status(app, |s| {
        s.recording = on;
        s.recording_since = on.then_some(since);
    });
    if let Some(e) = st.engine.lock().unwrap().as_ref() {
        e.set_recording(on);
    }
    sound::play_record(on);
}

/// Stores the markers that fall inside a clip that was just saved, as seconds into it.
fn attach_markers(app: &AppHandle, clip: &std::path::Path) {
    use std::time::{Duration, SystemTime};
    let st = state(app);
    let recording = clip.file_stem().is_some_and(|s| s.to_string_lossy().ends_with("(Recording)"));
    let end = if recording { None } else { st.last_save.lock().unwrap().take() }.unwrap_or_else(SystemTime::now);
    let Ok(info) = uniclip_engine::edit::probe(clip) else { return };
    let start = end - Duration::from_secs_f64(info.duration);
    let mut markers = st.markers.lock().unwrap();
    for m in markers.iter().filter(|m| **m >= start && **m <= end) {
        let _ = st.meta.add_marker(clip, m.duration_since(start).unwrap_or_default().as_secs_f64());
    }
    // Nothing older than the longest possible clip can match again.
    markers.retain(|m| m.elapsed().is_ok_and(|e| e < Duration::from_secs(15 * 60)));
}

fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    // Wide like a media app: most of the main screen, centered (Lucki's request).
    let (w, h) = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| {
            let size = m.work_area().size.to_logical::<f64>(m.scale_factor());
            ((size.width * 0.92).max(960.0), (size.height * 0.92).max(640.0))
        })
        .unwrap_or((1440.0, 860.0));
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("UniClip")
        .inner_size(w, h)
        .min_inner_size(640.0, 420.0)
        .center()
        .build();
}

#[tauri::command]
fn get_status(app: AppHandle) -> Status {
    state(&app).status.lock().unwrap().clone()
}

#[tauri::command]
fn save_clip(app: AppHandle) {
    save_now(&app);
}

#[tauri::command]
fn open_clips_folder(app: AppHandle) -> Result<(), String> {
    let dir = state(&app).settings.lock().unwrap().clips_dir.clone();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    std::process::Command::new("explorer").arg(&dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Lets the UI load thumbnails (asset protocol) from the clips folder and the thumbnail cache only.
fn allow_assets(app: &AppHandle) {
    let st = state(app);
    let scope = app.asset_protocol_scope();
    let s = st.settings.lock().unwrap();
    for dir in std::iter::once(&s.clips_dir).chain(&s.library_dirs) {
        let _ = scope.allow_directory(dir, true);
    }
    let _ = scope.allow_directory(&st.thumbs_dir, true);
}

/// Game folder name to its icon file, for games UniClip has seen running.
#[tauri::command(async)]
fn game_icons(app: AppHandle) -> std::collections::HashMap<String, PathBuf> {
    let dir = state(&app).thumbs_dir.join("icons");
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| Some((e.path().file_stem()?.to_str()?.to_string(), e.path()))).collect()
}

#[tauri::command(async)]
fn list_clips(app: AppHandle) -> Vec<library::Clip> {
    let st = state(&app);
    let (dir, extra) = {
        let s = st.settings.lock().unwrap();
        (s.clips_dir.clone(), s.library_dirs.clone())
    };
    let mut clips = library::scan(&dir, &st.thumbs_dir, &extra);
    for c in &mut clips {
        c.meta = st.meta.get(&c.path);
    }
    let missing: Vec<_> = clips.iter().filter(|c| c.thumb.is_none()).cloned().collect();
    if !missing.is_empty() && !st.thumbs_running.swap(true, Ordering::Relaxed) {
        let (app, thumbs) = (app.clone(), st.thumbs_dir.clone());
        std::thread::spawn(move || {
            for clip in missing {
                // Each finished thumbnail goes straight to the open Library.
                match library::make_thumb(&thumbs, clip) {
                    Ok(c) => {
                        let _ = app.emit("clip", c);
                    }
                    Err(e) => eprintln!("thumbnail: {e}"),
                }
            }
            state(&app).thumbs_running.store(false, Ordering::Relaxed);
        });
    }
    clips
}

fn checked_clip(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    let s = state(app).settings.lock().unwrap().clone();
    // Discord copies live in the app's data folder, outside the library.
    let compressed = app.path().app_data_dir().map(|d| d.join("Compressed")).unwrap_or_default();
    let dirs: Vec<&std::path::Path> = std::iter::once(&s.clips_dir).chain(&s.library_dirs).chain([&compressed]).map(|d| d.as_path()).collect();
    let p = PathBuf::from(path);
    if library::is_clip(&dirs, &p) { Ok(p) } else { Err("not a clip in the clips folder".into()) }
}

#[tauri::command]
fn open_clip(app: AppHandle, path: String) -> Result<(), String> {
    let p = checked_clip(&app, &path)?;
    // explorer.exe opens a file with its default app (the user's video player).
    std::process::Command::new("explorer").arg(p).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn set_meta(app: AppHandle, paths: Vec<String>, change: meta::Change) -> Result<(), String> {
    let paths = paths.iter().map(|p| checked_clip(&app, p)).collect::<Result<Vec<_>, _>>()?;
    state(&app).meta.change(&paths, &change)
}

#[tauri::command]
fn list_collections(app: AppHandle) -> Vec<String> {
    state(&app).meta.collections()
}

#[tauri::command]
fn new_collection(app: AppHandle, name: String) -> Result<(), String> {
    state(&app).meta.new_collection(&name)
}

#[tauri::command]
fn delete_collection(app: AppHandle, name: String) -> Result<(), String> {
    state(&app).meta.delete_collection(&name)
}

/// Moves clips to the Recycle Bin.
#[tauri::command(async)]
fn delete_clips(app: AppHandle, paths: Vec<String>) -> Result<(), String> {
    let paths = paths.iter().map(|p| checked_clip(&app, p)).collect::<Result<Vec<_>, _>>()?;
    library::recycle(&paths)?;
    for p in &paths {
        state(&app).meta.forget(p);
    }
    Ok(())
}

/// Moves clips into another game's folder (creating it), never overwriting a file there.
#[tauri::command(async)]
fn set_clip_game(app: AppHandle, paths: Vec<String>, game: String) -> Result<(), String> {
    let game = games::folder_name(game.trim());
    if game.is_empty() {
        return Err("give the game a name".into());
    }
    let st = state(&app);
    let dir = st.settings.lock().unwrap().clips_dir.join(&game);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for p in paths {
        let p = checked_clip(&app, &p)?;
        let Some(name) = p.file_name() else { continue };
        let to = dir.join(name);
        if to == p {
            continue;
        }
        if to.exists() {
            return Err(format!("{} already has a file named {}", game, name.to_string_lossy()));
        }
        std::fs::rename(&p, &to).map_err(|e| e.to_string())?;
        st.meta.moved(&p, &to);
    }
    Ok(())
}

/// Opens the window on a clip (the toast's Open button).
#[tauri::command]
fn open_in_app(app: AppHandle, path: String) -> Result<(), String> {
    checked_clip(&app, &path)?;
    *state(&app).pending_open.lock().unwrap() = Some(path.clone());
    toast::close(&app);
    open_window(&app);
    let _ = app.emit_to("main", "open-clip", path);
    Ok(())
}

#[tauri::command]
fn take_pending_open(app: AppHandle) -> Option<String> {
    state(&app).pending_open.lock().unwrap().take()
}

#[tauri::command]
fn close_toast(app: AppHandle) {
    toast::close(&app);
}

#[tauri::command]
fn toggle_recording(app: AppHandle) {
    run_action(&app, "record");
}

#[tauri::command]
fn open_game_folder(app: AppHandle, game: String) -> Result<(), String> {
    let dir = state(&app).settings.lock().unwrap().clips_dir.join(games::folder_name(&game));
    if !dir.is_dir() {
        return Err("that game has no folder in the clips folder".into());
    }
    std::process::Command::new("explorer").arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn clip_info(app: AppHandle, path: String) -> Result<uniclip_engine::edit::Info, String> {
    uniclip_engine::edit::probe(&checked_clip(&app, &path)?)
}

#[tauri::command]
fn compress_plan(mb: u32, secs: f64, height: u32, fps: f64) -> uniclip_engine::edit::Plan {
    uniclip_engine::edit::compress_plan(mb as u64 * 1_000_000, secs, height, fps)
}

/// Starts a trim or Discord export in the background; progress arrives as "export" events.
#[tauri::command]
fn export_clip(app: AppHandle, path: String, edit: editor::EditIn, kind: editor::Kind, target_mb: u32, overwrite: bool) -> Result<(), String> {
    let p = checked_clip(&app, &path)?;
    let encoders = state(&app).settings.lock().unwrap().encoders();
    editor::export(app, p, edit, kind, target_mb, overwrite, encoders)
}

#[tauri::command]
fn compress_clips(app: AppHandle, paths: Vec<String>, target_mb: u32) -> Result<(), String> {
    let paths = paths.iter().map(|p| checked_clip(&app, p)).collect::<Result<Vec<_>, _>>()?;
    let encoders = state(&app).settings.lock().unwrap().encoders();
    editor::compress_many(app, paths, target_mb, encoders)
}

#[tauri::command]
fn cancel_export() {
    editor::CANCEL.store(true, Ordering::SeqCst);
}

#[tauri::command]
fn copy_clip_file(app: AppHandle, path: String) -> Result<(), String> {
    editor::copy_files_to_clipboard(&[&checked_clip(&app, &path)?])
}

#[tauri::command]
fn show_clip(app: AppHandle, path: String) -> Result<(), String> {
    let p = checked_clip(&app, &path)?;
    std::process::Command::new("explorer").arg(format!("/select,{}", p.display())).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings(app: AppHandle) -> Settings {
    state(&app).settings.lock().unwrap().clone()
}

/// Saves the settings and restarts the buffer if anything it uses changed.
#[tauri::command(async)]
fn set_settings(app: AppHandle, settings: Settings) -> Result<(), String> {
    let mut settings = settings.validated()?;
    let st = state(&app);
    // Hotkeys, game names and indexed folders change only through their own commands.
    {
        let cur = st.settings.lock().unwrap();
        settings.hotkeys = cur.hotkeys.clone();
        settings.game_names = cur.game_names.clone();
        settings.library_dirs = cur.library_dirs.clone();
    }
    let old = std::mem::replace(&mut *st.settings.lock().unwrap(), settings.clone());
    settings.save(&st.settings_path).map_err(|e| e.to_string())?;
    let _ = st.desktop_item.set_checked(settings.desktop_clipping);
    allow_assets(&app);
    apply_gains(&app);
    check_storage(&app);
    if settings.capture_differs(&old) && st.engine.lock().unwrap().is_some() {
        let source = st.source.lock().unwrap().clone();
        switch_to(&app, source);
    }
    Ok(())
}

#[tauri::command(async)]
fn pick_folder(app: AppHandle) -> Option<String> {
    app.dialog().file().blocking_pick_folder().map(|p| p.to_string())
}

#[tauri::command]
fn get_autostart(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
fn set_autostart(app: AppHandle, on: bool) -> Result<bool, String> {
    let al = app.autolaunch();
    if on { al.enable() } else { al.disable() }.map_err(|e| e.to_string())?;
    Ok(al.is_enabled().unwrap_or(false))
}

/// "alt+KeyU" -> "Alt+U", for menus and the UI.
/// "Num - saves the last 2:00", or how long is kept when Save clip has no hotkey.
fn overlay_hint(s: &Settings) -> String {
    let kept = format!("{}:{:02}", s.clip_secs / 60, s.clip_secs % 60);
    if s.hotkeys.save_clip.is_empty() { format!("Keeping the last {kept}") } else { format!("{} saves the last {kept}", pretty_combo(&s.hotkeys.save_clip)) }
}

fn pretty_combo(combo: &str) -> String {
    combo
        .split('+')
        .map(|k| {
            let num = match k {
                "NumpadMultiply" => Some("Num *".to_string()),
                "NumpadSubtract" => Some("Num -".to_string()),
                "NumpadAdd" => Some("Num +".to_string()),
                "NumpadDivide" => Some("Num /".to_string()),
                "NumpadDecimal" => Some("Num .".to_string()),
                "NumpadEnter" => Some("Num Enter".to_string()),
                _ => k.strip_prefix("Numpad").filter(|d| d.len() == 1).map(|d| format!("Num {d}")),
            };
            if let Some(n) = num {
                return n;
            }
            let k = k.strip_prefix("Key").or_else(|| k.strip_prefix("Digit")).unwrap_or(k);
            let mut c = k.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect::<Vec<String>>()
        .join("+")
}

fn run_action(app: &AppHandle, action: &str) {
    match action {
        "save_clip" => save_now(app),
        "screenshot" => {
            if let Some(e) = &*state(app).engine.lock().unwrap() {
                e.screenshot();
            }
        }
        "record" => {
            let on = !state(app).status.lock().unwrap().recording;
            set_recording(app, on);
        }
        "marker" => {
            if state(app).status.lock().unwrap().running {
                state(app).markers.lock().unwrap().push(std::time::SystemTime::now());
                sound::play_marker();
            }
        }
        "open_app" => open_window(app),
        "pause" => {
            let paused = state(app).status.lock().unwrap().paused;
            set_paused(app, !paused);
        }
        "desktop_clipping" => {
            let on = !state(app).settings.lock().unwrap().desktop_clipping;
            set_desktop_clipping(app, on);
        }
        "mute_mic" => {
            set_status(app, |s| s.mic_muted = !s.mic_muted);
            apply_gains(app);
            sound::play_mic(state(app).status.lock().unwrap().mic_muted);
        }
        _ => {}
    }
}

/// Copies the volume settings (and the mic mute) into the gains the audio threads read.
fn apply_gains(app: &AppHandle) {
    let st = state(app);
    let (sys, mic, discord) = {
        let s = st.settings.lock().unwrap();
        (s.system_volume, s.mic_volume, s.discord_volume)
    };
    st.discord_gain.store(discord, Ordering::Relaxed);
    let muted = st.status.lock().unwrap().mic_muted;
    st.system_gain.store(sys, Ordering::Relaxed);
    st.mic_gain.store(if muted { 0 } else { mic }, Ordering::Relaxed);
}

/// (Re)registers every bound hotkey from the settings. A combo another app owns stays unregistered;
/// [`get_hotkeys`] reports it.
fn register_hotkeys(app: &AppHandle) {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let hk = state(app).settings.lock().unwrap().hotkeys.clone();
    for action in Hotkeys::ACTIONS {
        let combo = hk.get(action).unwrap();
        if combo.is_empty() {
            continue;
        }
        let r = gs.on_shortcut(combo.as_str(), move |app, _s, event| {
            if event.state() == ShortcutState::Pressed {
                // Off the event loop: pausing joins the capture thread.
                let app = app.clone();
                std::thread::spawn(move || run_action(&app, action));
            }
        });
        if let Err(e) = r {
            eprintln!("could not register {combo}: {e}");
        }
    }
    let label = if hk.save_clip.is_empty() { "Save Clip".to_string() } else { format!("Save Clip\t{}", pretty_combo(&hk.save_clip)) };
    let _ = state(app).save_item.set_text(label);
}

#[derive(Serialize)]
struct HotkeyRow {
    action: &'static str,
    combo: String,
    label: String,
    /// False when the combo is bound but another app already owns it.
    ok: bool,
}

#[tauri::command]
fn get_hotkeys(app: AppHandle) -> Vec<HotkeyRow> {
    let hk = state(&app).settings.lock().unwrap().hotkeys.clone();
    let gs = app.global_shortcut();
    Hotkeys::ACTIONS
        .iter()
        .map(|&action| {
            let combo = hk.get(action).unwrap().clone();
            let ok = combo.is_empty() || combo.parse::<Shortcut>().is_ok_and(|s| gs.is_registered(s));
            HotkeyRow { action, label: pretty_combo(&combo), combo, ok }
        })
        .collect()
}

/// Binds `combo` ("" unbinds) to `action`. Fails, changing nothing, if the combo is invalid,
/// used by another UniClip action, or owned by another app.
#[tauri::command]
fn set_hotkey(app: AppHandle, action: String, combo: String) -> Result<(), String> {
    if !combo.is_empty() {
        combo.parse::<Shortcut>().map_err(|e| format!("{combo}: {e}"))?;
    }
    let st = state(&app);
    let mut hk = st.settings.lock().unwrap().hotkeys.clone();
    if let Some(other) = Hotkeys::ACTIONS.iter().find(|&&a| a != action && !combo.is_empty() && hk.get(a) == Some(&combo)) {
        return Err(format!("{} is already used for {}", pretty_combo(&combo), other.replace('_', " ")));
    }
    let old = hk.clone();
    hk.set(&action, combo.clone())?;
    st.settings.lock().unwrap().hotkeys = hk;
    register_hotkeys(&app);
    if !combo.is_empty() && !combo.parse::<Shortcut>().is_ok_and(|s| app.global_shortcut().is_registered(s)) {
        st.settings.lock().unwrap().hotkeys = old;
        register_hotkeys(&app);
        return Err(format!("Another app already uses {}", pretty_combo(&combo)));
    }
    let settings = st.settings.lock().unwrap().clone();
    settings.save(&st.settings_path).map_err(|e| e.to_string())
}

/// Turns hotkeys off while the UI records a new combo, so pressing the current one doesn't fire it.
#[tauri::command]
fn suspend_hotkeys(app: AppHandle, suspend: bool) {
    if suspend {
        let _ = app.global_shortcut().unregister_all();
    } else {
        register_hotkeys(&app);
    }
}

fn main() {
    tauri::Builder::default()
        // Must be first: a second launch just opens the existing app's window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| open_window(app)))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            notify::register(&app.path().app_data_dir()?);
            let handle = app.handle().clone();
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let settings = Settings::load(&settings_path);
            if !settings_path.exists() {
                let _ = settings.save(&settings_path);
            }

            let save = MenuItemBuilder::with_id("save", "Save Clip").build(app)?;
            let pause = CheckMenuItemBuilder::with_id("pause", "Pause Buffer").build(app)?;
            let desktop = CheckMenuItemBuilder::with_id("desktop", "Desktop Clipping").checked(settings.desktop_clipping).build(app)?;
            let autostart = CheckMenuItemBuilder::with_id("autostart", "Start With Windows")
                .checked(app.autolaunch().is_enabled().unwrap_or(false))
                .build(app)?;
            let open = MenuItemBuilder::with_id("open", "Open UniClip").build(app)?;
            let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let menu = MenuBuilder::new(app).items(&[&save, &pause, &desktop]).separator().items(&[&autostart, &open]).separator().item(&quit).build()?;

            app.manage(AppState {
                engine: Mutex::new(None),
                source: Mutex::new(Source::Nothing),
                status: Mutex::new(Status { detail: Some("waiting for a game".into()), ..Default::default() }),
                settings: Mutex::new(settings),
                settings_path,
                thumbs_dir: app.path().app_cache_dir()?.join("thumbs"),
                markers: Mutex::new(Vec::new()),
                last_save: Mutex::new(None),
                pending_open: Mutex::new(None),
                meta: meta::Meta::load(app.path().app_data_dir()?.join("library.json")),
                thumbs_running: AtomicBool::new(false),
                pause_item: pause.clone(),
                desktop_item: desktop.clone(),
                save_item: save.clone(),
                system_gain: Default::default(),
                mic_gain: Default::default(),
                discord_gain: Default::default(),
            });
            apply_gains(&handle);
            let h = handle.clone();
            std::thread::spawn(move || check_storage(&h));
            allow_assets(&handle);

            let autostart_item = autostart.clone();
            TrayIconBuilder::with_id("main")
                .icon(tauri::image::Image::from_bytes(include_bytes!("../../../../docs/design/icons/png/uniclip-32.png"))?)
                .tooltip("UniClip")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| match event.id.as_ref() {
                    "save" => save_now(app),
                    "pause" => {
                        let paused = state(app).status.lock().unwrap().paused;
                        set_paused(app, !paused);
                    }
                    "desktop" => {
                        let on = !state(app).settings.lock().unwrap().desktop_clipping;
                        set_desktop_clipping(app, on);
                    }
                    "autostart" => {
                        let al = app.autolaunch();
                        let on = al.is_enabled().unwrap_or(false);
                        let _ = if on { al.disable() } else { al.enable() };
                        let _ = autostart_item.set_checked(al.is_enabled().unwrap_or(false));
                    }
                    "open" => open_window(app),
                    "quit" => {
                        stop_engine(app); // deletes the segment folder before exit
                        app.exit(0);
                    }
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                        open_window(tray.app_handle());
                    }
                })
                .build(app)?;

            register_hotkeys(&handle);
            // A new install opens straight into setup instead of hiding in the tray.
            if !state(&handle).settings.lock().unwrap().first_run_done {
                open_window(&handle);
            }

            watch_privacy(handle.clone());
            watch_games(handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_status,
            save_clip,
            open_clips_folder,
            list_clips,
            open_clip,
            show_clip,
            clip_info,
            set_meta,
            list_collections,
            new_collection,
            delete_collection,
            delete_clips,
            set_clip_game,
            open_game_folder,
            toggle_recording,
            open_in_app,
            take_pending_open,
            close_toast,
            compress_plan,
            export_clip,
            cancel_export,
            compress_clips,
            copy_clip_file,
            get_settings,
            set_settings,
            pick_folder,
            get_autostart,
            set_autostart,
            get_hotkeys,
            set_hotkey,
            rename_game,
            game_icons,
            medal_find,
            medal_pick,
            medal_import,
            suspend_hotkeys
        ])
        .build(tauri::generate_context!())
        .expect("error while building UniClip")
        .run(|_app, event| {
            // Closing the window destroys it (and its WebView); the app keeps running in the tray.
            if let RunEvent::ExitRequested { code: None, api, .. } = event {
                api.prevent_exit();
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn pretty_combos() {
        assert_eq!(super::pretty_combo("alt+F10"), "Alt+F10");
        assert_eq!(super::pretty_combo("ctrl+shift+KeyM"), "Ctrl+Shift+M");
        assert_eq!(super::pretty_combo("alt+Digit1"), "Alt+1");
        assert_eq!(super::pretty_combo(""), "");
        assert_eq!(super::pretty_combo("NumpadMultiply"), "Num *");
        assert_eq!(super::pretty_combo("ctrl+Numpad5"), "Ctrl+Num 5");
    }
}
