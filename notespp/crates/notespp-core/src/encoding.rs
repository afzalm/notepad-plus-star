use encoding_rs::Encoding;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEncoding {
    Utf8,
    Utf8Bom,
    Utf16LeBom,
    Utf16BeBom,
    Legacy(&'static Encoding),
}

impl Default for TextEncoding {
    fn default() -> Self {
        Self::Utf8
    }
}

impl TextEncoding {
    pub fn windows_1252() -> Self {
        Self::Legacy(encoding_rs::WINDOWS_1252)
    }

    pub fn iso_8859_15() -> Self {
        Self::Legacy(encoding_rs::ISO_8859_15)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8-BOM",
            Self::Utf16LeBom => "UTF-16 LE BOM",
            Self::Utf16BeBom => "UTF-16 BE BOM",
            Self::Legacy(enc) => {
                if enc == encoding_rs::WINDOWS_1252 {
                    "ANSI (Windows-1252)"
                } else {
                    enc.name()
                }
            }
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Utf8 => "utf8",
            Self::Utf8Bom => "utf8-bom",
            Self::Utf16LeBom => "utf16-le",
            Self::Utf16BeBom => "utf16-be",
            Self::Legacy(enc) => enc.name(),
        }
    }

    pub fn from_id(id: &str) -> Self {
        let trimmed = id.trim();
        match trimmed.to_ascii_lowercase().as_str() {
            "" | "utf8" | "utf-8" => Self::Utf8,
            "utf8-bom" | "utf-8-bom" => Self::Utf8Bom,
            "utf16-le" | "utf-16le" | "ucs-2 le bom" => Self::Utf16LeBom,
            "utf16-be" | "utf-16be" | "ucs-2 be bom" => Self::Utf16BeBom,
            "ansi" | "windows-1252" => Self::Legacy(encoding_rs::WINDOWS_1252),
            _ => Encoding::for_label(trimmed.as_bytes())
                .filter(|&e| e != encoding_rs::UTF_8)
                .map(Self::Legacy)
                .unwrap_or(Self::Utf8),
        }
    }
}

pub fn decode_with_encoding(bytes: &[u8], enc: TextEncoding) -> String {
    match enc {
        TextEncoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        TextEncoding::Utf8Bom => {
            let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
            String::from_utf8_lossy(body).into_owned()
        }
        TextEncoding::Utf16LeBom => {
            let body = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(bytes);
            let (cow, _) = encoding_rs::UTF_16LE.decode_without_bom_handling(body);
            cow.into_owned()
        }
        TextEncoding::Utf16BeBom => {
            let body = bytes.strip_prefix(&[0xFE, 0xFF]).unwrap_or(bytes);
            let (cow, _) = encoding_rs::UTF_16BE.decode_without_bom_handling(body);
            cow.into_owned()
        }
        TextEncoding::Legacy(e) => {
            let (cow, _) = e.decode_without_bom_handling(bytes);
            cow.into_owned()
        }
    }
}

pub fn detect_and_decode(bytes: &[u8]) -> (TextEncoding, String) {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return (
            TextEncoding::Utf8Bom,
            String::from_utf8_lossy(rest).into_owned(),
        );
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let (cow, _) = encoding_rs::UTF_16LE.decode_without_bom_handling(rest);
        return (TextEncoding::Utf16LeBom, cow.into_owned());
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (cow, _) = encoding_rs::UTF_16BE.decode_without_bom_handling(rest);
        return (TextEncoding::Utf16BeBom, cow.into_owned());
    }

    if let Ok(utf8) = std::str::from_utf8(bytes) {
        return (TextEncoding::Utf8, utf8.to_string());
    }

    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Allow);
    detector.feed(bytes, true);
    let guessed = detector.guess(None, chardetng::Utf8Detection::Deny);
    let enc = if guessed == encoding_rs::UTF_8 || guessed == encoding_rs::REPLACEMENT {
        encoding_rs::WINDOWS_1252
    } else {
        guessed
    };
    let (cow, _) = enc.decode_without_bom_handling(bytes);
    (TextEncoding::Legacy(enc), cow.into_owned())
}

pub fn encode_text(text: &str, enc: TextEncoding) -> (Vec<u8>, bool) {
    match enc {
        TextEncoding::Utf8 => (text.as_bytes().to_vec(), false),
        TextEncoding::Utf8Bom => {
            let mut out = Vec::with_capacity(3 + text.len());
            out.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
            out.extend_from_slice(text.as_bytes());
            (out, false)
        }
        TextEncoding::Utf16LeBom => {
            let mut out = Vec::with_capacity(2 + text.len() * 2);
            out.extend_from_slice(&[0xFF, 0xFE]);
            for u in text.encode_utf16() {
                out.extend_from_slice(&u.to_le_bytes());
            }
            (out, false)
        }
        TextEncoding::Utf16BeBom => {
            let mut out = Vec::with_capacity(2 + text.len() * 2);
            out.extend_from_slice(&[0xFE, 0xFF]);
            for u in text.encode_utf16() {
                out.extend_from_slice(&u.to_be_bytes());
            }
            (out, false)
        }
        TextEncoding::Legacy(e) => {
            let (cow, _, had_errors) = e.encode(text);
            (cow.into_owned(), had_errors)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_utf8_and_boms() {
        let sample = "Hello Notes++ — café 🚀";
        for enc in [
            TextEncoding::Utf8,
            TextEncoding::Utf8Bom,
            TextEncoding::Utf16LeBom,
            TextEncoding::Utf16BeBom,
        ] {
            let (bytes, had_err) = encode_text(sample, enc);
            assert!(!had_err);
            let (detected, decoded) = detect_and_decode(&bytes);
            assert_eq!(detected, enc);
            assert_eq!(decoded, sample);
        }
    }

    #[test]
    fn detects_windows_1252_and_reports_unmappable() {
        // "café" in Windows-1252 (0xE9 = é, invalid UTF-8)
        let raw = b"caf\xe9 \x93hi\x94";
        let (enc, text) = detect_and_decode(raw);
        assert_eq!(enc, TextEncoding::windows_1252());
        assert_eq!(text, "café \u{201C}hi\u{201D}");

        let (reencoded, had_err) = encode_text(&text, TextEncoding::windows_1252());
        assert!(!had_err);
        assert_eq!(reencoded, raw);

        let (_, unmappable) = encode_text("🚀", TextEncoding::windows_1252());
        assert!(unmappable);
    }

    #[test]
    fn parses_encoding_ids() {
        assert_eq!(TextEncoding::from_id("utf8-bom"), TextEncoding::Utf8Bom);
        assert_eq!(TextEncoding::from_id("utf16-le"), TextEncoding::Utf16LeBom);
        assert_eq!(
            TextEncoding::from_id("windows-1252"),
            TextEncoding::windows_1252()
        );
        assert_eq!(
            TextEncoding::from_id("Shift_JIS"),
            TextEncoding::Legacy(encoding_rs::SHIFT_JIS)
        );
    }
}
