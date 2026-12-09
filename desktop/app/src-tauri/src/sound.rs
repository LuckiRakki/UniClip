// SPDX-License-Identifier: GPL-3.0-only
//! Short cues made in code so there's no audio file to ship: clip saved, mic muted and unmuted.

use std::sync::OnceLock;

use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows::core::PCWSTR;

const RATE: u32 = 44_100;

/// 16-bit mono WAV of `notes` (Hz, seconds), each with a quick fade so it doesn't click.
fn chime(notes: &[(f32, f32)]) -> Vec<u8> {
    let note = |hz: f32, secs: f32| {
        let n = (RATE as f32 * secs) as usize;
        (0..n).map(move |i| {
            let t = i as f32 / RATE as f32;
            let env = (1.0 - i as f32 / n as f32).powi(2) * (i as f32 / 200.0).min(1.0);
            ((t * hz * std::f32::consts::TAU).sin() * env * 0.25 * i16::MAX as f32) as i16
        })
    };
    let pcm: Vec<i16> = notes.iter().flat_map(|&(hz, secs)| note(hz, secs)).collect();
    let data_len = (pcm.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend(b"RIFF");
    w.extend((36 + data_len).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes()); // PCM
    w.extend(1u16.to_le_bytes()); // mono
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(data_len.to_le_bytes());
    for s in pcm {
        w.extend(s.to_le_bytes());
    }
    w
}

fn play(wav: &'static [u8]) {
    unsafe {
        let _ = PlaySoundW(PCWSTR(wav.as_ptr() as *const u16), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
    }
}

// Async playback reads the buffer after play returns, so each WAV lives forever.
pub fn play_saved() {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    play(WAV.get_or_init(|| chime(&[(660.0, 0.09), (990.0, 0.14)])));
}

/// Falling notes for muted, rising for unmuted.
pub fn play_mic(muted: bool) {
    static MUTE: OnceLock<Vec<u8>> = OnceLock::new();
    static UNMUTE: OnceLock<Vec<u8>> = OnceLock::new();
    if muted {
        play(MUTE.get_or_init(|| chime(&[(587.0, 0.08), (392.0, 0.12)])));
    } else {
        play(UNMUTE.get_or_init(|| chime(&[(392.0, 0.08), (587.0, 0.12)])));
    }
}

/// One short high tick for a marker.
pub fn play_marker() {
    static WAV: OnceLock<Vec<u8>> = OnceLock::new();
    play(WAV.get_or_init(|| chime(&[(1320.0, 0.07)])));
}

/// Two low notes to start a recording, one to stop it.
pub fn play_record(on: bool) {
    static START: OnceLock<Vec<u8>> = OnceLock::new();
    static STOP: OnceLock<Vec<u8>> = OnceLock::new();
    if on {
        play(START.get_or_init(|| chime(&[(440.0, 0.08), (440.0, 0.12)])));
    } else {
        play(STOP.get_or_init(|| chime(&[(330.0, 0.16)])));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn chime_is_a_valid_wav() {
        let w = super::chime(&[(660.0, 0.09), (990.0, 0.14)]);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(w[4..8].try_into().unwrap()) as usize, w.len() - 8);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()) as usize, w.len() - 44);
    }
}
