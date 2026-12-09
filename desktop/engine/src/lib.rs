// SPDX-License-Identifier: GPL-3.0-only
//! UniClip capture engine: WGC capture -> GPU encode -> disk/RAM replay buffer -> MP4 on demand.
//! Runs on its own threads; the app talks to it through [`Engine`].

mod audio;
mod buffer;
mod capture;
pub mod edit;
mod encode;
mod thumb;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{TrySendError, channel, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use buffer::{Buffer, Msg, Segment, StreamInfo};
pub use buffer::Mode;
pub use capture::list_windows;
pub use thumb::{preview_strip, thumbnail};
pub use audio::Gain;
use windows::Win32::Graphics::Direct3D11::*;

/// Disk-mode write queue: 5 segments = 10 s of video (roadmap 1a).
const QUEUE_SEGMENTS: usize = 5;

#[derive(Clone, Debug)]
pub enum Target {
    PrimaryMonitor,
    /// The monitor the mouse is on when capture starts.
    MouseMonitor,
    /// First visible, non-minimized window whose title contains this text.
    WindowTitle(String),
    /// A specific window (HWND as an integer), e.g. a detected game.
    Window(isize),
}

#[derive(Clone, Debug)]
pub struct Config {
    pub target: Target,
    /// Start with a full recording running (it continues in a new file after a restart).
    pub record: bool,
    pub mode: Mode,
    pub clip_secs: u32,
    pub fps: u32,
    pub mbps: u32,
    /// Encode at most this many lines (720, 1080, 1440), scaled on the GPU; 0 = the capture's own size.
    pub max_height: u32,
    pub encoder: String,
    pub out_dir: PathBuf,
    /// Clip file name prefix ("Fortnite", "Desktop").
    pub name: String,
    pub seg_dir: PathBuf,
    /// Record what the default speakers play as its own track.
    pub system_audio: bool,
    /// Record the default microphone as its own track.
    pub mic: bool,
    /// Record Discord (if running when capture starts) as its own track, and leave it out of the system track.
    pub discord: bool,
    /// Live volumes in percent; the app keeps these and can change them while capture runs.
    pub system_gain: audio::Gain,
    pub mic_gain: audio::Gain,
    pub discord_gain: audio::Gain,
}

#[derive(Debug)]
pub enum Event {
    Saved(PathBuf),
    SaveFailed(String),
    Screenshot(PathBuf),
    ScreenshotFailed(String),
    /// Disk mode dropped a segment because the drive fell behind.
    DriveBehind,
    /// Capture stopped by itself (error), not by [`Engine::stop`].
    Failed(String),
}

/// Copies `tex` (BGRA) to CPU memory through a staging texture made on first use.
/// Returns the row stride in bytes and the pixels.
fn read_back(device: &ID3D11Device, d3d: &ID3D11DeviceContext, tex: &ID3D11Texture2D, staging: &mut Option<ID3D11Texture2D>) -> Result<(usize, Vec<u8>), String> {
    unsafe {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        tex.GetDesc(&mut desc);
        if staging.is_none() {
            let mut sd = desc;
            sd.Usage = D3D11_USAGE_STAGING;
            sd.BindFlags = 0;
            sd.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            sd.MiscFlags = 0;
            let mut t = None;
            device.CreateTexture2D(&sd, None, Some(&mut t)).map_err(|e| e.to_string())?;
            *staging = t;
        }
        let st = staging.as_ref().unwrap();
        d3d.CopyResource(st, tex);
        let mut m = D3D11_MAPPED_SUBRESOURCE::default();
        d3d.Map(st, 0, D3D11_MAP_READ, 0, Some(&mut m)).map_err(|e| format!("map screenshot: {e}"))?;
        let stride = m.RowPitch as usize;
        let pixels = std::slice::from_raw_parts(m.pData as *const u8, stride * desc.Height as usize).to_vec();
        d3d.Unmap(st, 0);
        Ok((stride, pixels))
    }
}

pub type OnEvent = Arc<dyn Fn(Event) + Send + Sync>;

pub struct Engine {
    save: Arc<AtomicBool>,
    shot: Arc<AtomicBool>,
    rec: Arc<AtomicBool>,
    blank: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    pub description: String,
}

impl Engine {
    /// Starts capturing. Returns once capture and the encoder are running, or with the setup error.
    pub fn start(cfg: Config, on_event: OnEvent) -> Result<Engine, String> {
        let save = Arc::new(AtomicBool::new(false));
        let shot = Arc::new(AtomicBool::new(false));
        let rec = Arc::new(AtomicBool::new(cfg.record));
        let blank = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let (ready_tx, ready_rx) = sync_channel::<Result<String, String>>(1);
        let (s, sh, st, r, b) = (save.clone(), shot.clone(), stop.clone(), rec.clone(), blank.clone());
        let thread = std::thread::Builder::new()
            .name("uniclip-capture".into())
            .spawn(move || {
                if let Err(e) = run(cfg, s, sh, r, b, st, &ready_tx, on_event.clone()) {
                    // Before ready this reaches start(); after it, the app hears about it as an event.
                    if ready_tx.try_send(Err(e.clone())).is_err() {
                        on_event(Event::Failed(e));
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv() {
            Ok(Ok(description)) => Ok(Engine { save, shot, rec, blank, stop, thread: Some(thread), description }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => Err("capture thread exited during setup".into()),
        }
    }

    /// Saves the last `clip_secs` to an MP4; the result arrives as [`Event::Saved`].
    pub fn save_clip(&self) {
        self.save.store(true, Ordering::Relaxed);
    }

    /// Starts or stops a full recording, written straight to disk next to the clips; it starts on
    /// the next keyframe (up to a segment early) and arrives as [`Event::Saved`] when it stops,
    /// including when the engine stops.
    pub fn set_recording(&self, on: bool) {
        self.rec.store(on, Ordering::Relaxed);
    }

    /// Records black frames instead of the screen while `on` (a private app is in front).
    /// Audio keeps recording.
    pub fn set_private(&self, on: bool) {
        self.blank.store(on, Ordering::Relaxed);
    }

    /// Saves the newest frame as a full-size PNG next to the clips; the result arrives as [`Event::Screenshot`].
    pub fn screenshot(&self) {
        self.shot.store(true, Ordering::Relaxed);
    }

    /// Stops capture and deletes the segment folder. Blocks until the threads are done.
    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[allow(clippy::too_many_arguments)]
fn run(cfg: Config, save: Arc<AtomicBool>, shot: Arc<AtomicBool>, rec: Arc<AtomicBool>, blank: Arc<AtomicBool>, stop: Arc<AtomicBool>, ready: &std::sync::mpsc::SyncSender<Result<String, String>>, on_event: OnEvent) -> Result<(), String> {
    let (device, d3d) = capture::create_device().map_err(|e| format!("D3D11 device: {e}"))?;
    let (item, name) = match &cfg.target {
        Target::WindowTitle(t) => capture::item_for_window(t).map_err(|e| e.to_string())?,
        Target::Window(h) => (capture::item_for_hwnd(*h).map_err(|e| e.to_string())?, cfg.name.clone()),
        Target::PrimaryMonitor => (capture::item_for_monitor(false).map_err(|e| e.to_string())?, "primary monitor".into()),
        Target::MouseMonitor => (capture::item_for_monitor(true).map_err(|e| e.to_string())?, "monitor under the mouse".into()),
    };
    let size = item.Size().map_err(|e| e.to_string())?;
    if size.Width < 128 || size.Height < 128 {
        return Err(format!("{name} is {}x{}: minimized or too small to capture", size.Width, size.Height));
    }
    let cap = capture::Capture::start(&device, &item, cfg.fps).map_err(|e| format!("capture: {e}"))?;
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
            // The video processor reads it when scaling.
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let mut t = None;
        device.CreateTexture2D(&desc, None, Some(&mut t)).map_err(|e| e.to_string())?;
        t.unwrap()
    };
    let mut enc = encode::Encoder::new(&device, &d3d, &last, cfg.max_height, cfg.fps, cfg.mbps as i64 * 1_000_000, &cfg.encoder)?;
    let (out_w, out_h) = encode::output_size(size.Width as u32, size.Height as u32, cfg.max_height);

    // Every track's timestamps count from here, so audio and video line up.
    let t0 = Instant::now();
    let (atx, arx) = channel();
    let (mtx, mrx) = channel();
    let mut tracks = vec![enc.track()];
    let mut audio = Vec::new();
    let mut audio_note = String::new();
    // shortcut: Discord is looked up once per capture start; if it opens later it stays in the system track until the next game.
    let discord = if cfg.discord { audio::find_app(&["Discord.exe", "DiscordPTB.exe", "DiscordCanary.exe"]) } else { None };
    let sources = [
        (cfg.system_audio, audio::Source::System { exclude: discord }, &cfg.system_gain),
        (discord.is_some(), audio::Source::App { pid: discord.unwrap_or(0), name: "Discord" }, &cfg.discord_gain),
        (cfg.mic, audio::Source::Mic, &cfg.mic_gain),
    ];
    for (on, src, gain) in sources {
        if !on {
            continue;
        }
        let tap = Some((audio.len(), mtx.clone()));
        let mut started = audio::Audio::start(src, tracks.len() as u8, t0, atx.clone(), tap.clone(), gain.clone());
        // Per-app capture needs Windows 10 2004+; without it, record everything in one track.
        if let (Err(_), audio::Source::System { exclude: Some(_) }) = (&started, src) {
            started = audio::Audio::start(audio::Source::System { exclude: None }, tracks.len() as u8, t0, atx.clone(), tap, gain.clone());
        }
        match started {
            Ok(a) => {
                tracks.push(a.track.clone());
                audio.push(a);
            }
            // A missing mic shouldn't stop video capture.
            Err(e) => audio_note += &format!(", {e}"),
        }
    }
    drop(mtx); // the sources hold the only senders, so the mixer ends with them
    // With several sources, track 1 is all of them mixed (what players play), then each on its own.
    let n = audio.len();
    let mixer = if n > 1 {
        match audio::Mixer::start(n as u8 + 1, n, mrx, atx.clone()) {
            Ok(m) => {
                tracks.insert(1, m.track.clone());
                Some(m)
            }
            Err(e) => {
                audio_note += &format!(", mix: {e}");
                None
            }
        }
    } else {
        None
    };
    let remap = |id: u8| match (&mixer, id as usize) {
        (Some(_), i) if i == n + 1 => 1,
        (Some(_), i) => i as u8 + 1,
        (None, _) => id,
    };
    drop(atx);
    let info = StreamInfo { tracks, fps: cfg.fps };

    let (tx, rx) = sync_channel::<Msg>(QUEUE_SEGMENTS);
    let dropped = Arc::new(AtomicU64::new(0));
    let buf = Buffer { mode: cfg.mode, clip_secs: cfg.clip_secs, seg_dir: cfg.seg_dir.clone(), out_dir: cfg.out_dir.clone(), name: cfg.name.clone(), info, on_event: on_event.clone() };
    let d2 = dropped.clone();
    let buf_thread = std::thread::Builder::new().name("uniclip-buffer".into()).spawn(move || buf.run(rx, &d2)).map_err(|e| e.to_string())?;

    let scaled = if (out_w, out_h) != (size.Width as u32 & !1, size.Height as u32 & !1) { format!(" scaled to {out_w}x{out_h}") } else { String::new() };
    let description = format!("{name} at {}x{}{scaled} {} fps, {} Mbps, {}, {:?} mode, {} s clips, {} audio track(s){audio_note}", size.Width, size.Height, cfg.fps, cfg.mbps, cfg.encoder, cfg.mode, cfg.clip_secs, audio.len());
    let _ = ready.send(Ok(description));

    let interval = Duration::from_secs_f64(1.0 / cfg.fps as f64);
    let mut next = Instant::now();
    let mut have_frame = false;
    let mut staging = None;
    let mut cur = Segment { packets: Vec::new() };
    let mut save_armed = false;
    let mut blanked = false;
    let mut recording = false;
    let mut result = Ok(());
    while !stop.load(Ordering::Relaxed) {
        let private = blank.load(Ordering::Relaxed);
        if private && !blanked {
            // Black from now on, until the private app leaves the foreground.
            let black = vec![0u8; size.Width as usize * size.Height as usize * 4];
            unsafe { d3d.UpdateSubresource(&last, 0, None, black.as_ptr() as _, size.Width as u32 * 4, 0) };
            blanked = true;
            have_frame = true;
        }
        let frame = cap.next_frame();
        if private {
            // frames are dropped unseen
        } else if let Some((_frame, tex)) = frame {
            blanked = false;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            unsafe { tex.GetDesc(&mut desc) };
            let bx = D3D11_BOX { left: 0, top: 0, front: 0, right: desc.Width.min(size.Width as u32), bottom: desc.Height.min(size.Height as u32), back: 1 };
            unsafe { d3d.CopySubresourceRegion(&last, 0, 0, 0, 0, &tex, 0, Some(&bx)) };
            have_frame = true;
        }
        if have_frame && shot.swap(false, Ordering::Relaxed) {
            match read_back(&device, &d3d, &last, &mut staging) {
                Ok((stride, pixels)) => {
                    let (w, h, dir) = (size.Width as u32, size.Height as u32, cfg.out_dir.clone());
                    let path = dir.join(format!("{} - {}.png", cfg.name, buffer::timestamp()));
                    let ev = on_event.clone();
                    // PNG encoding of a 4K frame takes a moment; keep it off the capture loop.
                    let _ = std::thread::Builder::new().name("uniclip-screenshot".into()).spawn(move || {
                        match std::fs::create_dir_all(&dir).map_err(|e| e.to_string()).and_then(|_| thumb::bgra_png(w, h, stride, &pixels, &path)) {
                            Ok(()) => ev(Event::Screenshot(path)),
                            Err(e) => ev(Event::ScreenshotFailed(e)),
                        }
                    });
                }
                Err(e) => on_event(Event::ScreenshotFailed(e)),
            }
        }
        if have_frame {
            // A save closes the current segment with a forced keyframe, so the clip ends now, not up to 2 s ago.
            let want_rec = rec.load(Ordering::Relaxed);
            // Starting or stopping a recording also cuts the segment right here.
            let save_now = save.swap(false, Ordering::Relaxed);
            let force = save_now || want_rec != recording;
            save_armed |= save_now;
            cur.packets.extend(arx.try_iter().map(|mut p| {
                p.stream = remap(p.stream);
                p
            }));
            let pts = (t0.elapsed().as_secs_f64() * cfg.fps as f64).round() as i64;
            let r = enc.encode(&last, pts, force, &mut |p| {
                if p.key && !cur.packets.is_empty() {
                    let seg = std::mem::replace(&mut cur, Segment { packets: Vec::new() });
                    // A recording starts with the segment that just ended and stops after it.
                    if want_rec && !recording {
                        recording = true;
                        let _ = tx.send(Msg::Record(true));
                    }
                    match tx.try_send(Msg::Segment(seg)) {
                        Ok(()) => {}
                        Err(TrySendError::Full(_)) => {
                            dropped.fetch_add(1, Ordering::Relaxed);
                            on_event(Event::DriveBehind);
                        }
                        Err(TrySendError::Disconnected(_)) => {}
                    }
                    if save_armed {
                        save_armed = false;
                        let _ = tx.send(Msg::Save);
                    }
                    if !want_rec && recording {
                        recording = false;
                        let _ = tx.send(Msg::Record(false));
                    }
                }
                cur.packets.push(p);
            });
            if let Err(e) = r {
                result = Err(e);
                break;
            }
        }
        next += interval;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now; // fell behind: skip ticks rather than burst
        }
    }
    drop(audio); // stops and joins the audio threads
    drop(mixer); // then the mixer, whose input they were
    drop(tx); // ends the buffer thread, which deletes the segment folder
    let _ = buf_thread.join();
    result
}
