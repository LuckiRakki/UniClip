//! Copies the FFmpeg DLLs UniClip links against into ffmpeg/. tauri.conf.json lists them as
//! resources, so tauri_build puts them next to the built exe and the installer ships them beside
//! uniclip.exe: UniClip runs from anywhere, not only with FFmpeg on PATH.

use std::path::{Path, PathBuf};

// Note: while UniClip runs, its DLLs in target/<profile> are locked, so stop it before building.

/// avformat needs avcodec and avutil; avcodec needs swresample. avfilter and avdevice aren't used.
const LIBS: [&str; 5] = ["avcodec-", "avformat-", "avutil-", "swresample-", "swscale-"];

fn main() {
    println!("cargo:rerun-if-env-changed=FFMPEG_DIR");
    let bin = PathBuf::from(std::env::var("FFMPEG_DIR").expect("FFMPEG_DIR not set: dot-source tools/dev-tools.ps1")).join("bin");
    let ship = Path::new("ffmpeg");
    std::fs::create_dir_all(ship).unwrap();
    for entry in std::fs::read_dir(&bin).expect("FFmpeg bin folder").flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".dll") && LIBS.iter().any(|l| name.starts_with(l)) {
            std::fs::copy(entry.path(), ship.join(&name)).unwrap_or_else(|e| panic!("copy {name}: {e}"));
        }
    }
    tauri_build::build()
}
