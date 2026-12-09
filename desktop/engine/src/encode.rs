// SPDX-License-Identifier: GPL-3.0-only
//! GPU encode through linked-in FFmpeg (h264_amf / h264_nvenc). Frames stay D3D11 textures
//! from capture to encoder; the encoder does the BGRA -> NV12 conversion on the GPU.

use std::ffi::{CString, c_void};
use std::ptr::null_mut;

use ffmpeg_sys_next as ff;
use windows::Win32::Graphics::Direct3D11::*;
use windows::core::Interface;

use crate::buffer::{Pkt, Track, TrackKind};

pub fn av_err(code: i32) -> String {
    let mut buf = [0i8; 128];
    unsafe { ff::av_strerror(code, buf.as_mut_ptr(), buf.len()) };
    let msg = unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy();
    format!("{msg} ({code})")
}

fn check(code: i32, what: &str) -> Result<i32, String> {
    if code < 0 { Err(format!("{what}: {}", av_err(code))) } else { Ok(code) }
}

pub struct Encoder {
    ctx: *mut ff::AVCodecContext,
    frames_ref: *mut ff::AVBufferRef,
    device_ref: *mut ff::AVBufferRef,
    pkt: *mut ff::AVPacket,
    d3d: ID3D11DeviceContext,
    width: u32,
    height: u32,
    fps: u32,
    last_pts: i64,
    next_key: i64,
    gop: i64,
    /// Set when the output size differs from the capture: scales on the GPU before encoding.
    scaler: Option<Scaler>,
}

/// GPU scaling with the D3D11 video processor (the fixed-function unit video players use).
struct Scaler {
    video: ID3D11VideoContext,
    processor: ID3D11VideoProcessor,
    input: ID3D11VideoProcessorInputView,
    output: ID3D11VideoProcessorOutputView,
    scaled: ID3D11Texture2D,
}

impl Scaler {
    /// `src` is the texture every frame arrives in (the engine's own copy); it must stay the same.
    fn new(device: &ID3D11Device, d3d: &ID3D11DeviceContext, src: &ID3D11Texture2D, width: u32, height: u32, fps: u32) -> windows::core::Result<Self> {
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_RATIONAL, DXGI_SAMPLE_DESC};
        unsafe {
            let mut sd = D3D11_TEXTURE2D_DESC::default();
            src.GetDesc(&mut sd);
            let vdev: ID3D11VideoDevice = device.cast()?;
            let rate = DXGI_RATIONAL { Numerator: fps, Denominator: 1 };
            let content = D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                InputFrameRate: rate,
                InputWidth: sd.Width,
                InputHeight: sd.Height,
                OutputFrameRate: rate,
                OutputWidth: width,
                OutputHeight: height,
                Usage: D3D11_VIDEO_USAGE_PLAYBACK_NORMAL,
            };
            let en = vdev.CreateVideoProcessorEnumerator(&content)?;
            let processor = vdev.CreateVideoProcessor(&en, 0)?;
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                ..Default::default()
            };
            let mut scaled = None;
            device.CreateTexture2D(&desc, None, Some(&mut scaled))?;
            let scaled = scaled.unwrap();
            let iv = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC { FourCC: 0, ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPIV { MipSlice: 0, ArraySlice: 0 } } };
            let mut input = None;
            vdev.CreateVideoProcessorInputView(src, &en, &iv, Some(&mut input))?;
            let ov = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC { ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D, Anonymous: D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_VPOV { MipSlice: 0 } } };
            let mut output = None;
            vdev.CreateVideoProcessorOutputView(&scaled, &en, &ov, Some(&mut output))?;
            Ok(Self { video: d3d.cast()?, processor, input: input.unwrap(), output: output.unwrap(), scaled })
        }
    }

    fn scale(&self) -> windows::core::Result<()> {
        let stream = D3D11_VIDEO_PROCESSOR_STREAM { Enable: true.into(), pInputSurface: std::mem::ManuallyDrop::new(Some(self.input.clone())), ..Default::default() };
        let streams = [stream];
        let r = unsafe { self.video.VideoProcessorBlt(&self.processor, &self.output, 0, &streams) };
        let [mut stream] = streams;
        unsafe { std::mem::ManuallyDrop::drop(&mut stream.pInputSurface) };
        r
    }
}

/// Output size for a capture of `w`x`h` limited to `max_height` lines (0 = no limit): keeps the
/// aspect ratio, never upscales, even dimensions.
pub fn output_size(w: u32, h: u32, max_height: u32) -> (u32, u32) {
    if max_height == 0 || h <= max_height {
        return (w & !1, h & !1);
    }
    let ow = (w as u64 * max_height as u64 / h as u64) as u32;
    (ow & !1, max_height & !1)
}

// The raw FFmpeg pointers are only ever used from the capture thread that owns the Encoder.
unsafe impl Send for Encoder {}

