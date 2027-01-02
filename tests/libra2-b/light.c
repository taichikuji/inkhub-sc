// SPDX-License-Identifier: GPL-2.0
/* Mock the LM3630A sleep flag and table 13 read-to-clear semantics. */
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
static int elapsed, transfers, fail_at, writes, gpio_writes, stuck, pending;
// Minimum bus time after the wake write, not a model of the converter.
enum { READ_US = 36 * 10, WRITE_US = 27 * 10 }; /* B00, 100 kHz */
static int wake_us;
static int irq_at, reads, stopped_at, irq, reassert, bad_reg;
static struct regmap map;
#define pr_err(...) ((void)0)

static int gpiod_get_value_cansleep(struct gpio_desc *pin)
{
	return pin == &power && stuck ? 0 : pin->high;
}

static int gpiod_set_value_cansleep(struct gpio_desc *pin, int v)
{
	if (pin == &enable && v)
		assert(power.high);
	if (pin == &power && !v)
		assert(!enable.high);
	gpio_writes++;
	pin->high = v;
	return 0;
}

static void msleep(int n) { elapsed += n; }
static void usleep_range(int a, int b)
{
	assert(a == 1000 && b == 2000);
	if (writes == 10)
		wake_us += a;
}

static int regmap_read(struct regmap *m, u8 r, unsigned int *v)
{
	assert(enable.high && power.high && elapsed >= 50 && !stopped_at);
	if (++transfers == fail_at)
		return -ENXIO;
	if (writes == 10)
		wake_us += READ_US;
	if (!r && m->bytes[0] == 0x46 && pending-- <= 0)
		m->bytes[0] = 6;
	if (r == 9 && ++reads == irq_at)
		m->bytes[9] = irq;
	*v = m->bytes[r];
	if (r == 9 && *v) {
		stopped_at = transfers;
		if (!(m->bytes[0] & 0x40) && !reassert)
			m->bytes[9] = 0;
	}
	if (r == bad_reg)
		*v ^= 1;
	return 0;
}

static int regmap_write(struct regmap *m, u8 r, u8 v)
{
	static const u8 expected[][2] = {
		{0x50, 3}, {1, 0x18}, {7, 0}, {8, 0}, {2, 0x63},
		{5, 0}, {6, 0}, {0, 0x84}, {0, 0x86}, {0, 6}
	};

	assert(enable.high && power.high && elapsed >= 50 && !stopped_at);
	assert((m->bytes[0] & 0xc0) == 0xc0 && !m->bytes[3] && !m->bytes[4]);
	assert(writes < 10 && expected[writes][0] == r && expected[writes][1] == v);
	writes++;
	if (++transfers == fail_at)
		return -EREMOTEIO;
	m->bytes[r] = r ? v : v | 0x40; /* read-only SLEEP_STATUS */
	return 0;
}

#include "lm3630-b.h"

static struct lamp run(int bus_fault, int flag_at, int flag, int delay, int mismatch)
{
	struct lamp l = {.power = &power, .enable = &enable, .map = &map};
	int ret, total;

	map = (struct regmap){.bytes = {0xc0, 0x18, 0x38, 0, 0, 31, 31, [31] = 2}};
	wake_us = writes = elapsed = gpio_writes = reads = transfers = stopped_at = 0;
	fail_at = bus_fault;
	irq_at = flag_at;
	irq = flag;
	pending = delay;
	bad_reg = mismatch;
	ret = dark_cycle(&l);
	assert(ret == l.fault && !enable.high && !power.high && !l.on);
	total = transfers + gpio_writes;
	assert(dark_cycle(&l) == -EALREADY && transfers + gpio_writes == total);
	return l;
}

/* Replay the already captured Nickel state, without a new wake. Both
 * possible post-read states produce exactly the same first observation. */
