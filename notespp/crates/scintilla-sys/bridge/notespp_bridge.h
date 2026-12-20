#pragma once

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct NppSciView NppSciView;

typedef struct NppSciNotification {
    uint32_t code;
    intptr_t position;
    int32_t ch;
    int32_t modifiers;
    int32_t modification_type;
    intptr_t length;
    intptr_t lines_added;
    intptr_t line;
    int32_t updated;
} NppSciNotification;

typedef void (*NppSciNotifyFn)(void *userdata, const NppSciNotification *notification);

NppSciView *npp_sci_create(double x, double y, double width, double height);
void npp_sci_destroy(NppSciView *view);
void *npp_sci_nsview(NppSciView *view);

intptr_t npp_sci_send(NppSciView *view, uint32_t message, uintptr_t wparam, intptr_t lparam);
int32_t npp_sci_set_lexer(NppSciView *view, const char *language_name);

int32_t npp_sci_lexer_count(void);
int32_t npp_sci_lexer_name(uint32_t index, char *buf, int32_t buf_len);

void npp_sci_set_notify_callback(NppSciView *view, NppSciNotifyFn cb, void *userdata);
int32_t npp_sci_last_regex_error(char *buf, int32_t buf_len);
int32_t npp_sci_self_test_boost_regex(void);

#ifdef __cplusplus
}
#endif
