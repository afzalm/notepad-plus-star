use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use rayon::prelude::*;
use walkdir::WalkDir;

use crate::encoding::detect_and_decode;

#[derive(Debug, Clone)]
pub struct FileMatch {
    pub path: PathBuf,
    pub line_number: usize,
    pub line_text: String,
    pub match_start_char: usize,
    pub match_len_char: usize,
}

#[derive(Debug, Clone, Default)]
pub struct SearchSummary {
    pub matches: Vec<FileMatch>,
    pub files_scanned: usize,
    pub cancelled: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SearchRequest {
    pub root: PathBuf,
    pub query: String,
    pub filters: Vec<String>,
    pub match_case: bool,
    pub whole_word: bool,
    pub regex: bool,
    pub include_hidden: bool,
    pub max_results: usize,
}

/// A simple glob matcher supporting `*` (any run) and `?` (any single char).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (np, nt) = (p.len(), t.len());
    let mut dp = vec![vec![false; nt + 1]; np + 1];
    dp[0][0] = true;
    for i in 1..=np {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        } else {
            break;
        }
    }
    for i in 1..=np {
        for j in 1..=nt {
            match p[i - 1] {
                '*' => dp[i][j] = dp[i - 1][j] || dp[i][j - 1],
                '?' => dp[i][j] = dp[i - 1][j - 1],
                c => dp[i][j] = dp[i - 1][j - 1] && c == t[j - 1],
            }
        }
    }
    dp[np][nt]
}

pub fn file_matches_filters(file_name: &str, filters: &[String]) -> bool {
    if filters.is_empty() {
        return true;
    }
    filters.iter().any(|f| glob_match(f, file_name))
}

/// True if the byte buffer contains a NUL byte (heuristic for binary data).
fn looks_binary(bytes: &[u8]) -> bool {
    let sample = &bytes[..bytes.len().min(8000)];
    sample.contains(&0u8)
}

/// Splits text into (1-based line number, line content), handling CRLF/CR/LF.
fn split_lines(text: &str) -> Vec<(usize, &str)> {
    let mut lines = Vec::new();
    let mut line_no = 1usize;
    let mut start = 0usize;
    let bytes = text.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'\r' || b == b'\n' {
            lines.push((line_no, &text[start..i]));
            line_no += 1;
            if b == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 2;
            } else {
                i += 1;
            }
            start = i;
        } else {
            i += 1;
        }
    }
    if start <= text.len() {
        lines.push((line_no, &text[start..]));
    }
    lines
}

enum Matcher {
    Regex(fancy_regex::Regex),
    Literal {
        query: String,
        case_sensitive: bool,
        whole_word: bool,
    },
}

impl Matcher {
    fn whole_word_ok(&self, line: &str, start_char: usize, len_char: usize) -> bool {
        if !matches!(self, Matcher::Literal { .. }) {
            return true; // word-boundary handled via \b wrapping for regex
        }
        let chars: Vec<char> = line.chars().collect();
        let before = if start_char == 0 {
            None
        } else {
            chars.get(start_char - 1).copied()
        };
        let after = chars.get(start_char + len_char).copied();
        let is_word = |c: char| c.is_alphanumeric() || c == '_';
        match (before, after) {
            (Some(b), _) if is_word(b) => false,
            (_, Some(a)) if is_word(a) => false,
            _ => true,
        }
    }
}

/// Collects match char-ranges on a single line for a pre-compiled matcher.
fn match_ranges(matcher: &Matcher, line: &str) -> Result<Vec<(usize, usize)>, String> {
    let mut out = Vec::new();
    match matcher {
        Matcher::Regex(re) => {
            let mut pos = 0usize;
            while pos <= line.len() {
                let m = re.find_from_pos(line, pos).map_err(|e| e.to_string())?;
                let Some(m) = m else { break };
                let start_char = line[..m.start()].chars().count();
                let len_char = line[m.start()..m.end()].chars().count();
                out.push((start_char, len_char));
                if m.start() == m.end() {
                    match line[m.end()..].chars().next() {
                        Some(c) => pos = m.end() + c.len_utf8(),
                        None => break,
                    }
                } else {
                    pos = m.end();
                }
            }
        }
        Matcher::Literal {
            query,
            case_sensitive,
            whole_word,
        } => {
            let find = |hay: &str, needle: &str| -> Option<usize> {
                if *case_sensitive {
                    hay.find(needle)
                } else {
                    hay.to_lowercase().find(&needle.to_lowercase())
                }
            };
            let mut offset = 0usize;
            while let Some(rel) = find(&line[offset..], query) {
                let abs = offset + rel;
                let start_char = line[..abs].chars().count();
                let len_char = query.chars().count();
                if !*whole_word || matcher.whole_word_ok(line, start_char, len_char) {
                    out.push((start_char, len_char));
                }
                offset = abs + query.len().max(1);
            }
        }
    }
    Ok(out)
}

fn compile_matcher(req: &SearchRequest) -> Result<Matcher, String> {
    if req.regex {
        let mut pattern = req.query.clone();
        if req.whole_word {
            pattern = format!(r"\b(?:{pattern})\b");
        }
        let re = fancy_regex::RegexBuilder::new(&pattern)
            .case_insensitive(!req.match_case)
            .build()
            .map_err(|e| format!("Invalid regular expression: {e}"))?;
        Ok(Matcher::Regex(re))
    } else {
        Ok(Matcher::Literal {
            query: req.query.clone(),
            case_sensitive: req.match_case,
            whole_word: req.whole_word,
        })
    }
}

