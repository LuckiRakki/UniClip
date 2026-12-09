// SPDX-License-Identifier: GPL-3.0-only
//! UniClip Phase 0 capture spike. See README.md for usage.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use uniclip_engine::{Config, Engine, Event, Mode, Target};
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_NOREPEAT, RegisterHotKey, VK_F10};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

struct Args {
    window: Option<String>,
    mode: Mode,
    clip_secs: u32,
    fps: u32,
    mbps: u32,
    max_height: u32,
    encoder: String,
    out: PathBuf,
    /// Also save a clip every N seconds (scripted tests and benchmarks).
    save_every: Option<u64>,
}

fn usage() -> ! {
    eprintln!(
        "usage: uniclip-spike [--window <title part> | --monitor] [--mode disk|ram] [--clip-secs 30]\n\
         \x20                    [--fps 60] [--mbps 20] [--max-height 1080] [--encoder h264_amf|h264_nvenc] [--out <dir>]\n\
         \x20                    [--save-every <secs>]\n\
         \x20      uniclip-spike --list\n\
         Alt+F10 saves the last --clip-secs seconds. Ctrl+C quits."
    );
    std::process::exit(2)
}

fn parse_args() -> Args {
    let mut a = Args {
        window: None,
        mode: Mode::Disk,
        clip_secs: 30,
        fps: 60,
        mbps: 20,
        max_height: 0,
        encoder: "h264_amf".into(),
        out: PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Videos").join("UniClip-spike"),
        save_every: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_else(|| usage());
        match k.as_str() {
            "--list" => {
                for (_, t) in uniclip_engine::list_windows() {
                    println!("{t}");
                }
                std::process::exit(0)
            }
            "--window" => a.window = Some(v()),
            "--monitor" => a.window = None,
            "--mode" => a.mode = match v().as_str() { "disk" => Mode::Disk, "ram" => Mode::Ram, _ => usage() },
            "--clip-secs" => a.clip_secs = v().parse().unwrap_or_else(|_| usage()),
            "--fps" => a.fps = v().parse().unwrap_or_else(|_| usage()),
            "--max-height" => a.max_height = v().parse().unwrap_or_else(|_| usage()),
            "--mbps" => a.mbps = v().parse().unwrap_or_else(|_| usage()),
            "--encoder" => a.encoder = v(),
            "--out" => a.out = v().into(),
            "--save-every" => a.save_every = Some(v().parse().unwrap_or_else(|_| usage())),
            _ => usage(),
        }
    }
    if a.fps == 0 || a.clip_secs == 0 || a.mbps == 0 {
        usage()
    }
    a
}

fn main() {
    let args = parse_args();
    if let Err(e) = run(args) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run(args: Args) -> Result<(), String> {
    let cfg = Config {
        target: args.window.clone().map_or(Target::PrimaryMonitor, Target::WindowTitle),
        mode: args.mode,
        clip_secs: args.clip_secs,
        fps: args.fps,
        mbps: args.mbps,
        max_height: args.max_height,
        record: false,
        encoder: args.encoder.clone(),
        out_dir: args.out.clone(),
        name: "UniClip".into(),
        seg_dir: std::env::temp_dir().join("uniclip-spike-segments"),
        system_audio: true,
        mic: true,
        system_gain: std::sync::Arc::new(100.into()),
        mic_gain: std::sync::Arc::new(100.into()),
        discord: true,
        discord_gain: std::sync::Arc::new(100.into()),
    };
    let engine = Arc::new(Engine::start(
        cfg,
        Arc::new(|e| match e {
            Event::Saved(p) => println!("clip saved: {}", p.display()),
            Event::SaveFailed(e) => eprintln!("clip save failed: {e}"),
            Event::Screenshot(p) => println!("screenshot saved: {}", p.display()),
            Event::ScreenshotFailed(e) => eprintln!("screenshot failed: {e}"),
            Event::DriveBehind => eprintln!("warning: the drive can't keep up with the replay buffer; 2 s gap in the buffer"),
            Event::Failed(e) => {
                eprintln!("error: {e}");
                std::process::exit(1)
            }
        }),
    )?);
    println!("UniClip spike (pid {}): capturing {} -> {}", std::process::id(), engine.description, args.out.display());
    println!("Press Alt+F10 to save a clip, Ctrl+C to quit.");
    if let Some(secs) = args.save_every {
        let e = engine.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(secs));
            e.save_clip();
        });
    }
    unsafe {
        // Hotkeys are delivered to the queue of the thread that registered them.
        if RegisterHotKey(None, 1, MOD_ALT | MOD_NOREPEAT, VK_F10.0 as u32).is_err() {
            eprintln!("Alt+F10 is taken by another app (Medal? GeForce/Radeon overlay?)");
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                engine.save_clip();
            }
        }
    }
    Ok(())
}
