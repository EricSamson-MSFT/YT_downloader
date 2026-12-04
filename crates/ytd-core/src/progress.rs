//! Parsing of the machine-readable lines yt-dlp prints while downloading.

use serde::Serialize;

use crate::request::{FILE_MARKER, PROGRESS_MARKER};

/// A progress update for the stream currently being downloaded.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub downloaded_bytes: Option<u64>,
    pub total_bytes: Option<u64>,
    /// Bytes per second.
    pub speed: Option<f64>,
    /// Seconds remaining.
    pub eta: Option<u64>,
    /// 0–100, when the total size is known.
    pub percent: Option<f64>,
}

/// One classified line of yt-dlp standard output.
#[derive(Debug, Clone, PartialEq)]
pub enum OutputLine {
    Progress(Progress),
    /// Final path of the produced file.
    File(String),
    Other(String),
}

fn number(token: Option<&str>) -> Option<f64> {
    token
        .and_then(|t| t.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v >= 0.0)
}

/// Classifies a single line of yt-dlp output.
pub fn parse_line(line: &str) -> OutputLine {
    let line = line.trim_end_matches(['\r', '\n']);
    let trimmed = line.trim_start();

    if let Some(rest) = trimmed.strip_prefix(FILE_MARKER) {
        if let Some(path) = rest.strip_prefix(' ') {
            if let Ok(path) = serde_json::from_str::<String>(path) {
                return OutputLine::File(path);
            }
        }
    }

    if let Some(rest) = trimmed.strip_prefix(PROGRESS_MARKER) {
        let mut tokens = rest.split_whitespace();
        let downloaded = number(tokens.next());
        let total = number(tokens.next());
        let estimate = number(tokens.next());
        let speed = number(tokens.next());
        let eta = number(tokens.next());

        let total = total.or(estimate).filter(|t| *t > 0.0);
        let percent = match (downloaded, total) {
            (Some(d), Some(t)) => Some((d / t * 100.0).clamp(0.0, 100.0)),
            _ => None,
        };
        return OutputLine::Progress(Progress {
            downloaded_bytes: downloaded.map(|v| v as u64),
            total_bytes: total.map(|v| v as u64),
            speed,
            eta: eta.map(|v| v.round() as u64),
            percent,
        });
    }

    OutputLine::Other(line.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_progress_line() {
        let line = "ytd-progress 5242880 10485760 NA 1048576.5 5\r\n";
        let OutputLine::Progress(p) = parse_line(line) else {
            panic!("expected progress")
        };
        assert_eq!(p.downloaded_bytes, Some(5_242_880));
        assert_eq!(p.total_bytes, Some(10_485_760));
        assert_eq!(p.speed, Some(1_048_576.5));
        assert_eq!(p.eta, Some(5));
        assert_eq!(p.percent, Some(50.0));
    }

    #[test]
    fn falls_back_to_estimate_and_handles_na() {
        let OutputLine::Progress(p) = parse_line("ytd-progress 250 NA 1000.0 NA NA") else {
            panic!("expected progress")
        };
        assert_eq!(p.total_bytes, Some(1000));
        assert_eq!(p.percent, Some(25.0));
        assert_eq!(p.speed, None);
        assert_eq!(p.eta, None);

        let OutputLine::Progress(p) = parse_line("ytd-progress NA NA NA NA NA") else {
            panic!("expected progress")
        };
        assert_eq!(p, Progress::default());
    }

    #[test]
    fn parses_file_line_with_spaces() {
        assert_eq!(
            parse_line("ytd-file \"C:\\\\Users\\\\me\\\\Downloads\\\\My video [abc].mp4\"\r\n"),
            OutputLine::File("C:\\Users\\me\\Downloads\\My video [abc].mp4".into())
        );
    }

    #[test]
    fn decodes_ascii_escaped_unicode_file_paths() {
        assert_eq!(
            parse_line(
                r#"ytd-file "C:\\Users\\Andr\u00e9\\L\u2019\u00e9t\u00e9 \ud83c\udfb5.mp4""#
            ),
            OutputLine::File("C:\\Users\\Andr\u{e9}\\L\u{2019}\u{e9}t\u{e9} \u{1f3b5}.mp4".into())
        );
        let invalid = r#"ytd-file "C:\\preview\\incomplete"#;
        assert_eq!(parse_line(invalid), OutputLine::Other(invalid.into()));
    }

    #[test]
    fn other_lines_are_passed_through() {
        assert_eq!(
            parse_line("[Merger] Merging formats"),
            OutputLine::Other("[Merger] Merging formats".into())
        );
    }
}
