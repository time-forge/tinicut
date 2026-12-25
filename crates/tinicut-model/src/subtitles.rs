//! Subtitles: lines with start and end times, given as a list or read from an SRT file, which
//! [`EditCommand::AddSubtitles`](crate::EditCommand::AddSubtitles) turns into text clips near the bottom of the frame.

use serde::{Deserialize, Serialize};

use crate::TextClip;

/// Name of the layer subtitles go on when the command names none.
pub const SUBTITLE_LAYER: &str = "Subtitles";
/// Font of subtitles (a size is added).
pub const SUBTITLE_FONT: &str = "Sans Bold";
/// Subtitle font size: a line of about 60 characters fits across the frame (the overlay scales sizes with the width).
pub const DEFAULT_SUBTITLE_SIZE: f64 = 16.0;
/// Where subtitles sit, from the top (0) to the bottom (1) of the frame.
pub const DEFAULT_SUBTITLE_Y: f64 = 0.9;

/// One subtitle: its words and when it shows, in seconds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subtitle {
    pub text: String,
    pub start: f64,
    pub end: f64,
}

impl Subtitle {
    /// The text clip that shows this line, centred at height `y`.
    pub fn to_clip(&self, font_size: f64, y: f64) -> TextClip {
        let mut clip = TextClip::new(self.text.clone(), self.start, self.end - self.start);
        clip.font = format!("{SUBTITLE_FONT} {font_size}");
        clip.y = y;
        clip
    }
}

/// Reads an SRT file: blocks of a number, `00:00:01,500 --> 00:00:04,000` and one or more lines of words, separated
/// by blank lines. The words' lines are kept (joined with `\n`). Any block that does not read is an error naming it.
pub fn parse_srt(srt: &str) -> Result<Vec<Subtitle>, String> {
    let srt = srt.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = Vec::new();
    for (n, block) in srt.split("\n\n").map(str::trim).filter(|b| !b.is_empty()).enumerate() {
        let what = || format!("subtitle block {}", n + 1);
        let mut rows = block.lines();
        let mut times = rows.next().ok_or_else(what)?;
        if !times.contains("-->") {
            // The block's number comes first.
            times = rows.next().ok_or_else(|| format!("{}: no times", what()))?;
        }
        let (from, to) = times
            .split_once("-->")
            .ok_or_else(|| format!("{}: times need `-->` between them", what()))?;
        let start = srt_time(from.trim()).ok_or_else(|| format!("{}: cannot read `{}`", what(), from.trim()))?;
        let end = srt_time(to.trim()).ok_or_else(|| format!("{}: cannot read `{}`", what(), to.trim()))?;
        let text = rows
            .map(str::trim)
            .filter(|r| !r.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if text.is_empty() {
            return Err(format!("{}: no words", what()));
        }
        lines.push(Subtitle { text, start, end });
    }
    if lines.is_empty() {
        return Err("no subtitles in the SRT text".into());
    }
    Ok(lines)
}

/// `01:02:03,004` (or `.004`) -> 3723.004 seconds.
fn srt_time(s: &str) -> Option<f64> {
    let (clock, millis) = s.split_once([',', '.'])?;
    let parts: Vec<u32> = clock.split(':').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [h, m, sec] = parts[..] else { return None };
    let millis: u32 = millis.parse().ok()?;
    (m < 60 && sec < 60 && millis < 1000).then(|| f64::from(h * 3600 + m * 60 + sec) + f64::from(millis) / 1000.0)
}

/// `#RRGGBB` (opaque) or `#AARRGGBB`, the `#` optional, as the ARGB number text clips use.
pub fn parse_color(s: &str) -> Option<u32> {
    let hex = s.trim().trim_start_matches('#');
    if !hex.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(0xFF00_0000 | n),
        8 => Some(n),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn srt_files_become_lines() {
        let srt = "1\r\n00:00:00,300 --> 00:00:04,000\r\nMeet n8n.\r\n\r\n2\r\n00:00:04.500 --> 00:00:08,250\r\nConnect\r\nyour apps.\r\n";
        let lines = parse_srt(srt).unwrap();
        assert_eq!(
            lines,
            [
                Subtitle {
                    text: "Meet n8n.".into(),
                    start: 0.3,
                    end: 4.0
                },
                Subtitle {
                    text: "Connect\nyour apps.".into(),
                    start: 4.5,
                    end: 8.25
                },
            ]
        );
        let hours = parse_srt("1\n01:02:03,004 --> 01:02:04,000\nLate\n").unwrap();
        assert!((hours[0].start - 3723.004).abs() < 1e-9);
    }

    #[test]
    fn broken_srt_is_refused() {
        assert!(parse_srt("").is_err(), "no lines");
        assert!(parse_srt("1\n00:00:01 --> 00:00:02\nNo millis\n").is_err());
        assert!(parse_srt("1\n00:00:01,000 00:00:02,000\nNo arrow\n").is_err());
        assert!(parse_srt("1\n00:99:01,000 --> 00:00:02,000\nBad minutes\n").is_err());
        assert!(parse_srt("1\n00:00:01,000 --> 00:00:02,000\n\n").is_err(), "no words");
    }

    #[test]
    fn colors_are_hex() {
        assert_eq!(
            parse_color("#FFD700"),
            Some(0xFFFF_D700),
            "opaque when no alpha is given"
        );
        assert_eq!(parse_color("80ffffff"), Some(0x80FF_FFFF));
        assert_eq!(parse_color("#FFF"), None);
        assert_eq!(parse_color("red"), None);
    }
}
