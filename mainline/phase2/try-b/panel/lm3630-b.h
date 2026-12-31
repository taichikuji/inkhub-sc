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
};

static int cut(struct lamp *l)
{
	int ret = gpiod_set_value_cansleep(l->enable, 0);

	ret |= gpiod_set_value_cansleep(l->power, 0);
	if (l->on)
		msleep(50);
	l->on = false;
	if (ret || gpiod_get_value_cansleep(l->enable) ||
	    gpiod_get_value_cansleep(l->power))
		l->fault = -EIO;
	return l->fault;
}

static int verify(struct lamp *l, u8 reg, u8 value)
{
	unsigned int actual;

	return regmap_read(l->map, reg, &actual) || actual != value ? -EIO : 0;
}

static int put_checked(struct lamp *l, u8 reg, u8 value)
{
	return regmap_write(l->map, reg, value) || verify(l, reg, value) ? -EIO : 0;
}

static int wake(struct lamp *l)
{
	l->on = true;
	if (gpiod_set_value_cansleep(l->power, 1) ||
	    gpiod_get_value_cansleep(l->power) != 1 ||
	    gpiod_set_value_cansleep(l->enable, 1) ||
	    gpiod_get_value_cansleep(l->enable) != 1)
		return -EIO;
	msleep(50);
	usleep_range(1000, 2000);
	/* Refuse unexpected silicon or reset state before the first write. */
	if (verify(l, 0x1f, 2) || verify(l, 0, 0xc0) ||
	    verify(l, 1, 0x18) || verify(l, 2, 0x38) ||
	    verify(l, 3, 0) || verify(l, 4, 0) || verify(l, 9, 0))
		return -ENODEV;
	if (put_checked(l, 0x50, 3) || put_checked(l, 1, 0x18) ||
	    put_checked(l, 7, 0) || put_checked(l, 8, 0) ||
	    put_checked(l, 2, 0x63))
		return -EIO;
	return 0;
}

static int illuminate(struct lamp *l, const struct point *p)
{
	int ret;

	if (!p || l->fault)
		return cut(l);
	if (p->ia > 31 || p->ib > 31 || !(p->a | p->b)) {
		l->fault = -EINVAL;
		return cut(l);
	}
	/* A drag and the release can resolve to the same calibrated point.
	 * Check status without toggling either bank a second time. */
	if (l->on && !memcmp(&l->last, p, sizeof(*p))) {
		if (verify(l, 9, 0) || verify(l, 0, 6))
			goto fail;
		return 0;
	}
	if (!l->on) {
		ret = wake(l);
		if (ret) {
			l->fault = ret;
			return cut(l);
		}
	}
	/* Keep both banks disabled while changing a calibrated pair. Never
	 * combine one colour's brightness with another colour's current. */
	if (verify(l, 9, 0) || regmap_write(l->map, 0, 0))
		goto fail;
	usleep_range(1000, 2000);
	if (verify(l, 0, 0) || put_checked(l, 3, p->a) ||
	    put_checked(l, 5, p->ia) || put_checked(l, 4, p->b) ||
	    put_checked(l, 6, p->ib) || put_checked(l, 0, 6))
		goto fail;
	msleep(10);
	if (!verify(l, 9, 0)) {
		l->last = *p;
		return 0;
	}
fail:
	l->fault = -EIO;
	return cut(l);
}
