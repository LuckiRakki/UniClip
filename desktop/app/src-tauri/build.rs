//! Copies the FFmpeg DLLs UniClip links against into ffmpeg/. tauri.conf.json lists them as
//! resources, so tauri_build puts them next to the built exe and the installer ships them beside
//! uniclip.exe: UniClip runs from anywhere, not only with FFmpeg on PATH.

use std::path::{Path, PathBuf};

// Note: while UniClip runs, its DLLs in target/<profile> are locked. tauri_build copies resources
// every time this script runs, so it only reruns when something changed (unchanged DLLs aren't
// rewritten); when it does, stop UniClip first.

/// avformat needs avcodec and avutil; avcodec needs swresample; avfilter runs the editor. avdevice isn't used.
const LIBS: [&str; 6] = ["avcodec-", "avfilter-", "avformat-", "avutil-", "swresample-", "swscale-"];

fn main() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    let bin = PathBuf::from(std::env::var("FFMPEG_DIR").expect("FFMPEG_DIR not set: dot-source tools/dev-tools.ps1")).join("bin");
    let ship = Path::new("ffmpeg");
    std::fs::create_dir_all(ship).unwrap();
    for entry in std::fs::read_dir(&bin).expect("FFmpeg bin folder").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".dll") && LIBS.iter().any(|l| name.starts_with(l)) {
            let to = ship.join(&name);
            if std::fs::metadata(&to).map(|m| m.len()).ok() != entry.metadata().map(|m| m.len()).ok() {
                std::fs::copy(entry.path(), &to).unwrap_or_else(|e| panic!("copy {name}: {e}"));
            }
        }
    }
    tauri_build::build()
}
