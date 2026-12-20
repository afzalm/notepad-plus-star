#![allow(non_camel_case_types, dead_code)]

use std::ffi::{CStr, CString, c_char, c_void};

#[repr(C)]
pub struct NppSciView {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct NppSciNotification {
    pub code: u32,
    pub position: isize,
    pub ch: i32,
    pub modifiers: i32,
    pub modification_type: i32,
    pub length: isize,
    pub lines_added: isize,
    pub line: isize,
    pub updated: i32,
}

pub type NppSciNotifyFn =
    Option<unsafe extern "C" fn(userdata: *mut c_void, notification: *const NppSciNotification)>;

unsafe extern "C" {
    pub fn npp_sci_create(x: f64, y: f64, width: f64, height: f64) -> *mut NppSciView;
    pub fn npp_sci_destroy(view: *mut NppSciView);
    pub fn npp_sci_nsview(view: *mut NppSciView) -> *mut c_void;

    pub fn npp_sci_send(
        view: *mut NppSciView,
        message: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize;
    pub fn npp_sci_set_lexer(view: *mut NppSciView, language_name: *const c_char) -> i32;

    pub fn npp_sci_lexer_count() -> i32;
    pub fn npp_sci_lexer_name(index: u32, buf: *mut c_char, buf_len: i32) -> i32;

    pub fn npp_sci_set_notify_callback(
        view: *mut NppSciView,
        cb: NppSciNotifyFn,
        userdata: *mut c_void,
    );
    pub fn npp_sci_last_regex_error(buf: *mut c_char, buf_len: i32) -> i32;
    pub fn npp_sci_self_test_boost_regex() -> i32;
}

// Core Scintilla message IDs (from scintilla/include/Scintilla.h)
pub const SCI_SETTEXT: u32 = 2181;
pub const SCI_GETTEXT: u32 = 2182;
pub const SCI_GETTEXTLENGTH: u32 = 2183;
pub const SCI_SETSAVEPOINT: u32 = 2014;
pub const SCI_GETMODIFY: u32 = 2159;
pub const SCI_EMPTYUNDOBUFFER: u32 = 2175;
pub const SCI_APPENDTEXT: u32 = 2282;
pub const SCI_DELETERANGE: u32 = 2645;
pub const SCI_UNDO: u32 = 2176;
pub const SCI_REDO: u32 = 2011;
pub const SCI_CUT: u32 = 2177;
pub const SCI_COPY: u32 = 2178;
pub const SCI_PASTE: u32 = 2179;
pub const SCI_SELECTALL: u32 = 2013;
pub const SCI_GETLINECOUNT: u32 = 2154;
pub const SCI_GETCURRENTPOS: u32 = 2008;
pub const SCI_LINEFROMPOSITION: u32 = 2166;
pub const SCI_GETCOLUMN: u32 = 2129;

pub const SCI_GETANCHOR: u32 = 2009;
pub const SCI_GOTOPOS: u32 = 2025;
pub const SCI_GETFIRSTVISIBLELINE: u32 = 2152;
pub const SCI_SETSEL: u32 = 2160;
pub const SCI_SETFIRSTVISIBLELINE: u32 = 2613;
pub const SCI_GETDOCPOINTER: u32 = 2357;
pub const SCI_SETDOCPOINTER: u32 = 2358;
pub const SCI_CREATEDOCUMENT: u32 = 2375;
pub const SCI_ADDREFDOCUMENT: u32 = 2376;
pub const SCI_RELEASEDOCUMENT: u32 = 2377;

pub const SCI_BEGINUNDOACTION: u32 = 2078;
pub const SCI_ENDUNDOACTION: u32 = 2079;
pub const SCI_GETSELECTIONSTART: u32 = 2143;
pub const SCI_GETSELECTIONEND: u32 = 2145;
pub const SCI_GETSELTEXT: u32 = 2161;
pub const SCI_SCROLLCARET: u32 = 2169;
pub const SCI_SETTARGETSTART: u32 = 2190;
pub const SCI_GETTARGETSTART: u32 = 2191;
pub const SCI_SETTARGETEND: u32 = 2192;
pub const SCI_GETTARGETEND: u32 = 2193;
pub const SCI_REPLACETARGET: u32 = 2194;
pub const SCI_REPLACETARGETRE: u32 = 2195;
pub const SCI_SEARCHINTARGET: u32 = 2197;
pub const SCI_SETSEARCHFLAGS: u32 = 2198;
pub const SCI_SETTARGETRANGE: u32 = 2686;

pub const SCFIND_NONE: usize = 0x0;
pub const SCFIND_WHOLEWORD: usize = 0x2;
pub const SCFIND_MATCHCASE: usize = 0x4;
pub const SCFIND_REGEXP: usize = 0x0020_0000;
pub const SCFIND_REGEXP_EMPTYMATCH_NOTAFTERMATCH: usize = 0x2000_0000;
pub const SCFIND_REGEXP_DOTMATCHESNL: usize = 0x1000_0000;

pub const SCI_GOTOLINE: u32 = 2024;
pub const SCI_POSITIONFROMLINE: u32 = 2167;
pub const SCI_POSITIONRELATIVE: u32 = 2670;

pub const SCI_STYLECLEARALL: u32 = 2050;
pub const SCI_STYLESETFORE: u32 = 2051;
pub const SCI_STYLESETBACK: u32 = 2052;
pub const SCI_STYLESETBOLD: u32 = 2053;
pub const SCI_STYLESETITALIC: u32 = 2054;
pub const SCI_STYLESETSIZE: u32 = 2055;
pub const SCI_STYLESETFONT: u32 = 2056;
pub const SCI_STYLESETEOLFILLED: u32 = 2057;
pub const SCI_SETCARETFORE: u32 = 2069;
pub const SCI_SETCARETLINEVISIBLE: u32 = 2096;
pub const SCI_SETCARETLINEBACK: u32 = 2098;
pub const SCI_SETSELBACK: u32 = 2068;

pub const SCI_SETMARGINTYPEN: u32 = 2240;
pub const SCI_SETMARGINWIDTHN: u32 = 2242;
pub const SCI_SETMARGINMASKN: u32 = 2244;
pub const SCI_SETMARGINSENSITIVEN: u32 = 2246;
pub const SCI_TEXTWIDTH: u32 = 2276;
pub const SCI_SETFOLDMARGINCOLOUR: u32 = 2290;
pub const SCI_SETFOLDMARGINHICOLOUR: u32 = 2291;
pub const SCI_MARKERDEFINE: u32 = 2040;
pub const SCI_MARKERSETFORE: u32 = 2041;
pub const SCI_MARKERSETBACK: u32 = 2042;
pub const SCI_SETAUTOMATICFOLD: u32 = 2663;

pub const SCI_SETTABWIDTH: u32 = 2036;
pub const SCI_SETUSETABS: u32 = 2124;
pub const SCI_SETINDENTATIONGUIDES: u32 = 2132;
pub const SCI_SETVIEWWS: u32 = 2021;
pub const SCI_SETEOLMODE: u32 = 2031;
pub const SCI_GETEOLMODE: u32 = 2030;
pub const SCI_SETCODEPAGE: u32 = 2037;

pub const SCI_SETKEYWORDS: u32 = 4005;
pub const SCI_SETPROPERTY: u32 = 4004;
pub const SCI_COLOURISE: u32 = 4003;

// Constants
pub const STYLE_DEFAULT: usize = 32;
pub const STYLE_LINENUMBER: usize = 33;
pub const STYLE_BRACELIGHT: usize = 34;
pub const STYLE_BRACEBAD: usize = 35;
pub const STYLE_INDENTGUIDE: usize = 37;

pub const SC_MARGIN_SYMBOL: isize = 0;
pub const SC_MARGIN_NUMBER: isize = 1;
pub const SC_MASK_FOLDERS: isize = -33554432; // 0xFE000000

pub const SC_MARKNUM_FOLDEREND: usize = 25;
pub const SC_MARKNUM_FOLDEROPENMID: usize = 26;
pub const SC_MARKNUM_FOLDERMIDTAIL: usize = 27;
pub const SC_MARKNUM_FOLDERTAIL: usize = 28;
pub const SC_MARKNUM_FOLDERSUB: usize = 29;
pub const SC_MARKNUM_FOLDER: usize = 30;
pub const SC_MARKNUM_FOLDEROPEN: usize = 31;

pub const SC_MARK_BOXPLUS: isize = 12;
pub const SC_MARK_BOXMINUS: isize = 14;
pub const SC_MARK_VLINE: isize = 9;
pub const SC_MARK_LCORNER: isize = 10;
pub const SC_MARK_BOXPLUSCONNECTED: isize = 13;
pub const SC_MARK_BOXMINUSCONNECTED: isize = 15;
pub const SC_MARK_TCORNER: isize = 11;

pub const SC_AUTOMATICFOLD_SHOW: isize = 0x0001;
pub const SC_AUTOMATICFOLD_CLICK: isize = 0x0002;
pub const SC_AUTOMATICFOLD_CHANGE: isize = 0x0004;

pub const SC_CP_UTF8: usize = 65001;
pub const SC_EOL_CRLF: usize = 0;
pub const SC_EOL_CR: usize = 1;
pub const SC_EOL_LF: usize = 2;
pub const SC_IV_LOOKBOTH: usize = 3;

pub const SCN_UPDATEUI: u32 = 2007;
pub const SCN_MODIFIED: u32 = 2008;
pub const SCN_SAVEPOINTREACHED: u32 = 2002;
pub const SCN_SAVEPOINTLEFT: u32 = 2003;

pub fn list_lexers() -> Vec<String> {
    let count = unsafe { npp_sci_lexer_count() };
    let mut out = Vec::with_capacity(count.max(0) as usize);
    let mut buf = [0i8; 128];
    for i in 0..count.max(0) as u32 {
        unsafe {
            if npp_sci_lexer_name(i, buf.as_mut_ptr(), buf.len() as i32) != 0 {
                if let Ok(s) = CStr::from_ptr(buf.as_ptr()).to_str() {
                    out.push(s.to_string());
                }
            }
        }
    }
    out
}

pub fn last_regex_error() -> Option<String> {
    let mut buf = [0i8; 256];
    let n = unsafe { npp_sci_last_regex_error(buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return None;
    }
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_str()
        .ok()
        .map(str::to_string)
}

pub fn cstr(s: &str) -> CString {
    CString::new(s).unwrap_or_else(|_| CString::new(s.replace('\0', "")).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexilla_has_all_lexers() {
        let lexers = list_lexers();
        assert!(lexers.len() > 100, "expected >100 lexers, got {}", lexers.len());
        assert!(lexers.iter().any(|l| l == "rust"));
        assert!(lexers.iter().any(|l| l == "python"));
        assert!(lexers.iter().any(|l| l == "cpp"));
    }

    #[test]
    fn boost_regex_lookbehind_and_error_work() {
        let rc = unsafe { npp_sci_self_test_boost_regex() };
        assert_eq!(rc, 0, "boost regex self-test failed with code {rc}");
        assert!(last_regex_error().is_some());
    }
}
