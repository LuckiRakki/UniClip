// SPDX-License-Identifier: GPL-3.0-only
//! UniClip Phase 0 capture spike. See README.md for usage.

mod buffer;
mod capture;
mod encode;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{TrySendError, sync_channel};
use std::time::{Duration, Instant};

use buffer::{Buffer, Mode, Msg, Segment};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_ALT, MOD_NOREPEAT, RegisterHotKey, VK_F10};
use windows::Win32::UI::WindowsAndMessaging::{GetMessageW, MSG, WM_HOTKEY};

/// Disk-mode write queue: 5 segments = 10 s of video (roadmap 1a).
const QUEUE_SEGMENTS: usize = 5;

struct Args {
    window: Option<String>,
    mode: Mode,
    clip_secs: u32,
    fps: u32,
    mbps: u32,
    encoder: String,
    out: PathBuf,
    /// Also save a clip every N seconds (scripted tests and benchmarks).
    save_every: Option<u64>,
}

fn usage() -> ! {
    eprintln!(
        "usage: uniclip-spike [--window <title part> | --monitor] [--mode disk|ram] [--clip-secs 30]\n\
         \x20                    [--fps 60] [--mbps 20] [--encoder h264_amf|h264_nvenc] [--out <dir>]\n\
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
        encoder: "h264_amf".into(),
        out: PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Videos").join("UniClip-spike"),
        save_every: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(k) = it.next() {
        let mut v = || it.next().unwrap_or_else(|| usage());
        match k.as_str() {
            "--list" => {
                for (_, t) in capture::list_windows() {
                    println!("{t}");
                }
                std::process::exit(0)
            }
            "--window" => a.window = Some(v()),
            "--monitor" => a.window = None,
            "--mode" => a.mode = match v().as_str() { "disk" => Mode::Disk, "ram" => Mode::Ram, _ => usage() },
            "--clip-secs" => a.clip_secs = v().parse().unwrap_or_else(|_| usage()),
            "--fps" => a.fps = v().parse().unwrap_or_else(|_| usage()),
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
    let (device, d3d) = capture::create_device().map_err(|e| format!("D3D11 device: {e}"))?;
    let (item, name) = match &args.window {
        Some(t) => capture::item_for_window(t).map_err(|e| e.to_string())?,
        None => (capture::item_for_primary_monitor().map_err(|e| e.to_string())?, "primary monitor".into()),
    };
    let size = item.Size().map_err(|e| e.to_string())?;
    if size.Width < 128 || size.Height < 128 {
        return Err(format!("{name} is {}x{}: minimized or too small to capture", size.Width, size.Height));
    }
    let cap = capture::Capture::start(&device, &item, args.fps).map_err(|e| format!("capture: {e}"))?;
    let mut enc = encode::Encoder::new(&device, &d3d, size.Width as u32, size.Height as u32, args.fps, args.mbps as i64 * 1_000_000, &args.encoder)?;

    // Our own copy of the newest frame, re-encoded when the source sends nothing new (static screens).
    let last = unsafe {
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.Width as u32,
            Height: size.Height as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            ..Default::default()
        };
        let mut t = None;
        device.CreateTexture2D(&desc, None, Some(&mut t)).map_err(|e| e.to_string())?;
        t.unwrap()
    };

    let (tx, rx) = sync_channel::<Msg>(QUEUE_SEGMENTS);
    let dropped = Arc::new(AtomicU64::new(0));
    let buf = Buffer {
        mode: args.mode,
        clip_secs: args.clip_secs,
        seg_dir: std::env::temp_dir().join("uniclip-spike-segments"),
        out_dir: args.out.clone(),
        info: enc.info(),
    };
    let d2 = dropped.clone();
    std::thread::spawn(move || buf.run(rx, &d2));

    let save = Arc::new(AtomicBool::new(false));
    let s2 = save.clone();
    std::thread::spawn(move || unsafe {
        // Hotkeys are delivered to the queue of the thread that registered them.
        if RegisterHotKey(None, 1, MOD_ALT | MOD_NOREPEAT, VK_F10.0 as u32).is_err() {
            eprintln!("Alt+F10 is taken by another app (Medal? GeForce/Radeon overlay?)");
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY {
                s2.store(true, Ordering::Relaxed);
            }
        }
    });

    println!(
        "UniClip spike (pid {}): capturing {name} at {}x{} {} fps, {} Mbps, {}, {:?} mode, {} s clips -> {}",
        std::process::id(),
        size.Width,
        size.Height,
        args.fps,
        args.mbps,
        args.encoder,
        args.mode,
        args.clip_secs,
        args.out.display()
    );
    println!("Press Alt+F10 to save a clip, Ctrl+C to quit.");
    if let Some(secs) = args.save_every {
        let s3 = save.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(secs));
            s3.store(true, Ordering::Relaxed);
        });
    }

    let interval = Duration::from_secs_f64(1.0 / args.fps as f64);
    let mut next = Instant::now();
    let mut have_frame = false;
    let mut cur = Segment { packets: Vec::new() };
    let mut save_armed = false;
    loop {
        if let Some((_frame, tex)) = cap.next_frame() {
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe { tex.GetDesc(&mut desc) };
            let bx = D3D11_BOX { left: 0, top: 0, front: 0, right: desc.Width.min(size.Width as u32), bottom: desc.Height.min(size.Height as u32), back: 1 };
            unsafe { d3d.CopySubresourceRegion(&last, 0, 0, 0, 0, &tex, 0, Some(&bx)) };
            have_frame = true;
        }
        if have_frame {
            // A save closes the current segment with a forced keyframe, so the clip ends now, not up to 2 s ago.
            let force = save.swap(false, Ordering::Relaxed);
            save_armed |= force;
            enc.encode(&last, force, &mut |p| {
                if p.key && !cur.packets.is_empty() {
                    let seg = std::mem::replace(&mut cur, Segment { packets: Vec::new() });
                    match tx.try_send(Msg::Segment(seg)) {
                        Ok(()) => {}
                        Err(TrySendError::Full(_)) => {
                            dropped.fetch_add(1, Ordering::Relaxed);
                            eprintln!("warning: the drive can't keep up with the replay buffer; 2 s gap in the buffer");
                        }
                        Err(TrySendError::Disconnected(_)) => {}
                    }
                    if save_armed {
                        save_armed = false;
                        let _ = tx.send(Msg::Save);
                    }
                }
                cur.packets.push(p);
            })?;
        }
        next += interval;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now; // fell behind: skip ticks rather than burst
        }
    }
}
