/* Native evdev ABI boundary; policy keeps its tested 16-byte wire format. */
#ifndef LIBRA2_POWERD_INPUT_H
#define LIBRA2_POWERD_INPUT_H
#include <linux/input.h>
#include <string.h>
#include "powerd_core.h"

/* evdev timestamps use the syscall ABI's long, not libc's timeval. Older
 * kernel headers describe them as timeval, which becomes 64-bit with musl
 * time64 even on ARM32. That incorrectly makes a 16-byte record 24 bytes.
 * Keep this boundary independent of libc and of the build host's headers. */
struct pd_input_event {
    unsigned long seconds, microseconds;
    uint16_t type, code;
    int32_t value;
};
_Static_assert(sizeof(struct pd_input_event) == 2 * sizeof(long) + 8,
               "evdev records follow the native syscall word size");

static inline int pd_feed_native(struct pd_core *core, const void *bytes,
                                 size_t length, long long now_ms)
{
    const unsigned char *p = bytes;
    if (length % sizeof(struct pd_input_event)) return -1;
    while (length) {
        struct pd_input_event event;
        unsigned char wire[PD_EVENT_WIRE_SIZE] = {0};
        uint32_t value;
        memcpy(&event, p, sizeof(event));
        /* Policy uses now_ms, never the evdev wall-clock fields. */
        wire[8] = event.type; wire[9] = event.type >> 8;
        wire[10] = event.code; wire[11] = event.code >> 8;
        value = (uint32_t)event.value;
        wire[12] = value; wire[13] = value >> 8;
        wire[14] = value >> 16; wire[15] = value >> 24;
        pd_core_feed(core, wire, sizeof(wire), now_ms);
        p += sizeof(event); length -= sizeof(event);
    }
    return 0;
}
#endif
