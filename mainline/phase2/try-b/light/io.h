// SPDX-License-Identifier: GPL-2.0
/* E70K10B. Kobo GPL drivers/video/backlight/lm3630a_bl.c
 * (Texas Instruments, 2012), chip_init and _lm3630a_set_FL.
 * TI SNVS974B tables 3-13,19-20. No default current or PWM. */
struct lamp {
	struct gpio_desc *power, *enable;
	struct regmap *map;
	bool attempted;
	unsigned int control, status, samples;
	bool have_control, have_status;
	bool on, awake;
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
	l->on = l->awake = false;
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

static inline int put_checked(struct lamp *l, const char *stage, u8 reg, u8 value)
{
	if (send_byte(l, stage, reg, value))
		return l->fault;
	return verify(l, stage, reg, value);
}
