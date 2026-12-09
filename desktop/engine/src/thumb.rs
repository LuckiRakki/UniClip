// SPDX-License-Identifier: GPL-3.0-only
//! Library thumbnails: decode one frame about a second in, scale it, and save it as a PNG.

use std::ffi::CString;
use std::path::Path;
use std::ptr::{null, null_mut};

use ffmpeg_sys_next as ff;

use crate::encode::av_err;

pub const THUMB_W: i32 = 384;
pub const THUMB_H: i32 = 216;

/// Writes a 384x216 PNG of `video` to `out` and returns the video's length in seconds.
pub fn thumbnail(video: &Path, out: &Path) -> Result<f64, String> {
    let cpath = CString::new(video.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let mut t = Thumb { ic: null_mut(), dec: null_mut(), enc: null_mut(), sws: null_mut(), frame: ff_frame(), rgb: ff_frame(), pkt: unsafe { ff::av_packet_alloc() } };
    unsafe {
        chk(ff::avformat_open_input(&mut t.ic, cpath.as_ptr(), null(), null_mut()), "open")?;
        chk(ff::avformat_find_stream_info(t.ic, null_mut()), "stream info")?;
        let duration = (*t.ic).duration.max(0) as f64 / ff::AV_TIME_BASE as f64;
        let mut codec: *const ff::AVCodec = null();
        let si = chk(ff::av_find_best_stream(t.ic, ff::AVMediaType::AVMEDIA_TYPE_VIDEO, -1, -1, &mut codec, 0), "no video stream")?;
        let st = *(*t.ic).streams.add(si as usize);
        let tb = (*st).time_base;
        t.dec = ff::avcodec_alloc_context3(codec);
        chk(ff::avcodec_parameters_to_context(t.dec, (*st).codecpar), "decoder params")?;
        chk(ff::avcodec_open2(t.dec, codec, null_mut()), "open decoder")?;

        // A second in skips black fade-ins; short clips use their middle.
        let want = (duration / 2.0).min(1.0);
        let start = if (*st).start_time == ff::AV_NOPTS_VALUE { 0 } else { (*st).start_time };
        let mut got = false;
        let mut eof = false;
        'read: while !eof {
            if ff::av_read_frame(t.ic, t.pkt) < 0 {
                eof = true;
                ff::avcodec_send_packet(t.dec, null());
            } else {
                if (*t.pkt).stream_index == si {
                    ff::avcodec_send_packet(t.dec, t.pkt);
                }
                ff::av_packet_unref(t.pkt);
            }
            while ff::avcodec_receive_frame(t.dec, t.frame) == 0 {
                got = true;
                let pts = (*t.frame).best_effort_timestamp;
                if pts != ff::AV_NOPTS_VALUE && (pts - start) as f64 * tb.num as f64 / tb.den as f64 >= want {
                    break 'read;
                }
            }
        }
        if !got {
            return Err("no frame decoded".into());
        }

        let f = &*t.frame;
        t.sws = ff::sws_getContext(f.width, f.height, std::mem::transmute::<i32, ff::AVPixelFormat>(f.format), THUMB_W, THUMB_H, ff::AVPixelFormat::AV_PIX_FMT_RGB24, ff::SwsFlags::SWS_BILINEAR as i32, null_mut(), null_mut(), null());
        if t.sws.is_null() {
            return Err("scaler setup failed".into());
        }
        (*t.rgb).format = ff::AVPixelFormat::AV_PIX_FMT_RGB24 as i32;
        (*t.rgb).width = THUMB_W;
        (*t.rgb).height = THUMB_H;
        chk(ff::av_frame_get_buffer(t.rgb, 0), "frame buffer")?;
        ff::sws_scale(t.sws, f.data.as_ptr() as _, f.linesize.as_ptr(), 0, f.height, (*t.rgb).data.as_ptr(), (*t.rgb).linesize.as_ptr());

        write_png(&mut t, THUMB_W, THUMB_H, out)?;
        Ok(duration)
    }
}

pub const STRIP_W: i32 = 160;
pub const STRIP_H: i32 = 90;

