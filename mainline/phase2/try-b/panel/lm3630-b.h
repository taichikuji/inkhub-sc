// SPDX-License-Identifier: GPL-2.0
/* E70K10B. Kobo GPL drivers/video/backlight/lm3630a_bl.c
 * (Texas Instruments, 2012), chip_init and _lm3630a_set_FL.
 * TI SNVS974B tables 3-13,19-20. No default current or PWM. */
struct point {
	u8 a, b, ia, ib;
};

struct lamp {
	struct gpio_desc *power, *enable;
	struct regmap *map;
	struct point last;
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
	pr_err("libra-light: bus=0 addr=0x36 stage=%s op=%s errno=%d reg=%d expected=%d observed=%d\n",
	       stage, op, err, reg, expected, observed);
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
	return l->fault;
}

static int read_byte(struct lamp *l, const char *stage, u8 reg, int expected,
		     unsigned int *actual)
{
	int ret = regmap_read(l->map, reg, actual);

	return ret ? reject(l, stage, "read", ret, reg, expected, -1) : 0;
}

static int verify(struct lamp *l, const char *stage, u8 reg, u8 value)
{
	unsigned int actual;

	if (read_byte(l, stage, reg, value, &actual))
		return l->fault;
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

static int wake(struct lamp *l)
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
	    verify(l, "reset-status", 9, 0))
		return l->fault;
	if (put_checked(l, "filter", 0x50, 3) || put_checked(l, "config", 1, 0x18) ||
	    put_checked(l, "on-off-ramp", 7, 0) || put_checked(l, "run-ramp", 8, 0) ||
	    put_checked(l, "boost", 2, 0x63))
		return l->fault;
	return 0;
}

/* TI table 4: SLEEP_CMD is writable, SLEEP_STATUS is asynchronous.
 * Keep Kobo's initial 1-2 ms wait. Only the exact pending state on first
 * wake merits another read. Never retry a write, NACK or invalid state. */
static int banks_off(struct lamp *l, bool waking)
{
	unsigned int value, i;

	if (send_byte(l, "banks-off", 0, 0))
		return l->fault;
	for (i = 0; i < 10; i++) {
		usleep_range(1000, 2000);
		if (read_byte(l, "banks-off", 0, 0, &value))
			return l->fault;
		if (!value) {
			if (i)
				pr_info("libra-light: SLEEP_STATUS cleared after %u reads\n", i + 1);
			return 0;
		}
		if (!waking || value != 0x40)
			return reject(l, "banks-off", "mismatch", -EIO, 0, 0, value);
		if (verify(l, "wake-status", 9, 0))
			return l->fault;
	}
	return reject(l, "wake", "timeout", -ETIMEDOUT, 0, 0, value);
}

static int illuminate(struct lamp *l, const struct point *p)
{
	bool waking = !l->on;
	unsigned int a;

	if (l->fault)
		return l->fault;
	if (!p)
		return cut(l);
	if (p->ia > 31 || p->ib > 31 || !(p->a | p->b)) {
		reject(l, "calibration", "point", -EINVAL, -1, -1, -1);
		return cut(l);
	}
	if (!waking && !memcmp(&l->last, p, sizeof(*p))) {
		if (verify(l, "repeat-status", 9, 0) || verify(l, "repeat-control", 0, 6))
			return cut(l);
		return 0;
	}
	if (waking && wake(l))
		return cut(l);
	/* Hold both banks off across the whole pair. Kobo masks I_A to five
	 * bits (TI table 9). Preserve sampler fields and check the full byte. */
	if (verify(l, "pre-status", 9, 0) || banks_off(l, waking) ||
	    read_byte(l, "current-a-before", 5, -1, &a) ||
	    put_checked(l, "brightness-a", 3, p->a) ||
	    put_checked(l, "current-a", 5, (a & 0xe0) | p->ia) ||
	    put_checked(l, "brightness-b", 4, p->b) ||
	    put_checked(l, "current-b", 6, p->ib) ||
	    verify(l, "pre-enable-status", 9, 0) ||
	    put_checked(l, "enable", 0, 6))
		return cut(l);
	msleep(10);
	if (verify(l, "active-status", 9, 0) || verify(l, "active-control", 0, 6))
		return cut(l);
	l->last = *p;
	return 0;
}
