//! The shape of the `ocr.swift --json` output (recognized lines and their boxes in image pixels)
//! (CYBERNEURA-DEV-1210). This is the pure, Tauri-independent part, and the tests that pin the
//! shape live here (Swift cannot run on this host, so both sides' tests keep the format in sync).

use serde::{Deserialize, Serialize};

/// One line recognized by OCR. `box` is [x, y, w, h] in the image's natural-resolution pixels, top-left origin
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrLine {
    pub text: String,
    #[serde(rename = "box")]
    pub bbox: [f64; 4],
}

/// Reads the stdout of `ocr.swift --json`. Empty (no results) is an empty array
pub(crate) fn parse_ocr_lines(stdout: &str) -> Result<Vec<OcrLine>, String> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    serde_json::from_str(trimmed).map_err(|e| format!("Failed to parse the OCR output: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_swift_json_output() {
        // Exactly what ocr.swift prints with --json (a one-line JSON array)
        let out = r#"[{"text":"user@example.com","box":[10,20.5,120,14]},{"text":"hello","box":[0,0,1,1]}]"#;
        let lines = parse_ocr_lines(out).unwrap();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].text, "user@example.com");
        assert_eq!(lines[0].bbox, [10.0, 20.5, 120.0, 14.0]);
        assert_eq!(lines[1].text, "hello");
    }

    #[test]
    fn empty_output_means_no_lines() {
        assert_eq!(parse_ocr_lines("").unwrap(), Vec::<OcrLine>::new());
        assert_eq!(parse_ocr_lines("[]\n").unwrap(), Vec::<OcrLine>::new());
    }

    #[test]
    fn rejects_the_plain_text_output() {
        // Missing --json (newline-separated strings) is an error (not silently zero lines)
        assert!(parse_ocr_lines("hello\nworld").is_err());
    }

    #[test]
    fn round_trips_through_serde() {
        let line = OcrLine {
            text: "sk-abc".into(),
            bbox: [1.0, 2.0, 3.0, 4.0],
        };
        let json = serde_json::to_string(&line).unwrap();
        assert_eq!(json, r#"{"text":"sk-abc","box":[1.0,2.0,3.0,4.0]}"#);
        assert_eq!(serde_json::from_str::<OcrLine>(&json).unwrap(), line);
    }
}
