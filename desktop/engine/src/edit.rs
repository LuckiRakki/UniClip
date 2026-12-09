// SPDX-License-Identifier: GPL-3.0-only
//! Clip editing: trim, per-track volume, crop, speed and size limits, written to a new file.
//! `Mode::Copy` copies the streams (instant, cuts on a keyframe); `Mode::Encode` decodes, runs an
//! FFmpeg filter graph and re-encodes (frame-exact; used for precise trims and the compressor).

use std::ffi::{CStr, CString};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};

use ffmpeg_sys_next as ff;

use crate::encode::av_err;

#[derive(Clone, Debug)]
pub struct Edit {
    /// Seconds into the clip.
    pub start: f64,
    pub end: f64,
    /// Volume of each audio track in file order (1.0 = as recorded); 0 leaves the track out.
    /// Tracks past the end of the list keep 1.0.
    pub gains: Vec<f32>,
    /// x, y, width, height in the clip's pixels.
    pub crop: Option<[u32; 4]>,
    /// 0.25 to 2; 1 = normal.
    pub speed: f64,
}

#[derive(Clone, Debug)]
pub enum Mode {
    /// Copies the streams without re-encoding: instant and lossless, but the cut starts on the
    /// keyframe at or before `start`, and gains other than 0 or 1, crop and speed are ignored.
    Copy,
    Encode {
        /// Hardware encoder name (h264_amf, h264_nvenc, h264_qsv) or h264_mf.
        encoder: String,
        /// 0 = the source's own bitrate.
        video_kbps: u32,
        audio_kbps: u32,
        /// 0 = no limit.
        max_height: u32,
        max_fps: u32,
        /// Mix every kept track into one stereo track (Discord only plays the first track).
        mix_audio: bool,
    },
}

/// What the editor needs to know about a clip.
#[derive(Clone, Debug, serde::Serialize)]
pub struct Info {
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration: f64,
    /// Video bitrate in kbps.
    pub kbps: u32,
    /// Audio track names in order ("Game", "Mic", "Discord"; "Track 2" when unnamed).
    pub tracks: Vec<String>,
}

pub fn probe(path: &Path) -> Result<Info, String> {
    let c = cstr(&path.to_string_lossy());
    let mut ic = null_mut();
    unsafe {
        chk(ff::avformat_open_input(&mut ic, c.as_ptr(), null(), null_mut()), "open clip")?;
        let mut info = Info { width: 0, height: 0, fps: 0.0, duration: 0.0, kbps: 0, tracks: Vec::new() };
        let r = chk(ff::avformat_find_stream_info(ic, null_mut()), "stream info").map(|_| {
            info.duration = (*ic).duration.max(0) as f64 / ff::AV_TIME_BASE as f64;
            for i in 0..(*ic).nb_streams as usize {
                let st = *(*ic).streams.add(i);
                let par = &*(*st).codecpar;
                match par.codec_type {
                    ff::AVMediaType::AVMEDIA_TYPE_VIDEO if info.width == 0 => {
                        info.width = par.width as u32;
                        info.height = par.height as u32;
                        let r = (*st).avg_frame_rate;
                        info.fps = if r.den > 0 { r.num as f64 / r.den as f64 } else { 0.0 };
                        info.kbps = (par.bit_rate / 1000) as u32;
                    }
                    ff::AVMediaType::AVMEDIA_TYPE_AUDIO => {
                        // MP4 keeps track names as the handler name; FFmpeg's default one isn't a name.
                        let name = [c"title", c"handler_name"]
                            .iter()
                            .map(|k| ff::av_dict_get((*st).metadata, k.as_ptr(), null(), 0))
                            .filter(|t| !t.is_null())
                            .map(|t| CStr::from_ptr((*t).value).to_string_lossy().into_owned())
                            .find(|n| !n.is_empty() && n != "SoundHandler")
                            .unwrap_or_else(|| format!("Track {}", info.tracks.len() + 1));
                        info.tracks.push(name);
                    }
                    _ => {}
                }
            }
        });
        ff::avformat_close_input(&mut ic);
        r.map(|_| info)
    }
}

/// Settings that make `secs` of video land under `bytes`: drops to 30 fps, then 720p and 480p,
/// as the bitrate gets too low for the picture to hold up.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Plan {
    pub video_kbps: u32,
    pub audio_kbps: u32,
    pub height: u32,
    pub fps: u32,
}

