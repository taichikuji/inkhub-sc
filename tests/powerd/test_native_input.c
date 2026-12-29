#include <assert.h>
#include <stdio.h>
#include "powerd_input.h"

int main(void)
{
    struct pd_config cfg;
    struct pd_core native, reference;
    struct pd_input_event events[3] = {0};
    /* Independent ABI gate: musl time64 plus old kernel headers used to
     * make this 24 on ARM32. The kernel still supplies 16-byte records. */
    assert(sizeof(events[0]) == (sizeof(void *) == 4 ? 16 : 24));
    unsigned char expected[3 * PD_EVENT_WIRE_SIZE] = {0};
    pd_config_defaults(&cfg);
    pd_core_init(&native, &cfg, 0);
    pd_core_init(&reference, &cfg, 0);
    events[0].type = EV_KEY; events[0].code = KEY_POWER; events[0].value = 1;
    events[1].type = EV_SYN;
    events[2].type = EV_KEY; events[2].code = KEY_POWER; events[2].value = 0;
    expected[8] = EV_KEY; expected[10] = KEY_POWER; expected[12] = 1;
    expected[40] = EV_KEY; expected[42] = KEY_POWER;
    assert(pd_feed_native(&native, events, sizeof(events) - 1, 1000) == -1);
    assert(native.events_seen == 0);
    assert(pd_feed_native(&native, events, sizeof(events), 1000) == 0);
    assert(pd_core_feed(&reference, expected, sizeof(expected), 1000) == 3);
    assert(memcmp(&native, &reference, sizeof(native)) == 0);
    /* Unaligned buffers and negative tracking IDs must keep their meaning. */
    events[0].type = EV_ABS; events[0].code = ABS_MT_TRACKING_ID;
    events[0].value = -1;
    unsigned char unaligned[1 + sizeof(struct pd_input_event)];
    memcpy(unaligned + 1, events, sizeof(events[0]));
    memset(expected, 0, PD_EVENT_WIRE_SIZE);
    expected[8] = EV_ABS; expected[10] = ABS_MT_TRACKING_ID;
    memset(expected + 12, 255, 4);
    assert(pd_feed_native(&native, unaligned + 1, sizeof(events[0]), 2000) == 0);
    pd_core_feed(&reference, expected, PD_EVENT_WIRE_SIZE, 2000);
    assert(memcmp(&native, &reference, sizeof(native)) == 0);
    printf("native %zu-byte evdev: same policy as the 16-byte fixtures\n", sizeof(events[0]));
    return 0;
}
