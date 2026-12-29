#ifndef POWERD_IDLE_H
#define POWERD_IDLE_H

/* Transparent-idle policy. All timestamps are CLOCK_BOOTTIME milliseconds.
 * The caller must hold the exclusive work lease while checking and entering
 * suspend. Missing capability/readiness is a refusal, never implied idle. */
struct pd_idle_state {
    long long retry_after_ms;
    unsigned failures;
};

struct pd_idle_env {
    int enabled, capable, participants_ready, exclusive_lease;
    int pending_input, active_work, external_power;
    /*
     * Round 91: this used to be radios_active, and a live radio was a HOLD.
     * That was wrong, and measuring stock is what showed it. Stock does not
     * stay awake for the radio: it DROPS the association and then sleeps
     * cheaply. With the link held up its idle cycle surfaces every 79 s and
     * costs 19.7 mA; with the link down it sleeps at 1.96 mA. Ten times,
     * and the same device either way.
     *
     * So the caller takes the link down FIRST and then asks. This field is
     * what is left after that: a radio that could not be brought down, or
     * whose state could not be read, which is still a hold because an
     * unknown radio is an unknown drain. Ruled by Justin, 22 Sep 2026:
     * "take the link down, then sleep".
     */
    int radios_up_after_takedown;
    long long now_ms, last_input_ms, quiet_ms;
    /* Absolute deadlines: -1 means none, 0 is already due. */
    long long app_deadline_ms, sleep_deadline_ms, off_deadline_ms;
};

struct pd_idle_plan {
    int suspend;
    long long wake_deadline_ms; /* -1: input-only wake, no maintenance alarm */
    const char *hold;
};

struct pd_idle_plan pd_idle_decide(const struct pd_idle_state *, const struct pd_idle_env *);
void pd_idle_result(struct pd_idle_state *, long long now_ms, int failed,
                    int unsolicited_short_wake);
#endif
