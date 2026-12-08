// SPDX-License-Identifier: GPL-3.0-only
//! UniClip desktop app shell: tray, hotkey, settings, and the capture engine running in-process.
//! The window is created on demand and destroyed on close, so tray-only idle carries no WebView.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod settings;

use std::sync::{Arc, Mutex};

use serde::Serialize;
use settings::Settings;
use tauri::menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use uniclip_engine::{Config, Engine, Event, Mode, Target};

const SAVE_HOTKEY: &str = "alt+F10";

#[derive(Clone, Default, Serialize)]
struct Status {
    running: bool,
    paused: bool,
    detail: Option<String>,
    last_clip: Option<String>,
}

struct AppState {
    engine: Mutex<Option<Engine>>,
    status: Mutex<Status>,
    settings: Mutex<Settings>,
    pause_item: CheckMenuItem<tauri::Wry>,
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
        let tip = match (s.running, s.paused) {
            (true, _) => "UniClip: replay buffer running (Alt+F10 saves)".to_string(),
            (false, true) => "UniClip: paused".to_string(),
            (false, false) => format!("UniClip: stopped{}", s.detail.as_deref().map(|d| format!(" ({d})")).unwrap_or_default()),
        };
        let _ = tray.set_tooltip(Some(tip));
    }
    let _ = app.emit("status", s);
}

fn on_engine_event(app: AppHandle) -> uniclip_engine::OnEvent {
    Arc::new(move |e| match e {
        Event::Saved(p) => set_status(&app, |s| s.last_clip = Some(p.display().to_string())),
        Event::SaveFailed(e) => set_status(&app, |s| s.detail = Some(format!("Clip save failed: {e}"))),
        Event::DriveBehind => set_status(&app, |s| s.detail = Some("Your drive can't keep up with the replay buffer. Try RAM mode or a lower bitrate.".into())),
        Event::Failed(e) => set_status(&app, |s| {
            s.running = false;
            s.detail = Some(e);
        }),
    })
}

fn start_engine(app: &AppHandle) {
    let settings = state(app).settings.lock().unwrap().clone();
    let mut last_err = String::from("no encoder configured");
    for encoder in settings.encoders() {
        let cfg = Config {
            // shortcut: always the primary monitor until game detection lands (next PR).
            target: Target::PrimaryMonitor,
            mode: if settings.buffer_mode == "ram" { Mode::Ram } else { Mode::Disk },
            clip_secs: settings.clip_secs,
            fps: settings.fps,
            mbps: settings.mbps,
            encoder,
            out_dir: settings.clips_dir.clone(),
            seg_dir: std::env::temp_dir().join("uniclip-segments"),
        };
        match Engine::start(cfg, on_engine_event(app.clone())) {
            Ok(engine) => {
                let detail = engine.description.clone();
                *state(app).engine.lock().unwrap() = Some(engine);
                set_status(app, |s| {
                    s.running = true;
                    s.paused = false;
                    s.detail = Some(detail);
                });
                return;
            }
            Err(e) => last_err = e,
        }
    }
    set_status(app, |s| {
        s.running = false;
        s.detail = Some(last_err);
    });
}

fn stop_engine(app: &AppHandle) {
    // Take it out first: dropping joins the capture thread, whose events lock the state.
    let engine = state(app).engine.lock().unwrap().take();
    drop(engine);
}

fn set_paused(app: &AppHandle, paused: bool) {
    if paused {
        stop_engine(app);
        set_status(app, |s| {
            s.running = false;
            s.paused = true;
            s.detail = None;
        });
    } else {
        start_engine(app);
    }
    let _ = state(app).pause_item.set_checked(paused);
}

fn save_now(app: &AppHandle) {
    if let Some(e) = state(app).engine.lock().unwrap().as_ref() {
        e.save_clip();
    }
}

fn open_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    let _ = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("UniClip")
        .inner_size(960.0, 640.0)
        .min_inner_size(640.0, 420.0)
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

fn main() {
    tauri::Builder::default()
        // Must be first: a second launch just opens the existing app's window.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| open_window(app)))
        .plugin(tauri_plugin_autostart::Builder::new().build())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let handle = app.handle().clone();
            let settings_path = app.path().app_config_dir()?.join("settings.json");
            let settings = Settings::load(&settings_path);
            if !settings_path.exists() {
                let _ = settings.save(&settings_path);
            }

            let save = MenuItemBuilder::with_id("save", "Save clip\tAlt+F10").build(app)?;
            let pause = CheckMenuItemBuilder::with_id("pause", "Pause buffer").build(app)?;
            let autostart = CheckMenuItemBuilder::with_id("autostart", "Start with Windows")
                .checked(app.autolaunch().is_enabled().unwrap_or(false))
                .build(app)?;
            let open = MenuItemBuilder::with_id("open", "Open UniClip").build(app)?;
            let quit = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let menu = MenuBuilder::new(app).items(&[&save, &pause]).separator().items(&[&autostart, &open]).separator().item(&quit).build()?;

            app.manage(AppState {
                engine: Mutex::new(None),
                status: Mutex::new(Status::default()),
                settings: Mutex::new(settings),

                pause_item: pause.clone(),
            });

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

            if let Err(e) = app.global_shortcut().on_shortcut(SAVE_HOTKEY, |app, _shortcut, event| {
                if event.state() == ShortcutState::Pressed {
                    save_now(app);
                }
            }) {
                // Usually another clipper (Medal, a GPU overlay) already owns Alt+F10.
                eprintln!("could not register {SAVE_HOTKEY}: {e}");
            }

            start_engine(&handle);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![get_status, save_clip, open_clips_folder])
        .build(tauri::generate_context!())
        .expect("error while building UniClip")
        .run(|_app, event| {
            // Closing the window destroys it (and its WebView); the app keeps running in the tray.
            if let RunEvent::ExitRequested { code: None, api, .. } = event {
                api.prevent_exit();
            }
        });
}
