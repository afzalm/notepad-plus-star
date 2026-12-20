use crate::editor::FindOptions;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSAutoresizingMaskOptions, NSBezelStyle, NSBox, NSBoxType, NSButton, NSColor,
    NSControlStateValueOff, NSControlStateValueOn, NSFont, NSTextField, NSTextFieldDelegate,
    NSView,
};
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};

pub const FIND_ONLY_HEIGHT: f64 = 38.0;
pub const FIND_REPLACE_HEIGHT: f64 = 72.0;

pub struct FindBar {
    pub container: Retained<NSBox>,
    pub find_field: Retained<NSTextField>,
    pub replace_field: Retained<NSTextField>,
    replace_label: Retained<NSTextField>,
    replace_btn: Retained<NSButton>,
    replace_all_btn: Retained<NSButton>,
    case_check: Retained<NSButton>,
    word_check: Retained<NSButton>,
    regex_check: Retained<NSButton>,
    wrap_check: Retained<NSButton>,
    info_label: Retained<NSTextField>,
    row1_items: Vec<(Retained<NSView>, f64, f64, bool)>,
    pub visible: bool,
    pub replace_mode: bool,
}

impl FindBar {
    pub fn new(
        mtm: MainThreadMarker,
        width: f64,
        y_top: f64,
        target: &AnyObject,
        field_delegate: &ProtocolObject<dyn NSTextFieldDelegate>,
    ) -> Self {
        let container = NSBox::initWithFrame(
            NSBox::alloc(mtm),
            NSRect::new(NSPoint::new(0.0, y_top), NSSize::new(width, 0.0)),
        );
        container.setBoxType(NSBoxType::Custom);
        container.setBorderWidth(0.5);
        container.setBorderColor(&NSColor::separatorColor());
        container.setFillColor(&NSColor::windowBackgroundColor());
        container.setContentViewMargins(NSSize::new(0.0, 0.0));
        container.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        container.setHidden(true);

        // Row 1 (always near top of FindBar when visible)
        // We position subviews inside container using autoresizing ViewMinYMargin so when
        // height changes between 38 and 72, Row 1 stays at the top of the bar!
        let r1_y = 7.0;
        let find_lbl = NSTextField::labelWithString(&NSString::from_str("Find:"), mtm);
        find_lbl.setFrame(NSRect::new(NSPoint::new(10.0, r1_y + 3.0), NSSize::new(36.0, 18.0)));
        find_lbl.setFont(Some(&NSFont::systemFontOfSize(12.0)));
        find_lbl.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&find_lbl);

