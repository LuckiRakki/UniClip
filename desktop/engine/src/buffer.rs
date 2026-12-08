// SPDX-License-Identifier: GPL-3.0-only
//! Replay buffer. The encoder thread groups packets into ~2 s segments (one GOP each, starting
//! at a keyframe) and hands them to this thread, which keeps them in RAM or on disk. Saving a clip
//! joins the newest segments into an MP4 without re-encoding, the same way in both modes.

use std::collections::VecDeque;
use std::ffi::CString;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::mpsc::Receiver;
use std::time::Instant;

use ffmpeg_sys_next as ff;

pub const SEGMENT_SECS: u32 = 2;

pub struct Pkt {
    pub pts: i64,
    pub dts: i64,
    pub key: bool,
    pub data: Vec<u8>,
}

/// One GOP: starts with a keyframe and decodes on its own.
pub struct Segment {
    pub packets: Vec<Pkt>,
}

impl Segment {
    fn bytes(&self) -> usize {
        self.packets.iter().map(|p| p.data.len()).sum()
    }
}

#[derive(Clone)]
pub struct StreamInfo {
    pub codec_id: ff::AVCodecID,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub extradata: Vec<u8>,
}

pub enum Msg {
    Segment(Segment),
    /// Save the last `clip_secs` to an MP4.
    Save,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Disk,
    Ram,
}

enum Held {
    Ram(Segment),
    Disk { path: PathBuf, bytes: usize },
}

pub struct Buffer {
    pub mode: Mode,
    pub clip_secs: u32,
    pub seg_dir: PathBuf,
    pub out_dir: PathBuf,
    /// File name prefix, e.g. "Fortnite" gives "Fortnite - 2026-12-08 15-30-12.mp4".
    pub name: String,
    pub info: StreamInfo,
    pub on_event: crate::OnEvent,
}

impl Buffer {
    pub fn run(self, rx: Receiver<Msg>, dropped: &std::sync::atomic::AtomicU64) {
        let _ = fs::remove_dir_all(&self.seg_dir);
        fs::create_dir_all(&self.seg_dir).expect("segment dir");
        fs::create_dir_all(&self.out_dir).expect("clips dir");

        // Held segments with their frame count, oldest first.
        let mut held: VecDeque<(Held, usize)> = VecDeque::new();
        let mut held_frames = 0usize;
        let keep_frames = (self.clip_secs * self.info.fps) as usize;
        let (mut seq, mut written) = (0u64, 0u64);
        let mut last_stats = Instant::now();

        for msg in rx {
            match msg {
                Msg::Segment(seg) => {
                    let frames = seg.packets.len();
                    let item = match self.mode {
                        Mode::Ram => Held::Ram(seg),
                        Mode::Disk => {
                            let path = self.seg_dir.join(format!("{seq:08}.seg"));
                            seq += 1;
                            let bytes = seg.bytes();
                            if let Err(e) = write_segment(&path, &seg) {
                                eprintln!("segment write failed, buffer has a gap: {e}");
                                (self.on_event)(crate::Event::DriveBehind);
                                continue;
                            }
                            written += bytes as u64;
                            Held::Disk { path, bytes }
                        }
                    };
                    held.push_back((item, frames));
                    held_frames += frames;
                    // Keep just enough whole segments to cover the clip length.
                    while held.len() > 1 && held_frames - held[0].1 >= keep_frames {
                        let (old, f) = held.pop_front().unwrap();
                        held_frames -= f;
                        if let Held::Disk { path, .. } = old {
                            let _ = fs::remove_file(path);
                        }
                    }
                }
                Msg::Save => {
                    let t = Instant::now();
                    let path = self.out_dir.join(format!("{} - {}.mp4", self.name, timestamp()));
                    match self.save(&held, &path) {
                        Ok(()) => {
                            println!("clip saved: {} ({:.0} ms)", path.display(), t.elapsed().as_secs_f64() * 1000.0);
                            (self.on_event)(crate::Event::Saved(path));
                        }
                        Err(e) => {
                            let _ = fs::remove_file(&path);
                            (self.on_event)(crate::Event::SaveFailed(e));
                        }
                    }
                }
            }
            if last_stats.elapsed().as_secs() >= 10 {
                last_stats = Instant::now();
                let bytes: usize = held.iter().map(|(h, _)| match h { Held::Ram(s) => s.bytes(), Held::Disk { bytes, .. } => *bytes }).sum();
                println!(
                    "[{:?}] holding {:.1} s in {} segments, {:.1} MB; disk written {:.0} MB; dropped segments {}",
                    self.mode,
                    held_frames as f64 / self.info.fps as f64,
                    held.len(),
                    bytes as f64 / 1e6,
                    written as f64 / 1e6,
                    dropped.load(std::sync::atomic::Ordering::Relaxed)
                );
            }
        }
        let _ = fs::remove_dir_all(&self.seg_dir);
    }

    fn save(&self, held: &VecDeque<(Held, usize)>, path: &Path) -> Result<(), String> {
        // Newest segments covering clip_secs (the oldest one may add up to 2 s extra).
        let mut frames = 0;
        let mut start = held.len();
        while start > 0 && frames < (self.clip_secs * self.info.fps) as usize {
            start -= 1;
            frames += held[start].1;
        }
        let mut mux = Mp4::create(path, &self.info)?;
        for (h, _) in held.iter().skip(start) {
            match h {
                Held::Ram(seg) => mux.write(seg)?,
                Held::Disk { path, .. } => mux.write(&read_segment(path).map_err(|e| e.to_string())?)?,
            }
        }
        mux.finish()
    }
}