/// Writes a hover-preview strip of `video` to `out`: `frames` small frames side by side, taken
/// evenly across the clip (each by seeking, so long clips are cheap). Returns the clip's tint:
/// the average color, weighted toward saturated pixels so grey UI doesn't wash it out.
pub fn preview_strip(video: &Path, out: &Path, frames: usize) -> Result<[u8; 3], String> {
    let cpath = CString::new(video.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let mut t = Thumb { ic: null_mut(), dec: null_mut(), enc: null_mut(), sws: null_mut(), frame: ff_frame(), rgb: ff_frame(), pkt: unsafe { ff::av_packet_alloc() } };
    let n = frames.max(1) as i32;
    unsafe {
        chk(ff::avformat_open_input(&mut t.ic, cpath.as_ptr(), null(), null_mut()), "open")?;
        chk(ff::avformat_find_stream_info(t.ic, null_mut()), "stream info")?;
        let duration = (*t.ic).duration.max(0) as f64 / ff::AV_TIME_BASE as f64;
        let mut codec: *const ff::AVCodec = null();
        let si = chk(ff::av_find_best_stream(t.ic, ff::AVMediaType::AVMEDIA_TYPE_VIDEO, -1, -1, &mut codec, 0), "no video stream")?;
        let st = *(*t.ic).streams.add(si as usize);
        let tb = (*st).time_base;
        t.dec = ff::avcodec_alloc_context3(codec);
        chk(ff::avcodec_parameters_to_context(t.dec, (*st).codecpar), "decoder params")?;
        chk(ff::avcodec_open2(t.dec, codec, null_mut()), "open decoder")?;
        let start = if (*st).start_time == ff::AV_NOPTS_VALUE { 0 } else { (*st).start_time };

        (*t.rgb).format = ff::AVPixelFormat::AV_PIX_FMT_RGB24 as i32;
        (*t.rgb).width = STRIP_W * n;
        (*t.rgb).height = STRIP_H;
        chk(ff::av_frame_get_buffer(t.rgb, 0), "frame buffer")?;
        let stride = (*t.rgb).linesize[0] as usize;
        std::ptr::write_bytes((*t.rgb).data[0], 0, stride * STRIP_H as usize);

        for i in 0..n {
            let want = duration * (i as f64 + 0.5) / n as f64;
            let ts = start + (want * tb.den as f64 / tb.num as f64) as i64;
            ff::av_seek_frame(t.ic, si, ts, ff::AVSEEK_FLAG_BACKWARD as i32);
            ff::avcodec_flush_buffers(t.dec);
            let mut got = false;
            'read: loop {
                let eof = ff::av_read_frame(t.ic, t.pkt) < 0;
                if eof {
                    ff::avcodec_send_packet(t.dec, null());
                } else {
                    if (*t.pkt).stream_index == si {
                        ff::avcodec_send_packet(t.dec, t.pkt);
                    }
                    ff::av_packet_unref(t.pkt);
                }
                while ff::avcodec_receive_frame(t.dec, t.frame) == 0 {
                    got = true;
                    let pts = (*t.frame).best_effort_timestamp;
                    if pts == ff::AV_NOPTS_VALUE || (pts - start) as f64 * tb.num as f64 / tb.den as f64 >= want - 0.05 {
                        break 'read;
                    }
                }
                if eof {
                    break;
                }
            }
            if !got {
                continue;
            }
            let f = &*t.frame;
            t.sws = ff::sws_getCachedContext(t.sws, f.width, f.height, std::mem::transmute::<i32, ff::AVPixelFormat>(f.format), STRIP_W, STRIP_H, ff::AVPixelFormat::AV_PIX_FMT_RGB24, ff::SwsFlags::SWS_BILINEAR as i32, null_mut(), null_mut(), null());
            if t.sws.is_null() {
                return Err("scaler setup failed".into());
            }
            let dst = [(*t.rgb).data[0].add(i as usize * STRIP_W as usize * 3), null_mut(), null_mut(), null_mut()];
            let dst_stride = [stride as i32, 0, 0, 0];
            ff::sws_scale(t.sws, f.data.as_ptr() as _, f.linesize.as_ptr(), 0, f.height, dst.as_ptr(), dst_stride.as_ptr());
        }
        let px = std::slice::from_raw_parts((*t.rgb).data[0], stride * STRIP_H as usize);
        let tint = tint_of(px, stride, (STRIP_W * n) as usize, STRIP_H as usize);
        write_png(&mut t, STRIP_W * n, STRIP_H, out)?;
        Ok(tint)
    }
}

/// Average RGB24 color weighted by saturation (max - min), plus a little so grey images still
/// get their own grey.
fn tint_of(px: &[u8], stride: usize, w: usize, h: usize) -> [u8; 3] {
    let mut sum = [0f64; 3];
    let mut total = 0f64;
    for y in (0..h).step_by(2) {
        for x in (0..w).step_by(2) {
            let p = &px[y * stride + x * 3..][..3];
            let (mx, mn) = (p.iter().max().unwrap(), p.iter().min().unwrap());
            let wgt = (mx - mn) as f64 + 4.0;
            for c in 0..3 {
                sum[c] += p[c] as f64 * wgt;
            }
            total += wgt;
        }
    }
    if total == 0.0 {
        return [0, 0, 0];
    }
    sum.map(|v| (v / total).round() as u8)
}

/// Encodes `t.rgb` (RGB24, `w`x`h`) as a PNG at `out`.
unsafe fn write_png(t: &mut Thumb, w: i32, h: i32, out: &Path) -> Result<(), String> {
    unsafe {
        let png = ff::avcodec_find_encoder(ff::AVCodecID::AV_CODEC_ID_PNG);
        t.enc = ff::avcodec_alloc_context3(png);
        (*t.enc).width = w;
        (*t.enc).height = h;
        (*t.enc).pix_fmt = ff::AVPixelFormat::AV_PIX_FMT_RGB24;
        (*t.enc).time_base = ff::AVRational { num: 1, den: 1 };
        chk(ff::avcodec_open2(t.enc, png, null_mut()), "open png encoder")?;
        chk(ff::avcodec_send_frame(t.enc, t.rgb), "encode png")?;
        chk(ff::avcodec_receive_packet(t.enc, t.pkt), "encode png")?;
        let data = std::slice::from_raw_parts((*t.pkt).data, (*t.pkt).size as usize);
        // Write then rename, so a half-written file is never picked up.
        let tmp = out.with_extension("tmp");
        std::fs::write(&tmp, data).and_then(|_| std::fs::rename(&tmp, out)).map_err(|e| e.to_string())
    }
}

