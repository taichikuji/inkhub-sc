// SPDX-License-Identifier: GPL-2.0
/* Scripted hardware boundaries, no device access. */
#include <assert.h>
#include <errno.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
typedef uint8_t u8;
struct gpio_desc { int high; };
struct regmap { u8 bytes[81]; };
static struct gpio_desc power, enable;
static struct regmap map;
static int bus, gpio, fail_bus, fail_pin, alarms, flag_at, flags, stop_at;
static int delay50, ramps, writes, corrupt_at, readbacks;
static char order[128];
#define pr_err(...) ((void)0)

static int gpiod_set_value_cansleep(struct gpio_desc *p, int value)
{
	if (++gpio == fail_pin)
		return -EIO;
	if (value && p == &enable)
		assert(power.high);
	p->high = value;
	return 0;
}

static int gpiod_get_value_cansleep(struct gpio_desc *p)
{
	return ++gpio == fail_pin ? -EIO : p->high;
}

static void msleep(int n) { assert(n == 50); delay50++; }
static void usleep_range(int a, int b)
{
	assert(b == a + 1000 && (a == 1000 || a == 4000));
	ramps += a == 4000;
}

static int regmap_read(struct regmap *m, u8 r, unsigned int *v)
{
	assert(enable.high && power.high && !stop_at);
	if (++bus == fail_bus)
		return -ENXIO;
	*v = m->bytes[r];
	if (r == 9 && ++alarms == flag_at) {
		*v = flags;
		stop_at = bus;
	}
	if (r != 9 && ++readbacks == corrupt_at)
		*v ^= 1;
	return 0;
}

static int regmap_write(struct regmap *m, u8 r, u8 value)
{
	assert(enable.high && power.high && !stop_at);
	if (++bus == fail_bus)
		return -EREMOTEIO;
	assert(r != 9 && r != 10 && r != 11 && (r != 2 || value == 0x63));
	assert(writes + 1 < (int)sizeof(order));
	order[writes++] = r == 80 ? 'F' : '0' + r;
	order[writes] = 0;
	if (!r)
		value = value & 0x80 ? value | 0x40 : value & ~0x40;
	m->bytes[r] = value;
	return 0;
}
#include "../../mainline/phase2/try-b/light/sequence.h"

static const struct lamp_point cold = {0, 149, 3, 2};
static struct lamp reset(void)
{
	enable.high = power.high = 0;
	map = (struct regmap){.bytes = {0xc0, 0x18, 0x38, 0, 0, 31, 31, [31] = 2}};
	bus = gpio = alarms = stop_at = delay50 = ramps = writes = readbacks = 0;
	return (struct lamp){.power = &power, .enable = &enable, .map = &map};
}

static int run(bool probe)
{
	struct lamp l = reset();
	/* Synthetic second point exercises a selector change and a zero code. */
	struct lamp_point warm = {148, 0, 2, 3};
	if ((!probe || !lamp_probe(&l)) && !lamp_apply(&l, &cold)) {
		assert(!strcmp(order, "F78256003403546") && ramps == 1);
		assert(delay50 == !probe && map.bytes[0] == 6);
		if (!lamp_apply(&l, &warm)) {
			assert(!strcmp(order, "F782560034035463546") && ramps == 2);
			assert(map.bytes[3] == 148 && !map.bytes[4]);
			lamp_apply(&l, NULL);
		}
	}
	assert(!l.on && !l.awake);
	if (!fail_pin)
		assert(!power.high && !enable.high);
	int total = bus + gpio;
	assert(lamp_apply(&l, NULL) == l.fault && total == bus + gpio);
	if (l.fault) {
		assert(lamp_probe(&l) == l.fault && lamp_apply(&l, &cold) == l.fault);
		assert(total == bus + gpio);
	}
	return l.fault;
}

int main(void)
{
	for (int probe = 0; probe < 2; probe++) {
		assert(!run(probe));
		int n = bus, pins = gpio, samples = alarms;
		for (fail_bus = 1; fail_bus <= n; fail_bus++)
			assert(run(probe) < 0 && bus == fail_bus);
		fail_bus = 0;
		for (fail_pin = 1; fail_pin <= pins; fail_pin++)
			assert(run(probe) < 0);
		fail_pin = 0;
		for (flag_at = 1; flag_at <= samples; flag_at++)
			for (flags = 1; flags <= 255; flags++)
				assert(run(probe) == -EIO && bus == stop_at);
		flag_at = 0;
		printf("probe=%d: %d bus, %d GPIO failures and %d alarm injections OK\n",
		       probe, n, pins, samples * 255);
	}
	struct lamp l = reset();
	for (corrupt_at = 1; corrupt_at <= 6; corrupt_at++) {
		l = reset();
		assert(lamp_probe(&l) == -EIO && !writes && !power.high);
	}
	corrupt_at = 0;
	l = reset();
	assert(!lamp_probe(&l));
	assert(lamp_probe(&l) == -EALREADY);
	map.bytes[2] ^= 1;
	assert(lamp_apply(&l, &cold) == -EIO && !power.high);
	for (int code = 0; code < 4; code++) {
		l = reset();
		struct lamp_point invalid = {0, code, 3, 2};
		assert(lamp_apply(&l, &invalid) == -EINVAL && !bus && !gpio);
	}
	l = reset();
	assert(lamp_apply(&l, &(struct lamp_point){0,149,32,2}) == -EINVAL && !bus);
	static struct lamp_point table[10100];
	table[19] = cold;
	table[10099] = (struct lamp_point){148,0,2,3};
	l = reset();
	assert(!lamp_select(&l, table, sizeof table, 20, 0) && map.bytes[4] == 149);
	assert(!lamp_select(&l, table, sizeof table, 100, 100) && map.bytes[3] == 148);
	int before = bus;
	assert(lamp_select(&l, table, sizeof table, 101, 0) == -EINVAL);
	assert(!power.high && bus == before);
	l = reset();
	assert(lamp_select(&l, table, sizeof table - 1, 1, 0) == -EINVAL);
	l = reset();
	assert(lamp_select(&l, table, sizeof table, 1, 101) == -EINVAL);
	l = reset();
	assert(!lamp_select(&l, NULL, 0, 0, 101) && !bus && !gpio);
	assert(lamp_select(&l, NULL, 0, 1, 0) == -EINVAL);
	return 0;
}