impl Encoder {
    /// Encodes frames of `src` at `max_height` lines or less (0 = the capture's own size).
    pub fn new(device: &ID3D11Device, d3d: &ID3D11DeviceContext, src: &ID3D11Texture2D, max_height: u32, fps: u32, bitrate: i64, name: &str) -> Result<Self, String> {
        let mut sd = D3D11_TEXTURE2D_DESC::default();
        unsafe { src.GetDesc(&mut sd) };
        // Most encoders want even dimensions.
        let (width, height) = output_size(sd.Width, sd.Height, max_height);
        let scaler = if height < sd.Height & !1 { Some(Scaler::new(device, d3d, src, width, height, fps).map_err(|e| format!("scaler: {e}"))?) } else { None };
        unsafe {
            let device_ref = ff::av_hwdevice_ctx_alloc(ff::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA);
            if device_ref.is_null() {
                return Err("av_hwdevice_ctx_alloc failed".into());
            }
            let hw = (*device_ref).data as *mut ff::AVHWDeviceContext;
            let d3dctx = (*hw).hwctx as *mut ff::AVD3D11VADeviceContext;
            // FFmpeg releases this reference when the device context is freed.
            (*d3dctx).device = device.clone().into_raw() as _;
            check(ff::av_hwdevice_ctx_init(device_ref), "hwdevice init")?;

            let frames_ref = ff::av_hwframe_ctx_alloc(device_ref);
            let frames = (*frames_ref).data as *mut ff::AVHWFramesContext;
            (*frames).format = ff::AVPixelFormat::AV_PIX_FMT_D3D11;
            (*frames).sw_format = ff::AVPixelFormat::AV_PIX_FMT_BGRA;
            (*frames).width = width as i32;
            (*frames).height = height as i32;
            // 0 = one texture per frame instead of a texture array (AMF copies array slices).
            (*frames).initial_pool_size = 0;
            let fctx = (*frames).hwctx as *mut ff::AVD3D11VAFramesContext;
            (*fctx).BindFlags = (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32;
            check(ff::av_hwframe_ctx_init(frames_ref), "hwframes init")?;

            let cname = CString::new(name).unwrap();
            let codec = ff::avcodec_find_encoder_by_name(cname.as_ptr());
            if codec.is_null() {
                return Err(format!("encoder {name} not in this FFmpeg build"));
            }
            let ctx = ff::avcodec_alloc_context3(codec);
            (*ctx).width = width as i32;
            (*ctx).height = height as i32;
            (*ctx).pix_fmt = ff::AVPixelFormat::AV_PIX_FMT_D3D11;
            (*ctx).sw_pix_fmt = ff::AVPixelFormat::AV_PIX_FMT_BGRA;
            (*ctx).time_base = ff::AVRational { num: 1, den: fps as i32 };
            (*ctx).framerate = ff::AVRational { num: fps as i32, den: 1 };
            (*ctx).gop_size = (fps * crate::buffer::SEGMENT_SECS) as i32;
            (*ctx).max_b_frames = 0;
            (*ctx).bit_rate = bitrate;
            (*ctx).rc_max_rate = bitrate;
            (*ctx).rc_buffer_size = bitrate as i32;
            (*ctx).color_primaries = ff::AVColorPrimaries::AVCOL_PRI_BT709;
            (*ctx).color_trc = ff::AVColorTransferCharacteristic::AVCOL_TRC_BT709;
            (*ctx).colorspace = ff::AVColorSpace::AVCOL_SPC_BT709;
            (*ctx).color_range = ff::AVColorRange::AVCOL_RANGE_MPEG;
            (*ctx).flags |= ff::AV_CODEC_FLAG_GLOBAL_HEADER as i32;
            (*ctx).hw_frames_ctx = ff::av_buffer_ref(frames_ref);
            // Fast presets (roadmap 1b). forced_idr makes our forced I frames real keyframes.
            let opts: &[(&str, &str)] = if name.contains("amf") {
                &[("quality", "speed"), ("usage", "lowlatency"), ("rc", "cbr"), ("forced_idr", "1")]
            } else {
                &[("preset", "p2"), ("tune", "ll"), ("rc", "cbr"), ("forced_idr", "1")]
            };
            for &(k, v) in opts {
                let (k, v) = (CString::new(k).unwrap(), CString::new(v).unwrap());
                ff::av_opt_set((*ctx).priv_data, k.as_ptr(), v.as_ptr(), 0);
            }
            check(ff::avcodec_open2(ctx, codec, null_mut()), &format!("opening {name} at {width}x{height}"))?;

            Ok(Self { ctx, frames_ref, device_ref, pkt: ff::av_packet_alloc(), d3d: d3d.clone(), width, height, fps, last_pts: -1, next_key: 0, gop: (*ctx).gop_size as i64, scaler })
        }
    }

    pub fn track(&self) -> Track {
        unsafe {
            let c = &*self.ctx;
            Track {
                name: "Video",
                codec_id: c.codec_id,
                kind: TrackKind::Video { width: self.width, height: self.height, fps: self.fps },
                time_base: c.time_base,
                extradata: std::slice::from_raw_parts(c.extradata, c.extradata_size.max(0) as usize).to_vec(),
                bit_rate: c.bit_rate,
            }
        }
    }

    /// Copy `src` into a pooled encoder texture (GPU to GPU) and encode it.
    /// `pts` is in frames since the engine started (wall clock); bumped by one if it would repeat.
    pub fn encode(&mut self, src: &ID3D11Texture2D, pts: i64, force_key: bool, out: &mut impl FnMut(Pkt)) -> Result<(), String> {
        let pts = pts.max(self.last_pts + 1);
        self.last_pts = pts;
        unsafe {
            let frame = ff::av_frame_alloc();
            let r = (|| {
                check(ff::av_hwframe_get_buffer(self.frames_ref, frame, 0), "hwframe_get_buffer")?;
                let dst_raw = (*frame).data[0] as *mut c_void;
                let index = (*frame).data[1] as usize as u32;
                let dst = ID3D11Resource::from_raw_borrowed(&dst_raw).ok_or("null encoder texture")?;
                let src = match &self.scaler {
                    Some(sc) => {
                        sc.scale().map_err(|e| format!("scale: {e}"))?;
                        &sc.scaled
                    }
                    None => src,
                };
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                src.GetDesc(&mut desc);
                // shortcut: a resized window is cropped/padded to the start size, re-create the encoder in Phase 1.
                let bx = D3D11_BOX { left: 0, top: 0, front: 0, right: desc.Width.min(self.width), bottom: desc.Height.min(self.height), back: 1 };
                self.d3d.CopySubresourceRegion(dst, index, 0, 0, 0, src, 0, Some(&bx));

                (*frame).pts = pts;
                // Some encoders (AMF with D3D11 input) ignore gop_size, so we force every segment start.
                if force_key || pts >= self.next_key {
                    (*frame).pict_type = ff::AVPictureType::AV_PICTURE_TYPE_I;
                    self.next_key = pts + self.gop;
                }
                check(ff::avcodec_send_frame(self.ctx, frame), "send_frame")?;
                self.drain(out)
            })();
            let mut frame = frame;
            ff::av_frame_free(&mut frame);
            r
        }
    }

    fn drain(&mut self, out: &mut impl FnMut(Pkt)) -> Result<(), String> {
        unsafe {
            loop {
                let r = ff::avcodec_receive_packet(self.ctx, self.pkt);
                if r == ff::AVERROR(ff::EAGAIN) || r == ff::AVERROR_EOF {
                    return Ok(());
                }
                check(r, "receive_packet")?;
                let p = &*self.pkt;
                out(Pkt {
                    stream: 0,
                    pts: p.pts,
                    dts: p.dts,
                    key: p.flags & ff::AV_PKT_FLAG_KEY as i32 != 0,
                    data: std::slice::from_raw_parts(p.data, p.size as usize).to_vec(),
                });
                ff::av_packet_unref(self.pkt);
            }
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        unsafe {
            ff::av_packet_free(&mut self.pkt);
            ff::avcodec_free_context(&mut self.ctx);
            ff::av_buffer_unref(&mut self.frames_ref);
            ff::av_buffer_unref(&mut self.device_ref);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn output_sizes() {
        use super::output_size;
        assert_eq!(output_size(2560, 1440, 0), (2560, 1440));
        assert_eq!(output_size(2560, 1440, 1080), (1920, 1080));
        assert_eq!(output_size(1920, 1080, 1440), (1920, 1080)); // never upscales
        assert_eq!(output_size(3440, 1440, 720), (1720, 720));
        assert_eq!(output_size(787, 493, 0), (786, 492));
    }

    /// Scales a 1280x720 texture to 360 lines on this PC's GPU and encodes a few frames.
    #[test]
    fn scales_before_encoding() {
        use super::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
        let (device, d3d) = crate::capture::create_device().unwrap();
        let desc = D3D11_TEXTURE2D_DESC {
            Width: 1280,
            Height: 720,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
            ..Default::default()
        };
        let mut src = None;
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut src)) }.unwrap();
        let src = src.unwrap();
        let encoder = ["h264_amf", "h264_nvenc", "h264_qsv"].into_iter().find_map(|n| Encoder::new(&device, &d3d, &src, 360, 30, 2_000_000, n).ok());
        let Some(mut enc) = encoder else { return eprintln!("no hardware encoder here; skipped") };
        assert!(matches!(enc.track().kind, TrackKind::Video { width: 640, height: 360, .. }));
        let mut packets = 0;
        for pts in 0..10 {
            enc.encode(&src, pts, pts == 0, &mut |_| packets += 1).unwrap();
        }
        assert!(packets > 0);
    }
}