        let find_field = NSTextField::initWithFrame(
            NSTextField::alloc(mtm),
            NSRect::new(NSPoint::new(50.0, r1_y), NSSize::new(260.0, 24.0)),
        );
        find_field.setPlaceholderString(Some(&NSString::from_str("Search text or regex...")));
        find_field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0)));
        unsafe { find_field.setDelegate(Some(field_delegate)) };
        find_field.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&find_field);

        let prev_btn = make_btn(mtm, "Prev", 318.0, r1_y, 52.0, target, sel!(findPrevAction:));
        prev_btn.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&prev_btn);

        let next_btn = make_btn(mtm, "Next", 374.0, r1_y, 52.0, target, sel!(findNextAction:));
        next_btn.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&next_btn);

        let count_btn = make_btn(mtm, "Count", 430.0, r1_y, 60.0, target, sel!(countMatchesAction:));
        count_btn.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&count_btn);

        let case_check = make_check(mtm, "Aa", 500.0, r1_y + 2.0, 42.0, false);
        case_check.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&case_check);

        let word_check = make_check(mtm, "Word", 544.0, r1_y + 2.0, 56.0, false);
        word_check.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&word_check);

        let regex_check = make_check(mtm, ".*", 602.0, r1_y + 2.0, 38.0, false);
        regex_check.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&regex_check);

        let wrap_check = make_check(mtm, "Wrap", 644.0, r1_y + 2.0, 56.0, true);
        wrap_check.setAutoresizingMask(NSAutoresizingMaskOptions::ViewMinYMargin);
        container.addSubview(&wrap_check);

        let info_label = NSTextField::labelWithString(&NSString::from_str(""), mtm);
        info_label.setFrame(NSRect::new(NSPoint::new(708.0, r1_y + 3.0), NSSize::new(260.0, 18.0)));
        info_label.setFont(Some(&NSFont::systemFontOfSize(11.0)));
        info_label.setTextColor(Some(&NSColor::secondaryLabelColor()));
        info_label.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        container.addSubview(&info_label);

        let close_btn = NSButton::initWithFrame(
            NSButton::alloc(mtm),
            NSRect::new(NSPoint::new(width - 30.0, r1_y + 1.0), NSSize::new(22.0, 22.0)),
        );
        close_btn.setBordered(false);
        close_btn.setTitle(&NSString::from_str("×"));
        close_btn.setFont(Some(&NSFont::systemFontOfSize(15.0)));
        unsafe {
            close_btn.setTarget(Some(target));
            close_btn.setAction(Some(sel!(closeFindBarAction:)));
        }
        close_btn.setAutoresizingMask(
            NSAutoresizingMaskOptions::ViewMinXMargin | NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        container.addSubview(&close_btn);

        // Row 2 (Replace row, positioned at y = 7 when bar height = 72)
        let r2_y = -27.0; // shifted relative to initial 0-height; positioned cleanly in relayout_rows()
        let replace_label = NSTextField::labelWithString(&NSString::from_str("Repl:"), mtm);
        replace_label.setFrame(NSRect::new(NSPoint::new(10.0, r2_y + 3.0), NSSize::new(36.0, 18.0)));
        replace_label.setFont(Some(&NSFont::systemFontOfSize(12.0)));
        replace_label.setHidden(true);
        container.addSubview(&replace_label);

        let replace_field = NSTextField::initWithFrame(
            NSTextField::alloc(mtm),
            NSRect::new(NSPoint::new(50.0, r2_y), NSSize::new(260.0, 24.0)),
        );
        replace_field.setPlaceholderString(Some(&NSString::from_str("Replace with ($1 / \\1 in regex)...")));
        replace_field.setFont(Some(&NSFont::monospacedSystemFontOfSize_weight(12.0, 0.0)));
        unsafe { replace_field.setDelegate(Some(field_delegate)) };
        replace_field.setHidden(true);
        container.addSubview(&replace_field);

        let replace_btn = make_btn(mtm, "Replace", 318.0, r2_y, 70.0, target, sel!(replaceCurrentAction:));
        replace_btn.setHidden(true);
        container.addSubview(&replace_btn);

        let replace_all_btn = make_btn(mtm, "Replace All", 392.0, r2_y, 92.0, target, sel!(replaceAllAction:));
        replace_all_btn.setHidden(true);
        container.addSubview(&replace_all_btn);

        let row1_items: Vec<(Retained<NSView>, f64, f64, bool)> = vec![
            (Retained::into_super(Retained::into_super(find_lbl)), 10.0, 28.0, false),
            (Retained::into_super(Retained::into_super(find_field.clone())), 50.0, 31.0, false),
            (Retained::into_super(Retained::into_super(prev_btn)), 318.0, 31.0, false),
            (Retained::into_super(Retained::into_super(next_btn)), 374.0, 31.0, false),
            (Retained::into_super(Retained::into_super(count_btn)), 430.0, 31.0, false),
            (Retained::into_super(Retained::into_super(case_check.clone())), 500.0, 29.0, false),
            (Retained::into_super(Retained::into_super(word_check.clone())), 544.0, 29.0, false),
            (Retained::into_super(Retained::into_super(regex_check.clone())), 602.0, 29.0, false),
            (Retained::into_super(Retained::into_super(wrap_check.clone())), 644.0, 29.0, false),
            (Retained::into_super(Retained::into_super(info_label.clone())), 708.0, 28.0, false),
            (Retained::into_super(Retained::into_super(close_btn)), 30.0, 30.0, true),
        ];

        Self {
            container,
            find_field,
            replace_field,
            replace_label,
            replace_btn,
            replace_all_btn,
            case_check,
            word_check,
            regex_check,
            wrap_check,
            info_label,
            row1_items,
            visible: false,
            replace_mode: false,
        }
    }

    pub fn desired_height(&self) -> f64 {
        if !self.visible {
            0.0
        } else if self.replace_mode {
            FIND_REPLACE_HEIGHT
        } else {
            FIND_ONLY_HEIGHT
        }
    }

    pub fn set_mode(&mut self, visible: bool, replace_mode: bool) {
        self.visible = visible;
        self.replace_mode = replace_mode;
        self.container.setHidden(!visible);

        let show_repl = visible && replace_mode;
        self.replace_label.setHidden(!show_repl);
        self.replace_field.setHidden(!show_repl);
        self.replace_btn.setHidden(!show_repl);
        self.replace_all_btn.setHidden(!show_repl);
    }

    pub fn layout(&self, width: f64, y_bottom: f64) {
        let h = self.desired_height();
        self.container.setFrame(NSRect::new(
            NSPoint::new(0.0, y_bottom),
            NSSize::new(width, h),
        ));
        if h > 0.0 {
            self.replace_label
                .setFrameOrigin(NSPoint::new(10.0, 10.0));
            self.replace_field
                .setFrameOrigin(NSPoint::new(50.0, 7.0));
            self.replace_btn
                .setFrameOrigin(NSPoint::new(318.0, 7.0));
            self.replace_all_btn
                .setFrameOrigin(NSPoint::new(392.0, 7.0));

            for (view, x_or_right, top_offset, from_right) in &self.row1_items {
                let x = if *from_right {
                    (width - *x_or_right).max(0.0)
                } else {
                    *x_or_right
                };
                view.setFrameOrigin(NSPoint::new(x, h - *top_offset));
            }
        }
    }

    pub fn query(&self) -> String {
        self.find_field.stringValue().to_string()
    }

    pub fn replacement(&self) -> String {
        self.replace_field.stringValue().to_string()
    }

    pub fn options(&self) -> FindOptions {
        FindOptions {
            match_case: self.case_check.state() == NSControlStateValueOn,
            whole_word: self.word_check.state() == NSControlStateValueOn,
            regex: self.regex_check.state() == NSControlStateValueOn,
            wrap_around: self.wrap_check.state() == NSControlStateValueOn,
        }
    }

    pub fn set_info(&self, msg: &str, is_error: bool) {
        self.info_label.setStringValue(&NSString::from_str(msg));
        let color = if is_error {
            NSColor::systemRedColor()
        } else {
            NSColor::secondaryLabelColor()
        };
        self.info_label.setTextColor(Some(&color));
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
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, 24.0)),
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

fn make_check(
    mtm: MainThreadMarker,
    title: &str,
    x: f64,
    y: f64,
    w: f64,
    checked: bool,
) -> Retained<NSButton> {
    let btn = NSButton::initWithFrame(
        NSButton::alloc(mtm),
        NSRect::new(NSPoint::new(x, y), NSSize::new(w, 20.0)),
    );
    btn.setButtonType(objc2_app_kit::NSButtonType::Switch);
    btn.setTitle(&NSString::from_str(title));
    btn.setFont(Some(&NSFont::systemFontOfSize(11.5)));
    btn.setState(if checked {
        NSControlStateValueOn
    } else {
        NSControlStateValueOff
    });
    btn
}