// Segment file: per packet [key u8][pts i64][dts i64][len u32][data].
fn write_segment(path: &Path, seg: &Segment) -> std::io::Result<()> {
    let mut w = BufWriter::new(File::create(path)?);
    for p in &seg.packets {
        w.write_all(&[p.key as u8])?;
        w.write_all(&p.pts.to_le_bytes())?;
        w.write_all(&p.dts.to_le_bytes())?;
        w.write_all(&(p.data.len() as u32).to_le_bytes())?;
        w.write_all(&p.data)?;
    }
    w.flush()
}

fn read_segment(path: &Path) -> std::io::Result<Segment> {
    let mut r = BufReader::new(File::open(path)?);
    let mut packets = Vec::new();
    let mut key = [0u8; 1];
    while r.read(&mut key)? == 1 {
        let (mut a, mut b, mut l) = ([0u8; 8], [0u8; 8], [0u8; 4]);
        r.read_exact(&mut a)?;
        r.read_exact(&mut b)?;
        r.read_exact(&mut l)?;
        let mut data = vec![0u8; u32::from_le_bytes(l) as usize];
        r.read_exact(&mut data)?;
        packets.push(Pkt { key: key[0] != 0, pts: i64::from_le_bytes(a), dts: i64::from_le_bytes(b), data });
    }
    Ok(Segment { packets })
}

fn timestamp() -> String {
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// Minimal libavformat MP4 writer for already-encoded packets.
struct Mp4 {
    oc: *mut ff::AVFormatContext,
    src_tb: ff::AVRational,
    base: Option<i64>,
}

impl Mp4 {
    fn create(path: &Path, info: &StreamInfo) -> Result<Self, String> {
        let cpath = CString::new(path.to_string_lossy().as_bytes()).unwrap();
        unsafe {
            let mut oc = null_mut();
            let r = ff::avformat_alloc_output_context2(&mut oc, null_mut(), null_mut(), cpath.as_ptr());
            if r < 0 {
                return Err(format!("mp4 alloc: {}", crate::encode::av_err(r)));
            }
            let st = ff::avformat_new_stream(oc, null_mut());
            let par = &mut *(*st).codecpar;
            par.codec_type = ff::AVMediaType::AVMEDIA_TYPE_VIDEO;
            par.codec_id = info.codec_id;
            par.width = info.width as i32;
            par.height = info.height as i32;
            let n = info.extradata.len();
            par.extradata = ff::av_mallocz(n + ff::AV_INPUT_BUFFER_PADDING_SIZE as usize) as *mut u8;
            std::ptr::copy_nonoverlapping(info.extradata.as_ptr(), par.extradata, n);
            par.extradata_size = n as i32;
            let src_tb = ff::AVRational { num: 1, den: info.fps as i32 };
            (*st).time_base = src_tb;
            (*st).avg_frame_rate = ff::AVRational { num: info.fps as i32, den: 1 };
            let mut me = Self { oc, src_tb, base: None };
            let r = ff::avio_open(&mut (*oc).pb, cpath.as_ptr(), ff::AVIO_FLAG_WRITE as i32);
            if r < 0 {
                return Err(format!("open {}: {}", path.display(), crate::encode::av_err(r)));
            }
            let r = ff::avformat_write_header(oc, null_mut());
            if r < 0 {
                me.finish_inner(false);
                return Err(format!("mp4 header: {}", crate::encode::av_err(r)));
            }
            Ok(me)
        }
    }

    fn write(&mut self, seg: &Segment) -> Result<(), String> {
        unsafe {
            let st = *(*self.oc).streams;
            for p in &seg.packets {
                let base = *self.base.get_or_insert(p.dts.min(p.pts));
                let mut pkt = ff::av_packet_alloc();
                ff::av_new_packet(pkt, p.data.len() as i32);
                std::ptr::copy_nonoverlapping(p.data.as_ptr(), (*pkt).data, p.data.len());
                (*pkt).pts = p.pts - base;
                (*pkt).dts = p.dts - base;
                (*pkt).duration = 1;
                (*pkt).flags = if p.key { ff::AV_PKT_FLAG_KEY as i32 } else { 0 };
                (*pkt).stream_index = 0;
                ff::av_packet_rescale_ts(pkt, self.src_tb, (*st).time_base);
                let r = ff::av_interleaved_write_frame(self.oc, pkt);
                ff::av_packet_free(&mut pkt);
                if r < 0 {
                    return Err(format!("mp4 write: {}", crate::encode::av_err(r)));
                }
            }
        }
        Ok(())
    }

    fn finish(mut self) -> Result<(), String> {
        let r = self.finish_inner(true);
        if r < 0 { Err(format!("mp4 trailer: {}", crate::encode::av_err(r))) } else { Ok(()) }
    }

    fn finish_inner(&mut self, trailer: bool) -> i32 {
        unsafe {
            let r = if trailer { ff::av_write_trailer(self.oc) } else { 0 };
            ff::avio_closep(&mut (*self.oc).pb);
            ff::avformat_free_context(self.oc);
            self.oc = null_mut();
            r
        }
    }
}

impl Drop for Mp4 {
    fn drop(&mut self) {
        if !self.oc.is_null() {
            self.finish_inner(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_file_round_trips() {
        let path = std::env::temp_dir().join("uniclip-seg-test.seg");
        let seg = Segment {
            packets: vec![
                Pkt { key: true, pts: 0, dts: -1, data: vec![1, 2, 3] },
                Pkt { key: false, pts: 1, dts: 0, data: vec![] },
            ],
        };
        write_segment(&path, &seg).unwrap();
        let back = read_segment(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(back.packets.len(), 2);
        assert!(back.packets[0].key && !back.packets[1].key);
        assert_eq!((back.packets[0].dts, back.packets[1].pts), (-1, 1));
        assert_eq!(back.packets[0].data, vec![1, 2, 3]);
    }
}
