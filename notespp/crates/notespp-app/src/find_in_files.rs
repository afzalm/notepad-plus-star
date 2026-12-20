use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, channel};
use std::sync::Arc;

use notespp_core::search::{FileMatch, SearchRequest, SearchSummary, search_in_files};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Sel};
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBackingStoreType, NSBezelStyle, NSButton, NSButtonType, NSColor,
    NSControlStateValueOn, NSFont, NSOpenPanel, NSScrollView, NSTextAlignment, NSTextField, NSView,
    NSWindow, NSWindowStyleMask,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

pub const MAX_RESULTS: usize = 500;
const ROW_HEIGHT: f64 = 22.0;

enum FifEvent {
    Done(SearchSummary),
}

pub struct FindInFilesWindow {
    pub window: Retained<NSWindow>,
    pub find_field: Retained<NSTextField>,
    pub dir_field: Retained<NSTextField>,
    pub filter_field: Retained<NSTextField>,
    pub case_check: Retained<NSButton>,
    pub word_check: Retained<NSButton>,
    pub regex_check: Retained<NSButton>,
    pub hidden_check: Retained<NSButton>,
    pub status_label: Retained<NSTextField>,
    scroll: Retained<NSScrollView>,
    results_view: Retained<NSView>,
    pub results: RefCell<Vec<FileMatch>>,
    result_buttons: RefCell<Vec<Retained<NSButton>>>,
    rx: RefCell<Option<Receiver<FifEvent>>>,
    cancel: Arc<AtomicBool>,
    pub poll_timer: RefCell<Option<Retained<objc2_foundation::NSTimer>>>,
    pub searching: RefCell<bool>,
}

