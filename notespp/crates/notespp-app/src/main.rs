mod editor;
mod find_bar;
mod find_in_files;

use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;

use editor::{Editor, FindResult};
use find_bar::FindBar;
use find_in_files::FindInFilesWindow;
use notespp_core::encoding::{
    TextEncoding, decode_with_encoding, detect_and_decode, encode_text,
};
use notespp_core::langs::{LanguageDef, detect_language_by_extension, parse_langs_xml};
use notespp_core::session::{
    SessionData, SessionEntry, app_support_dir, backup_dir, cleanup_orphan_backups,
    load_session_file, make_backup_path, parse_untitled_number, write_session_file,
};
use notespp_core::stylers::{StylerTheme, parse_stylers_xml};
use notespp_core::tabs::{OpenTarget, TabId, TabManager};
use notespp_core::{DEFAULT_LANGS_XML, DEFAULT_STYLERS_XML};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, NSObjectProtocol, ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSAlertStyle, NSApplication,
    NSApplicationActivationPolicy, NSApplicationDelegate, NSApplicationTerminateReply,
    NSAutoresizingMaskOptions, NSBackingStoreType, NSBox, NSBoxType, NSButton, NSColor,
    NSControl, NSControlStateValueOff, NSControlStateValueOn, NSControlTextEditingDelegate,
    NSEventModifierFlags, NSFont, NSMenu, NSMenuItem, NSModalResponseOK, NSOpenPanel, NSSavePanel,
    NSTextField, NSTextFieldDelegate, NSTextView, NSView, NSWindow, NSWindowDelegate,
    NSWindowStyleMask,
};
use objc2_foundation::{
    MainThreadMarker, NSArray, NSNotification, NSObject, NSPoint, NSRect, NSSize, NSString,
    NSTimer,
};
use scintilla_sys::{
    NppSciNotification, SCN_MODIFIED, SCN_SAVEPOINTLEFT, SCN_SAVEPOINTREACHED, SCN_UPDATEUI,
};

const TAB_BAR_HEIGHT: f64 = 32.0;
const STATUS_BAR_HEIGHT: f64 = 24.0;

const WELCOME_SNIPPET: &str = r#"// Welcome to Notes++ (macOS Rust + Scintilla + Lexilla)
//
// Step 3: Multi-tab documents + unsaved-change prompts
// Try Cmd+N (New Tab), Cmd+O (Open), Cmd+W (Close Tab), Cmd+Shift+]/[ (Switch Tabs).

fn greet(target: &str) -> String {
    let mut lines = Vec::new();
    for i in 1..=3 {
        lines.push(format!("[{i}] Hello, {target}!"));
    }
    lines.join("\n")
}

fn main() {
    println!("{}", greet("Notes++"));
}
"#;

const MENU_LANGS: &[(&str, &str)] = &[
    ("Plain Text", "normal"),
    ("Rust", "rust"),
    ("C++", "cpp"),
    ("C", "c"),
    ("Python", "python"),
    ("JavaScript", "javascript"),
    ("JSON", "json"),
    ("XML", "xml"),
    ("HTML", "html"),
    ("SQL", "sql"),
    ("Bash", "bash"),
    ("YAML", "yaml"),
    ("Markdown", "markdown"),
];

const CONVERT_ENCODINGS: &[(&str, &str)] = &[
    ("Convert to UTF-8", "utf8"),
    ("Convert to UTF-8-BOM", "utf8-bom"),
    ("Convert to UTF-16 LE BOM", "utf16-le"),
    ("Convert to UTF-16 BE BOM", "utf16-be"),
    ("Convert to ANSI (Windows-1252)", "windows-1252"),
];

