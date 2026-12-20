use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionEntry {
    pub filename: String,
    pub backup_file_path: Option<PathBuf>,
    pub lang: String,
    pub encoding: String,
    pub first_visible_line: isize,
    pub start_pos: isize,
    pub end_pos: isize,
    pub is_untitled: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionData {
    pub active_index: usize,
    pub entries: Vec<SessionEntry>,
    pub snapshot_enabled: bool,
}

pub fn app_support_dir() -> PathBuf {
    if let Some(home) = std::env::var_os("HOME") {
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
            .join("Notes++")
    } else {
        std::env::temp_dir().join("Notes++")
    }
}

pub fn session_file_path(base_dir: &Path) -> PathBuf {
    base_dir.join("session.xml")
}

pub fn backup_dir(base_dir: &Path) -> PathBuf {
    base_dir.join("backup")
}

pub fn make_backup_path(base_dir: &Path, display_name: &str, tab_id: u64) -> PathBuf {
    let safe_name: String = display_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = safe_name.trim_matches('.');
    let prefix = if trimmed.is_empty() { "tab" } else { trimmed };
    backup_dir(base_dir).join(format!("{prefix}.{tab_id}.bak"))
}

fn escape_xml(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

impl SessionData {
    pub fn to_xml(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" ?>\n<NotepadPlus>\n");
        let _ = writeln!(
            out,
            "    <Session activeView=\"0\" snapshot=\"{}\">",
            if self.snapshot_enabled { "yes" } else { "no" }
        );
        let _ = writeln!(out, "        <mainView activeIndex=\"{}\">", self.active_index);
        for e in &self.entries {
            let backup = e
                .backup_file_path
                .as_ref()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "            <File firstVisibleLine=\"{}\" startPos=\"{}\" endPos=\"{}\" lang=\"{}\" encoding=\"{}\" filename=\"{}\" backupFilePath=\"{}\" untitled=\"{}\" />",
                e.first_visible_line.max(0),
                e.start_pos.max(0),
                e.end_pos.max(0),
                escape_xml(&e.lang),
                escape_xml(&e.encoding),
                escape_xml(&e.filename),
                escape_xml(&backup),
                if e.is_untitled { "yes" } else { "no" }
            );
        }
        out.push_str("        </mainView>\n    </Session>\n</NotepadPlus>\n");
        out
    }

    pub fn from_xml(xml: &str) -> Result<Self, roxmltree::Error> {
        let doc = roxmltree::Document::parse(xml)?;
        let mut data = SessionData {
            active_index: 0,
            entries: Vec::new(),
            snapshot_enabled: true,
        };

        if let Some(session_node) = doc.descendants().find(|n| n.has_tag_name("Session")) {
            if let Some(snap) = session_node.attribute("snapshot") {
                data.snapshot_enabled = snap != "no";
            }
            if let Some(main_view) = session_node
                .children()
                .find(|c| c.has_tag_name("mainView"))
            {
                data.active_index = main_view
                    .attribute("activeIndex")
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0);

                for file_node in main_view.children().filter(|c| c.has_tag_name("File")) {
                    let Some(filename) = file_node.attribute("filename") else {
                        continue;
                    };
                    if filename.is_empty() {
                        continue;
                    }
                    let backup_file_path = file_node
                        .attribute("backupFilePath")
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(PathBuf::from);
                    let lang = file_node
                        .attribute("lang")
                        .unwrap_or("normal")
                        .to_string();
                    let encoding = file_node
                        .attribute("encoding")
                        .unwrap_or("utf8")
                        .to_string();
                    let first_visible_line = file_node
                        .attribute("firstVisibleLine")
                        .and_then(|s| s.parse::<isize>().ok())
                        .unwrap_or(0);
                    let start_pos = file_node
                        .attribute("startPos")
                        .and_then(|s| s.parse::<isize>().ok())
                        .unwrap_or(0);
                    let end_pos = file_node
                        .attribute("endPos")
                        .and_then(|s| s.parse::<isize>().ok())
                        .unwrap_or(0);
                    let is_untitled = match file_node.attribute("untitled") {
                        Some("yes") => true,
                        Some("no") => false,
                        _ => !Path::new(filename).is_absolute(),
                    };
                    data.entries.push(SessionEntry {
                        filename: filename.to_string(),
                        backup_file_path,
                        lang,
                        encoding,
                        first_visible_line,
                        start_pos,
                        end_pos,
                        is_untitled,
                    });
                }
            }
        }
        Ok(data)
    }
}

