// SPDX-License-Identifier: GPL-3.0-only
//! Audio capture: WASAPI shared mode (loopback for game/system sound, the default mic for voice),
//! encoded to AAC on its own thread. Each source becomes its own track in the clip; with more than
//! one source, a [`Mixer`] adds a track of all of them together, which is what video players play.

use std::ffi::CString;
use std::ptr::null_mut;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::collections::VecDeque;
use windows::core::Interface;
use std::sync::mpsc::{Receiver, Sender, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use ffmpeg_sys_next as ff;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

use crate::buffer::{Pkt, Track, TrackKind};
use crate::encode::av_err;

const RATE: u32 = 48_000;
const CHANNELS: usize = 2;
const BITRATE: i64 = 160_000;
/// A gap this long (no data from the device) is filled with silence so audio stays in sync.
const GAP: i64 = RATE as i64 / 20;

/// Raw samples for the mixer: (input index, position in samples since t0, interleaved stereo).
pub type Chunk = (usize, i64, Vec<f32>);

/// Volume in percent (100 = as captured, 0 = muted), read for every packet so it changes live.
pub type Gain = Arc<AtomicU32>;

/// Scales samples by `percent`, clamped to [-1, 1]. Returns None at 100% so nothing is copied.
fn apply_gain(s: &[f32], percent: u32) -> Option<Vec<f32>> {
    if percent == 100 {
        return None;
    }
    let g = percent as f32 / 100.0;
    Some(s.iter().map(|v| (v * g).clamp(-1.0, 1.0)).collect())
}

#[derive(Clone, Copy, Debug)]
pub enum Source {
    /// Everything the default speakers play (game, voice chat, music), minus one app's process
    /// tree when `exclude` is set (that app gets its own track).
    System { exclude: Option<u32> },
    /// One app's sound (Discord): process `pid` and its children.
    App { pid: u32, name: &'static str },
    Mic,
}

/// Completion callback for ActivateAudioInterfaceAsync; must be agile (it's called on any thread).
#[windows::core::implement(IActivateAudioInterfaceCompletionHandler, windows::Win32::System::Com::IAgileObject)]
struct Activated(std::sync::mpsc::SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Activated_Impl {
    fn ActivateCompleted(&self, _op: windows::core::Ref<IActivateAudioInterfaceAsyncOperation>) -> windows::core::Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

impl windows::Win32::System::Com::IAgileObject_Impl for Activated_Impl {}

/// An audio client that captures only process `pid`'s tree (or everything but it).
/// Needs Windows 10 2004 or later.
fn process_loopback(pid: u32, include: bool) -> windows::core::Result<IAudioClient> {
    use std::mem::ManuallyDrop;
    use windows::Win32::System::Com::StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0};
    use windows::Win32::System::Com::BLOB;
    use windows::Win32::System::Variant::VT_BLOB;
    let params = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: if include { PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE } else { PROCESS_LOOPBACK_MODE_EXCLUDE_TARGET_PROCESS_TREE },
            },
        },
    };
    // Never dropped: PROPVARIANT's Drop would free the blob, which points at `params` on the stack.
    let prop = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                Anonymous: PROPVARIANT_0_0_0 { blob: BLOB { cbSize: size_of::<AUDIOCLIENT_ACTIVATION_PARAMS>() as u32, pBlobData: &params as *const _ as *mut u8 } },
                ..Default::default()
            }),
        },
    });
    let (tx, rx) = sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Activated(tx).into();
    unsafe {
        let op = ActivateAudioInterfaceAsync(VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK, &IAudioClient::IID, Some(&*prop), &handler)?;
        // `prop` (and `params`) must live until the callback; we wait for it right here.
        rx.recv_timeout(Duration::from_secs(5)).map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
        let mut hr = windows::core::HRESULT(0);
        let mut unk = None;
        op.GetActivateResult(&mut hr, &mut unk)?;
        hr.ok()?;
        unk.ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?.cast()
    }
}

