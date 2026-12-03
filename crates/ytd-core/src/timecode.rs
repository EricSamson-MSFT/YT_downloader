//! Parsing and formatting of timestamps such as `1:02:03.250`.

use crate::{Error, Result};

/// Parses a timestamp into seconds.
///
/// Accepted forms: `SS`, `MM:SS`, `HH:MM:SS`, each optionally followed by a
/// fractional part (`.250`). Surrounding whitespace is ignored.
pub fn parse(input: &str) -> Result<f64> {
    let trimmed = input.trim();
    let err = || Error::InvalidTime(input.to_string());
    if trimmed.is_empty() {
        return Err(err());
    }

    let parts: Vec<&str> = trimmed.split(':').collect();
    if parts.len() > 3 {
        return Err(err());
    }

    let mut total = 0.0;
    let last = parts.len() - 1;
    for (i, part) in parts.iter().enumerate() {
        if part.is_empty() || !part.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return Err(err());
        }
        // Only the last component may carry a fractional part.
        if i != last && part.contains('.') {
            return Err(err());
        }
        let value: f64 = part.parse().map_err(|_| err())?;
        // Minutes / seconds after the leading component must be < 60.
        if i > 0 && value >= 60.0 {
            return Err(err());
        }
        total = total * 60.0 + value;
    }
    if !total.is_finite() {
        return Err(err());
    }
    Ok(total)
}

/// Formats seconds as `H:MM:SS.mmm` (hours omitted when zero, e.g. `2:05.500`).
pub fn format(seconds: f64) -> String {
    let millis_total = (seconds.max(0.0) * 1000.0).round() as u64;
    let millis = millis_total % 1000;
    let secs_total = millis_total / 1000;
    let s = secs_total % 60;
    let m = (secs_total / 60) % 60;
    let h = secs_total / 3600;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}.{millis:03}")
    } else {
        format!("{m}:{s:02}.{millis:03}")
    }
}

/// Formats seconds in a way that is safe to embed in a Windows file name,
/// e.g. `1h02m03s`, or `01m05s` when shorter than an hour.
pub fn format_for_filename(seconds: f64) -> String {
    let secs_total = seconds.max(0.0).floor() as u64;
    let s = secs_total % 60;
    let m = (secs_total / 60) % 60;
    let h = secs_total / 3600;
    if h > 0 {
        format!("{h}h{m:02}m{s:02}s")
    } else {
        format!("{m:02}m{s:02}s")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_seconds() {
        assert_eq!(parse("75").unwrap(), 75.0);
        assert_eq!(parse(" 7.5 ").unwrap(), 7.5);
    }

    #[test]
    fn parses_minutes_and_hours() {
        assert_eq!(parse("1:15").unwrap(), 75.0);
        assert_eq!(parse("1:02:03").unwrap(), 3723.0);
        assert_eq!(parse("0:00:01.250").unwrap(), 1.25);
    }

    #[test]
    fn rejects_invalid_input() {
        for bad in ["", "abc", "1:2:3:4", "1:60", "1.5:00", "-5", "1::2", ":30"] {
            assert!(parse(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn formats_round_trip() {
        assert_eq!(format(0.0), "0:00.000");
        assert_eq!(format(75.5), "1:15.500");
        assert_eq!(format(3723.25), "1:02:03.250");
        assert_eq!(parse(&format(3723.25)).unwrap(), 3723.25);
    }

    #[test]
    fn formats_for_filename() {
        assert_eq!(format_for_filename(65.9), "01m05s");
        assert_eq!(format_for_filename(3723.0), "1h02m03s");
    }
}