const REOPEN_ENCODINGS: &[(&str, &str)] = &[
    ("UTF-8", "utf8"),
    ("ANSI (Windows-1252)", "windows-1252"),
    ("ISO-8859-15", "iso-8859-15"),
    ("Windows-1251 (Cyrillic)", "windows-1251"),
    ("Shift_JIS (Japanese)", "shift_jis"),
    ("GBK (Simplified Chinese)", "gbk"),
    ("Big5 (Traditional Chinese)", "big5"),
    ("EUC-KR (Korean)", "euc-kr"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SaveChoice {
    Save,
    DontSave,
    Cancel,
}

struct AppState {
    mtm: MainThreadMarker,
    window: Retained<NSWindow>,
    tab_strip: Retained<NSView>,
    find_bar: FindBar,
    status_label: Retained<NSTextField>,
    editor: Editor,
    tabs: TabManager,
    langs: Vec<LanguageDef>,
    theme: StylerTheme,
    delegate_target: Option<Retained<NotesAppDelegate>>,
    allow_close_without_prompt: bool,
    session_dir: PathBuf,
    snapshot_enabled: bool,
    snapshot_menu_item: Option<Retained<NSMenuItem>>,
    backup_timer: Option<Retained<NSTimer>>,
    active_backup_dirty: bool,
    find_in_files: Option<FindInFilesWindow>,
}

impl AppState {
    fn layout_views(&self) {
        let Some(content) = self.window.contentView() else {
            return;
        };
        let bounds = content.bounds();
        let w = bounds.size.width;
        let h = bounds.size.height;
        let find_h = self.find_bar.desired_height();

        self.tab_strip.setFrame(NSRect::new(
            NSPoint::new(0.0, h - TAB_BAR_HEIGHT),
            NSSize::new(w, TAB_BAR_HEIGHT),
        ));
        self.find_bar
            .layout(w, h - TAB_BAR_HEIGHT - find_h);

        let ed_h = (h - TAB_BAR_HEIGHT - find_h - STATUS_BAR_HEIGHT).max(60.0);
        let sci_nsview: &NSView = unsafe { &*(self.editor.nsview_ptr() as *const NSView) };
        sci_nsview.setFrame(NSRect::new(
            NSPoint::new(0.0, STATUS_BAR_HEIGHT),
            NSSize::new(w, ed_h),
        ));

        self.status_label.setFrame(NSRect::new(
            NSPoint::new(0.0, 0.0),
            NSSize::new(w, STATUS_BAR_HEIGHT),
        ));
    }

    fn show_find_bar(&mut self, replace_mode: bool) {
        if let Some(sel_text) = self.editor.selected_single_line_text() {
            self.find_bar
                .find_field
                .setStringValue(&NSString::from_str(&sel_text));
        }
        self.find_bar.set_mode(true, replace_mode);
        self.find_bar.set_info("", false);
        self.layout_views();
        self.window
            .makeFirstResponder(Some(&*self.find_bar.find_field));
        unsafe { self.find_bar.find_field.selectText(None) };
    }

    fn close_find_bar(&mut self) {
        if !self.find_bar.visible {
            return;
        }
        self.find_bar.set_mode(false, false);
        self.layout_views();
        let sci_view: &NSView = unsafe { &*(self.editor.nsview_ptr() as *const NSView) };
        self.window.makeFirstResponder(Some(sci_view));
    }

    fn run_find(&mut self, forward: bool) {
        if !self.find_bar.visible {
            self.show_find_bar(false);
        }
        let query = self.find_bar.query();
        if query.is_empty() {
            self.find_bar.set_info("", false);
            return;
        }
        let opts = self.find_bar.options();
        match self.editor.find_next(&query, opts, forward) {
            FindResult::Found { .. } => {
                self.find_bar.set_info("", false);
                self.update_status();
            }
            FindResult::NotFound => {
                self.find_bar.set_info("Not found", false);
            }
            FindResult::InvalidRegex(err) => {
                self.find_bar.set_info(&format!("Regex error: {err}"), true);
            }
        }
    }

    fn run_count(&self) {
        let query = self.find_bar.query();
        if query.is_empty() {
            self.find_bar.set_info("", false);
            return;
        }
        match self.editor.count_matches(&query, self.find_bar.options()) {
            Ok(n) => self.find_bar.set_info(&format!("{n} match(es)"), false),
            Err(err) => self.find_bar.set_info(&format!("Regex error: {err}"), true),
        }
    }

    fn run_replace_current(&mut self) {
        let query = self.find_bar.query();
        if query.is_empty() {
            return;
        }
        let repl = self.find_bar.replacement();
        let opts = self.find_bar.options();
        match self.editor.replace_current(&query, &repl, opts) {
            FindResult::Found { .. } => self.find_bar.set_info("Replaced", false),
            FindResult::NotFound => self.find_bar.set_info("No more matches", false),
            FindResult::InvalidRegex(err) => {
                self.find_bar.set_info(&format!("Regex error: {err}"), true);
            }
        }
    }

    fn run_replace_all(&mut self) {
        let query = self.find_bar.query();
        if query.is_empty() {
            return;
        }
        let repl = self.find_bar.replacement();
        let opts = self.find_bar.options();
        match self.editor.replace_all(&query, &repl, opts) {
            Ok(n) => self.find_bar.set_info(&format!("Replaced {n}"), false),
            Err(err) => self.find_bar.set_info(&format!("Regex error: {err}"), true),
        }
    }

    fn sync_active_tab_from_editor(&mut self) {
        let modified = self.editor.is_modified();
        let len = self.editor.text_length();
        let (anchor, pos, first_line) = self.editor.capture_view_state();
        if let Some(tab) = self.tabs.active_tab_mut() {
            tab.modified = modified;
            if modified || len > 0 {
                tab.is_empty_initial = false;
            }
            tab.anchor = anchor;
            tab.current_pos = pos;
            tab.first_visible_line = first_line;
        }
    }

    fn load_active_tab_into_editor(&self) {
        let Some(tab) = self.tabs.active_tab() else {
            return;
        };
        self.editor.set_doc_pointer(tab.doc_ptr);
        self.editor
            .apply_language(&tab.lang, &self.langs, &self.theme);
        self.editor
            .restore_view_state(tab.anchor, tab.current_pos, tab.first_visible_line);
        self.editor.update_line_number_margin();
    }

    fn update_title(&self) {
        let Some(tab) = self.tabs.active_tab() else {
            self.window.setTitle(&NSString::from_str("Notes++"));
            self.window.setDocumentEdited(false);
            return;
        };
        let dot = if tab.modified { "* " } else { "" };
        let title = NSString::from_str(&format!("{dot}Notes++ — {}", tab.display_name()));
        self.window.setTitle(&title);
        self.window.setDocumentEdited(tab.modified);
    }

    fn update_status(&self) {
        let (line, col) = self.editor.cursor_line_col();
        let total = self.editor.line_count();
        let eol = self.editor.eol_mode().label();
        let (lang_id, enc_label) = self
            .tabs
            .active_tab()
            .map(|t| (t.lang.as_str(), t.encoding.label()))
            .unwrap_or(("normal", "UTF-8"));
        let lang_label = MENU_LANGS
            .iter()
            .find(|(_, id)| *id == lang_id)
            .map(|(label, _)| *label)
            .unwrap_or(lang_id);

        let text = format!(
            "  Ln {line}, Col {col}   |   Lines: {total}   |   {enc_label}   |   {eol}   |   {lang_label}"
        );
        self.status_label.setStringValue(&NSString::from_str(&text));
    }

    fn rebuild_tab_bar(&self) {
        let subviews = self.tab_strip.subviews();
        let count = subviews.count();
        for i in (0..count).rev() {
            subviews.objectAtIndex(i).removeFromSuperview();
        }

        let Some(target) = self.delegate_target.as_ref() else {
            return;
        };

        let active_id = self.tabs.active_tab().map(|t| t.id);
        let mut x = 6.0;
        let tab_h = 26.0;
        let tab_y = 3.0;

        for tab in self.tabs.tabs() {
            let is_active = Some(tab.id) == active_id;
            let name = tab.display_name();
            let label = if tab.modified {
                format!("● {name}")
            } else {
                name
            };
            let est_width = ((label.chars().count() as f64) * 7.5 + 42.0).clamp(96.0, 200.0);

            let container = NSBox::initWithFrame(
                NSBox::alloc(self.mtm),
                NSRect::new(NSPoint::new(x, tab_y), NSSize::new(est_width, tab_h)),
            );
            container.setBoxType(NSBoxType::Custom);
            container.setBorderWidth(0.0);
            container.setCornerRadius(5.0);
            container.setContentViewMargins(NSSize::new(0.0, 0.0));
            let bg = if is_active {
                NSColor::controlBackgroundColor()
            } else {
                NSColor::clearColor()
            };
            container.setFillColor(&bg);

            let close_w = 20.0;
            let title_btn = NSButton::initWithFrame(
                NSButton::alloc(self.mtm),
                NSRect::new(
                    NSPoint::new(4.0, 1.0),
                    NSSize::new(est_width - close_w - 6.0, tab_h - 2.0),
                ),
            );
            title_btn.setBordered(false);
            title_btn.setTitle(&NSString::from_str(&label));
            let font = if is_active {
                NSFont::systemFontOfSize_weight(12.0, 0.3)
            } else {
                NSFont::systemFontOfSize(12.0)
            };
            title_btn.setFont(Some(&font));
            title_btn.setTag(tab.id.0 as isize);
            unsafe {
                title_btn.setTarget(Some(&**target));
                title_btn.setAction(Some(sel!(selectTabAction:)));
            }
            container.addSubview(&title_btn);

            let close_btn = NSButton::initWithFrame(
                NSButton::alloc(self.mtm),
                NSRect::new(
                    NSPoint::new(est_width - close_w - 2.0, 3.0),
                    NSSize::new(close_w, tab_h - 6.0),
                ),
            );
            close_btn.setBordered(false);
            close_btn.setTitle(&NSString::from_str("×"));
            close_btn.setFont(Some(&NSFont::systemFontOfSize(13.0)));
            close_btn.setTag(tab.id.0 as isize);
            unsafe {
                close_btn.setTarget(Some(&**target));
                close_btn.setAction(Some(sel!(closeTabAction:)));
            }
            container.addSubview(&close_btn);

            self.tab_strip.addSubview(&container);
            x += est_width + 4.0;
        }

        let plus_btn = NSButton::initWithFrame(
            NSButton::alloc(self.mtm),
            NSRect::new(NSPoint::new(x + 2.0, 4.0), NSSize::new(24.0, 24.0)),
        );
        plus_btn.setBordered(false);
        plus_btn.setTitle(&NSString::from_str("+"));
        plus_btn.setFont(Some(&NSFont::systemFontOfSize(16.0)));
        unsafe {
            plus_btn.setTarget(Some(&**target));
            plus_btn.setAction(Some(sel!(newDocumentAction:)));
        }
        self.tab_strip.addSubview(&plus_btn);
    }

    fn backup_active_tab_if_needed(&mut self) {
        if !self.snapshot_enabled {
            return;
        }
        self.sync_active_tab_from_editor();
        let Some(active) = self.tabs.active_tab() else {
            return;
        };
        let tab_id = active.id;
        let is_dirty = active.modified;
        let existing_backup = active.backup_path.clone();
        let display = active.display_name();

        if is_dirty {
            let text = self.editor.get_text();
            let bdir = backup_dir(&self.session_dir);
            let _ = std::fs::create_dir_all(&bdir);
            let bpath = existing_backup
                .unwrap_or_else(|| make_backup_path(&self.session_dir, &display, tab_id.0));
            if std::fs::write(&bpath, text.as_bytes()).is_ok() {
                if let Some(tab) = self.tabs.find_by_id_mut(tab_id) {
                    tab.backup_path = Some(bpath);
                }
            }
        } else if let Some(bpath) = existing_backup {
            let _ = std::fs::remove_file(&bpath);
            if let Some(tab) = self.tabs.find_by_id_mut(tab_id) {
                tab.backup_path = None;
            }
        }
        self.active_backup_dirty = false;
    }

    fn persist_session(&mut self) {
        self.sync_active_tab_from_editor();
        if self.snapshot_enabled {
            self.backup_active_tab_if_needed();
        }
        let entries: Vec<SessionEntry> = self
            .tabs
            .tabs()
            .iter()
            .filter_map(|t| {
                if t.path.is_none() && !t.modified && t.is_empty_initial && self.tabs.tabs().len() > 1 {
                    return None;
                }
                let filename = match &t.path {
                    Some(p) => p.to_string_lossy().into_owned(),
                    None => t.display_name(),
                };
                Some(SessionEntry {
                    filename,
                    backup_file_path: if self.snapshot_enabled && t.modified {
                        t.backup_path.clone()
                    } else {
                        None
                    },
                    lang: t.lang.clone(),
                    encoding: t.encoding.id().to_string(),
                    first_visible_line: t.first_visible_line,
                    start_pos: t.anchor,
                    end_pos: t.current_pos,
                    is_untitled: t.path.is_none(),
                })
            })
            .collect();

        let keep: Vec<PathBuf> = entries
            .iter()
            .filter_map(|e| e.backup_file_path.clone())
            .collect();
        let active_index = self
            .tabs
            .active_index()
            .min(entries.len().saturating_sub(1));

        let data = SessionData {
            active_index,
            entries,
            snapshot_enabled: self.snapshot_enabled,
        };
        let _ = write_session_file(&self.session_dir, &data);
        cleanup_orphan_backups(&self.session_dir, &keep);
    }

    fn restore_session(&mut self) -> bool {
        let Some(session) = load_session_file(&self.session_dir) else {
            return false;
        };
        self.snapshot_enabled = session.snapshot_enabled;
        if session.entries.is_empty() {
            return false;
        }

        let mut restored_ids = Vec::new();
        for entry in session.entries {
            if entry.is_untitled {
                let Some(bpath) = entry.backup_file_path.as_ref().filter(|p| p.exists()) else {
                    continue;
                };
                let Ok(bytes) = std::fs::read(bpath) else {
                    continue;
                };
                let text = String::from_utf8_lossy(&bytes).into_owned();
                let num = parse_untitled_number(&entry.filename).unwrap_or(1);
                let encoding = TextEncoding::from_id(&entry.encoding);
                let doc_ptr = self.editor.create_document();
                let id = self.tabs.add_restored_untitled(
                    num,
                    &entry.lang,
                    encoding,
                    doc_ptr,
                    Some(bpath.clone()),
                    true,
                    entry.start_pos,
                    entry.end_pos,
                    entry.first_visible_line,
                );
                self.editor.set_doc_pointer(doc_ptr);
                self.editor.set_text_with_dirty(&text, true);
                restored_ids.push(id);
            } else {
                let path = PathBuf::from(&entry.filename);
                let backup = entry.backup_file_path.as_ref().filter(|p| p.exists()).cloned();
                let mut encoding = TextEncoding::from_id(&entry.encoding);
                let (text, dirty) = if let Some(ref bpath) = backup {
                    match std::fs::read(bpath) {
                        Ok(bytes) => (String::from_utf8_lossy(&bytes).into_owned(), true),
                        Err(_) => continue,
                    }
                } else {
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            if entry.encoding.is_empty() {
                                let (det, decoded) = detect_and_decode(&bytes);
                                encoding = det;
                                (decoded, false)
                            } else {
                                (decode_with_encoding(&bytes, encoding), false)
                            }
                        }
                        Err(_) => continue,
                    }
                };
                let doc_ptr = self.editor.create_document();
                let id = self.tabs.add_restored_file(
                    path,
                    &entry.lang,
                    encoding,
                    doc_ptr,
                    backup,
                    dirty,
                    entry.start_pos,
                    entry.end_pos,
                    entry.first_visible_line,
                );
                self.editor.set_doc_pointer(doc_ptr);
                self.editor.set_text_with_dirty(&text, dirty);
                restored_ids.push(id);
            }
        }

        if restored_ids.is_empty() {
            return false;
        }

        let target_idx = session.active_index.min(restored_ids.len() - 1);
        let target_id = restored_ids[target_idx];
        self.tabs.select(target_id);
        self.load_active_tab_into_editor();
        self.update_title();
        self.update_status();
        self.rebuild_tab_bar();
        true
    }

    fn select_tab(&mut self, id: TabId) {
        if self.tabs.active_tab().map(|t| t.id) == Some(id) {
            return;
        }
        self.backup_active_tab_if_needed();
        self.sync_active_tab_from_editor();
        if self.tabs.select(id) {
            self.load_active_tab_into_editor();
            self.update_title();
            self.update_status();
            self.rebuild_tab_bar();
        }
    }

    fn select_next_tab(&mut self) {
        self.backup_active_tab_if_needed();
        self.sync_active_tab_from_editor();
        if self.tabs.select_next().is_some() {
            self.load_active_tab_into_editor();
            self.update_title();
            self.update_status();
            self.rebuild_tab_bar();
        }
    }

    fn select_prev_tab(&mut self) {
        self.backup_active_tab_if_needed();
        self.sync_active_tab_from_editor();
        if self.tabs.select_prev().is_some() {
            self.load_active_tab_into_editor();
            self.update_title();
            self.update_status();
            self.rebuild_tab_bar();
        }
    }

    fn set_language(&mut self, lang_name: &str) {
        if let Some(tab) = self.tabs.active_tab_mut() {
            tab.lang = lang_name.to_string();
        }
        self.editor
            .apply_language(lang_name, &self.langs, &self.theme);
        self.update_status();
        self.persist_session();
    }

    fn new_document(&mut self) {
        self.backup_active_tab_if_needed();
        self.sync_active_tab_from_editor();
        let doc_ptr = self.editor.create_document();
        self.tabs.add_untitled("normal", doc_ptr);
        self.load_active_tab_into_editor();
        self.update_title();
        self.update_status();
        self.rebuild_tab_bar();
        self.persist_session();
    }

    fn open_path(&mut self, path: PathBuf) {
        let path = std::path::absolute(&path).unwrap_or(path);
        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(err) => {
                show_error(self.mtm, "Open Failed", &format!("{err}"));
                return;
            }
        };
        let (detected_enc, text) = detect_and_decode(&bytes);
        let detected = path
            .extension()
            .and_then(|e| e.to_str())
            .and_then(|ext| detect_language_by_extension(&self.langs, ext))
            .map(|l| l.name.clone())
            .unwrap_or_else(|| "normal".to_string());

        self.backup_active_tab_if_needed();
        self.sync_active_tab_from_editor();
        let editor = &self.editor;
        match self.tabs.plan_open(&path, &detected, || editor.create_document()) {
            OpenTarget::FocusExisting(_) => {
                self.load_active_tab_into_editor();
            }
            OpenTarget::ReuseActive(_) | OpenTarget::CreateNew(_) => {
                self.load_active_tab_into_editor();
                self.editor.set_text(&text);
                if let Some(tab) = self.tabs.active_tab_mut() {
                    tab.encoding = detected_enc;
                    tab.modified = false;
                    tab.is_empty_initial = false;
                    if let Some(old_bak) = tab.backup_path.take() {
                        let _ = std::fs::remove_file(old_bak);
                    }
                }
            }
        }
        self.update_title();
        self.update_status();
        self.rebuild_tab_bar();
        self.persist_session();
    }

    fn convert_active_encoding(&mut self, target: TextEncoding) {
        let current = self
            .tabs
            .active_tab()
            .map(|t| t.encoding)
            .unwrap_or(TextEncoding::Utf8);
        if current == target {
            return;
        }
        let text = self.editor.get_text();
        let (anchor, pos, first_line) = self.editor.capture_view_state();
        self.editor.set_text_with_dirty(&text, true);
        self.editor.restore_view_state(anchor, pos, first_line);
        if let Some(tab) = self.tabs.active_tab_mut() {
            tab.encoding = target;
            tab.modified = true;
            tab.is_empty_initial = false;
        }
        self.active_backup_dirty = true;
        self.update_title();
        self.update_status();
        self.rebuild_tab_bar();
        self.persist_session();
    }

    fn reopen_active_with_encoding(&mut self, target: TextEncoding) {
        let Some(path) = self.tabs.active_tab().and_then(|t| t.path.clone()) else {
            show_error(
                self.mtm,
                "Cannot Reopen",
                "This tab has not been saved to a file on disk yet. Use 'Convert to ...' instead.",
            );
            return;
        };
        if self.editor.is_modified() {
            let alert = NSAlert::new(self.mtm);
            alert.setAlertStyle(NSAlertStyle::Warning);
            alert.setMessageText(&NSString::from_str("Discard unsaved changes and reopen?"));
            alert.setInformativeText(&NSString::from_str(&format!(
                "Reopening \"{}\" with {} will reload bytes from disk.",
                path.display(),
                target.label()
            )));
            alert.addButtonWithTitle(&NSString::from_str("Reopen"));
            let cancel = alert.addButtonWithTitle(&NSString::from_str("Cancel"));
            cancel.setKeyEquivalent(&NSString::from_str("\u{1b}"));
            if alert.runModal() != NSAlertFirstButtonReturn {
                return;
            }
        }

        let bytes = match std::fs::read(&path) {
            Ok(b) => b,
            Err(err) => {
                show_error(self.mtm, "Reopen Failed", &format!("{err}"));
                return;
            }
        };
        let text = decode_with_encoding(&bytes, target);
        self.editor.set_text(&text);
        if let Some(tab) = self.tabs.active_tab_mut() {
            tab.encoding = target;
            tab.modified = false;
            tab.is_empty_initial = false;
            if let Some(bak) = tab.backup_path.take() {
                let _ = std::fs::remove_file(bak);
            }
        }
        self.active_backup_dirty = false;
        self.update_title();
        self.update_status();
        self.rebuild_tab_bar();
        self.persist_session();
    }

    fn save_active_to_path(&mut self, path: PathBuf) -> bool {
        let text = self.editor.get_text();
        let mut target_enc = self
            .tabs
            .active_tab()
            .map(|t| t.encoding)
            .unwrap_or(TextEncoding::Utf8);
        let (mut bytes, had_unmappable) = encode_text(&text, target_enc);
        if had_unmappable {
            let alert = NSAlert::new(self.mtm);
            alert.setAlertStyle(NSAlertStyle::Warning);
            alert.setMessageText(&NSString::from_str(&format!(
                "Some characters cannot be encoded as {}.",
                target_enc.label()
            )));
            alert.setInformativeText(&NSString::from_str(
                "Choose 'Save as UTF-8' to preserve all characters, or 'Save Lossy' to replace unsupported characters.",
            ));
            alert.addButtonWithTitle(&NSString::from_str("Save as UTF-8"));
            alert.addButtonWithTitle(&NSString::from_str("Save Lossy"));
            let cancel = alert.addButtonWithTitle(&NSString::from_str("Cancel"));
            cancel.setKeyEquivalent(&NSString::from_str("\u{1b}"));

            let resp = alert.runModal();
            if resp == NSAlertFirstButtonReturn {
                target_enc = TextEncoding::Utf8;
                (bytes, _) = encode_text(&text, target_enc);
            } else if resp != NSAlertSecondButtonReturn {
                return false;
            }
        }

        match std::fs::write(&path, &bytes) {
            Ok(()) => {
                self.editor.set_save_point();
                if let Some(tab) = self.tabs.active_tab_mut() {
                    tab.path = Some(path);
                    tab.untitled_number = None;
                    tab.encoding = target_enc;
                    tab.modified = false;
                    tab.is_empty_initial = false;
                    if let Some(bak) = tab.backup_path.take() {
                        let _ = std::fs::remove_file(bak);
                    }
                }
                self.active_backup_dirty = false;
                self.update_title();
                self.update_status();
                self.rebuild_tab_bar();
                self.persist_session();
                true
            }
            Err(err) => {
                show_error(self.mtm, "Save Failed", &format!("{err}"));
                false
            }
        }
    }

    fn open_dialog(&mut self) {
        let panel = NSOpenPanel::openPanel(self.mtm);
        panel.setCanChooseFiles(true);
        panel.setCanChooseDirectories(false);
        panel.setAllowsMultipleSelection(true);
        if panel.runModal() == NSModalResponseOK {
            let urls = panel.URLs();
            for i in 0..urls.count() {
                let url = urls.objectAtIndex(i);
                if let Some(ns_path) = url.path() {
                    self.open_path(PathBuf::from(ns_path.to_string()));
                }
            }
        }
    }

    fn save(&mut self) -> bool {
        let existing_path = self.tabs.active_tab().and_then(|t| t.path.clone());
        if let Some(path) = existing_path {
            self.save_active_to_path(path)
        } else {
            self.save_as_dialog()
        }
    }

    fn save_as_dialog(&mut self) -> bool {
        let panel = NSSavePanel::savePanel(self.mtm);
        let default_name = self
            .tabs
            .active_tab()
            .and_then(|t| t.path.as_ref())
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| "untitled.txt".to_string());
        panel.setNameFieldStringValue(&NSString::from_str(&default_name));
        if panel.runModal() == NSModalResponseOK {
            if let Some(url) = panel.URL() {
                if let Some(ns_path) = url.path() {
                    return self.save_active_to_path(PathBuf::from(ns_path.to_string()));
                }
            }
        }
        false
    }

    fn save_all(&mut self) {
        let Some(orig_id) = self.tabs.active_tab().map(|t| t.id) else {
            return;
        };
        let dirty_ids = {
            self.sync_active_tab_from_editor();
            self.tabs.dirty_tab_ids()
        };
        for id in dirty_ids {
            self.select_tab(id);
            if !self.save() {
                break;
            }
        }
        if self.tabs.find_by_id(orig_id).is_some() {
            self.select_tab(orig_id);
        }
    }

    fn close_tab(&mut self, id: TabId) {
        self.sync_active_tab_from_editor();
        let Some((name, is_dirty)) = self
            .tabs
            .find_by_id(id)
            .map(|t| (t.display_name(), t.modified))
        else {
            return;
        };

        if is_dirty {
            self.select_tab(id);
            match prompt_save_changes(self.mtm, &name) {
                SaveChoice::Save => {
                    if !self.save() {
                        return;
                    }
                }
                SaveChoice::DontSave => {}
                SaveChoice::Cancel => return,
            }
        }

        // If closing the last tab, create a fresh empty tab first so ScintillaView always has a doc.
        if self.tabs.tabs().len() == 1 {
            let fresh_doc = self.editor.create_document();
            self.tabs.add_untitled("normal", fresh_doc);
            self.load_active_tab_into_editor();
        }

        let was_active = self.tabs.active_tab().map(|t| t.id) == Some(id);
        if let Some(removed) = self.tabs.remove_tab(id) {
            if let Some(bak) = removed.backup_path {
                let _ = std::fs::remove_file(bak);
            }
            if was_active {
                self.load_active_tab_into_editor();
            }
            self.editor.release_document(removed.doc_ptr);
        }
        self.update_title();
        self.update_status();
        self.rebuild_tab_bar();
        self.persist_session();
    }

    /// Snapshots session if enabled, or prompts for dirty tabs if disabled.
    fn confirm_close_all(&mut self) -> bool {
        if self.allow_close_without_prompt {
            return true;
        }
        if self.snapshot_enabled {
            self.persist_session();
            self.allow_close_without_prompt = true;
            return true;
        }
        self.sync_active_tab_from_editor();
        let dirty_ids = self.tabs.dirty_tab_ids();
        for id in dirty_ids {
            let Some(name) = self.tabs.find_by_id(id).map(|t| t.display_name()) else {
                continue;
            };
            self.select_tab(id);
            match prompt_save_changes(self.mtm, &name) {
                SaveChoice::Save => {
                    if !self.save() {
                        return false;
                    }
                }
                SaveChoice::DontSave => {
                    if let Some(t) = self.tabs.find_by_id_mut(id) {
                        t.modified = false;
                        if let Some(bak) = t.backup_path.take() {
                            let _ = std::fs::remove_file(bak);
                        }
                    }
                }
                SaveChoice::Cancel => return false,
            }
        }
        self.persist_session();
        self.allow_close_without_prompt = true;
        true
    }

    fn toggle_snapshot(&mut self) {
        self.snapshot_enabled = !self.snapshot_enabled;
        if let Some(item) = self.snapshot_menu_item.as_ref() {
            item.setState(if self.snapshot_enabled {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
        }
        self.persist_session();
    }

    fn open_find_in_files_window(&mut self) {
        if self.find_in_files.is_none() {
            let target = self.delegate_target.clone().expect("delegate target");
            let target_any: &AnyObject =
                unsafe { &*(&*target as *const NotesAppDelegate as *const AnyObject) };
            let fif = FindInFilesWindow::new(self.mtm, target_any);
            if let Some(sel) = self.editor.selected_single_line_text() {
                fif.find_field.setStringValue(&NSString::from_str(&sel));
            }
            self.find_in_files = Some(fif);
        }
        if let Some(fif) = self.find_in_files.as_ref() {
            fif.show();
        }
    }

    fn fif_browse(&mut self) {
        if let Some(fif) = self.find_in_files.as_ref() {
            fif.browse();
        }
    }

    fn fif_start(&mut self) {
        let target = self.delegate_target.clone().expect("delegate target");
        let target_any: &AnyObject =
            unsafe { &*(&*target as *const NotesAppDelegate as *const AnyObject) };
        if let Some(fif) = self.find_in_files.as_mut() {
            fif.start_search(target_any);
        }
    }

    fn fif_cancel(&mut self) {
        if let Some(fif) = self.find_in_files.as_mut() {
            fif.cancel_search();
        }
    }

    fn fif_poll(&mut self) {
        let target = self.delegate_target.clone().expect("delegate target");
        let target_any: &AnyObject =
            unsafe { &*(&*target as *const NotesAppDelegate as *const AnyObject) };
        if let Some(fif) = self.find_in_files.as_mut() {
            fif.poll(self.mtm, target_any);
        }
    }

    fn fif_open_result(&mut self, idx: usize) {
        let Some(m) = self
            .find_in_files
            .as_ref()
            .and_then(|fif| fif.results.borrow().get(idx).cloned())
        else {
            return;
        };
        let path = m.path.clone();
        let line = m.line_number;
        let sc = m.match_start_char;
        let lc = m.match_len_char;
        self.open_path(path);
        self.editor.goto_line_col(line, sc, lc);
        self.window.makeKeyAndOrderFront(None);
        let sci_view: &NSView = unsafe { &*(self.editor.nsview_ptr() as *const NSView) };
        self.window.makeFirstResponder(Some(sci_view));
    }

    fn fif_close(&mut self) {
        if let Some(fif) = self.find_in_files.as_mut() {
            fif.cancel_search();
            fif.window.close();
        }
    }
}

fn prompt_save_changes(mtm: MainThreadMarker, display_name: &str) -> SaveChoice {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(&format!(
        "Do you want to save changes to \"{display_name}\"?"
    )));
    alert.setInformativeText(&NSString::from_str(
        "Your changes will be lost if you don't save them.",
    ));
    alert.addButtonWithTitle(&NSString::from_str("Save"));
    alert.addButtonWithTitle(&NSString::from_str("Don't Save"));
    let cancel_btn = alert.addButtonWithTitle(&NSString::from_str("Cancel"));
    cancel_btn.setKeyEquivalent(&NSString::from_str("\u{1b}"));

    let resp = alert.runModal();
    if resp == NSAlertFirstButtonReturn {
        SaveChoice::Save
    } else if resp == NSAlertSecondButtonReturn {
        SaveChoice::DontSave
    } else {
        SaveChoice::Cancel
    }
}