pub fn compress_plan(bytes: u64, secs: f64, src_height: u32, src_fps: f64) -> Plan {
    let audio_kbps = if bytes as f64 * 8.0 / 1000.0 / secs.max(0.1) < 1200.0 { 96 } else { 128 };
    let video_kbps = bitrate_for_size(bytes, secs, audio_kbps);
    let mut height = src_height.min(1080);
    let mut fps = (src_fps.round() as u32).clamp(1, 60);
    if video_kbps < 4500 {
        fps = fps.min(30);
    }
    if video_kbps < 2500 {
        height = height.min(720);
    }
    if video_kbps < 1000 {
        height = height.min(480);
    }
    Plan { video_kbps, audio_kbps, height, fps }
}

/// Video bitrate that makes `secs` of video with `audio_kbps` of audio land under `bytes`,
/// with a 5% margin for the container and encoder overshoot.
pub fn bitrate_for_size(bytes: u64, secs: f64, audio_kbps: u32) -> u32 {
    let total_kbps = bytes as f64 * 8.0 / 1000.0 / secs.max(0.1) * 0.95;
    (total_kbps - audio_kbps as f64).max(100.0) as u32
}

/// Writes the edited clip to `output` (MP4). `progress` gets 0..1; setting `cancel` stops early
/// with an error, and a partial file is removed.
pub fn export(input: &Path, output: &Path, edit: &Edit, mode: &Mode, progress: &mut dyn FnMut(f64), cancel: &AtomicBool) -> Result<(), String> {
    if edit.end.partial_cmp(&edit.start) != Some(std::cmp::Ordering::Greater) {
        return Err("the trim is empty".into());
    }
    let mut job = Job::default();
    let r = unsafe { job.run(input, output, edit, mode, progress, cancel) };
    drop(job);
    if r.is_err() {
        let _ = std::fs::remove_file(output);
    }
    r
}

fn chk(code: i32, what: &str) -> Result<i32, String> {
    if code < 0 { Err(format!("{what}: {}", av_err(code))) } else { Ok(code) }
}

fn secs(ts: i64, tb: ff::AVRational) -> f64 {
    ts as f64 * tb.num as f64 / tb.den as f64
}

fn cstr(s: &str) -> CString {
    CString::new(s).unwrap()
}

/// One input stream that ends up in the output.
struct Lane {
    input: usize,
    dec: *mut ff::AVCodecContext,
    src: *mut ff::AVFilterContext,
    is_video: bool,
}

/// One output stream.
struct OutLane {
    stream: i32,
    enc: *mut ff::AVCodecContext,
    sink: *mut ff::AVFilterContext,
}

/// Everything FFmpeg allocated, freed on every exit path.
#[derive(Default)]
struct Job {
    ic: Option<*mut ff::AVFormatContext>,
    oc: Option<*mut ff::AVFormatContext>,
    graph: Option<*mut ff::AVFilterGraph>,
    lanes: Vec<Lane>,
    outs: Vec<OutLane>,
    header_written: bool,
}

impl Drop for Job {
    fn drop(&mut self) {
        unsafe {
            for l in &mut self.lanes {
                ff::avcodec_free_context(&mut l.dec);
            }
            for o in &mut self.outs {
                ff::avcodec_free_context(&mut o.enc);
            }
            if let Some(mut g) = self.graph.take() {
                ff::avfilter_graph_free(&mut g);
            }
            if let Some(oc) = self.oc.take() {
                if !(*oc).pb.is_null() {
                    if self.header_written {
                        ff::av_write_trailer(oc);
                    }
                    ff::avio_closep(&mut (*oc).pb);
                }
                ff::avformat_free_context(oc);
            }
            if let Some(mut ic) = self.ic.take() {
                ff::avformat_close_input(&mut ic);
            }
        }
    }
}

