// SPDX-License-Identifier: GPL-2.0
#include <assert.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
#include <linux/i2c.h>
#include <linux/i2c-dev.h>
static int mode, ticks, reads;
static int mock(struct i2c_rdwr_ioctl_data *x)
{
	struct i2c_msg *m = x->msgs;
	assert(x->nmsgs == 2 && m[0].addr == 0x32 && m[1].addr == 0x32);
	assert(!m[0].flags && m[0].len == 1 && m[1].flags == I2C_M_RD);
	int r = m[0].buf[0], v = 0;
	assert(m[1].len == ((r == 0xeb || r == 0xed || r == 0xfb) ? 2 : 1));
	reads++;
	switch (r) {
	case 0xff: v = mode == 1; break;
	case 0x37: v = 31; break;
	case 0x3a: v = 37; break;
	case 0xbd: v = mode == 2 ? 0x89 : mode == 7 ? 0x03 : mode == 8 ? 0x84 : 0x83; break;
	case 0xe0: v = mode == 9 ? 0xff : mode != 3; break;
	case 0xe1: assert(mode != 3); v = 98; break;
	case 0xeb: v = mode == 6 ? reads : 3401; break;
	case 0xed: v = 0xfff0; break;
	case 0xfb: v = 0x3ffc; break;
	case 0xa0: v = mode == 4 || !ticks++ ? 0x59 : 0; break;
	default: assert(0);
	}
	if (mode == 5) { assert(reads == 1); return 1; }
	m[1].buf[0] = m[1].len == 2 ? v >> 8 : v;
	if (m[1].len == 2)
		m[1].buf[1] = v;
	return 2;
}
#define main unused_main
#define ioctl(fd, request, arg) ((request) == I2C_RDWR ? mock((void *)(arg)) : -1)
#define usleep(n) ((void)0)
#include "../../mainline/phase2/try-b/ricoh-read.c"
#undef main
int main(int argc, char **argv)
{
	assert(argc == 2);
	mode = atoi(argv[1]);
	if (mode == 10) {
		for (mode = 0; mode < 10; mode++) {
			if (mode == 5) continue; // short transfer exits in sample()
			reads = 0;
			assert(energy() == (mode == 1 || mode == 2 || mode == 7 || mode == 9));
			assert(reads <= 4);
		}
		return 0;
	}
	int rc = observe();
	assert(rc == (mode != 0 && mode != 3));
	if (mode == 1) assert(reads == 1);
	if (mode == 2) assert(reads == 4);
	return rc;
}