fn show_error(mtm: MainThreadMarker, title: &str, msg: &str) {
    let alert = NSAlert::new(mtm);
    alert.setAlertStyle(NSAlertStyle::Warning);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(msg));
    alert.runModal();
}

unsafe extern "C" fn on_sci_notify(userdata: *mut c_void, notif: *const NppSciNotification) {
    if userdata.is_null() || notif.is_null() {
        return;
    }
    let state_rc = unsafe { &*(userdata as *const Rc<RefCell<AppState>>) };
    let n = unsafe { *notif };
    if let Ok(mut state) = state_rc.try_borrow_mut() {
        match n.code {
            SCN_UPDATEUI | SCN_MODIFIED => {
                if n.lines_added != 0 {
                    state.editor.update_line_number_margin();
                }
                if n.code == SCN_MODIFIED {
                    state.active_backup_dirty = true;
                }
                let prev_mod = state.tabs.active_tab().map(|t| t.modified).unwrap_or(false);
                state.sync_active_tab_from_editor();
                let now_mod = state.tabs.active_tab().map(|t| t.modified).unwrap_or(false);
                state.update_status();
                state.update_title();
                if prev_mod != now_mod {
                    state.rebuild_tab_bar();
                }
            }
            SCN_SAVEPOINTREACHED | SCN_SAVEPOINTLEFT => {
                let prev_mod = state.tabs.active_tab().map(|t| t.modified).unwrap_or(false);
                state.sync_active_tab_from_editor();
                let now_mod = state.tabs.active_tab().map(|t| t.modified).unwrap_or(false);
                state.update_title();
                if prev_mod != now_mod {
                    state.rebuild_tab_bar();
                }
            }
            _ => {}
        }
    }
}

