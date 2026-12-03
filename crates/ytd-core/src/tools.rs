//! Locating the external tools (`yt-dlp`, `ffmpeg`) the app relies on.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Platform specific file name of an executable (`yt-dlp` → `yt-dlp.exe` on Windows).
pub fn executable_name(base: &str) -> String {
    if cfg!(windows) {
        format!("{base}.exe")
    } else {
        base.to_string()
    }
}

/// Searches `preferred_dirs` first, then every directory of a `PATH`-style
/// variable, returning the first existing file named `executable_name(base)`.
pub fn find_tool(
    base: &str,
    preferred_dirs: &[PathBuf],
    path_var: Option<&OsStr>,
) -> Option<PathBuf> {
    let name = executable_name(base);
    let path_dirs = path_var
        .map(|p| std::env::split_paths(p).collect::<Vec<_>>())
        .unwrap_or_default();
    preferred_dirs
        .iter()
        .chain(path_dirs.iter())
        .map(|dir| dir.join(&name))
        .find(|candidate| candidate.is_file())
}

/// Download URL of the latest standalone yt-dlp build for this platform.
pub fn ytdlp_download_url() -> &'static str {
    if cfg!(windows) {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe"
    } else if cfg!(target_os = "macos") {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_macos"
    } else {
        "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp_linux"
    }
}

/// Download URL of a static ffmpeg build (zip) maintained by the yt-dlp project.
/// Only provided for Windows; other platforms should use the system package manager.
pub fn ffmpeg_download_url() -> Option<&'static str> {
    if cfg!(windows) {
        Some("https://github.com/yt-dlp/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip")
    } else {
        None
    }
}

/// If a zip entry is one of the ffmpeg executables we want to keep, returns its file name
/// (e.g. `ffmpeg-master-latest-win64-gpl/bin/ffmpeg.exe`).
pub fn is_wanted_ffmpeg_entry(entry: &str) -> Option<&'static str> {
    let file_name = Path::new(entry).file_name()?.to_str()?;
    let in_bin = Path::new(entry)
        .parent()
        .and_then(Path::file_name)
        .is_some_and(|p| p == "bin");
    if !in_bin {
        return None;
    }
    match file_name {
        "ffmpeg.exe" => Some("ffmpeg.exe"),
        "ffprobe.exe" => Some("ffprobe.exe"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_tool_in_preferred_dir_before_path() {
        let root = std::env::temp_dir().join(format!("ytd-core-tools-{}", std::process::id()));
        let preferred = root.join("preferred");
        let on_path = root.join("on_path");
        std::fs::create_dir_all(&preferred).unwrap();
        std::fs::create_dir_all(&on_path).unwrap();
        let name = executable_name("yt-dlp");
        std::fs::write(on_path.join(&name), b"").unwrap();

        let path_var = std::env::join_paths([&on_path]).unwrap();
        assert_eq!(
            find_tool("yt-dlp", std::slice::from_ref(&preferred), Some(&path_var)),
            Some(on_path.join(&name))
        );

        std::fs::write(preferred.join(&name), b"").unwrap();
        assert_eq!(
            find_tool("yt-dlp", std::slice::from_ref(&preferred), Some(&path_var)),
            Some(preferred.join(&name))
        );
        assert_eq!(
            find_tool("does-not-exist", &[preferred], Some(&path_var)),
            None
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn filters_ffmpeg_zip_entries() {
        assert_eq!(
            is_wanted_ffmpeg_entry("ffmpeg-x/bin/ffmpeg.exe"),
            Some("ffmpeg.exe")
        );
        assert_eq!(
            is_wanted_ffmpeg_entry("ffmpeg-x/bin/ffprobe.exe"),
            Some("ffprobe.exe")
        );
        assert_eq!(is_wanted_ffmpeg_entry("ffmpeg-x/bin/ffplay.exe"), None);
        assert_eq!(is_wanted_ffmpeg_entry("ffmpeg-x/doc/ffmpeg.exe"), None);
        assert_eq!(is_wanted_ffmpeg_entry("ffmpeg.exe"), None);
    }
}
