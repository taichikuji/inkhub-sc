// SPDX-License-Identifier: GPL-2.0
/* E70K10B only. Derived from Kobo GPL lm3630a_bl.c, Texas Instruments 2012.
 * No driver registration. The caller must serialize requests and authenticate
 * the complete HWCONFIG + catalogue before passing a decoded point. */
#include "io.h"

struct lamp_point { u8 a, b, ia, ib; };

static int masked(struct lamp *l, const char *stage, u8 reg, u8 mask, u8 bits)
{
	unsigned int old;
	u8 next;

	if (read_byte(l, stage, reg, bits, &old))
		return l->fault;
	next = (old & ~mask) | bits;
	return next == old ? 0 : send_byte(l, stage, reg, next);
}

/* Probe has no 50 ms demand delay. Neither path assumes a bootloader level.
 * A non-reset handoff is a refusal, never an invitation to cycle HWEN. */
static int lamp_init(struct lamp *l, bool probe)
{
	l->on = true;
	if (pin(l, l->power, "power", 1, true) ||
	    pin(l, l->power, "power", 1, false) ||
	    pin(l, l->enable, "hwen", 1, true) ||
	    pin(l, l->enable, "hwen", 1, false))
		return l->fault;
	if (!probe)
		msleep(50);
	usleep_range(1000, 2000);
	if (pin(l, l->power, "power-settled", 1, false) ||
	    pin(l, l->enable, "hwen-settled", 1, false) ||
	    verify(l, "revision", 31, 2) || verify(l, "reset", 0, 0xc0) ||
	    verify(l, "config", 1, 0x18) || verify(l, "boost-reset", 2, 0x38) ||
	    verify(l, "reset-a", 3, 0) || verify(l, "reset-b", 4, 0) ||
	    verify(l, "mask", 10, 0) || verify(l, "reset-status", 9, 0) ||
	    put_checked(l, "filter", 0x50, 3) || masked(l, "pwm", 1, 7, 0) ||
	    put_checked(l, "on-off-ramp", 7, 0) || put_checked(l, "run-ramp", 8, 0) ||
	    put_checked(l, "boost", 2, 0x63) ||
	    masked(l, "init-ia", 5, 31, 0) || send_byte(l, "init-ib", 6, 0) ||
	    masked(l, "arm-a", 0, 0x14, 4) || masked(l, "arm-b", 0, 0x0b, 2))
		return l->fault;
	usleep_range(1000, 2000);
	if (send_byte(l, "init-a", 3, 0) || send_byte(l, "init-b", 4, 0) ||
	    verify(l, "armed", 0, 0xc6) || verify(l, "feedback", 1, 0x18) ||
	    verify(l, "ia", 5, 0) || verify(l, "ib", 6, 0) ||
	    verify(l, "a", 3, 0) || verify(l, "b", 4, 0) ||
	    verify(l, "armed-status", 9, 0))
		return l->fault;
	return 0;
}

static int lamp_probe(struct lamp *l)
{
	if (l->fault || l->on)
		return l->fault ? l->fault : -EALREADY;
	return lamp_init(l, true) ? cut(l) : 0;
}

static int lamp_check(struct lamp *l, const struct lamp_point *p)
{
	if (verify(l, "status", 9, 0) || verify(l, "control", 0, 6) ||
	    verify(l, "feedback", 1, 0x18) || verify(l, "boost", 2, 0x63) ||
	    verify(l, "a", 3, p->a) || verify(l, "ia", 5, p->ia) ||
	    verify(l, "b", 4, p->b) || verify(l, "ib", 6, p->ib) ||
	    verify(l, "end-status", 9, 0))
		return l->fault;
	return 0;
}

/* NULL is an explicit OFF. Never fall through to I2C after dropping power. */
static int lamp_apply(struct lamp *l, const struct lamp_point *p)
{
	if (l->fault)
		return l->fault;
	if (!p)
		return l->on ? cut(l) : 0;
	if (p->ia > 31 || p->ib > 31 || !(p->a | p->b) ||
	    (p->a && p->a < 4) || (p->b && p->b < 4)) {
		reject(l, "calibration", "point", -EINVAL, -1, -1, -1);
		return l->on ? cut(l) : l->fault;
	}
	if ((!l->on && lamp_init(l, false)) ||
	    pin(l, l->power, "power-active", 1, false) ||
	    pin(l, l->enable, "hwen-active", 1, false) ||
	    verify(l, "pre-status", 9, 0) ||
	    verify(l, "pre-feedback", 1, 0x18) || verify(l, "pre-boost", 2, 0x63) ||
	    verify(l, "pre-control", 0, l->awake ? 6 : 0xc6) ||
	    masked(l, "wake", 0, 0x80, 0))
		return cut(l);
	usleep_range(1000, 2000);
	/* Vendor order. No interleaved user callbacks or readback of half a pair. */
	if (send_byte(l, "brightness-a", 3, p->a) ||
	    masked(l, "current-a", 5, 31, p->ia) ||
	    send_byte(l, "brightness-b", 4, p->b) ||
	    send_byte(l, "current-b", 6, p->ib) ||
	    masked(l, "banks", 0, 6, 6) || lamp_check(l, p))
		return cut(l);
	/* Table 11: start code zero is 4 ms. Never delay a first alarm. */
	usleep_range(4000, 5000);
	if (lamp_check(l, p))
		return cut(l);
	l->awake = true;
	return 0;
}

/* light-table.rs order. Caller owns the immutable, authenticated array. */
static int lamp_select(struct lamp *l, const struct lamp_point *table,
		       size_t bytes, unsigned int percent, unsigned int warmth)
{
	if (!percent || l->fault)
		return lamp_apply(l, NULL);
	if (!table || bytes != 101 * 100 * sizeof(*table) ||
	    percent > 100 || warmth > 100) {
		reject(l, "calibration", "index", -EINVAL, -1, -1, -1);
		return l->on ? cut(l) : l->fault;
	}
	return lamp_apply(l, table + warmth * 100 + percent - 1);
}