impl Job {
    unsafe fn run(&mut self, input: &Path, output: &Path, edit: &Edit, mode: &Mode, progress: &mut dyn FnMut(f64), cancel: &AtomicBool) -> Result<(), String> {
        unsafe {
            let cin = cstr(&input.to_string_lossy());
            let mut ic = null_mut();
            chk(ff::avformat_open_input(&mut ic, cin.as_ptr(), null(), null_mut()), "open clip")?;
            self.ic = Some(ic);
            chk(ff::avformat_find_stream_info(ic, null_mut()), "stream info")?;
            let n = (*ic).nb_streams as usize;
            let stream = |i: usize| *(*ic).streams.add(i);
            let kind = |i: usize| (*(*stream(i)).codecpar).codec_type;

            // Pick the streams: the first video, and every audio track whose gain isn't 0.
            let video = (0..n).find(|&i| kind(i) == ff::AVMediaType::AVMEDIA_TYPE_VIDEO).ok_or("the clip has no video")?;
            // Gains are indexed by audio track number; a track at 0 is left out.
            let audio: Vec<(usize, f32)> = (0..n)
                .filter(|&i| kind(i) == ff::AVMediaType::AVMEDIA_TYPE_AUDIO)
                .enumerate()
                .map(|(k, i)| (i, edit.gains.get(k).copied().unwrap_or(1.0)))
                .filter(|&(_, g)| g > 0.0)
                .collect();

            let cout = cstr(&output.to_string_lossy());
            let mut oc = null_mut();
            chk(ff::avformat_alloc_output_context2(&mut oc, null(), null(), cout.as_ptr()), "output")?;
            self.oc = Some(oc);

            let duration = edit.end - edit.start;
            match mode {
                Mode::Copy => self.copy(ic, oc, video, &audio, edit, &cout, duration, progress, cancel),
                Mode::Encode { encoder, video_kbps, audio_kbps, max_height, max_fps, mix_audio } => {
                    self.encode(ic, oc, video, &audio, edit, &cout, encoder, *video_kbps, *audio_kbps, *max_height, *max_fps, *mix_audio, progress, cancel)
                }
            }
        }
    }

