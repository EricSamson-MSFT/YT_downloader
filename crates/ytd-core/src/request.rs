//! Translation of a user download request into `yt-dlp` command-line arguments.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::format::OutputFormat;
use crate::{timecode, Error, Result};

/// Marker printed by yt-dlp for every progress update (see [`crate::progress`]).
pub const PROGRESS_MARKER: &str = "ytd-progress";
/// Marker printed by yt-dlp once the final file has been written.
pub const FILE_MARKER: &str = "ytd-file";

/// Browsers yt-dlp can read cookies from (helps with age-gated / rate-limited content).
pub const SUPPORTED_BROWSERS: [&str; 9] = [
    "brave", "chrome", "chromium", "edge", "firefox", "opera", "safari", "vivaldi", "whale",
];

/// A time range of the video to download, in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub start: f64,
    pub end: f64,
}

impl Section {
    pub fn validate(&self) -> Result<()> {
        if !self.start.is_finite() || !self.end.is_finite() {
            return Err(Error::InvalidSection("times must be finite numbers".into()));
        }
        if self.start < 0.0 {
            return Err(Error::InvalidSection("start must not be negative".into()));
        }
        if self.end <= self.start {
            return Err(Error::InvalidSection("end must be after start".into()));
        }
        Ok(())
    }

    /// Value for yt-dlp's `--download-sections`.
    pub fn to_arg(&self) -> String {
        format!("*{:.3}-{:.3}", self.start, self.end)
    }

    /// Human readable suffix used in the output file name.
    pub fn file_suffix(&self) -> String {
        format!(
            " ({}-{})",
            timecode::format_for_filename(self.start),
            timecode::format_for_filename(self.end)
        )
    }
}

/// Everything the UI sends to start a download.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRequest {
    pub url: String,
    pub output_dir: PathBuf,
    /// Optional filename stem; the selected format supplies the extension.
    #[serde(default)]
    pub file_name: Option<String>,
    pub format: OutputFormat,
    /// Maximum video height (e.g. 1080). `None` = best available.
    #[serde(default)]
    pub max_height: Option<u32>,
    /// Target bitrate in kbit/s for lossy audio. `None` = best quality.
    #[serde(default)]
    pub audio_bitrate: Option<u32>,
    /// Only download this part of the video.
    #[serde(default)]
    pub section: Option<Section>,
    /// Re-encode around the cut points for frame-accurate sections (slower).
    #[serde(default)]
    pub precise_cuts: bool,
    /// Browser to borrow cookies from, to get past sign-in / bot checks.
    #[serde(default)]
    pub cookies_from_browser: Option<String>,
}

/// Returns an error unless `url` looks like an http(s) URL.
pub fn validate_url(url: &str) -> Result<()> {
    let lower = url.trim().to_ascii_lowercase();
    let has_scheme = lower.starts_with("https://") || lower.starts_with("http://");
    if !has_scheme || url.trim().chars().any(char::is_whitespace) || url.trim().len() < 12 {
        return Err(Error::InvalidUrl(url.to_string()));
    }
    Ok(())
}

