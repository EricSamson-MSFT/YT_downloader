//! Output formats and quality presets.

use serde::{Deserialize, Serialize};

/// Container / codec the user wants to end up with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    // Video
    Mp4,
    Mkv,
    Webm,
    // Audio only
    Mp3,
    M4a,
    Opus,
    Flac,
    Wav,
}

impl OutputFormat {
    pub const ALL: [OutputFormat; 8] = [
        OutputFormat::Mp4,
        OutputFormat::Mkv,
        OutputFormat::Webm,
        OutputFormat::Mp3,
        OutputFormat::M4a,
        OutputFormat::Opus,
        OutputFormat::Flac,
        OutputFormat::Wav,
    ];

    /// File extension (and yt-dlp format name) of this output.
    pub fn extension(self) -> &'static str {
        match self {
            OutputFormat::Mp4 => "mp4",
            OutputFormat::Mkv => "mkv",
            OutputFormat::Webm => "webm",
            OutputFormat::Mp3 => "mp3",
            OutputFormat::M4a => "m4a",
            OutputFormat::Opus => "opus",
            OutputFormat::Flac => "flac",
            OutputFormat::Wav => "wav",
        }
    }

    pub fn is_audio(self) -> bool {
        matches!(
            self,
            OutputFormat::Mp3
                | OutputFormat::M4a
                | OutputFormat::Opus
                | OutputFormat::Flac
                | OutputFormat::Wav
        )
    }

    /// Lossless audio formats ignore the bitrate setting.
    pub fn is_lossless_audio(self) -> bool {
        matches!(self, OutputFormat::Flac | OutputFormat::Wav)
    }

    /// yt-dlp `-f` selector for the best source streams for this output.
    pub fn format_selector(self, max_height: Option<u32>) -> String {
        match self {
            OutputFormat::Mp3 | OutputFormat::Flac | OutputFormat::Wav => "ba/b".into(),
            // Prefer a native stream so no lossy re-encode is needed.
            OutputFormat::M4a => "ba[ext=m4a]/ba/b".into(),
            OutputFormat::Opus => "ba[acodec=opus]/ba/b".into(),
            OutputFormat::Mp4 | OutputFormat::Mkv | OutputFormat::Webm => match max_height {
                Some(h) => format!("bv*[height<={h}]+ba/b[height<={h}]/bv*+ba/b"),
                None => "bv*+ba/b".into(),
            },
        }
    }

    /// yt-dlp `-S` format-sort string favouring streams that fit the container
    /// without re-encoding.
    pub fn format_sort(self) -> Option<&'static str> {
        match self {
            OutputFormat::Mp4 => Some("ext:mp4:m4a"),
            OutputFormat::Webm => Some("ext:webm:webm"),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_and_video_are_partitioned() {
        let audio: Vec<_> = OutputFormat::ALL.iter().filter(|f| f.is_audio()).collect();
        assert_eq!(audio.len(), 5);
        assert!(!OutputFormat::Mp4.is_audio());
        assert!(OutputFormat::Flac.is_lossless_audio());
        assert!(!OutputFormat::Mp3.is_lossless_audio());
    }

    #[test]
    fn serde_uses_lowercase_names() {
        assert_eq!(
            serde_json::to_string(&OutputFormat::M4a).unwrap(),
            "\"m4a\""
        );
        let f: OutputFormat = serde_json::from_str("\"webm\"").unwrap();
        assert_eq!(f, OutputFormat::Webm);
    }

    #[test]
    fn video_selector_respects_height() {
        assert_eq!(
            OutputFormat::Mp4.format_selector(Some(720)),
            "bv*[height<=720]+ba/b[height<=720]/bv*+ba/b"
        );
        assert_eq!(OutputFormat::Mkv.format_selector(None), "bv*+ba/b");
        assert_eq!(OutputFormat::Mp3.format_selector(Some(720)), "ba/b");
    }
}
