#pragma once
// Compatibility shim so lexilla/lexers/LexUser.cxx compiles cleanly on macOS/Linux
// without modifying vendored lexilla/.
#include <cstdio>

inline char *_itoa(int value, char *str, int base) {
    if (base == 16) {
        std::snprintf(str, 32, "%x", static_cast<unsigned int>(value));
    } else {
        std::snprintf(str, 32, "%d", value);
    }
    return str;
}
