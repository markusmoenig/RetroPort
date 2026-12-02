#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>

void retroport_core_log(int level, const char *format, ...)
{
    if (level < 3 && !getenv("RETROPORT_CORE_LOG")) {
        return;
    }

    va_list arguments;
    va_start(arguments, format);
    vfprintf(stderr, format, arguments);
    va_end(arguments);
}
