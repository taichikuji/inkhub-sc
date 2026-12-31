// SPDX-License-Identifier: GPL-2.0
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <errno.h>
#include <string.h>
typedef uint8_t u8;
struct gpio_desc { int high; };
struct regmap { u8 bytes[81]; };
static struct gpio_desc enable, power;
static int elapsed, transfers, fail_at, writes;

static int gpiod_get_value_cansleep(struct gpio_desc *pin) { return pin->high; }
static int gpiod_set_value_cansleep(struct gpio_desc *pin, int v)
{
	if (pin == &enable && v)
		assert(power.high);
	if (pin == &power && !v)
		assert(!enable.high);
	pin->high = v;
	return 0;
}
static void msleep(int n) { elapsed += n; }
static void usleep_range(int a, int b) { assert(a == 1000 && b == 2000); }
static int regmap_read(struct regmap *m, u8 r, unsigned int *v)
{
	assert(enable.high && power.high && elapsed >= 50);
	*v = m->bytes[r];
	return ++transfers == fail_at ? -EIO : 0;
}
static int regmap_write(struct regmap *m, u8 r, u8 v)
{
	assert(enable.high && power.high && elapsed >= 50);
	writes++;
	if (r >= 3 && r <= 6)
		assert(m->bytes[0] == 0);
	if (++transfers == fail_at)
		return -EIO;
	m->bytes[r] = v;
	return 0;
}
#include "../../mainline/phase2/try-b/panel/lm3630-b.h"

int main(void)
{
	const struct regmap reset = {.bytes = {0xc0, 0x18, 0x38, [31] = 2}};
	struct regmap map = reset;
	struct lamp l = {.power = &power, .enable = &enable, .map = &map};
	const struct point cold = {0, 149, 0, 5}, mixed = {168, 169, 7, 3};
	int i, count;

	assert(!illuminate(&l, &cold));
	assert(map.bytes[0] == 6 && map.bytes[2] == 0x63 && map.bytes[4] == 149);
	assert(!illuminate(&l, &mixed));
	assert(map.bytes[3] == 168 && map.bytes[4] == 169 &&
	       map.bytes[5] == 7 && map.bytes[6] == 3);
	writes = 0;
	assert(!illuminate(&l, &mixed) && !writes);
	count = transfers;
	assert(!illuminate(&l, NULL) && !enable.high && !power.high);
	for (i = 1; i <= count; i++) {
		map = reset;
		l.fault = elapsed = transfers = 0;
		fail_at = i;
		if (!illuminate(&l, &cold) && !illuminate(&l, &mixed))
			assert(illuminate(&l, &mixed));
		assert(l.fault && !power.high && !enable.high);
		assert(illuminate(&l, &cold) && transfers == i);
	}
	for (i = 0; i < 3; i++) {
		struct point bad = cold;
		map = reset;
		l.fault = fail_at = elapsed = transfers = 0;
		if (!i) map.bytes[31] = 0;
		if (i == 1) map.bytes[9] = 4;
		if (i == 2) bad.ib = 32;
		assert(illuminate(&l, &bad) && !enable.high && !power.high);
	}
	printf("LM3630A power, codes, selectors, off and %d bus aborts OK\n", count);
}
