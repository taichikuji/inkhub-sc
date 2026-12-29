#include "powerd_idle.h"
#include <assert.h>
#include <limits.h>
#include <stdio.h>

int main(void)
{
    struct pd_idle_state s = {0};
    struct pd_idle_env e = {
        .enabled=1, .capable=1, .participants_ready=1, .exclusive_lease=1,
        .now_ms=100000, .last_input_ms=1000, .quiet_ms=10000,
        .app_deadline_ms=-1, .sleep_deadline_ms=-1, .off_deadline_ms=-1
    };
    struct pd_idle_plan p = pd_idle_decide(&s, &e);
    assert(p.suspend && p.wake_deadline_ms == -1); /* no periodic polling wake */
    e.app_deadline_ms=150000; e.sleep_deadline_ms=140000; e.off_deadline_ms=130000;
    p=pd_idle_decide(&s, &e);
    assert(p.suspend && p.wake_deadline_ms == 130000);
    e.now_ms=129001; assert(!pd_idle_decide(&s, &e).suspend);
    e.now_ms=140000; assert(!pd_idle_decide(&s, &e).suspend); /* sleep time counts */
    e.now_ms=100000;
#define REFUSES(field, value) do { int old=e.field; e.field=value; assert(!pd_idle_decide(&s,&e).suspend); e.field=old; } while (0)
    REFUSES(enabled,0); REFUSES(capable,0); REFUSES(participants_ready,0);
    REFUSES(exclusive_lease,0); REFUSES(pending_input,1); REFUSES(active_work,1);
    REFUSES(external_power,-1);
    /* Round 91: a radio that is still up AFTER the caller took the link
     * down, or whose state could not be read, is a hold. A radio merely
     * being on is not: stock drops the association and sleeps cheaply,
     * which is ten times better than staying awake for it. */
    REFUSES(radios_up_after_takedown,-1); REFUSES(radios_up_after_takedown,1);
    e.last_input_ms=99000; assert(!pd_idle_decide(&s,&e).suspend); e.last_input_ms=1000;
    pd_idle_result(&s,100000,1,0); assert(s.retry_after_ms==110000);
    assert(!pd_idle_decide(&s,&e).suspend);
    pd_idle_result(&s,100000,0,1); assert(s.retry_after_ms==120000);
    for (int i=0;i<100;i++) pd_idle_result(&s,100000,1,0);
    assert(s.retry_after_ms==400000);
    pd_idle_result(&s,LLONG_MAX-1,1,0); assert(s.retry_after_ms==LLONG_MAX);
    pd_idle_result(&s,100000,0,0); assert(pd_idle_decide(&s,&e).suspend);
    e.off_deadline_ms=-2; assert(!pd_idle_decide(&s,&e).suspend);
    puts("transparent idle policy checks passed");
}