/// Saves a BGRA image (rows `stride` bytes apart) as a full-size PNG; alpha is dropped,
/// since games often leave garbage in it.
pub fn bgra_png(width: u32, height: u32, stride: usize, pixels: &[u8], out: &Path) -> Result<(), String> {
    let (w, h) = (width as i32, height as i32);
    if pixels.len() < stride * height as usize {
        return Err("screenshot buffer too small".into());
    }
    let mut t = Thumb { ic: null_mut(), dec: null_mut(), enc: null_mut(), sws: null_mut(), frame: null_mut(), rgb: ff_frame(), pkt: unsafe { ff::av_packet_alloc() } };
    unsafe {
        t.sws = ff::sws_getContext(w, h, ff::AVPixelFormat::AV_PIX_FMT_BGRA, w, h, ff::AVPixelFormat::AV_PIX_FMT_RGB24, ff::SwsFlags::SWS_POINT as i32, null_mut(), null_mut(), null());
        if t.sws.is_null() {
            return Err("scaler setup failed".into());
        }
        (*t.rgb).format = ff::AVPixelFormat::AV_PIX_FMT_RGB24 as i32;
        (*t.rgb).width = w;
        (*t.rgb).height = h;
        chk(ff::av_frame_get_buffer(t.rgb, 0), "frame buffer")?;
        let src = [pixels.as_ptr(), null(), null(), null()];
        let src_stride = [stride as i32, 0, 0, 0];
        ff::sws_scale(t.sws, src.as_ptr(), src_stride.as_ptr(), 0, h, (*t.rgb).data.as_ptr(), (*t.rgb).linesize.as_ptr());
        write_png(&mut t, w, h, out)
    }
}

fn ff_frame() -> *mut ff::AVFrame {
    unsafe { ff::av_frame_alloc() }
}

fn chk(code: i32, what: &str) -> Result<i32, String> {
    if code < 0 { Err(format!("{what}: {}", av_err(code))) } else { Ok(code) }
}

/// Frees everything on every exit path.
struct Thumb {
    ic: *mut ff::AVFormatContext,
    dec: *mut ff::AVCodecContext,
    enc: *mut ff::AVCodecContext,
    sws: *mut ff::SwsContext,
    frame: *mut ff::AVFrame,
    rgb: *mut ff::AVFrame,
    pkt: *mut ff::AVPacket,
}

impl Drop for Thumb {
    fn drop(&mut self) {
        unsafe {
            ff::sws_freeContext(self.sws);
            ff::avcodec_free_context(&mut self.dec);
            ff::avcodec_free_context(&mut self.enc);
            ff::av_frame_free(&mut self.frame);
            ff::av_frame_free(&mut self.rgb);
            ff::av_packet_free(&mut self.pkt);
            if !self.ic.is_null() {
                ff::avformat_close_input(&mut self.ic);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn png_from_bgra() {
        let dir = std::env::temp_dir().join("uniclip-shot-test");
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("shot.png");
        // 4x2 image, rows padded to 20 bytes like a mapped GPU texture.
        let px: Vec<u8> = (0..40).map(|i| i as u8).collect();
        super::bgra_png(4, 2, 20, &px, &out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
        assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 4);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn thumbnail_of_test_video() {
        let dir = std::env::temp_dir().join("uniclip-thumb-test");
        let _ = std::fs::create_dir_all(&dir);
        let video = dir.join("in.mp4");
        // Needs ffmpeg.exe on PATH (tools/dev-tools.ps1 puts it there); skipped otherwise.
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=640x360:rate=30:duration=3", "-c:v", "mpeg4"])
            .arg(&video)
            .status();
        if !made.map(|s| s.success()).unwrap_or(false) {
            eprintln!("ffmpeg not found, skipping");
            return;
        }
        let png = dir.join("out.png");
        let secs = super::thumbnail(&video, &png).unwrap();
        assert!((secs - 3.0).abs() < 0.1, "duration {secs}");
        let bytes = std::fs::read(&png).unwrap();
        assert_eq!(&bytes[1..4], b"PNG");

        let strip = dir.join("strip.png");
        let tint = super::preview_strip(&video, &strip, 6).unwrap();
        let bytes = std::fs::read(&strip).unwrap();
        assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), 6 * super::STRIP_W as u32);
        assert!(tint.iter().any(|&c| c > 40), "testsrc is colorful, got {tint:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tint_prefers_saturated_pixels() {
        // Every other pixel is sampled: one grey, one red. The red wins.
        let px = [128, 128, 128, 0, 0, 0, 255, 0, 0, 0, 0, 0];
        let t = super::tint_of(&px, 12, 4, 1);
        assert!(t[0] > 200 && t[1] < 50, "{t:?}");
    }
}
