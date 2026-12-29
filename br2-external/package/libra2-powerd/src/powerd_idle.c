#include "powerd_idle.h"
#include <limits.h>

static long long earlier(long long a, long long b)
{
    if (a < 0) return b;
    if (b < 0) return a;
    return a < b ? a : b;
}

struct pd_idle_plan pd_idle_decide(const struct pd_idle_state *s,
                                  const struct pd_idle_env *e)
{
    struct pd_idle_plan p = {0, -1, 0};
#define HOLD_IF(condition, message) do { if (condition) { p.hold = message; return p; } } while (0)
    HOLD_IF(e->enabled != 1 || e->capable != 1, "disabled or unsupported");
    HOLD_IF(e->participants_ready != 1 || e->exclusive_lease != 1, "work lease unavailable");
    HOLD_IF(e->pending_input != 0 || e->active_work != 0, "input or work pending");
    HOLD_IF(e->external_power != 0, "external power or unknown cable state");
    HOLD_IF(e->radios_up_after_takedown != 0, "radio still up after takedown, or unknown");
    HOLD_IF(e->now_ms < 0 || e->last_input_ms < 0 || e->quiet_ms < 0 ||
            e->last_input_ms > e->now_ms || e->app_deadline_ms < -1 ||
            e->sleep_deadline_ms < -1 || e->off_deadline_ms < -1, "invalid clock or deadline");
    HOLD_IF(e->now_ms < s->retry_after_ms, "wake failure backoff");
    HOLD_IF(e->now_ms - e->last_input_ms < e->quiet_ms, "recent interaction");
    p.wake_deadline_ms = earlier(e->app_deadline_ms,
                               earlier(e->sleep_deadline_ms, e->off_deadline_ms));
    /* RTC has second resolution. Service near deadlines awake instead of
     * rounding them late or creating a rapid suspend/resume loop. */
    HOLD_IF(p.wake_deadline_ms >= 0 &&
            (p.wake_deadline_ms <= e->now_ms ||
             p.wake_deadline_ms - e->now_ms < 2000), "deadline due");
    p.suspend = 1;
    return p;
#undef HOLD_IF
}

void pd_idle_result(struct pd_idle_state *s, long long now_ms, int failed,
                    int unsolicited_short_wake)
{
    long long delay;
    if (!failed && !unsolicited_short_wake) {
        s->failures = 0;
        s->retry_after_ms = 0;
        return;
    }
    if (s->failures < 6) ++s->failures;
    delay = 10000LL << (s->failures - 1);
    if (delay > 300000) delay = 300000;
    s->retry_after_ms = now_ms > LLONG_MAX - delay ? LLONG_MAX : now_ms + delay;
}
