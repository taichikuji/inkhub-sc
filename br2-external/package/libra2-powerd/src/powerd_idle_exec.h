#ifndef POWERD_IDLE_EXEC_H
#define POWERD_IDLE_EXEC_H
#include <stddef.h>

struct pd_idle_files {
    const char *pm_lock, *touch_wake, *alarm, *rtc_seconds;
    const char *wakeup_count, *state;
    /* Round 97: the accelerometer's wakeup switch (patch 0061). Optional:
     * NULL, empty or a file that is not there leaves the idle on touch
     * alone. When it is there it must read "disabled", as touch's must,
     * and it is enabled for the sleep and disabled again after. */
    const char *accel_wake;
};
/* Caller holds the exclusive work lease and validated platform/readiness.
 * wake_after_seconds=0 means no timer. Input descriptors are inspected,
 * never consumed. Returns 0 after resume, -1 on refusal/failure. */
int pd_idle_execute(const struct pd_idle_files *, const int *input_fds,
                    size_t input_count, long long wake_after_seconds);
#endif