impl FindInFilesWindow {
    pub fn new(mtm: MainThreadMarker, target: &AnyObject) -> Self {
        let rect = NSRect::new(NSPoint::new(200.0, 160.0), NSSize::new(820.0, 520.0));
        let style = NSWindowStyleMask::Titled
            | NSWindowStyleMask::Closable
            | NSWindowStyleMask::Miniaturizable
            | NSWindowStyleMask::Resizable;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                rect,
                style,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.setTitle(&NSString::from_str("Find in Files — Notes++"));

        let content = window.contentView().expect("contentView");
        let w = 820.0;
        let h = 520.0;
        let content_view = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, h)),
        );
        content.addSubview(&content_view);

        // Find what
        let lbl = NSTextField::labelWithString(&NSString::from_str("Find what:"), mtm);
        lbl.setFrame(NSRect::new(NSPoint::new(14.0, h - 38.0), NSSize::new(70.0, 18.0)));
        lbl.setFont(Some(&NSFont::systemFontOfSize(12.0)));
        content_view.addSubview(&lbl);

        let find_field = NSTextField::initWithFrame(
            NSTextField::alloc(mtm),
            NSRect::new(NSPoint::new(88.0, h - 42.0), NSSize::new(500.0, 26.0)),
        );
        find_field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0)));
        find_field.setPlaceholderString(Some(&NSString::from_str("Search text or regex...")));
        content_view.addSubview(&find_field);

        // Directory
        let dlbl = NSTextField::labelWithString(&NSString::from_str("Directory:"), mtm);
        dlbl.setFrame(NSRect::new(NSPoint::new(14.0, h - 74.0), NSSize::new(70.0, 18.0)));
        dlbl.setFont(Some(&NSFont::systemFontOfSize(12.0)));
        content_view.addSubview(&dlbl);

        let dir_field = NSTextField::initWithFrame(
            NSTextField::alloc(mtm),
            NSRect::new(NSPoint::new(88.0, h - 78.0), NSSize::new(500.0, 26.0)),
        );
        dir_field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(11.0, 0.0)));
        dir_field.setStringValue(&NSString::from_str(&std::env::current_dir()
            .unwrap_or_else(|_| PathBuf::from("/"))
            .to_string_lossy()));
        content_view.addSubview(&dir_field);

        let browse_btn = make_btn(mtm, "…", 596.0, h - 80.0, 40.0, target, sel!(findInFilesBrowseAction:));
        content_view.addSubview(&browse_btn);

        // Filters
        let flbl = NSTextField::labelWithString(&NSString::from_str("Filters:"), mtm);
        flbl.setFrame(NSRect::new(NSPoint::new(14.0, h - 110.0), NSSize::new(70.0, 18.0)));
        flbl.setFont(Some(&NSFont::systemFontOfSize(12.0)));
        content_view.addSubview(&flbl);

        let filter_field = NSTextField::initWithFrame(
            NSTextField::alloc(mtm),
            NSRect::new(NSPoint::new(88.0, h - 114.0), NSSize::new(500.0, 26.0)),
        );
        filter_field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(11.0, 0.0)));
        filter_field.setStringValue(&NSString::from_str("*.*"));
        content_view.addSubview(&filter_field);

        // Options row
        let case_check = make_check(mtm, "Match case", 88.0, h - 146.0, 96.0);
        content_view.addSubview(&case_check);
        let word_check = make_check(mtm, "Whole word", 194.0, h - 146.0, 100.0);
        content_view.addSubview(&word_check);
        let regex_check = make_check(mtm, "Regex (Boost-style)", 304.0, h - 146.0, 150.0);
        content_view.addSubview(&regex_check);
        let hidden_check = make_check(mtm, "Include hidden", 468.0, h - 146.0, 120.0);
        content_view.addSubview(&hidden_check);

        // Buttons
        let start_btn = make_btn(mtm, "Find All", 88.0, h - 180.0, 90.0, target, sel!(findInFilesStartAction:));
        content_view.addSubview(&start_btn);
        let cancel_btn = make_btn(mtm, "Cancel", 186.0, h - 180.0, 80.0, target, sel!(findInFilesCancelAction:));
        content_view.addSubview(&cancel_btn);

        let status_label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        status_label.setFrame(NSRect::new(
            NSPoint::new(276.0, h - 178.0),
            NSSize::new(380.0, 18.0),
        ));
        status_label.setFont(Some(&NSFont::systemFontOfSize(11.5)));
        status_label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        status_label.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        content_view.addSubview(&status_label);

        // Results scroll view
        let scroll = NSScrollView::initWithFrame(
            NSScrollView::alloc(mtm),
            NSRect::new(
                NSPoint::new(12.0, 12.0),
                NSSize::new(w - 24.0, h - 200.0),
            ),
        );
        scroll.setHasVerticalScroller(true);
        scroll.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable
                | NSAutoresizingMaskOptions::ViewHeightSizable,
        );
        scroll.setBorderType(objc2_app_kit::NSBorderType::BezelBorder);
        content_view.addSubview(&scroll);

        let results_view = NSView::initWithFrame(
            NSView::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w - 24.0, 0.0)),
        );
        scroll.setDocumentView(Some(&results_view));

        Self {
            window,
            find_field,
            dir_field,
            filter_field,
            case_check,
            word_check,
            regex_check,
            hidden_check,
            status_label,
            scroll,
            results_view,
            results: RefCell::new(Vec::new()),
            result_buttons: RefCell::new(Vec::new()),
            rx: RefCell::new(None),
            cancel: Arc::new(AtomicBool::new(false)),
            poll_timer: RefCell::new(None),
            searching: RefCell::new(false),
        }
    }

    pub fn show(&self) {
        self.window.makeKeyAndOrderFront(None);
        self.window.makeFirstResponder(Some(&*self.find_field));
    }

    pub fn browse(&self) {
        let mtm = MainThreadMarker::new().expect("main thread");
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(false);
        panel.setCanChooseDirectories(true);
        panel.setAllowsMultipleSelection(false);
        if let Some(path) = self.dir_field.stringValue().to_string().into() {
            let url = objc2_foundation::NSURL::fileURLWithPath(&NSString::from_str(&path));
            panel.setDirectoryURL(Some(&url));
        }
        if panel.runModal() == objc2_app_kit::NSModalResponseOK {
            if let Some(url) = panel.URL() {
                if let Some(p) = url.path() {
                    self.dir_field.setStringValue(&NSString::from_str(&p.to_string()));
                }
            }
        }
    }

    fn request(&self) -> Option<SearchRequest> {
        let query = self.find_field.stringValue().to_string();
        if query.is_empty() {
            return None;
        }
        let root = PathBuf::from(self.dir_field.stringValue().to_string());
        if !root.is_dir() {
            self.status_label
                .setStringValue(&NSString::from_str("Directory does not exist"));
            self.status_label.setTextColor(Some(&NSColor::systemRedColor()));
            return None;
        }
        let filters: Vec<String> = self
            .filter_field
            .stringValue()
            .to_string()
            .split_whitespace()
            .map(|s| s.to_string())
            .collect();
        Some(SearchRequest {
            root,
            query,
            filters,
            match_case: self.case_check.state() == NSControlStateValueOn,
            whole_word: self.word_check.state() == NSControlStateValueOn,
            regex: self.regex_check.state() == NSControlStateValueOn,
            include_hidden: self.hidden_check.state() == NSControlStateValueOn,
            max_results: MAX_RESULTS,
        })
    }

    pub fn start_search(&mut self, target: &AnyObject) {
        let Some(req) = self.request() else {
            return;
        };
        self.cancel.store(false, std::sync::atomic::Ordering::Relaxed);
        let (tx, rx) = channel::<FifEvent>();
        *self.rx.borrow_mut() = Some(rx);
        *self.searching.borrow_mut() = true;

        let cancel = self.cancel.clone();
        std::thread::spawn(move || {
            let summary = search_in_files(&req, &cancel);
            let _ = tx.send(FifEvent::Done(summary));
        });

        self.status_label
            .setStringValue(&NSString::from_str("Searching…"));
        self.status_label.setTextColor(Some(&NSColor::secondaryLabelColor()));

        let timer = unsafe {
            objc2_foundation::NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                0.1, target, sel!(findInFilesPollAction:), None, true,
            )
        };
        *self.poll_timer.borrow_mut() = Some(timer);
    }

    pub fn cancel_search(&mut self) {
        self.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn poll(&mut self, mtm: MainThreadMarker, target: &AnyObject) {
        let rx_guard = self.rx.borrow();
        let Some(rx) = rx_guard.as_ref() else {
            return;
        };
        if let Ok(FifEvent::Done(summary)) = rx.try_recv() {
            drop(rx_guard);
            self.finish(summary, mtm, target);
        }
    }

    fn finish(&mut self, summary: SearchSummary, mtm: MainThreadMarker, target: &AnyObject) {
        *self.rx.borrow_mut() = None;
        *self.searching.borrow_mut() = false;
        if let Some(timer) = self.poll_timer.borrow_mut().take() {
            timer.invalidate();
        }

        if let Some(err) = summary.error {
            self.status_label.setStringValue(&NSString::from_str(&err));
            self.status_label.setTextColor(Some(&NSColor::systemRedColor()));
            return;
        }

        let n = summary.matches.len();
        let cancelled = summary.cancelled;
        let status = if cancelled {
            format!("Cancelled — {} result(s)", n)
        } else if n >= MAX_RESULTS {
            format!("{} result(s) shown (limit {})", n, MAX_RESULTS)
        } else {
            format!(
                "{} result(s) in {} file(s)",
                n, summary.files_scanned
            )
        };
        self.status_label
            .setStringValue(&NSString::from_str(&status));
        self.status_label
            .setTextColor(Some(&NSColor::secondaryLabelColor()));

        self.rebuild_results(mtm, target, &summary.matches);
    }

    fn rebuild_results(
        &self,
        mtm: MainThreadMarker,
        target: &AnyObject,
        matches: &[FileMatch],
    ) {
        for btn in self.result_buttons.borrow().iter() {
            btn.removeFromSuperview();
        }
        self.result_buttons.borrow_mut().clear();
        *self.results.borrow_mut() = matches.to_vec();

        let w = self.scroll.contentSize().width.max(400.0);
        let total_h = (matches.len() as f64 * ROW_HEIGHT).max(1.0);
        self.results_view
            .setFrame(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(w, total_h)));

        for (i, m) in matches.iter().enumerate() {
            let y = total_h - (i as f64 + 1.0) * ROW_HEIGHT;
            let btn = NSButton::initWithFrame(
                NSButton::alloc(mtm),
                NSRect::new(NSPoint::new(0.0, y), NSSize::new(w, ROW_HEIGHT)),
            );
            btn.setBordered(false);
            btn.setBezelStyle(NSBezelStyle::Push);
            btn.setAlignment(NSTextAlignment::Left);
            btn.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(11.0, 0.0)));
            let file_name = m
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("?");
            let preview: String = m
                .line_text
                .chars()
                .take(120)
                .collect();
            let title = format!("{}:{}  {}", file_name, m.line_number, preview);
            btn.setTitle(&NSString::from_str(&title));
            btn.setTag(i as isize);
            unsafe {
                btn.setTarget(Some(target));
                btn.setAction(Some(sel!(findInFilesOpenResultAction:)));
            }
            self.results_view.addSubview(&btn);
            self.result_buttons.borrow_mut().push(btn);
        }
    }
}

fn make_btn(
    mtm: MainThreadMarker,
    title: &str,
    x: f64,
    y: f64,
    w: f64,
    target: &AnyObject,
    action: Sel,
) -> Retained<NSButton> {
    let btn = NSButton::initWithFrame(
        NSButton::alloc(mtm),
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, 26.0)),
    );
    btn.setTitle(&NSString::from_str(title));
    btn.setBezelStyle(NSBezelStyle::Push);
    btn.setFont(Some(&NSFont::systemFontOfSize(11.5)));
    unsafe {
        btn.setTarget(Some(target));
        btn.setAction(Some(action));
    }
    btn
}

fn make_check(mtm: MainThreadMarker, title: &str, x: f64, y: f64, w: f64) -> Retained<NSButton> {
    let btn = NSButton::initWithFrame(
        NSButton::alloc(mtm),
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, 20.0)),
    );
    btn.setButtonType(NSButtonType::Switch);
    btn.setTitle(&NSString::from_str(title));
    btn.setFont(Some(&NSFont::systemFontOfSize(11.5)));
    btn
}