fn search_one_file(path: &Path, matcher: &Matcher, max_results: usize) -> Result<Vec<FileMatch>, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    if looks_binary(&bytes) {
        return Ok(Vec::new());
    }
    let (_enc, text) = detect_and_decode(&bytes);

    let mut matches = Vec::new();
    for (line_number, line_text) in split_lines(&text) {
        let ranges = match_ranges(matcher, line_text)?;
        for (start_char, len_char) in ranges {
            matches.push(FileMatch {
                path: path.to_path_buf(),
                line_number,
                line_text: line_text.to_string(),
                match_start_char: start_char,
                match_len_char: len_char,
            });
            if matches.len() >= max_results {
                return Ok(matches);
            }
        }
    }
    Ok(matches)
}

pub fn search_in_files(req: &SearchRequest, cancel: &AtomicBool) -> SearchSummary {
    let matcher = match compile_matcher(req) {
        Ok(m) => m,
        Err(e) => {
            return SearchSummary {
                error: Some(e),
                ..Default::default()
            }
        }
    };

    let mut files: Vec<PathBuf> = WalkDir::new(&req.root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            req.include_hidden
                || !e.file_name().to_string_lossy().starts_with('.')
        })
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(|e| e.into_path())
        .filter(|p| {
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            file_matches_filters(&name, &req.filters)
        })
        .collect();
    files.sort();

    let limit = Arc::new(std::sync::atomic::AtomicUsize::new(req.max_results));
    let files_scanned = Arc::new(std::sync::atomic::AtomicUsize::new(0));

    let results: Vec<FileMatch> = files
        .par_iter()
        .map(|path| {
            if cancel.load(Ordering::Relaxed) || limit.load(Ordering::Relaxed) == 0 {
                return Vec::new();
            }
            let found = match search_one_file(path, &matcher, limit.load(Ordering::Relaxed)) {
                Ok(v) => v,
                Err(_) => return Vec::new(),
            };
            files_scanned.fetch_add(1, Ordering::Relaxed);
            let mut cur = limit.load(Ordering::Relaxed);
            while cur > 0 {
                let new = cur.saturating_sub(found.len());
                match limit.compare_exchange(cur, new, Ordering::Relaxed, Ordering::Relaxed) {
                    Ok(_) => break,
                    Err(actual) => cur = actual,
                }
            }
            found
        })
        .flatten()
        .collect();

    let mut summary = SearchSummary {
        matches: results,
        files_scanned: files_scanned.load(Ordering::Relaxed),
        cancelled: cancel.load(Ordering::Relaxed),
        error: None,
    };
    if summary.matches.len() > req.max_results {
        summary.matches.truncate(req.max_results);
    }
    summary
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_matching_works() {
        assert!(glob_match("*.rs", "main.rs"));
        assert!(!glob_match("*.rs", "main.py"));
        assert!(glob_match("file?.txt", "file1.txt"));
        assert!(glob_match("*", "anything"));
    }

    #[test]
    fn split_lines_handles_all_eols() {
        assert_eq!(
            split_lines("a\r\nb\rc\nd"),
            vec![(1, "a"), (2, "b"), (3, "c"), (4, "d")]
        );
        assert_eq!(split_lines("one"), vec![(1, "one")]);
    }

    #[test]
    fn literal_and_regex_search_work() {
        let cancel = AtomicBool::new(false);
        let dir = std::env::temp_dir().join(format!("notespp-search-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.rs"), "fn main() {\n    let x = foo_bar;\n}\n").unwrap();
        std::fs::write(dir.join("b.py"), "print('foo')\n").unwrap();

        let req = SearchRequest {
            root: dir.clone(),
            query: "foo".to_string(),
            filters: vec!["*.rs".to_string()],
            match_case: true,
            whole_word: false,
            regex: false,
            include_hidden: false,
            max_results: 100,
        };
        let s = search_in_files(&req, &cancel);
        assert_eq!(s.matches.len(), 1);
        assert_eq!(s.matches[0].line_number, 2);
        assert_eq!(s.matches[0].line_text, "    let x = foo_bar;");
        assert_eq!(s.files_scanned, 1);

        // Regex with lookbehind
        let req2 = SearchRequest {
            root: dir.clone(),
            query: r"(?<=x = )foo".to_string(),
            filters: vec!["*".to_string()],
            match_case: true,
            whole_word: false,
            regex: true,
            include_hidden: false,
            max_results: 100,
        };
        let s2 = search_in_files(&req2, &cancel);
        assert_eq!(s2.matches.len(), 1);
        assert_eq!(s2.matches[0].match_start_char, 12);
        assert_eq!(s2.matches[0].match_len_char, 3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn whole_word_and_binary_detection() {
        let matcher = compile_matcher(&SearchRequest {
            root: PathBuf::new(),
            query: "foo".to_string(),
            filters: vec![],
            match_case: true,
            whole_word: true,
            regex: false,
            include_hidden: false,
            max_results: 10,
        })
        .unwrap();
        let ranges = match_ranges(&matcher, "foo foo_bar foo").unwrap();
        assert_eq!(ranges, vec![(0, 3), (12, 3)]);

        assert!(looks_binary(b"text\x00more"));
        assert!(!looks_binary(b"plain text"));
    }
}
