// SPDX-License-Identifier: GPL-2.0
// Compile the very same sequencing code with memory-backed GPIO and regmap.
#include <assert.h>
#include <errno.h>
#include <stdbool.h>
#include <stdio.h>

struct gpio_desc { int value; };
struct regmap { unsigned int bytes[9]; };
static struct gpio_desc pg, bias;
static int fail_at, writes, reads, fail_read, ticks;
static bool timeout, fault, drop;

static int regmap_write(struct regmap *map, unsigned int reg, unsigned int val)
{
	assert(reg < 7 && val <= 255 && !bias.value);
	if (++writes == fail_at)
		return -EIO;
	map->bytes[reg] = val;
	if (reg == 0) {
		pg.value = !!(val & 128) && !timeout;
		map->bytes[7] = pg.value | ((pg.value && fault) ? 2 : 0);
	}
	return 0;
}

static int regmap_read(struct regmap *map, unsigned int reg, unsigned int *val)
{
	if (++reads == fail_read)
		return -EIO;
	*val = map->bytes[reg];
	return 0;
}

#ifdef TEST_REFRESH
static struct gpio_desc input, en;
static unsigned long jiffies;
#endif
static int gpiod_get_value_cansleep(struct gpio_desc *pin) { return pin->value; }
static int gpiod_set_value_cansleep(struct gpio_desc *pin, int val)
{
#ifdef TEST_REFRESH
	if (pin == &input)
		assert(!en.value && !bias.value);
	else if (pin == &en)
		assert(input.value && !bias.value);
	else
#endif
	assert(pin == &bias && (!val || (pg.value && !fault)));
	pin->value = val;
	return 0;
}

static void msleep(int ms) { assert(ms == 10 || ms == 20); ticks++; }
static void usleep_range(int min, int max)
{
#ifdef TEST_REFRESH
	if (min != 500) {
		jiffies++;
		return;
	}
#endif
	assert(min == 500 && max == 700);
	if (drop)
		pg.value = 0;
}

#include "../../mainline/phase2/try-b/panel/sy7636-b.c"

#ifndef TEST_REFRESH
int main(void)
{
	struct regmap map = { .bytes = { [VHIGH] = 0x60 } };
	struct sy_b b = { &map, &pg, &bias, 0, false };

	for (int s = 0; s <= 511; s++) {
		b.unit_sel = s;
		writes = 0;
		assert(configure(&b, s ^ 1) == -ERANGE && !writes);
		if (s < 50 || s > 305) {
			assert(configure(&b, s) == -ERANGE && !writes);
			continue;
		}
		assert(!configure(&b, s) && read_selector(&b) == s);
		assert((map.bytes[VHIGH] & 127) == 0x60 && map.bytes[DELAY] == 0xaa);
		assert(map.bytes[VLDO] == 0x62 && map.bytes[EXT] == 0x21);
		assert(bias_on(&b) && !bias.value);
		assert(!display_on(&b) && !bias_on(&b) && bias.value);
		assert(!display_off(&b) && !bias.value && !pg.value);
		assert(display_on(&b) && !b.ready);
	}
	b.unit_sel = 147;
	for (fail_at = 1; fail_at <= 6; fail_at++) {
		writes = 0;
		assert(configure(&b, 147) && !b.ready && display_on(&b));
	}
	fail_at = 0;
	for (fail_read = 1; fail_read <= 11; fail_read++) {
		reads = 0;
		assert(configure(&b, 147) && !b.ready);
	}
	fail_read = 0;
	assert(!configure(&b, 147));
	map.bytes[VLOW]++;
	assert(display_on(&b) && !pg.value);
	assert(!configure(&b, 147));
	ticks = 0;
	timeout = true;
	assert(display_on(&b) == -ETIMEDOUT && ticks == 21 && !pg.value);
	timeout = false;
	fault = true;
	assert(!configure(&b, 147) && display_on(&b) == -EIO && !pg.value);
	fault = false;
	drop = true;
	assert(!configure(&b, 147) && !display_on(&b));
	assert(bias_on(&b) && !bias.value);
	assert(!display_off(&b));
	puts("SY7636 selector, sequence and injected errors OK");
}
#endif