static void replay_nickel(int recurring)
{
	struct regmap stock = {.bytes = {
		[0] = 6, [1] = 0x18, [2] = 0x63, [3] = 0, [4] = 149,
		[5] = 3, [6] = 2, [9] = 2, [11] = 0, [31] = 2, [0x50] = 3
	}};
	struct lamp l = {.map = &stock, .power = &power, .enable = &enable, .on = true};

	enable.high = power.high = 1;
	elapsed = 50;
	transfers = writes = stopped_at = reads = irq_at = fail_at = 0;
	bad_reg = -1;
	reassert = recurring;
	assert(!verify(&l, "loaded", 0, 6));
	assert(verify(&l, "loaded-status", 9, 0) == -EIO);
	assert(cut(&l) == -EIO && !enable.high && !power.high);
	assert(!strcmp(l.op, "ovp-event") && l.observed == 2 && l.samples == 1);
	assert(!writes && stopped_at == transfers && stock.bytes[9] == 2 * recurring);
}

int main(void)
{
	struct lamp l = run(0, 0, 0, 1, -1);
	int count = transfers;

	assert(!l.fault && l.samples == 6 && l.control == 6 && writes == 10);
	for (int i = 1; i <= count; i++) {
		l = run(i, 0, 0, 1, -1);
		assert(l.fault && transfers == i && l.observed == -1);
		assert((!strcmp(l.op, "read") && l.fault == -ENXIO) ||
		       (!strcmp(l.op, "write") && l.fault == -EREMOTEIO));
	}
	for (int i = 1; i <= 6; i++)
		for (int flag = 1; flag <= 4; flag *= 2) {
			l = run(0, i, flag, 1, -1);
			assert(l.fault == -EIO && l.reg == 9 && l.observed == flag);
			assert(l.status == (unsigned)flag && reads == i && stopped_at == transfers);
			assert(map.bytes[9] == (i <= 4 ? flag : 0));
		}
	for (int flags = 1; flags <= 255; flags++) {
		l = run(0, 4, flags, 0, -1);
		assert(l.fault == -EIO && l.observed == flags && transfers == stopped_at);
		assert(!strcmp(l.op, flags == 2 ? "ovp-event" : "status-event"));
	}
	replay_nickel(0);
	replay_nickel(1);
	reassert = 1;
	l = run(0, 4, 2, 0, -1);
	assert(l.fault && !strcmp(l.stage, "awake-status") && map.bytes[9] == 2);
	// Mimitchi's synthetic B-only request. The vendor writes A first,
	// then updates I_A and writes B. An unchanged I_A can skip one write.
	assert(wake_us == 1720);
	int a = 1000 + WRITE_US;
	int b = a + READ_US + WRITE_US;
	assert(a == 1270 && b == 1900 && b + WRITE_US == 2170);
	assert(a < wake_us && wake_us < b);
	// Nickel 20% cold, I_A changed. A last masked CTRL update reads
	// but need not write. Table 11 gives a 4 ms startup even at code 0.
	int b_code = b + WRITE_US;
	int b_selector = b_code + WRITE_US;
	int first_status = b_selector + 2 * READ_US;
	assert(b_selector == 2440 && first_status == 3160);
	assert(first_status < b_code + 4000); /* no grace period inferred */
	l = run(0, 0, 0, 10, -1);
	assert(l.fault == -ETIMEDOUT && reads == 13 && l.observed == 0x46);
	stuck = 1;
	l = run(0, 0, 0, 0, -1);
	assert(l.fault && !transfers && !strcmp(l.stage, "power-on"));
	stuck = 0;
	for (int r = 0; r <= 4; r++) {
		l = run(0, 0, 0, 0, r);
		assert(l.fault && !writes);
	}
	l = run(0, 0, 0, 0, 10);
	assert(l.fault && !writes);
	printf("Dark cycle: %d bus aborts, all nonzero wake bytes, Nickel replay, GPIO, timeout and one-shot guards OK\n", count);
}
