#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EolMode {
    CrLf,
    Cr,
    Lf,
}

impl EolMode {
    pub fn detect(text: &str) -> Self {
        let bytes = text.as_bytes();
        let mut crlf = 0usize;
        let mut lf = 0usize;
        let mut cr = 0usize;
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'\r' => {
                    if i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                        crlf += 1;
                        i += 2;
                        continue;
                    } else {
                        cr += 1;
                    }
                }
                b'\n' => lf += 1,
                _ => {}
            }
            i += 1;
        }
        if crlf >= lf && crlf >= cr && crlf > 0 {
            Self::CrLf
        } else if cr > lf && cr > 0 {
            Self::Cr
        } else {
            Self::Lf
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::CrLf => "Windows (CR LF)",
            Self::Cr => "Macintosh (CR)",
            Self::Lf => "Unix (LF)",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::CrLf => "CRLF",
            Self::Cr => "CR",
            Self::Lf => "LF",
        }
    }

    pub fn to_scintilla_mode(self) -> usize {
        match self {
            Self::CrLf => 0,
            Self::Cr => 1,
            Self::Lf => 2,
        }
    }

    pub fn from_scintilla_mode(mode: isize) -> Self {
        match mode {
            0 => Self::CrLf,
            1 => Self::Cr,
            _ => Self::Lf,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_eols() {
        assert_eq!(EolMode::detect("a\r\nb\r\n"), EolMode::CrLf);
        assert_eq!(EolMode::detect("a\nb\n"), EolMode::Lf);
        assert_eq!(EolMode::detect("a\rb\r"), EolMode::Cr);
        assert_eq!(EolMode::detect("single line"), EolMode::Lf);
    }
}
