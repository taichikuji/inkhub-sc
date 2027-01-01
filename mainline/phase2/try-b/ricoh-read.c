// SPDX-License-Identifier: GPL-2.0
// RC5T619 bank 0 only. See rn5t618_power.c, rtc-rc5t619.c and
// Kobo ricoh619_battery.h. No device scan, register data writes or bank switch.
#define _TIME_BITS 64
#define _FILE_OFFSET_BITS 64
#include <string.h>
#include <time.h>
#include <fcntl.h>
#include <linux/i2c.h>
#include <linux/i2c-dev.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/ioctl.h>
#include <unistd.h>

static int fd;

static void read_block(unsigned char reg, unsigned char *data, int len)
{
	struct i2c_msg msg[] = {
		{ .addr = 0x32, .len = 1, .buf = &reg },
		{ .addr = 0x32, .flags = I2C_M_RD, .len = len, .buf = data }
	};
	struct i2c_rdwr_ioctl_data xfer = { msg, 2 };

	if (ioctl(fd, I2C_RDWR, &xfer) != 2) {
		fprintf(stderr, "Ricoh read failed at 0x%02x\n", reg);
		exit(1);
	}
}

static int sample(unsigned char reg, int len)
{
	unsigned char data[2];
	read_block(reg, data, len);
	return len == 1 ? data[0] : data[0] * 256 + data[1];
}

static int stable(unsigned char reg)
{
	int a = sample(reg, 2);
	for (int i = 0; i < 2; i++) {
		int b = sample(reg, 2);
		if (a == b)
			return b;
		a = b;
	}
	fprintf(stderr, "Unstable register pair at 0x%02x\n", reg);
	exit(1);
}

static int seconds(void)
{
	int bcd = sample(0xa0, 1);
	if (bcd > 0x59 || (bcd & 15) > 9) {
		puts("RTC invalid seconds");
		exit(1);
	}
	return (bcd >> 4) * 10 + (bcd & 15);
}

static int observe(void)
{
	if (sample(0xff, 1) != 0) {
		puts("Bank 0 unconfirmed; stopping");
		return 1;
	}
	int soc = sample(0x37, 1), arm = sample(0x3a, 1);
	printf("Ricoh DC2 selector=%d DC5 selector=%d\n", soc, arm);
	if (soc > 232 || arm > 232)
		return 1;
	int chg = sample(0xbd, 1), state = chg & 31;
	printf("CHGSTATE=0x%02x ADP=%d USB=%d state=%d\n",
	       chg, !!(chg & 64), !!(chg & 128), state);
	if (state > 5 && state != 14) {
		puts("Charger fault or unknown state; stopping");
		return 1;
	}
	int fg = sample(0xe0, 1);
	printf("FG_CTRL=0x%02x enabled=%d\n", fg, fg & 1);
	if (fg == 0xff)
		return 1;
	if (fg & 1) {
		int capacity = sample(0xe1, 1), voltage = stable(0xeb);
		int temp = stable(0xed) & 4095, current = stable(0xfb) & 16383;
		if (capacity > 100 || !voltage || voltage > 4095) {
			puts("Gauge data invalid");
			return 1;
		}
		printf("Gauge sample SOC=%d%% mV=%d deciC=%d mA=%d\n", capacity,
		       voltage * 5000 / 4095, ((temp ^ 2048) - 2048) * 10 / 16,
		       (current ^ 8192) - 8192);
	}
	int start = seconds();
	usleep(1200000);
	int delta = (seconds() + 60 - start) % 60;
	printf("RTC tick delta=%d s\n", delta);
	return (delta != 1 && delta != 2) || sample(0xff, 1) != 0;
}

// rc5t619_rtc_read_time: reject PON and pre-2000 dates. UTC in RAM only.
static time_t decode(const unsigned char *raw, int mode)
{
	int v[7];
	for (int i = 0; i < 7; i++) {
		int b = raw[i];
		if (i == 5)
			b &= 0x7f;
		if (i == 2 && !(mode & 0x20))
			b &= ~0x20;
		if (b > 0x99 || (b & 15) > 9)
			return -1;
		v[i] = (b >> 4) * 10 + (b & 15);
	}
	if (!(raw[5] & 0x80) || v[3] > 6 || v[5] < 1 || v[5] > 12 ||
	    v[0] > 59 || v[1] > 59 || v[2] > 23)
		return -1;
	if (!(mode & 0x20)) {
		if (!v[2] || v[2] > 12)
			return -1;
		v[2] = v[2] % 12 + ((raw[2] & 0x20) ? 12 : 0);
	}
	struct tm tm = { .tm_year = v[6] + 100, .tm_mon = v[5] - 1, .tm_mday = v[4],
			 .tm_hour = v[2], .tm_min = v[1], .tm_sec = v[0] };
	time_t t = timegm(&tm);
	return tm.tm_mday == v[4] && v[4] ? t : -1;
}

static int seed_clock(void)
{
	unsigned char raw[7];
	if (sample(0xff, 1) || (sample(0xaf, 1) & 0x10))
		return 1;
	int mode = sample(0xae, 1);
	read_block(0xa0, raw, sizeof(raw));
	time_t first = decode(raw, mode);
	usleep(1200000);
	read_block(0xa0, raw, sizeof(raw));
	time_t now = decode(raw, mode);
	if (first < 0 || (now - first != 1 && now - first != 2) ||
	    sample(0xae, 1) != mode || (sample(0xaf, 1) & 0x10) || sample(0xff, 1))
		return 1;
	if (clock_settime(CLOCK_REALTIME, &(struct timespec){ .tv_sec = now }))
		return 1;
	puts("RAM clock initialized from Ricoh RTC (UTC assumed)");
	return 0;
}

// CHGSTATE mapping from rn5t618_power.c. Never start the gauge.
static int energy(void)
{
	if (sample(0xff, 1))
		return 1;
	int chg = sample(0xbd, 1), state = chg & 31;
	if (!(chg & 0x80) || (state > 5 && state != 14))
		return 1;
	int fg = sample(0xe0, 1);
	if (fg == 0xff || sample(0xff, 1))
		return 1;
	const char *status = state == 4 ? "full" :
		(state == 2 || state == 3) ? "charging" :
		(state == 0 || state == 5) ? "discharging" : "not charging";
	printf("Battery USB present, charger=%s, gauge=%s, percentage unavailable\n",
	       status, (fg & 1) ? "enabled" : "disabled");
	return 0;
}

int main(int argc, char **argv)
{
	fd = open("/dev/i2c-2", O_RDONLY | O_CLOEXEC);
	if (fd < 0 || ioctl(fd, I2C_SLAVE, 0x32) < 0) {
		perror("Ricoh adapter");
		return 1;
	}
	if (argc == 2 && !strcmp(argv[1], "energy"))
		return energy();
	if (argc == 2 && !strcmp(argv[1], "clock")) {
		if (!seed_clock())
			return 0;
		fputs("RTC or bank check failed, UI stopped before panel start\n", stderr);
		return 1;
	}
	return argc == 1 ? observe() : 1;
}