impl DownloadRequest {
    /// Builds the argument list for `yt-dlp` (excluding the program itself).
    pub fn to_args(&self, ffmpeg_location: Option<&Path>) -> Result<Vec<String>> {
        validate_url(&self.url)?;
        if let Some(name) = &self.file_name {
            let device = name
                .split('.')
                .next()
                .unwrap_or("")
                .trim_end()
                .to_ascii_uppercase();
            let reserved = matches!(
                device.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) || ["COM", "LPT"].iter().any(|prefix| {
                device.strip_prefix(prefix).is_some_and(|n| {
                    matches!(
                        n,
                        "1" | "2"
                            | "3"
                            | "4"
                            | "5"
                            | "6"
                            | "7"
                            | "8"
                            | "9"
                            | "\u{b9}"
                            | "\u{b2}"
                            | "\u{b3}"
                    )
                })
            });
            if name.trim().is_empty()
                || name != name.trim()
                || name.ends_with('.')
                || name.encode_utf16().count() > 150
                || name
                    .chars()
                    .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
                || reserved
            {
                return Err(Error::InvalidOption(
                    "Use a filename of 1-150 characters without path separators, Windows reserved names, or <>:\"/\\|?*; do not end it with a dot or space.".into(),
                ));
            }
        }
        if let Some(section) = &self.section {
            section.validate()?;
        }
        if let Some(browser) = &self.cookies_from_browser {
            if !SUPPORTED_BROWSERS.contains(&browser.as_str()) {
                return Err(Error::InvalidOption(format!(
                    "unsupported browser {browser:?}"
                )));
            }
        }

        let mut args: Vec<String> = Vec::new();
        let mut push = |items: &[&str]| args.extend(items.iter().map(|s| s.to_string()));

        // Machine-readable, quiet output: only our progress lines and the final path.
        push(&[
            "--newline",
            "--no-colors",
            "--no-playlist",
            "--windows-filenames",
            "--quiet",
            "--progress",
            "--progress-template",
        ]);
        args.push(format!(
            "download:{PROGRESS_MARKER} %(progress.downloaded_bytes)s %(progress.total_bytes)s \
             %(progress.total_bytes_estimate)s %(progress.speed)s %(progress.eta)s \
             %(info.vcodec)s %(info.acodec)s downloading"
        ));
        args.push("--progress-template".into());
        args.push(format!(
            "postprocess:{PROGRESS_MARKER} NA NA NA NA NA none none processing"
        ));
        args.push("--print".into());
        // JSON's ASCII escapes preserve paths across Windows console encodings.
        args.push(format!("after_move:{FILE_MARKER} %(filepath)j"));

        args.push("-P".into());
        args.push(self.output_dir.to_string_lossy().into_owned());
        let suffix = self.section.map(|s| s.file_suffix()).unwrap_or_default();
        args.push("-o".into());
        args.push(match &self.file_name {
            Some(name) => format!("{}.%(ext)s", name.replace('%', "%%").replace('$', "$$")),
            None => format!("%(title).150B [%(id)s]{suffix}.%(ext)s"),
        });

        let fmt = self.format;
        args.push("-f".into());
        args.push(fmt.format_selector(self.max_height));
        if let Some(sort) = fmt.format_sort() {
            args.push("-S".into());
            args.push(sort.into());
        }

        if fmt.is_audio() {
            args.push("-x".into());
            args.push("--audio-format".into());
            args.push(fmt.extension().into());
            args.push("--audio-quality".into());
            args.push(match (fmt.is_lossless_audio(), self.audio_bitrate) {
                (false, Some(kbps)) => format!("{kbps}K"),
                _ => "0".into(),
            });
        } else {
            args.push("--merge-output-format".into());
            args.push(fmt.extension().into());
            if matches!(fmt, OutputFormat::Mp4 | OutputFormat::Mkv) {
                args.push("--remux-video".into());
                args.push(fmt.extension().into());
            }
        }
        args.push("--embed-metadata".into());

        if let Some(section) = &self.section {
            args.push("--download-sections".into());
            args.push(section.to_arg());
            if self.precise_cuts {
                args.push("--force-keyframes-at-cuts".into());
            }
        }

        if let Some(browser) = &self.cookies_from_browser {
            args.push("--cookies-from-browser".into());
            args.push(browser.clone());
        }
        if let Some(ffmpeg) = ffmpeg_location {
            args.push("--ffmpeg-location".into());
            args.push(ffmpeg.to_string_lossy().into_owned());
        }

        // `--` guarantees the URL is never interpreted as an option.
        args.push("--".into());
        args.push(self.url.trim().to_string());
        Ok(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(format: OutputFormat) -> DownloadRequest {
        DownloadRequest {
            url: "https://www.youtube.com/watch?v=dQw4w9WgXcQ".into(),
            output_dir: PathBuf::from("C:/Users/me/Downloads"),
            file_name: None,
            format,
            max_height: None,
            audio_bitrate: None,
            section: None,
            precise_cuts: false,
            cookies_from_browser: None,
        }
    }

    fn value_after<'a>(args: &'a [String], flag: &str) -> Option<&'a str> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    }

    #[test]
    fn video_request_merges_into_container() {
        let mut req = request(OutputFormat::Mp4);
        req.max_height = Some(1080);
        let args = req.to_args(None).unwrap();
        assert_eq!(
            value_after(&args, "-f"),
            Some("bv*[height<=1080]+ba/b[height<=1080]/bv*+ba/b")
        );
        assert_eq!(value_after(&args, "-S"), Some("ext:mp4:m4a"));
        assert_eq!(value_after(&args, "--merge-output-format"), Some("mp4"));
        assert_eq!(value_after(&args, "--remux-video"), Some("mp4"));
        assert!(!args.contains(&"-x".to_string()));
        assert!(!args.contains(&"--download-sections".to_string()));
        assert_eq!(
            &args[args.len() - 2..],
            ["--", "https://www.youtube.com/watch?v=dQw4w9WgXcQ"]
        );
    }

    #[test]
    fn audio_request_extracts_audio() {
        let mut req = request(OutputFormat::Mp3);
        req.audio_bitrate = Some(192);
        let args = req.to_args(None).unwrap();
        assert!(args.contains(&"-x".to_string()));
        assert_eq!(value_after(&args, "--audio-format"), Some("mp3"));
        assert_eq!(value_after(&args, "--audio-quality"), Some("192K"));
        assert!(!args.contains(&"--merge-output-format".to_string()));

        let mut flac = request(OutputFormat::Flac);
        flac.audio_bitrate = Some(192);
        let args = flac.to_args(None).unwrap();
        assert_eq!(value_after(&args, "--audio-quality"), Some("0"));
    }

    #[test]
    fn custom_filename_is_literal_and_format_supplies_extension() {
        let mut req = request(OutputFormat::Mp4);
        req.file_name = Some("L'\u{e9}t\u{e9} 100% %(title)s $HOME".into());
        assert_eq!(
            value_after(&req.to_args(None).unwrap(), "-o"),
            Some("L'\u{e9}t\u{e9} 100%% %%(title)s $$HOME.%(ext)s")
        );
        req.format = OutputFormat::Mp3;
        assert_eq!(
            value_after(&req.to_args(None).unwrap(), "--audio-format"),
            Some("mp3")
        );
    }

    #[test]
    fn rejects_unsafe_custom_filenames() {
        let mut req = request(OutputFormat::Mp4);
        for name in [
            "",
            " ",
            "../escape",
            "C:\\escape",
            "a:b",
            "NUL",
            "con.txt",
            "LPT1",
            "COM\u{b9}",
            "end.",
            "end ",
            "bad\nname",
        ] {
            req.file_name = Some(name.into());
            assert!(req.to_args(None).is_err(), "{name:?}");
        }
        req.file_name = Some("a".repeat(151));
        assert!(req.to_args(None).is_err());
    }

    #[test]
    fn section_is_passed_and_named() {
        let mut req = request(OutputFormat::Webm);
        req.section = Some(Section {
            start: 65.5,
            end: 130.0,
        });
        req.precise_cuts = true;
        let args = req.to_args(None).unwrap();
        assert_eq!(
            value_after(&args, "--download-sections"),
            Some("*65.500-130.000")
        );
        assert!(args.contains(&"--force-keyframes-at-cuts".to_string()));
        assert_eq!(
            value_after(&args, "-o"),
            Some("%(title).150B [%(id)s] (01m05s-02m10s).%(ext)s")
        );
    }

    #[test]
    fn invalid_sections_are_rejected() {
        for (start, end) in [(10.0, 5.0), (5.0, 5.0), (-1.0, 5.0), (0.0, f64::NAN)] {
            let mut req = request(OutputFormat::Mp4);
            req.section = Some(Section { start, end });
            assert!(
                req.to_args(None).is_err(),
                "{start}-{end} should be invalid"
            );
        }
    }

    #[test]
    fn url_must_be_http() {
        for bad in [
            "",
            "--exec calc",
            "file:///c:/x",
            "javascript:alert(1)",
            "https://a b.com/x",
        ] {
            let mut req = request(OutputFormat::Mp4);
            req.url = bad.into();
            assert!(req.to_args(None).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn cookies_and_ffmpeg_location() {
        let mut req = request(OutputFormat::Mkv);
        req.cookies_from_browser = Some("firefox".into());
        let args = req.to_args(Some(Path::new("C:/tools/ffmpeg.exe"))).unwrap();
        assert_eq!(
            value_after(&args, "--cookies-from-browser"),
            Some("firefox")
        );
        assert_eq!(
            value_after(&args, "--ffmpeg-location"),
            Some("C:/tools/ffmpeg.exe")
        );

        req.cookies_from_browser = Some("--exec".into());
        assert!(req.to_args(None).is_err());
    }

    #[test]
    fn deserializes_from_ui_json() {
        let json = r#"{
            "url": "https://youtu.be/dQw4w9WgXcQ",
            "outputDir": "D:/Media",
            "format": "opus",
            "audioBitrate": 160,
            "section": { "start": 1.5, "end": 9 }
        }"#;
        let req: DownloadRequest = serde_json::from_str(json).unwrap();
        assert_eq!(req.format, OutputFormat::Opus);
        assert_eq!(req.audio_bitrate, Some(160));
        assert_eq!(
            req.section,
            Some(Section {
                start: 1.5,
                end: 9.0
            })
        );
        assert!(!req.precise_cuts);
    }
}
