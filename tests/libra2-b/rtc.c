// SPDX-License-Identifier: GPL-2.0
#define _TIME_BITS 64
#define _FILE_OFFSET_BITS 64
#include <assert.h>
#include <string.h>
#include <time.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <linux/i2c.h>
#include <linux/i2c-dev.h>

static int fault, step;
static time_t clock_value;
static int mock(struct i2c_rdwr_ioctl_data *x)
{
	static const unsigned char order[] = {0xff, 0xaf, 0xae, 0xa0, 0xa0, 0xae, 0xaf, 0xff};
	struct i2c_msg *m = x->msgs;
	assert(x->nmsgs == 2 && m[0].addr == 0x32 && m[1].addr == 0x32);
	assert(!m[0].flags && m[0].len == 1 && m[1].flags == I2C_M_RD);
	assert(step < 8 && *m[0].buf == order[step]);
	unsigned char *out = m[1].buf;
	if (order[step] == 0xa0) {
		unsigned char midnight[] = {0, 0, 0, 2, 1, 0x83, 0x44};
		unsigned char before[] = {0x59, 0x59, 0x23, 1, 0x29, 0x82, 0x44};
		assert(m[1].len == 7);
		memcpy(out, step == 3 || fault == 8 ? before : midnight, 7);
		if (fault == 9) out[1] = 0x1a;
	} else {
		assert(m[1].len == 1);
		*out = (order[step] == 0xae ? 0x20 : 0) ^ (step == fault ? 0x10 : 0);
	}
	step++;
	return 2;
}

static int capture(clockid_t id, const struct timespec *ts)
{
	assert(id == CLOCK_REALTIME && step == 8 && !clock_value);
	clock_value = ts->tv_sec;
	return 0;
}
#define main unused_main
#define ioctl(fd, request, arg) ((request) == I2C_RDWR ? mock((void *)(arg)) : -1)
#define clock_settime capture
#define usleep(n) ((void)0)
#include "../../mainline/phase2/try-b/ricoh-read.c"
#undef main

int main(void)
{
	unsigned char date[] = {0, 0, 0x12, 6, 1, 0x81, 0};
	assert(decode(date, 0) == 946684800);
	date[2] = 0x32;
	assert(decode(date, 0) == 946728000);
	assert(decode(date, 0x20) == -1);
	date[2] = 0;
	date[5] = 0x02;
	assert(decode(date, 0x20) == -1);
	date[5] = 0x82;
	date[4] = 0x29;
	date[6] = 1;
	assert(decode(date, 0x20) == -1);
	for (fault = -1; fault <= 9; fault++) {
		if (fault == 3 || fault == 4) continue;
		step = clock_value = 0;
		assert(seed_clock() == (fault >= 0));
		assert(clock_value == (fault < 0 ? 2340403200LL : 0));
	}
}