    unsafe fn open_output(&mut self, oc: *mut ff::AVFormatContext, cout: &CString) -> Result<(), String> {
        unsafe {
            if (*(*oc).oformat).flags & ff::AVFMT_NOFILE as i32 == 0 {
                chk(ff::avio_open(&mut (*oc).pb, cout.as_ptr(), ff::AVIO_FLAG_WRITE as i32), "create output file")?;
            }
            // faststart: the index goes first, so the file plays while it downloads (Discord, the web viewer).
            let mut opts = null_mut();
            ff::av_dict_set(&mut opts, c"movflags".as_ptr(), c"+faststart".as_ptr(), 0);
            let r = ff::avformat_write_header(oc, &mut opts);
            ff::av_dict_free(&mut opts);
            chk(r, "write header")?;
            self.header_written = true;
            Ok(())
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn copy(&mut self, ic: *mut ff::AVFormatContext, oc: *mut ff::AVFormatContext, video: usize, audio: &[(usize, f32)], edit: &Edit, cout: &CString, duration: f64, progress: &mut dyn FnMut(f64), cancel: &AtomicBool) -> Result<(), String> {
        unsafe {
            let mut map = vec![-1i32; (*ic).nb_streams as usize];
            for &i in std::iter::once(&video).chain(audio.iter().map(|(i, _)| i)) {
                let ist = *(*ic).streams.add(i);
                let ost = ff::avformat_new_stream(oc, null());
                if ost.is_null() {
                    return Err("new stream".into());
                }
                chk(ff::avcodec_parameters_copy((*ost).codecpar, (*ist).codecpar), "copy stream")?;
                (*(*ost).codecpar).codec_tag = 0;
                (*ost).time_base = (*ist).time_base;
                // keep track names (Game, Mic, Discord) and languages
                ff::av_dict_copy(&mut (*ost).metadata, (*ist).metadata, 0);
                map[i] = (*ost).index;
                self.outs.push(OutLane { stream: (*ost).index, enc: null_mut(), sink: null_mut() });
            }
            self.open_output(oc, cout)?;

            chk(ff::av_seek_frame(ic, -1, (edit.start * ff::AV_TIME_BASE as f64) as i64, ff::AVSEEK_FLAG_BACKWARD as i32), "seek")?;
            let pkt = Pkt::new();
            // The output starts at the first video keyframe at or before `start`.
            let mut t0: Option<f64> = None;
            let mut done = vec![false; map.len()];
            while ff::av_read_frame(ic, pkt.0) >= 0 {
                let si = (*pkt.0).stream_index as usize;
                let out = map[si];
                let ist = *(*ic).streams.add(si);
                let tb = (*ist).time_base;
                let ts = if (*pkt.0).pts != ff::AV_NOPTS_VALUE { (*pkt.0).pts } else { (*pkt.0).dts };
                let at = secs(ts - start_time(ist), tb);
                if out < 0 || done[si] {
                    ff::av_packet_unref(pkt.0);
                    continue;
                }
                if t0.is_none() {
                    if si != video || (*pkt.0).flags & ff::AV_PKT_FLAG_KEY == 0 {
                        ff::av_packet_unref(pkt.0);
                        continue;
                    }
                    t0 = Some(at);
                }
                let t0 = t0.unwrap();
                if at < t0 - 0.0005 {
                    ff::av_packet_unref(pkt.0);
                    continue;
                }
                if at >= edit.end {
                    done[si] = true;
                    ff::av_packet_unref(pkt.0);
                    if map.iter().enumerate().all(|(i, &o)| o < 0 || done[i]) {
                        break;
                    }
                    continue;
                }
                let shift = ((t0 * tb.den as f64 / tb.num as f64).round() as i64) + start_time(ist);
                if (*pkt.0).pts != ff::AV_NOPTS_VALUE {
                    (*pkt.0).pts -= shift;
                }
                if (*pkt.0).dts != ff::AV_NOPTS_VALUE {
                    (*pkt.0).dts -= shift;
                }
                let ost = *(*oc).streams.add(out as usize);
                ff::av_packet_rescale_ts(pkt.0, tb, (*ost).time_base);
                (*pkt.0).stream_index = out;
                (*pkt.0).pos = -1;
                chk(ff::av_interleaved_write_frame(oc, pkt.0), "write")?;
                if si == video {
                    progress(((at - t0) / duration).clamp(0.0, 1.0));
                    if cancel.load(Ordering::Relaxed) {
                        return Err("cancelled".into());
                    }
                }
            }
            if t0.is_none() {
                return Err("nothing to copy in that range".into());
            }
            progress(1.0);
            Ok(())
        }
    }

    #[allow(clippy::too_many_arguments)]
    unsafe fn encode(
        &mut self, ic: *mut ff::AVFormatContext, oc: *mut ff::AVFormatContext, video: usize, audio: &[(usize, f32)], edit: &Edit, cout: &CString, encoder: &str, video_kbps: u32, audio_kbps: u32,
        max_height: u32, max_fps: u32, mix: bool, progress: &mut dyn FnMut(f64), cancel: &AtomicBool,
    ) -> Result<(), String> {
        unsafe {
            let speed = edit.speed.clamp(0.25, 2.0);
            let graph = ff::avfilter_graph_alloc();
            if graph.is_null() {
                return Err("filter graph".into());
            }
            self.graph = Some(graph);

            // Decoders and graph inputs.
            let vst = *(*ic).streams.add(video);
            let rate = if (*vst).avg_frame_rate.num > 0 { (*vst).avg_frame_rate } else { ff::AVRational { num: 60, den: 1 } };
            let src_fps = rate.num as f64 / rate.den as f64;
            let fps = if max_fps > 0 { src_fps.min(max_fps as f64) } else { src_fps }.round().max(1.0) as i32;
            for &i in std::iter::once(&video).chain(audio.iter().map(|(i, _)| i)) {
                let st = *(*ic).streams.add(i);
                let codec = ff::avcodec_find_decoder((*(*st).codecpar).codec_id);
                if codec.is_null() {
                    return Err("no decoder for a stream".into());
                }
                let dec = ff::avcodec_alloc_context3(codec);
                self.lanes.push(Lane { input: i, dec, src: null_mut(), is_video: i == video });
                chk(ff::avcodec_parameters_to_context(dec, (*st).codecpar), "decoder params")?;
                (*dec).pkt_timebase = (*st).time_base;
                // Software decode: frames go through the filter graph in system memory anyway.
                (*dec).thread_count = 0;
                chk(ff::avcodec_open2(dec, codec, null_mut()), "open decoder")?;
            }
            for (k, lane) in self.lanes.iter_mut().enumerate() {
                let st = *(*ic).streams.add(lane.input);
                let tb = (*st).time_base;
                let d = lane.dec;
                let (filter, args) = if lane.is_video {
                    let sar = if (*d).sample_aspect_ratio.num > 0 { (*d).sample_aspect_ratio } else { ff::AVRational { num: 1, den: 1 } };
                    ("buffer", format!("video_size={}x{}:pix_fmt={}:time_base={}/{}:pixel_aspect={}/{}", (*d).width, (*d).height, (*d).pix_fmt as i32, tb.num, tb.den, sar.num, sar.den))
                } else {
                    let mut layout = [0i8; 64];
                    ff::av_channel_layout_describe(&(*d).ch_layout, layout.as_mut_ptr(), layout.len());
                    let layout = CStr::from_ptr(layout.as_ptr()).to_string_lossy();
                    let fmt = CStr::from_ptr(ff::av_get_sample_fmt_name((*d).sample_fmt)).to_string_lossy();
                    ("abuffer", format!("time_base={}/{}:sample_rate={}:sample_fmt={fmt}:channel_layout={layout}", tb.num, tb.den, (*d).sample_rate))
                };
                let name = cstr(&format!("in{k}"));
                let args = cstr(&args);
                chk(ff::avfilter_graph_create_filter(&mut lane.src, ff::avfilter_get_by_name(cstr(filter).as_ptr()), name.as_ptr(), args.as_ptr(), null_mut(), graph), "graph input")?;
            }

            // The filter graph, as text.
            let (s, e) = (edit.start, edit.end);
            let mut v = format!("[in0]trim=start={s}:end={e},setpts=(PTS-STARTPTS)/{speed}");
            let (sw, sh) = ((*self.lanes[0].dec).width as u32, (*self.lanes[0].dec).height as u32);
            let mut h = sh;
            if let Some([x, y, w, ch]) = edit.crop {
                let (w, ch) = (w.min(sw - x.min(sw)) & !1, ch.min(sh - y.min(sh)) & !1);
                if w >= 16 && ch >= 16 && (w, ch) != (sw, sh) {
                    v += &format!(",crop={w}:{ch}:{x}:{y}");
                    h = ch;
                }
            }
            if max_height > 0 && h > max_height {
                v += &format!(",scale=-2:{}:flags=bicubic", max_height & !1);
            }
            v += &format!(",fps={fps},format=nv12[vout]");
            let tempo = match speed {
                s if s < 0.5 => format!(",atempo=0.5,atempo={}", s / 0.5),
                s if s != 1.0 => format!(",atempo={s}"),
                _ => String::new(),
            };
            let aformat = "aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo";
            let mut parts = vec![v];
            let mut a_outs = Vec::new();
            for (k, &(_, g)) in audio.iter().enumerate() {
                let label = if mix { format!("m{k}") } else { format!("aout{k}") };
                parts.push(format!("[in{}]atrim=start={s}:end={e},asetpts=PTS-STARTPTS,volume={g}{tempo},{aformat}[{label}]", k + 1));
                if !mix {
                    a_outs.push(label);
                }
            }
            if mix && !audio.is_empty() {
                let ins: String = (0..audio.len()).map(|k| format!("[m{k}]")).collect();
                parts.push(if audio.len() > 1 { format!("{ins}amix=inputs={}:normalize=0:duration=longest,{aformat}[aout0]", audio.len()) } else { format!("{ins}anull[aout0]") });
                a_outs.push("aout0".into());
            }
            let desc = cstr(&parts.join(";"));

            // Sinks, then link everything by label.
            let mut sinks = Vec::new();
            for label in std::iter::once("vout".to_string()).chain(a_outs.iter().cloned()) {
                let mut sink = null_mut();
                let f = if label == "vout" { c"buffersink" } else { c"abuffersink" };
                chk(ff::avfilter_graph_create_filter(&mut sink, ff::avfilter_get_by_name(f.as_ptr()), cstr(&label).as_ptr(), null(), null_mut(), graph), "graph output")?;
                sinks.push((label, sink));
            }
            let mut inputs = null_mut(); // our sinks: the graph's open outputs connect to them
            let mut outputs = null_mut(); // our sources
            for (label, sink) in &sinks {
                let io = ff::avfilter_inout_alloc();
                (*io).name = ff::av_strdup(cstr(label).as_ptr());
                (*io).filter_ctx = *sink;
                (*io).pad_idx = 0;
                (*io).next = inputs;
                inputs = io;
            }
            for (k, lane) in self.lanes.iter().enumerate() {
                let io = ff::avfilter_inout_alloc();
                (*io).name = ff::av_strdup(cstr(&format!("in{k}")).as_ptr());
                (*io).filter_ctx = lane.src;
                (*io).pad_idx = 0;
                (*io).next = outputs;
                outputs = io;
            }
            let r = ff::avfilter_graph_parse_ptr(graph, desc.as_ptr(), &mut inputs, &mut outputs, null_mut());
            ff::avfilter_inout_free(&mut inputs);
            ff::avfilter_inout_free(&mut outputs);
            chk(r, "filter graph")?;
            chk(ff::avfilter_graph_config(graph, null_mut()), "filter graph setup")?;

            // Encoders, sized from what the graph puts out.
            for (label, sink) in &sinks {
                let is_video = label == "vout";
                let codec = if is_video { ff::avcodec_find_encoder_by_name(cstr(encoder).as_ptr()) } else { ff::avcodec_find_encoder(ff::AVCodecID::AV_CODEC_ID_AAC) };
                if codec.is_null() {
                    return Err(format!("encoder {} not found", if is_video { encoder } else { "aac" }));
                }
                let enc = ff::avcodec_alloc_context3(codec);
                let ost = ff::avformat_new_stream(oc, null());
                self.outs.push(OutLane { stream: (*ost).index, enc, sink: *sink });
                if is_video {
                    (*enc).width = ff::av_buffersink_get_w(*sink);
                    (*enc).height = ff::av_buffersink_get_h(*sink);
                    (*enc).pix_fmt = ff::AVPixelFormat::AV_PIX_FMT_NV12;
                    (*enc).sample_aspect_ratio = ff::AVRational { num: 1, den: 1 };
                    (*enc).framerate = ff::AVRational { num: fps, den: 1 };
                    (*enc).time_base = ff::av_buffersink_get_time_base(*sink);
                    (*enc).gop_size = fps * 2;
                    (*enc).max_b_frames = 0;
                    let kbps = if video_kbps > 0 { video_kbps as i64 } else { ((*(*vst).codecpar).bit_rate / 1000).max(8000) };
                    (*enc).bit_rate = kbps * 1000;
                    if video_kbps > 0 {
                        // A size target: hold the bitrate (constant), so the file lands where it should.
                        (*enc).rc_max_rate = kbps * 1000;
                        (*enc).rc_buffer_size = (kbps * 1000) as i32;
                        ff::av_opt_set((*enc).priv_data, c"rc".as_ptr(), c"cbr".as_ptr(), 0);
                    }
                    ff::av_opt_set((*enc).priv_data, c"usage".as_ptr(), c"transcoding".as_ptr(), 0);
                    ff::av_opt_set((*enc).priv_data, c"quality".as_ptr(), c"quality".as_ptr(), 0);
                    ff::av_opt_set((*enc).priv_data, c"preset".as_ptr(), c"p5".as_ptr(), 0);
                } else {
                    (*enc).sample_rate = 48000;
                    (*enc).sample_fmt = ff::AVSampleFormat::AV_SAMPLE_FMT_FLTP;
                    ff::av_channel_layout_default(&mut (*enc).ch_layout, 2);
                    (*enc).bit_rate = audio_kbps.max(64) as i64 * 1000;
                    (*enc).time_base = ff::AVRational { num: 1, den: 48000 };
                }
                if (*(*oc).oformat).flags & ff::AVFMT_GLOBALHEADER as i32 != 0 {
                    (*enc).flags |= ff::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
                }
                chk(ff::avcodec_open2(enc, codec, null_mut()), &format!("open {}", if is_video { encoder } else { "aac" }))?;
                chk(ff::avcodec_parameters_from_context((*ost).codecpar, enc), "stream params")?;
                if !is_video {
                    // Keep track names (Game, Mic) when tracks stay separate.
                    let k: usize = label.trim_start_matches("aout").parse().unwrap_or(0);
                    if !mix && let Some(&(i, _)) = audio.get(k) {
                        ff::av_dict_copy(&mut (*ost).metadata, (*(*(*ic).streams.add(i))).metadata, 0);
                    } else if mix && audio.len() > 1 {
                        for key in [c"title", c"handler_name"] {
                            ff::av_dict_set(&mut (*ost).metadata, key.as_ptr(), c"Mixed audio".as_ptr(), 0);
                        }
                    }
                }
                (*ost).time_base = (*enc).time_base;
                if !is_video {
                    ff::av_buffersink_set_frame_size(*sink, (*enc).frame_size as u32);
                }
            }
            self.open_output(oc, cout)?;

            // Seek a little before the start so the decoder has a keyframe; trim drops the rest.
            if edit.start > 0.0 {
                ff::av_seek_frame(ic, -1, (edit.start * ff::AV_TIME_BASE as f64) as i64, ff::AVSEEK_FLAG_BACKWARD as i32);
            }
            let total = (edit.end - edit.start) / speed;
            let pkt = Pkt::new();
            let frame = Frame::new();
            let mut lane_of = vec![usize::MAX; (*ic).nb_streams as usize];
            for (k, l) in self.lanes.iter().enumerate() {
                lane_of[l.input] = k;
            }
            let mut past_end = vec![false; self.lanes.len()];
            loop {
                let more = ff::av_read_frame(ic, pkt.0) >= 0;
                if !more {
                    break;
                }
                let si = (*pkt.0).stream_index as usize;
                let k = lane_of[si];
                if k == usize::MAX || past_end[k] {
                    ff::av_packet_unref(pkt.0);
                    continue;
                }
                let st = *(*ic).streams.add(si);
                let ts = if (*pkt.0).pts != ff::AV_NOPTS_VALUE { (*pkt.0).pts } else { (*pkt.0).dts };
                if ts != ff::AV_NOPTS_VALUE && secs(ts - start_time(st), (*st).time_base) > edit.end + 0.5 {
                    past_end[k] = true;
                    ff::av_packet_unref(pkt.0);
                    if past_end.iter().all(|&p| p) {
                        break;
                    }
                    continue;
                }
                let r = ff::avcodec_send_packet(self.lanes[k].dec, pkt.0);
                ff::av_packet_unref(pkt.0);
                if r < 0 && r != ff::AVERROR(ff::EAGAIN) {
                    continue; // a damaged packet: skip it
                }
                self.pump_decoder(k, frame.0, false)?;
                if let Some(t) = self.drain_sinks(oc, false)? {
                    progress((t / total).clamp(0.0, 0.99));
                }
                if cancel.load(Ordering::Relaxed) {
                    return Err("cancelled".into());
                }
            }
            for k in 0..self.lanes.len() {
                ff::avcodec_send_packet(self.lanes[k].dec, null());
                self.pump_decoder(k, frame.0, true)?;
            }
            self.drain_sinks(oc, true)?;
            progress(1.0);
            Ok(())
        }
    }

    /// Moves decoded frames of lane `k` into the graph; `flush` also closes its input.
    unsafe fn pump_decoder(&mut self, k: usize, frame: *mut ff::AVFrame, flush: bool) -> Result<(), String> {
        unsafe {
            let lane = &self.lanes[k];
            while ff::avcodec_receive_frame(lane.dec, frame) == 0 {
                (*frame).pts = (*frame).best_effort_timestamp;
                // Timestamps relative to the stream start, so trim's seconds match the player's.
                let st = *(*self.ic.unwrap()).streams.add(lane.input);
                if (*frame).pts != ff::AV_NOPTS_VALUE {
                    (*frame).pts -= start_time(st);
                }
                let r = ff::av_buffersrc_add_frame_flags(lane.src, frame, 0);
                ff::av_frame_unref(frame);
                // EOF: trim has passed the end and closed this input; later frames aren't needed.
                if r != ff::AVERROR_EOF {
                    chk(r, "filter input")?;
                }
            }
            if flush {
                let r = ff::av_buffersrc_add_frame_flags(lane.src, null_mut(), 0);
                if r != ff::AVERROR_EOF {
                    chk(r, "filter flush")?;
                }
            }
            Ok(())
        }
    }

    /// Encodes and writes whatever the graph has ready; returns the output time reached.
    unsafe fn drain_sinks(&mut self, oc: *mut ff::AVFormatContext, flush: bool) -> Result<Option<f64>, String> {
        unsafe {
            let frame = Frame::new();
            let pkt = Pkt::new();
            let mut reached = None;
            for o in &self.outs {
                loop {
                    let r = ff::av_buffersink_get_frame(o.sink, frame.0);
                    let send = if r >= 0 {
                        (*frame.0).pict_type = ff::AVPictureType::AV_PICTURE_TYPE_NONE;
                        let tb = ff::av_buffersink_get_time_base(o.sink);
                        if (*frame.0).pts != ff::AV_NOPTS_VALUE {
                            (*frame.0).pts = ff::av_rescale_q((*frame.0).pts, tb, (*o.enc).time_base);
                            if o.stream == 0 {
                                reached = Some(secs((*frame.0).pts, (*o.enc).time_base));
                            }
                        }
                        let r = ff::avcodec_send_frame(o.enc, frame.0);
                        ff::av_frame_unref(frame.0);
                        r
                    } else if r == ff::AVERROR_EOF && flush {
                        ff::avcodec_send_frame(o.enc, null())
                    } else {
                        break;
                    };
                    if send < 0 && send != ff::AVERROR_EOF {
                        return Err(format!("encode: {}", av_err(send)));
                    }
                    let ost = *(*oc).streams.add(o.stream as usize);
                    while ff::avcodec_receive_packet(o.enc, pkt.0) == 0 {
                        ff::av_packet_rescale_ts(pkt.0, (*o.enc).time_base, (*ost).time_base);
                        (*pkt.0).stream_index = o.stream;
                        chk(ff::av_interleaved_write_frame(oc, pkt.0), "write")?;
                    }
                    if r < 0 {
                        break;
                    }
                }
            }
            Ok(reached)
        }
    }
}

unsafe fn start_time(st: *mut ff::AVStream) -> i64 {
    unsafe { if (*st).start_time == ff::AV_NOPTS_VALUE { 0 } else { (*st).start_time } }
}

struct Pkt(*mut ff::AVPacket);
impl Pkt {
    fn new() -> Self {
        Self(unsafe { ff::av_packet_alloc() })
    }
}
impl Drop for Pkt {
    fn drop(&mut self) {
        unsafe { ff::av_packet_free(&mut self.0) }
    }
}

struct Frame(*mut ff::AVFrame);
impl Frame {
    fn new() -> Self {
        Self(unsafe { ff::av_frame_alloc() })
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        unsafe { ff::av_frame_free(&mut self.0) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn compress_plans() {
        // 30 s of 1440p60 into 20 MB: about 4.9 Mbps at 1080p60
        assert_eq!(compress_plan(20_000_000, 30.0, 1440, 60.0), Plan { video_kbps: 4938, audio_kbps: 128, height: 1080, fps: 60 });
        assert_eq!(compress_plan(50_000_000, 30.0, 1440, 60.0).fps, 60);
        assert_eq!(compress_plan(10_000_000, 60.0, 1080, 60.0).height, 720);
        assert_eq!(compress_plan(5_000_000, 60.0, 1080, 60.0), Plan { video_kbps: 537, audio_kbps: 96, height: 480, fps: 30 });
    }

    #[test]
    fn size_target_bitrate() {
        // 30 s under 10 MB with 128 kbps audio: 10e6*8/1000/30*0.95 = 2533 - 128
        assert_eq!(bitrate_for_size(10_000_000, 30.0, 128), 2405);
        assert_eq!(bitrate_for_size(1000, 30.0, 128), 100);
    }

    /// Makes a 6 s test clip with two audio tracks using the ffmpeg CLI from the dev tools.
    fn sample(dir: &Path) -> Option<std::path::PathBuf> {
        let out = dir.join("in.mp4");
        let ok = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=60:duration=6", "-f", "lavfi", "-i", "sine=f=440:duration=6", "-f", "lavfi", "-i", "sine=f=660:duration=6"])
            .args(["-map", "0", "-map", "1", "-map", "2", "-c:v", "h264_mf", "-g", "120", "-c:a", "aac"])
            .arg(&out)
            .status()
            .is_ok_and(|s| s.success());
        ok.then_some(out)
    }

    fn probe(p: &Path) -> String {
        let o = Command::new("ffprobe").args(["-v", "error", "-show_entries", "stream=codec_type,width,height:format=duration", "-of", "compact"]).arg(p).output().unwrap();
        String::from_utf8_lossy(&o.stdout).into_owned()
    }

    #[test]
    fn trims_copy_and_encode() {
        let dir = std::env::temp_dir().join("uniclip-edit-test");
        let _ = std::fs::create_dir_all(&dir);
        let Some(input) = sample(&dir) else { return eprintln!("no ffmpeg CLI here; skipped") };
        let cancel = AtomicBool::new(false);
        let edit = Edit { start: 2.2, end: 4.0, gains: vec![1.0, 0.0], crop: None, speed: 1.0 };

        let copy = dir.join("copy.mp4");
        export(&input, &copy, &edit, &Mode::Copy, &mut |_| {}, &cancel).unwrap();
        let p = probe(&copy);
        assert_eq!(p.matches("codec_type=audio").count(), 1, "{p}");
        let d: f64 = p.rsplit("duration=").next().unwrap().trim().parse().unwrap();
        assert!((1.7..=4.0).contains(&d), "copy duration {d}"); // starts on the keyframe at 2 s

        let enc = ["h264_amf", "h264_nvenc", "h264_qsv", "h264_mf"].into_iter().find(|n| !unsafe { ff::avcodec_find_encoder_by_name(cstr(n).as_ptr()) }.is_null()).unwrap();
        let out = dir.join("enc.mp4");
        let mut last = 0.0;
        let edit = Edit { start: 1.0, end: 5.0, gains: vec![1.0, 0.5], crop: Some([0, 0, 960, 720]), speed: 2.0 };
        let mode = Mode::Encode { encoder: enc.into(), video_kbps: 2000, audio_kbps: 128, max_height: 360, max_fps: 30, mix_audio: true };
        export(&input, &out, &edit, &mode, &mut |p| last = p, &cancel).unwrap();
        assert_eq!(last, 1.0);
        let p = probe(&out);
        assert!(p.contains("width=480|height=360"), "{p}");
        assert_eq!(p.matches("codec_type=audio").count(), 1, "{p}");
        let d: f64 = p.rsplit("duration=").next().unwrap().trim().parse().unwrap();
        assert!((1.9..=2.15).contains(&d), "2x speed of 4 s should be 2 s, got {d}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