struct DelegateIvars {
    state: RefCell<Option<Rc<RefCell<AppState>>>>,
    notify_userdata: RefCell<Option<Box<Rc<RefCell<AppState>>>>>,
    initial_files: RefCell<Vec<PathBuf>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DelegateIvars]
    struct NotesAppDelegate;

    unsafe impl NSObjectProtocol for NotesAppDelegate {}

    unsafe impl NSControlTextEditingDelegate for NotesAppDelegate {
        #[unsafe(method(control:textView:doCommandBySelector:))]
        unsafe fn control_text_view_do_command_by_selector(
            &self,
            control: &NSControl,
            _text_view: &NSTextView,
            command_selector: Sel,
        ) -> bool {
            if command_selector == sel!(insertNewline:) {
                if let Some(st) = self.ivars().state.borrow().as_ref() {
                    let mut state = st.borrow_mut();
                    let is_repl = std::ptr::eq(
                        control as *const NSControl as *const AnyObject,
                        &*state.find_bar.replace_field as *const NSTextField as *const AnyObject,
                    );
                    if is_repl {
                        state.run_replace_current();
                    } else {
                        state.run_find(true);
                    }
                    return true.into();
                }
            } else if command_selector == sel!(cancelOperation:) {
                if let Some(st) = self.ivars().state.borrow().as_ref() {
                    st.borrow_mut().close_find_bar();
                    return true.into();
                }
            }
            false.into()
        }

        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, _obj: &NSNotification) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow().find_bar.set_info("", false);
            }
        }
    }

    unsafe impl NSTextFieldDelegate for NotesAppDelegate {}

    unsafe impl NSWindowDelegate for NotesAppDelegate {
        #[unsafe(method(windowShouldClose:))]
        fn window_should_close(&self, _sender: &NSWindow) -> Bool {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                if st.borrow_mut().confirm_close_all() {
                    Bool::YES
                } else {
                    Bool::NO
                }
            } else {
                Bool::YES
            }
        }
    }

    unsafe impl NSApplicationDelegate for NotesAppDelegate {
        #[unsafe(method(applicationDidFinishLaunching:))]
        fn did_finish_launching(&self, _notification: &NSNotification) {
            let mtm = MainThreadMarker::from(self);
            let app = NSApplication::sharedApplication(mtm);

            let langs = parse_langs_xml(DEFAULT_LANGS_XML).expect("valid langs.model.xml");
            let theme = parse_stylers_xml(DEFAULT_STYLERS_XML).expect("valid stylers.model.xml");

            let win_rect = NSRect::new(NSPoint::new(140.0, 120.0), NSSize::new(1100.0, 740.0));
            let style = NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable;
            let window = unsafe {
                NSWindow::initWithContentRect_styleMask_backing_defer(
                    NSWindow::alloc(mtm),
                    win_rect,
                    style,
                    NSBackingStoreType::Buffered,
                    false,
                )
            };
            window.setTitle(&NSString::from_str("Notes++"));
            window.setDelegate(Some(ProtocolObject::from_ref(self)));

            let content = window.contentView().expect("window contentView");
            let bounds = content.bounds();

            let tab_strip = NSView::initWithFrame(
                NSView::alloc(mtm),
                NSRect::new(
                    NSPoint::new(0.0, bounds.size.height - TAB_BAR_HEIGHT),
                    NSSize::new(bounds.size.width, TAB_BAR_HEIGHT),
                ),
            );
            tab_strip.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewMinYMargin,
            );
            tab_strip.setWantsLayer(true);
            content.addSubview(&tab_strip);

            let editor_h = (bounds.size.height - TAB_BAR_HEIGHT - STATUS_BAR_HEIGHT).max(100.0);
            let editor = Editor::new(0.0, STATUS_BAR_HEIGHT, bounds.size.width, editor_h);
            let sci_nsview: &NSView = unsafe { &*(editor.nsview_ptr() as *const NSView) };
            content.addSubview(sci_nsview);

            let self_as_any: &AnyObject = unsafe { &*(self as *const NotesAppDelegate as *const AnyObject) };
            let field_delegate: &ProtocolObject<dyn NSTextFieldDelegate> = ProtocolObject::from_ref(self);
            let find_bar = FindBar::new(
                mtm,
                bounds.size.width,
                bounds.size.height - TAB_BAR_HEIGHT,
                self_as_any,
                field_delegate,
            );
            content.addSubview(&find_bar.container);

            let status_label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
            status_label.setFrame(NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(bounds.size.width, STATUS_BAR_HEIGHT),
            ));
            status_label.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewMaxYMargin,
            );
            status_label.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(11.0, 0.0)));
            status_label.setDrawsBackground(true);
            status_label.setBackgroundColor(Some(&NSColor::windowBackgroundColor()));
            content.addSubview(&status_label);

            let initial_doc = editor.get_doc_pointer();
            editor.add_ref_document(initial_doc);

            let tabs = TabManager::new();

            let self_retained: Retained<NotesAppDelegate> =
                unsafe { Retained::retain(self as *const _ as *mut _) }.unwrap();

            let state = Rc::new(RefCell::new(AppState {
                mtm,
                window: window.clone(),
                tab_strip,
                find_bar,
                status_label,
                editor,
                tabs,
                langs,
                theme,
                delegate_target: Some(self_retained),
                allow_close_without_prompt: false,
                session_dir: app_support_dir(),
                snapshot_enabled: true,
                snapshot_menu_item: None,
                backup_timer: None,
                active_backup_dirty: false,
                find_in_files: None,
            }));

            let boxed = Box::new(state.clone());
            let ud_ptr = (&*boxed) as *const Rc<RefCell<AppState>> as *mut c_void;
            state
                .borrow()
                .editor
                .set_notify_callback(Some(on_sci_notify), ud_ptr);

            let initial_files: Vec<PathBuf> =
                self.ivars().initial_files.borrow_mut().drain(..).collect();

            {
                let mut st = state.borrow_mut();
                let restored = st.restore_session();
                if !restored && initial_files.is_empty() {
                    st.tabs.add_untitled("rust", initial_doc);
                    st.load_active_tab_into_editor();
                    st.editor.set_text(WELCOME_SNIPPET);
                    if let Some(tab) = st.tabs.active_tab_mut() {
                        tab.is_empty_initial = false;
                    }
                    st.set_language("rust");
                    st.update_title();
                    st.update_status();
                    st.rebuild_tab_bar();
                } else {
                    if !restored {
                        st.tabs.add_untitled("normal", initial_doc);
                        st.load_active_tab_into_editor();
                    } else {
                        st.editor.release_document(initial_doc);
                    }
                    for path in initial_files {
                        st.open_path(path);
                    }
                }
            }

            let timer = unsafe {
                NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                    5.0,
                    self,
                    sel!(backupTimerAction:),
                    None,
                    true,
                )
            };
            state.borrow_mut().backup_timer = Some(timer);

            *self.ivars().state.borrow_mut() = Some(state);
            *self.ivars().notify_userdata.borrow_mut() = Some(boxed);

            self.build_menus(mtm, &app);

            window.makeKeyAndOrderFront(None);
            let sci_view: &NSView = unsafe {
                &*(self.ivars().state.borrow().as_ref().unwrap().borrow().editor.nsview_ptr()
                    as *const NSView)
            };
            window.makeFirstResponder(Some(sci_view));
            #[allow(deprecated)]
            app.activateIgnoringOtherApps(true);
        }

        #[unsafe(method(applicationShouldTerminate:))]
        fn should_terminate(&self, _sender: &NSApplication) -> NSApplicationTerminateReply {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                if st.borrow_mut().confirm_close_all() {
                    NSApplicationTerminateReply::TerminateNow
                } else {
                    NSApplicationTerminateReply::TerminateCancel
                }
            } else {
                NSApplicationTerminateReply::TerminateNow
            }
        }

        #[unsafe(method(applicationShouldTerminateAfterLastWindowClosed:))]
        fn should_terminate_after_last_window_closed(&self, _sender: &NSApplication) -> Bool {
            Bool::YES
        }

        #[unsafe(method(application:openFiles:))]
        fn application_open_files(&self, _sender: &NSApplication, filenames: &NSArray<NSString>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                let mut state = st.borrow_mut();
                for i in 0..filenames.count() {
                    let s = filenames.objectAtIndex(i).to_string();
                    state.open_path(PathBuf::from(s));
                }
            }
        }

        #[unsafe(method(newDocumentAction:))]
        fn new_document_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().new_document();
            }
        }

        #[unsafe(method(openDocumentAction:))]
        fn open_document_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().open_dialog();
            }
        }

        #[unsafe(method(saveDocumentAction:))]
        fn save_document_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().save();
            }
        }

        #[unsafe(method(saveAsDocumentAction:))]
        fn save_as_document_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().save_as_dialog();
            }
        }

        #[unsafe(method(saveAllAction:))]
        fn save_all_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().save_all();
            }
        }

        #[unsafe(method(closeActiveTabAction:))]
        fn close_active_tab_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                let active_id = st.borrow().tabs.active_tab().map(|t| t.id);
                if let Some(id) = active_id {
                    st.borrow_mut().close_tab(id);
                }
            }
        }

        #[unsafe(method(selectTabAction:))]
        fn select_tab_action(&self, sender: &NSButton) {
            let id = TabId(sender.tag() as u64);
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().select_tab(id);
            }
        }

        #[unsafe(method(closeTabAction:))]
        fn close_tab_action(&self, sender: &NSButton) {
            let id = TabId(sender.tag() as u64);
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().close_tab(id);
            }
        }

        #[unsafe(method(nextTabAction:))]
        fn next_tab_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().select_next_tab();
            }
        }

        #[unsafe(method(prevTabAction:))]
        fn prev_tab_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().select_prev_tab();
            }
        }

        #[unsafe(method(undoAction:))]
        fn undo_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow().editor.undo();
            }
        }

        #[unsafe(method(redoAction:))]
        fn redo_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow().editor.redo();
            }
        }

        #[unsafe(method(cutAction:))]
        fn cut_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow().editor.cut();
            }
        }

        #[unsafe(method(copyAction:))]
        fn copy_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow().editor.copy();
            }
        }

        #[unsafe(method(pasteAction:))]
        fn paste_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow().editor.paste();
            }
        }

        #[unsafe(method(selectAllAction:))]
        fn select_all_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow().editor.select_all();
            }
        }

        #[unsafe(method(selectLanguageAction:))]
        fn select_language_action(&self, sender: &NSMenuItem) {
            let idx = sender.tag() as usize;
            if let Some((_, lang_id)) = MENU_LANGS.get(idx) {
                if let Some(st) = self.ivars().state.borrow().as_ref() {
                    st.borrow_mut().set_language(lang_id);
                }
            }
        }

        #[unsafe(method(convertEncodingAction:))]
        fn convert_encoding_action(&self, sender: &NSMenuItem) {
            let idx = sender.tag() as usize;
            if let Some((_, enc_id)) = CONVERT_ENCODINGS.get(idx) {
                let target = TextEncoding::from_id(enc_id);
                if let Some(st) = self.ivars().state.borrow().as_ref() {
                    st.borrow_mut().convert_active_encoding(target);
                }
            }
        }

        #[unsafe(method(reopenEncodingAction:))]
        fn reopen_encoding_action(&self, sender: &NSMenuItem) {
            let idx = sender.tag() as usize;
            if let Some((_, enc_id)) = REOPEN_ENCODINGS.get(idx) {
                let target = TextEncoding::from_id(enc_id);
                if let Some(st) = self.ivars().state.borrow().as_ref() {
                    st.borrow_mut().reopen_active_with_encoding(target);
                }
            }
        }

        #[unsafe(method(showFindAction:))]
        fn show_find_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().show_find_bar(false);
            }
        }

        #[unsafe(method(showReplaceAction:))]
        fn show_replace_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().show_find_bar(true);
            }
        }

        #[unsafe(method(closeFindBarAction:))]
        fn close_find_bar_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().close_find_bar();
            }
        }

        #[unsafe(method(findNextAction:))]
        fn find_next_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().run_find(true);
            }
        }

        #[unsafe(method(findPrevAction:))]
        fn find_prev_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().run_find(false);
            }
        }

        #[unsafe(method(countMatchesAction:))]
        fn count_matches_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow().run_count();
            }
        }

        #[unsafe(method(replaceCurrentAction:))]
        fn replace_current_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().run_replace_current();
            }
        }

        #[unsafe(method(replaceAllAction:))]
        fn replace_all_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().run_replace_all();
            }
        }

        #[unsafe(method(backupTimerAction:))]
        fn backup_timer_action(&self, _timer: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                let mut state = st.borrow_mut();
                if state.snapshot_enabled && state.active_backup_dirty {
                    state.persist_session();
                }
            }
        }

        #[unsafe(method(toggleSnapshotAction:))]
        fn toggle_snapshot_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().toggle_snapshot();
            }
        }

        #[unsafe(method(showFindInFilesAction:))]
        fn show_find_in_files_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().open_find_in_files_window();
            }
        }

        #[unsafe(method(findInFilesBrowseAction:))]
        fn find_in_files_browse_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().fif_browse();
            }
        }

        #[unsafe(method(findInFilesStartAction:))]
        fn find_in_files_start_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().fif_start();
            }
        }

        #[unsafe(method(findInFilesCancelAction:))]
        fn find_in_files_cancel_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().fif_cancel();
            }
        }

        #[unsafe(method(findInFilesPollAction:))]
        fn find_in_files_poll_action(&self, _timer: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().fif_poll();
            }
        }

        #[unsafe(method(findInFilesOpenResultAction:))]
        fn find_in_files_open_result_action(&self, sender: &NSButton) {
            let idx = sender.tag() as usize;
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().fif_open_result(idx);
            }
        }

        #[unsafe(method(findInFilesCloseAction:))]
        fn find_in_files_close_action(&self, _sender: Option<&AnyObject>) {
            if let Some(st) = self.ivars().state.borrow().as_ref() {
                st.borrow_mut().fif_close();
            }
        }

        #[unsafe(method(aboutAction:))]
        fn about_action(&self, _sender: Option<&AnyObject>) {
            let mtm = MainThreadMarker::from(self);
            let alert = NSAlert::new(mtm);
            alert.setAlertStyle(NSAlertStyle::Informational);
            alert.setMessageText(&NSString::from_str("Notes++"));
            alert.setInformativeText(&NSString::from_str(
                "Cross-platform Rust + Scintilla + Lexilla editor.\nInspired by Notepad++ (GPL-3.0).",
            ));
            alert.runModal();
        }
    }
);

