#import <Cocoa/Cocoa.h>
#import "ScintillaView.h"
#include "ILexer.h"
#include "Lexilla.h"
#include "notespp_bridge.h"

@interface NppSciDelegate : NSObject <ScintillaNotificationProtocol>
@property(nonatomic, assign) NppSciNotifyFn callback;
@property(nonatomic, assign) void *userdata;
@end

@implementation NppSciDelegate
- (void)notification:(SCNotification *)notification {
    if (!_callback || !notification) {
        return;
    }
    NppSciNotification n = {};
    n.code = notification->nmhdr.code;
    n.position = notification->position;
    n.ch = notification->ch;
    n.modifiers = notification->modifiers;
    n.modification_type = notification->modificationType;
    n.length = notification->length;
    n.lines_added = notification->linesAdded;
    n.line = notification->line;
    n.updated = notification->updated;
    _callback(_userdata, &n);
}
@end

struct NppSciView {
    ScintillaView *view;
    NppSciDelegate *delegate;
};

extern "C" {

NppSciView *npp_sci_create(double x, double y, double width, double height) {
    NSRect frame = NSMakeRect(x, y, width, height);
    ScintillaView *sv = [[ScintillaView alloc] initWithFrame:frame];
    [sv setAutoresizesSubviews:YES];
    [sv setAutoresizingMask:NSViewWidthSizable | NSViewHeightSizable];

    NppSciDelegate *del = [[NppSciDelegate alloc] init];
    sv.delegate = del;

    NppSciView *wrap = new NppSciView();
    wrap->view = sv;
    wrap->delegate = del;
    return wrap;
}

void npp_sci_destroy(NppSciView *wrap) {
    if (!wrap) {
        return;
    }
    if (wrap->view) {
        wrap->view.delegate = nil;
        [wrap->view removeFromSuperview];
        wrap->view = nil;
    }
    wrap->delegate = nil;
    delete wrap;
}

void *npp_sci_nsview(NppSciView *wrap) {
    if (!wrap || !wrap->view) {
        return nullptr;
    }
    return (__bridge void *)wrap->view;
}

intptr_t npp_sci_send(NppSciView *wrap, uint32_t message, uintptr_t wparam, intptr_t lparam) {
    if (!wrap || !wrap->view) {
        return 0;
    }
    return [wrap->view message:message wParam:(uptr_t)wparam lParam:(sptr_t)lparam];
}

int32_t npp_sci_set_lexer(NppSciView *wrap, const char *language_name) {
    if (!wrap || !wrap->view) {
        return 0;
    }
    if (!language_name || language_name[0] == '\0') {
        [wrap->view message:SCI_SETILEXER wParam:0 lParam:0];
        return 1;
    }
    Scintilla::ILexer5 *lexer = CreateLexer(language_name);
    if (!lexer) {
        [wrap->view message:SCI_SETILEXER wParam:0 lParam:0];
        return 0;
    }
    [wrap->view message:SCI_SETILEXER wParam:0 lParam:(sptr_t)lexer];
    return 1;
}

int32_t npp_sci_lexer_count(void) {
    return GetLexerCount();
}

int32_t npp_sci_lexer_name(uint32_t index, char *buf, int32_t buf_len) {
    if (!buf || buf_len <= 0) {
        return 0;
    }
    buf[0] = '\0';
    GetLexerName(index, buf, buf_len);
    return 1;
}

void npp_sci_set_notify_callback(NppSciView *wrap, NppSciNotifyFn cb, void *userdata) {
    if (!wrap || !wrap->delegate) {
        return;
    }
    wrap->delegate.callback = cb;
    wrap->delegate.userdata = userdata;
}

} // extern "C"
