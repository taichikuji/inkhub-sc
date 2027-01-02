// SPDX-License-Identifier: GPL-2.0
/* Host simulation only. Retired after OVP at zero brightness. */
/* E70K10B. Kobo GPL drivers/video/backlight/lm3630a_bl.c
 * (Texas Instruments, 2012), chip_init and _lm3630a_set_FL.
 * TI SNVS974B tables 3-13,19-20. No default current or PWM. */
struct lamp {
	struct gpio_desc *power, *enable;
	struct regmap *map;
	bool attempted;
	unsigned int control, status, samples;
	bool have_control, have_status;
	bool on;
	int fault;
	const char *stage, *op;
	int reg, expected, observed;
};

/* Retain the first failed operation even if shutdown itself fails. A bus
 * error has no observed byte. Never read a second time to construct a log. */
static int reject(struct lamp *l, const char *stage, const char *op, int err,
		  int reg, int expected, int observed)
{
	if (!l->fault) {
		l->fault = err;
		l->stage = stage;
		l->op = op;
		l->reg = reg;
		l->expected = expected;
		l->observed = observed;
	}
	return l->fault;
}

static int pin(struct lamp *l, struct gpio_desc *gpio, const char *stage,
	       int target, bool set)
{
	int ret;

	if (set) {
		ret = gpiod_set_value_cansleep(gpio, target);
		if (ret)
			return reject(l, stage, "gpio-set", ret, -1, target, -1);
		return 0;
	}
	ret = gpiod_get_value_cansleep(gpio);
	if (ret != target)
		return reject(l, stage, "gpio-read", ret < 0 ? ret : -EIO,
			      -1, target, ret < 0 ? -1 : ret);
	return 0;
}

static int cut(struct lamp *l)
{
	/* Both safety outputs must be lowered even after the first error. */
	pin(l, l->enable, "hwen-off", 0, true);
	pin(l, l->power, "power-off", 0, true);
	if (l->on)
		msleep(50);
	l->on = false;
	pin(l, l->enable, "hwen-off", 0, false);
	pin(l, l->power, "power-off", 0, false);
	/* Never block on a console before cutting power. */
	if (l->fault)
		pr_err("libra-light: bus=0 addr=0x36 stage=%s op=%s errno=%d reg=%d expected=%d observed=%d\n",
		       l->stage, l->op, l->fault, l->reg, l->expected, l->observed);
	return l->fault;
}

static int read_byte(struct lamp *l, const char *stage, u8 reg, int expected,
		     unsigned int *actual)
{
	int ret = regmap_read(l->map, reg, actual);

	if (ret)
		return reject(l, stage, "read", ret, reg, expected, -1);
	if (reg == 0) {
		l->control = *actual;
		l->have_control = true;
	} else if (reg == 9) {
		/* TI table 13: read clears flags only outside sleep. */
		l->status = *actual;
		l->have_status = true;
		l->samples++;
	}
	return 0;
}

static int verify(struct lamp *l, const char *stage, u8 reg, u8 value)
{
	unsigned int actual;

	if (read_byte(l, stage, reg, value, &actual))
		return l->fault;
	/* Table 13 reports events, not a live voltage or a failed transfer.
	 * Preserve mixed and unknown bits. Never poll for a clear to proceed. */
	if (reg == 9 && actual)
		return reject(l, stage, actual == 2 ? "ovp-event" : "status-event",
			      -EIO, reg, value, actual);
	if (actual != value)
		return reject(l, stage, "mismatch", -EIO, reg, value, actual);
	return 0;
}

static int send_byte(struct lamp *l, const char *stage, u8 reg, u8 value)
{
	int ret = regmap_write(l->map, reg, value);

	return ret ? reject(l, stage, "write", ret, reg, value, -1) : 0;
}

static int put_checked(struct lamp *l, const char *stage, u8 reg, u8 value)
{
	if (send_byte(l, stage, reg, value))
		return l->fault;
	return verify(l, stage, reg, value);
}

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