impl NotesAppDelegate {
    fn new(mtm: MainThreadMarker, initial_files: Vec<PathBuf>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(DelegateIvars {
            state: RefCell::new(None),
            notify_userdata: RefCell::new(None),
            initial_files: RefCell::new(initial_files),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn add_item(
        &self,
        mtm: MainThreadMarker,
        menu: &NSMenu,
        title: &str,
        action: Sel,
        key: &str,
        mods: Option<NSEventModifierFlags>,
    ) -> Retained<NSMenuItem> {
        let item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(action),
                &NSString::from_str(key),
            )
        };
        unsafe { item.setTarget(Some(self)) };
        if let Some(m) = mods {
            item.setKeyEquivalentModifierMask(m);
        }
        menu.addItem(&item);
        item
    }

    fn build_menus(&self, mtm: MainThreadMarker, app: &NSApplication) {
        let menubar = NSMenu::new(mtm);

        // App menu
        let app_item = NSMenuItem::new(mtm);
        let app_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Notes++"));
        self.add_item(mtm, &app_menu, "About Notes++", sel!(aboutAction:), "", None);
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let quit_item = unsafe {
            NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str("Quit Notes++"),
                Some(sel!(terminate:)),
                &NSString::from_str("q"),
            )
        };
        app_menu.addItem(&quit_item);
        app_item.setSubmenu(Some(&app_menu));
        menubar.addItem(&app_item);

        // File menu
        let file_item = NSMenuItem::new(mtm);
        let file_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("File"));
        self.add_item(mtm, &file_menu, "New Tab", sel!(newDocumentAction:), "n", None);
        self.add_item(mtm, &file_menu, "Open…", sel!(openDocumentAction:), "o", None);
        self.add_item(
            mtm,
            &file_menu,
            "Close Tab",
            sel!(closeActiveTabAction:),
            "w",
            None,
        );
        file_menu.addItem(&NSMenuItem::separatorItem(mtm));
        self.add_item(mtm, &file_menu, "Save", sel!(saveDocumentAction:), "s", None);
        self.add_item(
            mtm,
            &file_menu,
            "Save As…",
            sel!(saveAsDocumentAction:),
            "S",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Shift),
        );
        self.add_item(
            mtm,
            &file_menu,
            "Save All",
            sel!(saveAllAction:),
            "s",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Option),
        );
        file_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let snap_item = self.add_item(
            mtm,
            &file_menu,
            "Remember Session & Unsaved Backup",
            sel!(toggleSnapshotAction:),
            "",
            None,
        );
        if let Some(st) = self.ivars().state.borrow().as_ref() {
            let enabled = st.borrow().snapshot_enabled;
            snap_item.setState(if enabled {
                NSControlStateValueOn
            } else {
                NSControlStateValueOff
            });
            st.borrow_mut().snapshot_menu_item = Some(snap_item);
        }
        file_item.setSubmenu(Some(&file_menu));
        menubar.addItem(&file_item);

        // Edit menu
        let edit_item = NSMenuItem::new(mtm);
        let edit_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Edit"));
        self.add_item(mtm, &edit_menu, "Undo", sel!(undoAction:), "z", None);
        self.add_item(
            mtm,
            &edit_menu,
            "Redo",
            sel!(redoAction:),
            "Z",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Shift),
        );
        edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
        self.add_item(mtm, &edit_menu, "Cut", sel!(cutAction:), "x", None);
        self.add_item(mtm, &edit_menu, "Copy", sel!(copyAction:), "c", None);
        self.add_item(mtm, &edit_menu, "Paste", sel!(pasteAction:), "v", None);
        self.add_item(mtm, &edit_menu, "Select All", sel!(selectAllAction:), "a", None);
        edit_item.setSubmenu(Some(&edit_menu));
        menubar.addItem(&edit_item);

        // Search menu
        let search_item = NSMenuItem::new(mtm);
        let search_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Search"));
        self.add_item(mtm, &search_menu, "Find…", sel!(showFindAction:), "f", None);
        self.add_item(
            mtm,
            &search_menu,
            "Replace…",
            sel!(showReplaceAction:),
            "h",
            None,
        );
        search_menu.addItem(&NSMenuItem::separatorItem(mtm));
        self.add_item(mtm, &search_menu, "Find Next", sel!(findNextAction:), "g", None);
        self.add_item(
            mtm,
            &search_menu,
            "Find Previous",
            sel!(findPrevAction:),
            "G",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Shift),
        );
        self.add_item(
            mtm,
            &search_menu,
            "Count Matches",
            sel!(countMatchesAction:),
            "g",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Option),
        );
        self.add_item(
            mtm,
            &search_menu,
            "Find in Files…",
            sel!(showFindInFilesAction:),
            "F",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Shift),
        );
        search_item.setSubmenu(Some(&search_menu));
        menubar.addItem(&search_item);

        // Language menu
        let lang_item = NSMenuItem::new(mtm);
        let lang_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Language"));
        for (idx, (label, _)) in MENU_LANGS.iter().enumerate() {
            let item = self.add_item(
                mtm,
                &lang_menu,
                label,
                sel!(selectLanguageAction:),
                "",
                None,
            );
            item.setTag(idx as isize);
        }
        lang_item.setSubmenu(Some(&lang_menu));
        menubar.addItem(&lang_item);

        // Encoding menu
        let enc_item = NSMenuItem::new(mtm);
        let enc_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Encoding"));
        for (idx, (label, _)) in CONVERT_ENCODINGS.iter().enumerate() {
            let item = self.add_item(
                mtm,
                &enc_menu,
                label,
                sel!(convertEncodingAction:),
                "",
                None,
            );
            item.setTag(idx as isize);
        }
        enc_menu.addItem(&NSMenuItem::separatorItem(mtm));
        let reopen_item = NSMenuItem::new(mtm);
        reopen_item.setTitle(&NSString::from_str("Reopen with Encoding"));
        let reopen_menu = NSMenu::initWithTitle(
            NSMenu::alloc(mtm),
            &NSString::from_str("Reopen with Encoding"),
        );
        for (idx, (label, _)) in REOPEN_ENCODINGS.iter().enumerate() {
            let item = self.add_item(
                mtm,
                &reopen_menu,
                label,
                sel!(reopenEncodingAction:),
                "",
                None,
            );
            item.setTag(idx as isize);
        }
        reopen_item.setSubmenu(Some(&reopen_menu));
        enc_menu.addItem(&reopen_item);
        enc_item.setSubmenu(Some(&enc_menu));
        menubar.addItem(&enc_item);

        // Window / Tab navigation menu
        let win_item = NSMenuItem::new(mtm);
        let win_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Window"));
        self.add_item(
            mtm,
            &win_menu,
            "Next Tab",
            sel!(nextTabAction:),
            "]",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Shift),
        );
        self.add_item(
            mtm,
            &win_menu,
            "Previous Tab",
            sel!(prevTabAction:),
            "[",
            Some(NSEventModifierFlags::Command | NSEventModifierFlags::Shift),
        );
        win_item.setSubmenu(Some(&win_menu));
        menubar.addItem(&win_item);

        app.setMainMenu(Some(&menubar));
    }
}

fn main() {
    let initial_files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let mtm = MainThreadMarker::new().expect("must run on main thread");
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);

    let delegate = NotesAppDelegate::new(mtm, initial_files);
    let proto: &ProtocolObject<dyn NSApplicationDelegate> = ProtocolObject::from_ref(&*delegate);
    app.setDelegate(Some(proto));

    app.run();
}
