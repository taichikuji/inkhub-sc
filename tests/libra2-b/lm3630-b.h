// SPDX-License-Identifier: GPL-2.0
/* Retired zero-brightness simulation only. */
#include "../../mainline/phase2/try-b/light/io.h"

static int setup_asleep(struct lamp *l)
{
	l->on = true;
	if (pin(l, l->power, "power-on", 1, true) ||
	    pin(l, l->power, "power-on", 1, false) ||
	    pin(l, l->enable, "hwen-on", 1, true) ||
	    pin(l, l->enable, "hwen-on", 1, false))
		return l->fault;
	msleep(50);
	usleep_range(1000, 2000);
	if (pin(l, l->power, "power-settled", 1, false) ||
	    pin(l, l->enable, "hwen-settled", 1, false))
		return l->fault;
	/* TI table 3. No writes on unexpected silicon or reset state. */
	if (verify(l, "revision", 0x1f, 2) || verify(l, "reset", 0, 0xc0) ||
	    verify(l, "reset", 1, 0x18) || verify(l, "reset", 2, 0x38) ||
	    verify(l, "reset", 3, 0) || verify(l, "reset", 4, 0) ||
	    verify(l, "interrupt-enable", 10, 0) ||
	    verify(l, "reset-status", 9, 0))
		return l->fault;
	if (put_checked(l, "filter", 0x50, 3) || put_checked(l, "config", 1, 0x18) ||
	    put_checked(l, "on-off-ramp", 7, 0) || put_checked(l, "run-ramp", 8, 0) ||
	    put_checked(l, "boost", 2, 0x63))
		return l->fault;
	return 0;
}

/* Match Kobo chip_init with both brightness codes held at reset zero.
 * Selector zero is the vendor initialization code, NOT a zero-current
 * guarantee. Never write a brightness register or change feedback/OVP
 * from the values used by the stock driver. */
static int dark_cycle(struct lamp *l)
{
	unsigned int a, ctrl, i;

	if (l->attempted)
		return -EALREADY;
	l->attempted = true;
	if (l->fault)
		return l->fault;
	if (setup_asleep(l) || verify(l, "setup-status", 9, 0) ||
	    read_byte(l, "current-a-before", 5, -1, &a) ||
	    put_checked(l, "current-a-init", 5, a & 0xe0) ||
	    put_checked(l, "current-b-init", 6, 0) ||
	    verify(l, "sleep", 0, 0xc0) ||
	    send_byte(l, "arm-a", 0, 0x84) || verify(l, "arm-a", 0, 0xc4) ||
	    send_byte(l, "arm-b", 0, 0x86) || verify(l, "arm-b", 0, 0xc6))
		return cut(l);
	usleep_range(1000, 2000);
	if (verify(l, "armed-control", 0, 0xc6) ||
	    verify(l, "armed-a", 3, 0) || verify(l, "armed-b", 4, 0) ||
	    verify(l, "armed-feedback", 1, 0x18) || verify(l, "armed-boost", 2, 0x63) ||
	    verify(l, "armed-status", 9, 0) || send_byte(l, "wake", 0, 6))
		return cut(l);

	/* No more writes. Sample once per boundary. Any flag cuts both
	 * GPIOs immediately, even if it might have been transient. */
	for (i = 0; i < 10; i++) {
		usleep_range(1000, 2000);
		if (read_byte(l, "wake", 0, 6, &ctrl))
			return cut(l);
		if (ctrl != 0x46 && ctrl != 6) {
			reject(l, "wake", "mismatch", -EIO, 0, 6, ctrl);
			return cut(l);
		}
		if (verify(l, ctrl == 6 ? "awake-status" : "pending-status", 9, 0))
			return cut(l);
		if (ctrl == 6) {
			if (verify(l, "awake-a", 3, 0) || verify(l, "awake-b", 4, 0) ||
			    verify(l, "awake-feedback", 1, 0x18) ||
			    verify(l, "awake-boost", 2, 0x63) ||
			    verify(l, "final-control", 0, 6))
				return cut(l);
			verify(l, "final-status", 9, 0);
			return cut(l);
		}
	}
	reject(l, "wake", "timeout", -ETIMEDOUT, 0, 6, ctrl);
	return cut(l);
}
