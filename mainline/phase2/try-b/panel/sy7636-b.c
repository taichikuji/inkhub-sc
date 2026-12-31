// SPDX-License-Identifier: GPL-2.0
// Libra B regulator core. No probe or boot-time I/O.
// Kobo GPL sy7636-core.c, sy7636-regulator.c and imx6sll-e70k14b00.dts.
// VCOM bit layout and PG before VCOM_EN: Pablo Mazzini, LKML 2026-10-26
// patches 3/7 and 4/7 (https://lists.openwall.net/linux-kernel/2026/10/26/49).
#ifdef __KERNEL__
#include <linux/delay.h>
#include <linux/gpio/consumer.h>
#include <linux/regmap.h>
#include <linux/regulator/driver.h>
#endif

/* Caller must own PWRALL/EN, validate B00 and serialize both regulators.
 * unit_sel comes from signed HWCONFIG bytes 55..56 after identity checks.
 * No default selector. Losing input power invalidates initialization.
 */
struct sy_b {
	struct regmap *map;
	struct gpio_desc *pg, *vcom;
	unsigned int unit_sel;
	bool ready;
};

enum { MODE, VLOW, VHIGH, VLDO, LENGTH, EXT, DELAY, STATUS };
enum { DAY_OFF = 0x60, DAY_ON = 0xe0 }; /* manual VCOM + LIGHTNESS */

static int checked_write(struct sy_b *b, unsigned int reg, unsigned int val)
{
	unsigned int actual;
	int ret = regmap_write(b->map, reg, val);

	if (!ret)
		ret = regmap_read(b->map, reg, &actual);
	if (ret)
		return ret;
	return actual == val ? 0 : -EIO;
}

static int power_good(struct sy_b *b, bool on)
{
	unsigned int flags;
	int pg, ret = regmap_read(b->map, STATUS, &flags);

	if (ret)
		return ret;
	pg = gpiod_get_value_cansleep(b->pg);
	if (pg < 0)
		return pg;
	if (flags & 0x1e)
		return -EIO;
	return (flags & 1) == on && pg == on ? 0 : -EAGAIN;
}

static int wait_good(struct sy_b *b, bool on)
{
	int i, ret;

	for (i = 0; i < 20; i++) {
		msleep(10);
		ret = power_good(b, on);
		if (ret != -EAGAIN)
			return ret;
	}
	return -ETIMEDOUT;
}

static int read_selector(struct sy_b *b)
{
	unsigned int low, high;
	int ret = regmap_read(b->map, VLOW, &low);

	if (!ret)
		ret = regmap_read(b->map, VHIGH, &high);
	if (ret)
		return ret;
	return low | ((high & 0x80) << 1);
}

static int configure(struct sy_b *b, unsigned int sel)
{
	unsigned int mode, high;
	int ret;

	b->ready = false;
	if (sel < 50 || sel > 305 || sel != b->unit_sel)
		return -ERANGE;
	ret = regmap_read(b->map, MODE, &mode);
	if (ret || (mode & 0x80) || gpiod_get_value_cansleep(b->vcom) != 0)
		return ret ? ret : -EBUSY;
	ret = power_good(b, false);
	if (ret)
		return ret;
	ret = regmap_read(b->map, VHIGH, &high);
	if (ret)
		return ret;
	/* Preserve reserved bits. The verified B00 VDDH_EXT field is zero. */
	high = (high & 0x60) | ((sel >> 8) << 7);
	ret = checked_write(b, LENGTH, 5);
	if (!ret)
		ret = checked_write(b, EXT, (1 << 5) | 1);
	if (!ret)
		ret = checked_write(b, VLOW, sel & 255);
	if (!ret)
		ret = checked_write(b, VHIGH, high);
	if (!ret)
		ret = checked_write(b, VLDO, (3 << 5) | 2);
	if (!ret)
		ret = checked_write(b, DELAY, 0xaa);
	if (!ret && read_selector(b) != (int)sel)
		ret = -EIO;
	b->ready = !ret;
	return ret;
}

static int display_off(struct sy_b *b)
{
	int ret, off, bias;

	b->ready = false;
	bias = gpiod_set_value_cansleep(b->vcom, 0);
	/* Kobo day-mode shutdown. Do not skip rails-off on a length error. */
	ret = checked_write(b, LENGTH, 0);
	off = checked_write(b, MODE, DAY_OFF);
	if (!off)
		off = wait_good(b, false);
	return off ? off : (bias ? bias : ret);
}

static int display_on(struct sy_b *b)
{
	int ret, off;

	if (!b->ready || read_selector(b) != (int)b->unit_sel)
		return -EINVAL;
	ret = power_good(b, false);
	if (ret)
		return ret;
	ret = checked_write(b, MODE, DAY_ON);
	if (!ret)
		ret = wait_good(b, true);
	if (!ret)
		return 0;
	off = display_off(b);
	return off ? off : ret;
}

static int bias_on(struct sy_b *b)
{
	unsigned int mode;
	int ret;

	if (!b->ready || read_selector(b) != (int)b->unit_sel)
		return -EINVAL;
	ret = regmap_read(b->map, MODE, &mode);
	if (ret || mode != DAY_ON)
		return ret ? ret : -EINVAL;
	ret = power_good(b, true);
	if (ret)
		return ret;
	ret = gpiod_set_value_cansleep(b->vcom, 1);
	if (ret)
		return ret;
	usleep_range(500, 700);
	ret = power_good(b, true);
	if (ret)
		gpiod_set_value_cansleep(b->vcom, 0);
	return ret;
}

#if defined(__KERNEL__) && !defined(ONESHOT)
static int get_sel(struct regulator_dev *r)
{
	return read_selector(rdev_get_drvdata(r));
}

static int set_sel(struct regulator_dev *r, unsigned int sel)
{
	return configure(rdev_get_drvdata(r), sel);
}

static int enable_bias(struct regulator_dev *r)
{
	return bias_on(rdev_get_drvdata(r));
}

static int disable_bias(struct regulator_dev *r)
{
	struct sy_b *b = rdev_get_drvdata(r);

	return gpiod_set_value_cansleep(b->vcom, 0);
}

static int enable_display(struct regulator_dev *r)
{
	return display_on(rdev_get_drvdata(r));
}

static int disable_display(struct regulator_dev *r)
{
	return display_off(rdev_get_drvdata(r));
}

static const struct regulator_ops bias_ops = {
	.list_voltage = regulator_list_voltage_linear,
	.map_voltage = regulator_map_voltage_linear,
	.get_voltage_sel = get_sel,
	.set_voltage_sel = set_sel,
	.enable = enable_bias,
	.disable = disable_bias,
};

static const struct regulator_ops display_ops = {
	.enable = enable_display,
	.disable = disable_display,
};

/* No registration until input-power lifetime and EPDC unwind are verified. */
const struct regulator_desc libra_b_rails[] = {
	{ .name = "VCOM", .type = REGULATOR_VOLTAGE, .ops = &bias_ops,
	  .min_uV = 500000, .linear_min_sel = 50, .n_voltages = 306,
	  .uV_step = 10000 },
	{ .name = "DISPLAY", .type = REGULATOR_VOLTAGE, .ops = &display_ops, .id = 1 },
};
#endif