pub fn write_session_file(base_dir: &Path, data: &SessionData) -> std::io::Result<()> {
    std::fs::create_dir_all(base_dir)?;
    let path = session_file_path(base_dir);
    let tmp = base_dir.join("session.xml.tmp");
    std::fs::write(&tmp, data.to_xml().as_bytes())?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

pub fn load_session_file(base_dir: &Path) -> Option<SessionData> {
    let path = session_file_path(base_dir);
    let xml = std::fs::read_to_string(path).ok()?;
    SessionData::from_xml(&xml).ok()
}

pub fn parse_untitled_number(filename: &str) -> Option<usize> {
    filename
        .strip_prefix("new ")
        .and_then(|rest| rest.trim().parse::<usize>().ok())
        .filter(|&n| n > 0)
}

pub fn cleanup_orphan_backups(base_dir: &Path, keep: &[PathBuf]) {
    let bdir = backup_dir(base_dir);
    let Ok(entries) = std::fs::read_dir(&bdir) else {
        return;
    };
    let keep_set: HashSet<&Path> = keep.iter().map(PathBuf::as_path).collect();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() && !keep_set.contains(p.as_path()) {
            let _ = std::fs::remove_file(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_session_xml_with_special_chars() {
        let data = SessionData {
            active_index: 1,
            snapshot_enabled: true,
            entries: vec![
                SessionEntry {
                    filename: "/Users/test/a & \"b\".rs".to_string(),
                    backup_file_path: Some(PathBuf::from("/tmp/backup/a.1.bak")),
                    lang: "rust".to_string(),
                    encoding: "utf8".to_string(),
                    first_visible_line: 12,
                    start_pos: 40,
                    end_pos: 55,
                    is_untitled: false,
                },
                SessionEntry {
                    filename: "new 2".to_string(),
                    backup_file_path: Some(PathBuf::from("/tmp/backup/new_2.2.bak")),
                    lang: "normal".to_string(),
                    encoding: "utf8-bom".to_string(),
                    first_visible_line: 0,
                    start_pos: 3,
                    end_pos: 3,
                    is_untitled: true,
                },
            ],
        };

        let xml = data.to_xml();
        let parsed = SessionData::from_xml(&xml).expect("parse session xml");
        assert_eq!(parsed, data);
        assert_eq!(parse_untitled_number("new 2"), Some(2));
        assert_eq!(parse_untitled_number("notes.txt"), None);
    }

    #[test]
    fn writes_and_cleans_backups_in_temp_dir() {
        let dir = std::env::temp_dir().join(format!("notespp-session-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(backup_dir(&dir)).unwrap();

        let keep_p = make_backup_path(&dir, "main.rs", 1);
        let orphan_p = make_backup_path(&dir, "old.rs", 99);
        std::fs::write(&keep_p, b"fn main() {}").unwrap();
        std::fs::write(&orphan_p, b"stale").unwrap();

        let session = SessionData {
            active_index: 0,
            snapshot_enabled: true,
            entries: vec![SessionEntry {
                filename: "/tmp/main.rs".to_string(),
                backup_file_path: Some(keep_p.clone()),
                lang: "rust".to_string(),
                encoding: "utf8".to_string(),
                first_visible_line: 0,
                start_pos: 0,
                end_pos: 0,
                is_untitled: false,
            }],
        };
        write_session_file(&dir, &session).unwrap();
        let loaded = load_session_file(&dir).unwrap();
        assert_eq!(loaded, session);

        cleanup_orphan_backups(&dir, &[keep_p.clone()]);
        assert!(keep_p.exists());
        assert!(!orphan_p.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
