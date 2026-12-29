#include "powerd_core.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

int main(void)
{
    struct pd_core c;
    struct pd_config cfg;
    struct pd_env e;
    struct pd_decision d;
    pd_config_defaults(&cfg);
    cfg.idle_minutes=1; cfg.power_off_minutes=2;
    memset(&e,0,sizeof(e));
    e.battery_capacity=80; e.battery_voltage_now=4000000;
    pd_core_init(&c,&cfg,1000);
    pd_core_baseline_clocks(&c,0);
    assert(pd_core_notice_transparent_resume(&c,60000)==60000);
    assert(c.last_activity_ms==1000 && c.ignore_input_until_ms==0);
    pd_decide(&c,&e,1100,&d);
    assert(d.idle_seconds==60 && d.away_seconds==60);
    /* Normal clock detection cannot count the same sleep twice. */
    assert(pd_core_notice_clocks(&c,60000,1100)==0);
    assert(pd_core_notice_transparent_resume(&c,90000)==30000);
    pd_decide(&c,&e,1200,&d);
    assert(d.idle_seconds==90 && d.away_seconds==90);
    /* Explicit wake resets Sleep after, preserving total away time once. */
    pd_core_notice_resume(&c,1200);
    pd_decide(&c,&e,1200,&d);
    assert(d.idle_seconds==0 && d.away_seconds==90);
    pd_core_notice_activity(&c,1300);
    pd_decide(&c,&e,1300,&d);
    assert(d.idle_seconds==0 && d.away_seconds==0);
    puts("transparent clock: inactivity preserved without duplicate sleep or input suppression");
    return 0;
}