/// Process id of the main `exe` process (the one whose parent isn't the same app), if running.
pub fn find_app(exes: &[&str]) -> Option<u32> {
    use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    let mut procs = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            procs.push((e.th32ProcessID, e.th32ParentProcessID, String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase()));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = windows::Win32::Foundation::CloseHandle(snap);
    }
    let is_app = |name: &str| exes.iter().any(|x| x.eq_ignore_ascii_case(name));
    procs.iter().find(|(_, parent, name)| is_app(name) && !procs.iter().any(|(pid, _, n)| pid == parent && is_app(n))).map(|p| p.0)
}

pub struct Audio {
    pub track: Track,
    thread: Option<JoinHandle<()>>,
    stop: Arc<AtomicBool>,
}

impl Audio {
    /// Starts capturing `source` as track `stream`; packets carry pts in samples since `t0`.
    /// `tap` also sends the samples to a [`Mixer`] as input `.0`; `gain` scales both.
    pub fn start(source: Source, stream: u8, t0: Instant, out: Sender<Pkt>, tap: Option<(usize, Sender<Chunk>)>, gain: Gain) -> Result<Audio, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let st = stop.clone();
        let (ready_tx, ready_rx) = sync_channel::<Result<Track, String>>(1);
        let thread = std::thread::Builder::new()
            .name(format!("uniclip-audio-{source:?}"))
            .spawn(move || {
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }
                let r = run(source, stream, t0, &out, &st, &ready_tx, tap, &gain);
                if let Err(e) = r {
                    let _ = ready_tx.try_send(Err(e));
                }
                unsafe { CoUninitialize() };
            })
            .map_err(|e| e.to_string())?;
        match ready_rx.recv() {
            Ok(Ok(track)) => Ok(Audio { track, thread: Some(thread), stop }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(format!("{source:?} audio: {e}"))
            }
            Err(_) => Err(format!("{source:?} audio thread exited during setup")),
        }
    }
}

impl Drop for Audio {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn qpc_secs() -> f64 {
    let (mut c, mut f) = (0i64, 0i64);
    unsafe {
        let _ = QueryPerformanceCounter(&mut c);
        let _ = QueryPerformanceFrequency(&mut f);
    }
    c as f64 / f as f64
}

struct CloseOnDrop(windows::Win32::Foundation::HANDLE);
impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        let _ = unsafe { windows::Win32::Foundation::CloseHandle(self.0) };
    }
}
fn scopeguard(h: windows::Win32::Foundation::HANDLE) -> CloseOnDrop {
    CloseOnDrop(h)
}

