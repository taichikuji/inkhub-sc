// SPDX-License-Identifier: GPL-2.0
// Exercise the real frame parser with an ARM input_event stream and a short clock.
#include <assert.h>
#include <time.h>
static int ticks;
static int fake_time(clockid_t id, struct timespec *t)
{
    assert(id == CLOCK_MONOTONIC);
    t->tv_sec = ticks++;
    return 0;
}
#define clock_gettime fake_time
#define main device_main
#include "../../mainline/phase2/try-b/touch-events.c"
#undef main

int main(void)
{
    int p[2];
    struct input_event events[] = {
        { .type = EV_ABS, .code = ABS_MT_POSITION_X, .value = 42 },
        { .type = EV_ABS, .code = ABS_MT_POSITION_Y, .value = 100 },
        { .type = EV_SYN, .code = SYN_REPORT },
    };
    assert(!pipe(p));
    assert(write(p[1], events, sizeof events) == sizeof events);
    ticks = 0;
    assert(sample(p[0], ABS_MT_POSITION_X, ABS_MT_POSITION_Y) == 0);
    ticks = 0;
    events[2].code = SYN_DROPPED;
    assert(write(p[1], events, sizeof events) == sizeof events);
    assert(sample(p[0], ABS_MT_POSITION_X, ABS_MT_POSITION_Y) == 1);
    return 0;
}
