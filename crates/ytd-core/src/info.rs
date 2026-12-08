//! Video metadata as reported by `yt-dlp --dump-single-json`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{Error, Result};

/// Highest resolution used for the in-app preview player.
const PREVIEW_MAX_HEIGHT: u64 = 720;

/// Summary of a video shown in the UI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub uploader: Option<String>,
    /// Duration in seconds (absent for live streams).
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub webpage_url: Option<String>,
    pub is_live: bool,
    /// Distinct video heights available, highest first (e.g. `[2160, 1080, 720]`).
    pub heights: Vec<u32>,
    /// A direct, progressive (audio+video) stream URL that the built-in
    /// `<video>` element can play for previewing and picking a section.
    pub preview_url: Option<String>,
    /// Nominal frame rate of the selected progressive preview, not the full-resolution video.
    pub preview_fps: Option<f64>,
}

fn str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn has_codec(format: &Value, key: &str) -> bool {
    matches!(format.get(key).and_then(Value::as_str), Some(c) if c != "none")
}

impl VideoInfo {
    /// Parses the JSON printed by `yt-dlp -J`.
    pub fn from_json(json: &str) -> Result<Self> {
        let v: Value = serde_json::from_str(json).map_err(|e| Error::InvalidInfo(e.to_string()))?;

        if v.get("_type").and_then(Value::as_str) == Some("playlist") {
            return Err(Error::InvalidInfo(
                "this is a playlist; please open a single video".into(),
            ));
        }

        let id = str_field(&v, "id").ok_or_else(|| Error::InvalidInfo("missing id".into()))?;
        let title = str_field(&v, "title").unwrap_or_else(|| id.clone());
        let formats = v
            .get("formats")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default();

        let mut heights: Vec<u32> = formats
            .iter()
            .filter(|f| has_codec(f, "vcodec"))
            .filter_map(|f| f.get("height").and_then(Value::as_u64))
            .filter_map(|h| u32::try_from(h).ok())
            .collect();
        heights.sort_unstable_by(|a, b| b.cmp(a));
        heights.dedup();

        let preview = formats
            .iter()
            .filter(|f| has_codec(f, "vcodec") && has_codec(f, "acodec"))
            .filter(|f| f.get("protocol").and_then(Value::as_str) == Some("https"))
            .filter(|f| matches!(f.get("ext").and_then(Value::as_str), Some("mp4" | "webm")))
            .filter_map(|f| {
                let height = f.get("height").and_then(Value::as_u64).unwrap_or(0);
                let url = f.get("url").and_then(Value::as_str)?;
                (height <= PREVIEW_MAX_HEIGHT && url.starts_with("https://"))
                    .then(|| (height, url.to_owned(), f.get("fps").and_then(Value::as_f64)))
            })
            .max_by_key(|(height, _, _)| *height);
        let (preview_url, preview_fps) = preview
            .map(|(_, url, fps)| (Some(url), fps.filter(|fps| fps.is_finite() && *fps > 0.0)))
            .unwrap_or_default();

        Ok(VideoInfo {
            title,
            uploader: str_field(&v, "uploader").or_else(|| str_field(&v, "channel")),
            duration: v.get("duration").and_then(Value::as_f64),
            thumbnail: str_field(&v, "thumbnail"),
            webpage_url: str_field(&v, "webpage_url"),
            is_live: v.get("is_live").and_then(Value::as_bool).unwrap_or(false),
            heights,
            preview_url,
            preview_fps,
            id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{
        "id": "abc123",
        "title": "A great video",
        "channel": "Some Channel",
        "duration": 212.5,
        "thumbnail": "https://i.ytimg.com/vi/abc123/maxresdefault.jpg",
        "webpage_url": "https://www.youtube.com/watch?v=abc123",
        "formats": [
            {"format_id": "sb0", "vcodec": "none", "acodec": "none", "protocol": "mhtml", "url": "https://x/sb"},
            {"format_id": "140", "vcodec": "none", "acodec": "mp4a.40.2", "protocol": "https", "ext": "m4a", "url": "https://x/140"},
            {"format_id": "18", "vcodec": "avc1", "acodec": "mp4a.40.2", "height": 360, "protocol": "https", "ext": "mp4", "url": "https://x/18"},
            {"format_id": "22", "vcodec": "avc1", "acodec": "mp4a.40.2", "height": 720, "protocol": "https", "ext": "mp4", "url": "https://x/22"},
            {"format_id": "96", "vcodec": "avc1", "acodec": "mp4a.40.2", "height": 1080, "protocol": "m3u8_native", "ext": "mp4", "url": "https://x/96"},
            {"format_id": "137", "vcodec": "avc1", "acodec": "none", "height": 1080, "protocol": "https", "ext": "mp4", "url": "https://x/137"},
            {"format_id": "313", "vcodec": "vp9", "acodec": "none", "height": 2160, "protocol": "https", "ext": "webm", "url": "https://x/313"},
            {"format_id": "136", "vcodec": "avc1", "acodec": "none", "height": 720, "protocol": "https", "ext": "mp4", "url": "https://x/136"}
        ]
    }"#;

    #[test]
    fn parses_summary_fields() {
        let info = VideoInfo::from_json(SAMPLE).unwrap();
        assert_eq!(info.id, "abc123");
        assert_eq!(info.title, "A great video");
        assert_eq!(info.uploader.as_deref(), Some("Some Channel"));
        assert_eq!(info.duration, Some(212.5));
        assert!(!info.is_live);
        assert_eq!(info.heights, vec![2160, 1080, 720, 360]);
    }

    #[test]
    fn picks_best_progressive_preview() {
        let info = VideoInfo::from_json(SAMPLE).unwrap();
        assert_eq!(info.preview_url.as_deref(), Some("https://x/22"));
    }

    #[test]
    fn frame_rate_belongs_to_the_selected_preview() {
        let info = VideoInfo::from_json(
            r#"{"id":"x","fps":60,"formats":[
                {"vcodec":"avc1","acodec":"mp4a","height":360,"protocol":"https","ext":"mp4","url":"https://x/360","fps":24},
                {"vcodec":"avc1","acodec":"mp4a","height":720,"protocol":"https","ext":"mp4","url":"https://x/720","fps":29.97}
            ]}"#,
        ).unwrap();
        assert_eq!(info.preview_fps, Some(29.97));
        assert_eq!(VideoInfo::from_json(SAMPLE).unwrap().preview_fps, None);
    }

    #[test]
    fn handles_missing_formats() {
        let info = VideoInfo::from_json(r#"{"id": "x"}"#).unwrap();
        assert_eq!(info.title, "x");
        assert!(info.heights.is_empty());
        assert!(info.preview_url.is_none());
    }

    #[test]
    fn rejects_playlists_and_garbage() {
        assert!(VideoInfo::from_json(r#"{"_type": "playlist", "id": "p"}"#).is_err());
        assert!(VideoInfo::from_json("not json").is_err());
        assert!(VideoInfo::from_json("{}").is_err());
    }
}