fn run(source: Source, stream: u8, t0: Instant, out: &Sender<Pkt>, stop: &AtomicBool, ready: &std::sync::mpsc::SyncSender<Result<Track, String>>, tap: Option<(usize, Sender<Chunk>)>, gain: &AtomicU32) -> Result<(), String> {
    let e = |w: &'static str| move |err: windows::core::Error| format!("{w}: {err}");
    let client: IAudioClient = match source {
        Source::System { exclude: Some(pid) } => process_loopback(pid, false).map_err(e("process loopback"))?,
        Source::App { pid, .. } => process_loopback(pid, true).map_err(e("process loopback"))?,
        Source::System { exclude: None } | Source::Mic => unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e("device list"))?;
            let flow = if let Source::Mic = source { eCapture } else { eRender };
            let device = devices.GetDefaultAudioEndpoint(flow, eConsole).map_err(e("no default device"))?;
            device.Activate(CLSCTX_ALL, None).map_err(e("activate"))?
        },
    };
    let fmt = WAVEFORMATEX {
        wFormatTag: 3, // WAVE_FORMAT_IEEE_FLOAT
        nChannels: CHANNELS as u16,
        nSamplesPerSec: RATE,
        nAvgBytesPerSec: RATE * 8,
        nBlockAlign: 8,
        wBitsPerSample: 32,
        cbSize: 0,
    };
    let process = matches!(source, Source::App { .. } | Source::System { exclude: Some(_) });
    let mut flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
    if !matches!(source, Source::Mic) {
        flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
    }
    if process {
        // Process loopback only runs event-driven; we still poll, the event just has to exist.
        flags |= AUDCLNT_STREAMFLAGS_EVENTCALLBACK;
    }
    let event = if process { Some(unsafe { windows::Win32::System::Threading::CreateEventW(None, false, false, None) }.map_err(e("event"))?) } else { None };
    let capture: IAudioCaptureClient = unsafe {
        // 1 s of device buffer: we poll every 10 ms, so this only matters if the thread stalls.
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 10_000_000, 0, &fmt, None).map_err(e("init"))?;
        if let Some(ev) = event {
            client.SetEventHandle(ev).map_err(e("event handle"))?;
        }
        client.GetService().map_err(e("capture service"))?
    };
    // Closed when the thread ends.
    let _event = event.map(|h| scopeguard(h));
    let mut enc = Aac::new(stream, match source {
        Source::System { .. } => "Game and system",
        Source::App { name, .. } => name,
        Source::Mic => "Microphone",
    })?;
    enc.tap = tap;
    unsafe { client.Start().map_err(e("start"))? };
    ready.send(Ok(enc.track())).map_err(|e| e.to_string())?;

    // Device timestamps are QPC in 100 ns units; this is t0 on that clock.
    let t0_qpc = qpc_secs() - t0.elapsed().as_secs_f64();
    let at = |secs: f64| ((secs - t0_qpc) * RATE as f64).round() as i64;
    // Start the track at the current time, so it lines up with video.
    enc.written = at(qpc_secs());
    enc.next_pts = enc.written;
    let mut send = |p: Pkt| {
        let _ = out.send(p);
    };
    while !stop.load(Ordering::Relaxed) {
        let mut got = false;
        loop {
            let n = unsafe { capture.GetNextPacketSize() }.map_err(e("packet size"))?;
            if n == 0 {
                break;
            }
            let (mut data, mut frames, mut bflags, mut qpc) = (null_mut(), 0u32, 0u32, 0u64);
            unsafe { capture.GetBuffer(&mut data, &mut frames, &mut bflags, None, Some(&mut qpc)) }.map_err(e("get buffer"))?;
            got = true;
            let pos = at(qpc as f64 / 1e7);
            if pos > enc.written + GAP {
                enc.silence((pos - enc.written) as usize, &mut send)?;
            }
            // shortcut: overlap (device clock running ahead of QPC) is ignored, drift is a few ms per hour.
            let silent = bflags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
            if silent || data.is_null() {
                enc.silence(frames as usize, &mut send)?;
            } else {
                let s = unsafe { std::slice::from_raw_parts(data as *const f32, frames as usize * CHANNELS) };
                match apply_gain(s, gain.load(Ordering::Relaxed)) {
                    Some(scaled) => enc.push(&scaled, &mut send)?,
                    None => enc.push(s, &mut send)?,
                }
            }
            unsafe { capture.ReleaseBuffer(frames) }.map_err(e("release buffer"))?;
        }
        // Loopback sends nothing while nothing plays: keep the track going with silence.
        let now = at(qpc_secs());
        if !got && now > enc.written + 2 * GAP {
            enc.silence((now - GAP - enc.written) as usize, &mut send)?;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    unsafe {
        let _ = client.Stop();
    }
    Ok(())
}

/// Sums the sources' raw samples into one more AAC track.
pub struct Mixer {
    pub track: Track,
    thread: Option<JoinHandle<()>>,
}

impl Mixer {
    /// Mixes `inputs` sources arriving on `rx` into track `stream`. Ends when every source has stopped.
    pub fn start(stream: u8, inputs: usize, rx: Receiver<Chunk>, out: Sender<Pkt>) -> Result<Mixer, String> {
        let mut enc = Aac::new(stream, "All audio")?;
        let track = enc.track();
        let thread = std::thread::Builder::new()
            .name("uniclip-audio-mix".into())
            .spawn(move || {
                let mut send = |p: Pkt| {
                    let _ = out.send(p);
                };
                let mut bufs = vec![VecDeque::<f32>::new(); inputs];
                // Position (samples since t0) of each buffer's front; None until its first chunk.
                let mut pos = vec![None::<i64>; inputs];
                let mut started = false;
                let mut mixed = Vec::new();
                for (i, at, data) in rx {
                    if pos[i].is_none() {
                        pos[i] = Some(at);
                    }
                    bufs[i].extend(data);
                    if !started {
                        let Some(start) = pos.iter().copied().collect::<Option<Vec<_>>>().and_then(|p| p.into_iter().max()) else { continue };
                        // Drop each source's samples from before the last one started, so they line up.
                        for (b, p) in bufs.iter_mut().zip(pos.iter_mut()) {
                            let skip = ((start - p.unwrap()) as usize * CHANNELS).min(b.len());
                            b.drain(..skip);
                            *p = Some(start);
                        }
                        enc.written = start;
                        enc.next_pts = start;
                        started = true;
                    }
                    // shortcut: if one source stops early (device unplugged), the mixed track stops too; restart capture to recover.
                    let n = bufs.iter().map(|b| b.len()).min().unwrap_or(0);
                    if n == 0 {
                        continue;
                    }
                    mixed.clear();
                    mixed.extend((0..n).map(|k| bufs.iter().map(|b| b[k]).sum::<f32>().clamp(-1.0, 1.0)));
                    for b in &mut bufs {
                        b.drain(..n);
                    }
                    if enc.push(&mixed, &mut send).is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Mixer { track, thread: Some(thread) })
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        // The sources must be dropped first: their senders closing is what ends this thread.
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// FFmpeg's native AAC encoder fed with interleaved f32 stereo.
struct Aac {
    ctx: *mut ff::AVCodecContext,
    frame: *mut ff::AVFrame,
    pkt: *mut ff::AVPacket,
    stream: u8,
    /// Planar samples waiting for a full 1024-sample frame.
    pending: [Vec<f32>; CHANNELS],
    /// Samples handed to push/silence so far (pts of the next sample), counted from t0.
    written: i64,
    /// pts of the next frame sent to the encoder.
    next_pts: i64,
    tap: Option<(usize, Sender<Chunk>)>,
    name: &'static str,
}

// Only ever used by the one thread that owns it.
unsafe impl Send for Aac {}

impl Aac {
    fn new(stream: u8, name: &'static str) -> Result<Self, String> {
        unsafe {
            let codec_name = CString::new("aac").unwrap();
            let codec = ff::avcodec_find_encoder_by_name(codec_name.as_ptr());
            if codec.is_null() {
                return Err("aac encoder not in this FFmpeg build".into());
            }
            let ctx = ff::avcodec_alloc_context3(codec);
            (*ctx).sample_fmt = ff::AVSampleFormat::AV_SAMPLE_FMT_FLTP;
            (*ctx).sample_rate = RATE as i32;
            ff::av_channel_layout_default(&mut (*ctx).ch_layout, CHANNELS as i32);
            (*ctx).bit_rate = BITRATE;
            (*ctx).time_base = ff::AVRational { num: 1, den: RATE as i32 };
            (*ctx).flags |= ff::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            let r = ff::avcodec_open2(ctx, codec, null_mut());
            if r < 0 {
                let mut c = ctx;
                ff::avcodec_free_context(&mut c);
                return Err(format!("open aac: {}", av_err(r)));
            }
            let frame = ff::av_frame_alloc();
            (*frame).format = ff::AVSampleFormat::AV_SAMPLE_FMT_FLTP as i32;
            (*frame).sample_rate = RATE as i32;
            (*frame).nb_samples = (*ctx).frame_size;
            ff::av_channel_layout_default(&mut (*frame).ch_layout, CHANNELS as i32);
            ff::av_frame_get_buffer(frame, 0);
            Ok(Aac { ctx, frame, pkt: ff::av_packet_alloc(), stream, pending: Default::default(), written: 0, next_pts: 0, tap: None, name })
        }
    }

    fn track(&self) -> Track {
        unsafe {
            let c = &*self.ctx;
            Track {
                name: self.name,
                codec_id: c.codec_id,
                kind: TrackKind::Audio { sample_rate: RATE, channels: CHANNELS as u32, frame_size: c.frame_size as u32 },
                time_base: c.time_base,
                extradata: std::slice::from_raw_parts(c.extradata, c.extradata_size.max(0) as usize).to_vec(),
                bit_rate: c.bit_rate,
            }
        }
    }

    fn silence(&mut self, samples: usize, out: &mut impl FnMut(Pkt)) -> Result<(), String> {
        self.push(&vec![0.0; samples * CHANNELS], out)
    }

    fn push(&mut self, interleaved: &[f32], out: &mut impl FnMut(Pkt)) -> Result<(), String> {
        if let Some((i, tx)) = &self.tap {
            let _ = tx.send((*i, self.written, interleaved.to_vec()));
        }
        for s in interleaved.chunks_exact(CHANNELS) {
            for (c, v) in s.iter().enumerate() {
                self.pending[c].push(*v);
            }
        }
        self.written += (interleaved.len() / CHANNELS) as i64;
        let n = unsafe { (*self.ctx).frame_size } as usize;
        while self.pending[0].len() >= n {
            unsafe {
                ff::av_frame_make_writable(self.frame);
                for c in 0..CHANNELS {
                    let dst = std::slice::from_raw_parts_mut(*(*self.frame).data.as_ptr().add(c) as *mut f32, n);
                    dst.copy_from_slice(&self.pending[c][..n]);
                    self.pending[c].drain(..n);
                }
                (*self.frame).pts = self.next_pts;
                self.next_pts += n as i64;
                let r = ff::avcodec_send_frame(self.ctx, self.frame);
                if r < 0 {
                    return Err(format!("aac send: {}", av_err(r)));
                }
                while ff::avcodec_receive_packet(self.ctx, self.pkt) == 0 {
                    let p = &*self.pkt;
                    out(Pkt {
                        stream: self.stream,
                        pts: p.pts,
                        dts: p.dts,
                        key: true,
                        data: std::slice::from_raw_parts(p.data, p.size as usize).to_vec(),
                    });
                    ff::av_packet_unref(self.pkt);
                }
            }
        }
        Ok(())
    }
}

impl Drop for Aac {
    fn drop(&mut self) {
        unsafe {
            ff::av_frame_free(&mut self.frame);
            ff::av_packet_free(&mut self.pkt);
            ff::avcodec_free_context(&mut self.ctx);
        }
    }
}

#[cfg(test)]
mod gain_tests {
    use super::*;

    #[test]
    fn scales_and_clamps() {
        assert!(apply_gain(&[0.5], 100).is_none());
        assert_eq!(apply_gain(&[0.5, -0.25], 0).unwrap(), vec![0.0, 0.0]);
        assert_eq!(apply_gain(&[0.25, 0.8], 200).unwrap(), vec![0.5, 1.0]);
    }

    #[test]
    fn process_loopback_activates() {
        // Activates (records nothing) per-app capture of this test process, and finds it by exe name.
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let me = std::process::id();
        process_loopback(me, true).expect("include");
        process_loopback(me, false).expect("exclude");
        let exe = std::env::current_exe().unwrap();
        assert_eq!(find_app(&[exe.file_name().unwrap().to_str().unwrap()]), Some(me));
        assert_eq!(find_app(&["no-such-app.exe"]), None);
    }
}
