use std::path::Path;

use crate::{DownloadRequest, OutputFormat, Result};

pub const FPS_MARKER: &str = "ytd-preview-fps";

/// Reuse normal download validation/progress, but insist on browser-playable codecs
/// and never fall back to a full-resolution download for a preview.
pub fn preview_args(
    url: String,
    cookies_from_browser: Option<String>,
    output_dir: &Path,
    ffmpeg_dir: &Path,
) -> Result<Vec<String>> {
    let request = DownloadRequest {
        url,
        output_dir: output_dir.to_path_buf(),
        file_name: None,
        format: OutputFormat::Mp4,
        max_height: Some(480),
        audio_bitrate: None,
        section: None,
        precise_cuts: false,
        cookies_from_browser,
    };
    let mut args = request.to_args(Some(ffmpeg_dir))?;
    let selector = args.iter().position(|arg| arg == "-f").unwrap() + 1;
    args[selector] =
        "bv[height<=480][vcodec^=avc1]+ba[acodec^=mp4a]/b[height<=480][vcodec^=avc1][acodec^=mp4a]"
            .into();
    args.insert(0, "--ignore-config".into());
    args.splice(
        1..1,
        ["--print".into(), format!("after_move:{FPS_MARKER} %(fps)j")],
    );
    Ok(args)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_merges_compatible_audio_and_video_with_a_strict_size_limit() {
        let args = preview_args(
            "https://www.youtube.com/watch?v=example".into(),
            Some("edge".into()),
            Path::new("preview-cache"),
            Path::new("tools"),
        )
        .unwrap();
        let value = |flag| &args[args.iter().position(|arg| arg == flag).unwrap() + 1];
        let selector = value("-f");
        assert!(selector.contains("+ba[acodec^=mp4a]"));
        assert!(selector.split('/').all(|part| part.contains("height<=480")));
        assert!(selector
            .split('/')
            .all(|part| part.contains("vcodec^=avc1")));
        assert_eq!(value("--merge-output-format"), "mp4");
        assert_eq!(value("--cookies-from-browser"), "edge");
        assert_eq!(value("--ffmpeg-location"), "tools");
        assert_eq!(value("-P"), "preview-cache");
        assert!(!args.iter().any(|arg| arg == "--download-sections"));
    }

    #[test]
    fn rejects_invalid_preview_input() {
        for (url, browser) in [
            ("file:///private", None),
            ("https://www.youtube.com/watch?v=example", Some("invalid")),
        ] {
            assert!(preview_args(
                url.into(),
                browser.map(str::to_owned),
                Path::new("preview-cache"),
                Path::new("tools"),
            )
            .is_err());
        }
    }
}
