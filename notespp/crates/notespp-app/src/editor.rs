use std::collections::HashMap;
use std::ffi::{CStr, CString, c_void};

use notespp_core::eol::EolMode;
use notespp_core::langs::{LanguageDef, lexilla_name_for};
use notespp_core::stylers::{StylerTheme, parse_hex_color};
use scintilla_sys as sci;

pub struct Editor {
    raw: *mut sci::NppSciView,
}

impl Editor {
    pub fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        let raw = unsafe { sci::npp_sci_create(x, y, w, h) };
        assert!(!raw.is_null(), "failed to create ScintillaView");
        let ed = Self { raw };
        ed.init_defaults();
        ed
    }

    pub fn nsview_ptr(&self) -> *mut c_void {
        unsafe { sci::npp_sci_nsview(self.raw) }
    }

    pub fn send(&self, msg: u32, wparam: usize, lparam: isize) -> isize {
        unsafe { sci::npp_sci_send(self.raw, msg, wparam, lparam) }
    }

    pub fn set_notify_callback(&self, cb: sci::NppSciNotifyFn, userdata: *mut c_void) {
        unsafe { sci::npp_sci_set_notify_callback(self.raw, cb, userdata) };
    }

    fn init_defaults(&self) {
        self.send(sci::SCI_SETCODEPAGE, sci::SC_CP_UTF8, 0);
        self.send(sci::SCI_SETTABWIDTH, 4, 0);
        self.send(sci::SCI_SETUSETABS, 0, 0);
        self.send(sci::SCI_SETINDENTATIONGUIDES, sci::SC_IV_LOOKBOTH, 0);
        self.send(sci::SCI_SETEOLMODE, sci::SC_EOL_LF, 0);

        // Margin 0: Line numbers
        self.send(sci::SCI_SETMARGINTYPEN, 0, sci::SC_MARGIN_NUMBER);
        self.update_line_number_margin();

        // Margin 2: Code folding
        self.send(sci::SCI_SETMARGINTYPEN, 2, sci::SC_MARGIN_SYMBOL);
        self.send(sci::SCI_SETMARGINMASKN, 2, sci::SC_MASK_FOLDERS);
        self.send(sci::SCI_SETMARGINWIDTHN, 2, 14);
        self.send(sci::SCI_SETMARGINSENSITIVEN, 2, 1);
        self.send(
            sci::SCI_SETAUTOMATICFOLD,
            (sci::SC_AUTOMATICFOLD_SHOW | sci::SC_AUTOMATICFOLD_CLICK | sci::SC_AUTOMATICFOLD_CHANGE)
                as usize,
            0,
        );

        let fold_markers = [
            (sci::SC_MARKNUM_FOLDEROPEN, sci::SC_MARK_BOXMINUS),
            (sci::SC_MARKNUM_FOLDER, sci::SC_MARK_BOXPLUS),
            (sci::SC_MARKNUM_FOLDERSUB, sci::SC_MARK_VLINE),
            (sci::SC_MARKNUM_FOLDERTAIL, sci::SC_MARK_LCORNER),
            (sci::SC_MARKNUM_FOLDEREND, sci::SC_MARK_BOXPLUSCONNECTED),
            (sci::SC_MARKNUM_FOLDEROPENMID, sci::SC_MARK_BOXMINUSCONNECTED),
            (sci::SC_MARKNUM_FOLDERMIDTAIL, sci::SC_MARK_TCORNER),
        ];
        for (num, shape) in fold_markers {
            self.send(sci::SCI_MARKERDEFINE, num, shape);
            self.send(sci::SCI_MARKERSETFORE, num, 0x00FF_FFFF);
            self.send(sci::SCI_MARKERSETBACK, num, 0x0080_8080);
        }
    }

    pub fn update_line_number_margin(&self) {
        let lines = self.line_count().max(1);
        let digits = format!("{lines}").len().max(3);
        let sample = sci::cstr(&format!("_{}", "9".repeat(digits)));
        let width = self.send(
            sci::SCI_TEXTWIDTH,
            sci::STYLE_LINENUMBER,
            sample.as_ptr() as isize,
        );
        self.send(sci::SCI_SETMARGINWIDTHN, 0, width.max(36));
    }

    pub fn set_text(&self, text: &str) {
        self.set_text_with_dirty(text, false);
    }

    pub fn set_text_with_dirty(&self, text: &str, dirty: bool) {
        let eol = EolMode::detect(text);
        self.send(sci::SCI_SETEOLMODE, eol.to_scintilla_mode(), 0);
        if !dirty {
            let c = sci::cstr(text);
            self.send(sci::SCI_SETTEXT, 0, c.as_ptr() as isize);
            self.send(sci::SCI_EMPTYUNDOBUFFER, 0, 0);
            self.send(sci::SCI_SETSAVEPOINT, 0, 0);
        } else {
            let empty = sci::cstr("");
            self.send(sci::SCI_SETTEXT, 0, empty.as_ptr() as isize);
            self.send(sci::SCI_EMPTYUNDOBUFFER, 0, 0);
            self.send(sci::SCI_SETSAVEPOINT, 0, 0);
            if !text.is_empty() {
                self.send(
                    sci::SCI_APPENDTEXT,
                    text.len(),
                    text.as_ptr() as isize,
                );
            } else {
                let sp = sci::cstr(" ");
                self.send(sci::SCI_APPENDTEXT, 1, sp.as_ptr() as isize);
                self.send(sci::SCI_DELETERANGE, 0, 1);
            }
        }
        self.update_line_number_margin();
    }

    pub fn get_text(&self) -> String {
        let len = self.send(sci::SCI_GETTEXTLENGTH, 0, 0).max(0) as usize;
        let mut buf = vec![0u8; len + 1];
        self.send(sci::SCI_GETTEXT, len + 1, buf.as_mut_ptr() as isize);
        unsafe { CStr::from_ptr(buf.as_ptr() as *const i8) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn set_save_point(&self) {
        self.send(sci::SCI_SETSAVEPOINT, 0, 0);
    }

    pub fn is_modified(&self) -> bool {
        self.send(sci::SCI_GETMODIFY, 0, 0) != 0
    }

    pub fn cursor_line_col(&self) -> (isize, isize) {
        let pos = self.send(sci::SCI_GETCURRENTPOS, 0, 0);
        let line = self.send(sci::SCI_LINEFROMPOSITION, pos as usize, 0) + 1;
        let col = self.send(sci::SCI_GETCOLUMN, pos as usize, 0) + 1;
        (line, col)
    }

    pub fn line_count(&self) -> isize {
        self.send(sci::SCI_GETLINECOUNT, 0, 0)
    }

    pub fn text_length(&self) -> isize {
        self.send(sci::SCI_GETTEXTLENGTH, 0, 0)
    }

    pub fn eol_mode(&self) -> EolMode {
        EolMode::from_scintilla_mode(self.send(sci::SCI_GETEOLMODE, 0, 0))
    }

    pub fn get_doc_pointer(&self) -> isize {
        self.send(sci::SCI_GETDOCPOINTER, 0, 0)
    }

    pub fn add_ref_document(&self, doc_ptr: isize) {
        if doc_ptr != 0 {
            self.send(sci::SCI_ADDREFDOCUMENT, 0, doc_ptr);
        }
    }

    pub fn create_document(&self) -> isize {
        self.send(sci::SCI_CREATEDOCUMENT, 0, 0)
    }

    pub fn set_doc_pointer(&self, doc_ptr: isize) {
        self.send(sci::SCI_SETDOCPOINTER, 0, doc_ptr);
        self.update_line_number_margin();
    }

    pub fn release_document(&self, doc_ptr: isize) {
        if doc_ptr != 0 {
            self.send(sci::SCI_RELEASEDOCUMENT, 0, doc_ptr);
        }
    }

    pub fn capture_view_state(&self) -> (isize, isize, isize) {
        let anchor = self.send(sci::SCI_GETANCHOR, 0, 0);
        let pos = self.send(sci::SCI_GETCURRENTPOS, 0, 0);
        let first_line = self.send(sci::SCI_GETFIRSTVISIBLELINE, 0, 0);
        (anchor, pos, first_line)
    }

    pub fn restore_view_state(&self, anchor: isize, pos: isize, first_line: isize) {
        self.send(sci::SCI_SETSEL, anchor.max(0) as usize, pos.max(0));
        self.send(sci::SCI_SETFIRSTVISIBLELINE, first_line.max(0) as usize, 0);
    }

    pub fn apply_language(
        &self,
        npp_lang: &str,
        langs: &[LanguageDef],
        theme: &StylerTheme,
    ) {
        // 1. Reset base style from GlobalStyles
        let font = CString::new("Menlo").unwrap();
        self.send(sci::SCI_STYLESETFONT, sci::STYLE_DEFAULT, font.as_ptr() as isize);
        self.send(sci::SCI_STYLESETSIZE, sci::STYLE_DEFAULT, 13);

        if let Some(def) = theme.global_styles.get("Default Style") {
            if let Some(fg) = def.fg_color {
                self.send(sci::SCI_STYLESETFORE, sci::STYLE_DEFAULT, fg as isize);
            }
            if let Some(bg) = def.bg_color {
                self.send(sci::SCI_STYLESETBACK, sci::STYLE_DEFAULT, bg as isize);
            }
        } else {
            self.send(sci::SCI_STYLESETFORE, sci::STYLE_DEFAULT, 0x0000_0000);
            self.send(sci::SCI_STYLESETBACK, sci::STYLE_DEFAULT, 0x00FF_FFFF);
        }
        self.send(sci::SCI_STYLECLEARALL, 0, 0);

        if let Some(ln) = theme.global_styles.get("Line number margin") {
            if let Some(fg) = ln.fg_color {
                self.send(sci::SCI_STYLESETFORE, sci::STYLE_LINENUMBER, fg as isize);
            }
            if let Some(bg) = ln.bg_color {
                self.send(sci::SCI_STYLESETBACK, sci::STYLE_LINENUMBER, bg as isize);
            }
        }
        if let Some(cur) = theme.global_styles.get("Current line background colour") {
            if let Some(bg) = cur.bg_color {
                self.send(sci::SCI_SETCARETLINEVISIBLE, 1, 0);
                self.send(sci::SCI_SETCARETLINEBACK, bg as usize, 0);
            }
        }
        if let Some(caret) = theme.global_styles.get("Caret colour") {
            if let Some(fg) = caret.fg_color {
                self.send(sci::SCI_SETCARETFORE, fg as usize, 0);
            }
        }
        if let Some(sel) = theme.global_styles.get("Selected text colour") {
            if let Some(bg) = sel.bg_color {
                self.send(sci::SCI_SETSELBACK, 1, bg as isize);
            }
        }
        if let Some(fold_margin) = theme.global_styles.get("Fold margin") {
            if let Some(fg) = fold_margin.fg_color {
                self.send(sci::SCI_SETFOLDMARGINCOLOUR, 1, fg as isize);
            }
            if let Some(bg) = fold_margin.bg_color {
                self.send(sci::SCI_SETFOLDMARGINHICOLOUR, 1, bg as isize);
            }
        }
        if let Some(indent) = theme.global_styles.get("Indent guideline style") {
            if let Some(fg) = indent.fg_color {
                self.send(sci::SCI_STYLESETFORE, sci::STYLE_INDENTGUIDE, fg as isize);
            }
        }

        // 2. Attach Lexilla lexer
        let Some(lex_name) = lexilla_name_for(npp_lang) else {
            unsafe { sci::npp_sci_set_lexer(self.raw, std::ptr::null()) };
            self.send(sci::SCI_COLOURISE, 0, -1);
            return;
        };

        let c_lex = sci::cstr(lex_name);
        unsafe { sci::npp_sci_set_lexer(self.raw, c_lex.as_ptr()) };

        let fold_key = sci::cstr("fold");
        let fold_val = sci::cstr("1");
        self.send(
            sci::SCI_SETPROPERTY,
            fold_key.as_ptr() as usize,
            fold_val.as_ptr() as isize,
        );

        // 3. Apply language keywords & token colors from langs.model.xml + stylers.model.xml
        let lang_def = langs.iter().find(|l| l.name == npp_lang);
        let kw_map: HashMap<&str, &str> = lang_def
            .map(|l| l.keywords.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect())
            .unwrap_or_default();

        // Map Notepad++ keywordClass names to Scintilla keyword list indices
        let kw_slots = [
            ("instre1", 0usize),
            ("instre2", 1),
            ("type1", 2),
            ("type2", 3),
            ("type3", 4),
            ("type4", 5),
            ("type5", 6),
            ("type6", 7),
        ];
        for (class_name, slot) in kw_slots {
            if let Some(words) = kw_map.get(class_name) {
                let c_words = sci::cstr(words);
                self.send(sci::SCI_SETKEYWORDS, slot, c_words.as_ptr() as isize);
            }
        }

        if let Some(styles) = theme.lexer_styles.get(npp_lang) {
            for st in styles {
                if st.style_id == sci::STYLE_DEFAULT {
                    continue;
                }
                if let Some(fg) = st.fg_color {
                    self.send(sci::SCI_STYLESETFORE, st.style_id, fg as isize);
                }
                if let Some(bg) = st.bg_color {
                    self.send(sci::SCI_STYLESETBACK, st.style_id, bg as isize);
                }
                self.send(sci::SCI_STYLESETBOLD, st.style_id, st.bold as isize);
                self.send(sci::SCI_STYLESETITALIC, st.style_id, st.italic as isize);
            }
        } else {
            // Fallback clean palette if styler name differs from Lexilla name
            if let Some(c) = parse_hex_color("008000") {
                self.send(sci::SCI_STYLESETFORE, 1, c as isize);
            }
        }

        self.send(sci::SCI_COLOURISE, 0, -1);
    }

    pub fn undo(&self) {
        self.send(sci::SCI_UNDO, 0, 0);
    }
    pub fn redo(&self) {
        self.send(sci::SCI_REDO, 0, 0);
    }
    pub fn cut(&self) {
        self.send(sci::SCI_CUT, 0, 0);
    }
    pub fn copy(&self) {
        self.send(sci::SCI_COPY, 0, 0);
    }
    pub fn paste(&self) {
        self.send(sci::SCI_PASTE, 0, 0);
    }
    pub fn select_all(&self) {
        self.send(sci::SCI_SELECTALL, 0, 0);
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            unsafe { sci::npp_sci_destroy(self.raw) };
            self.raw = std::ptr::null_mut();
        }
    }
}
