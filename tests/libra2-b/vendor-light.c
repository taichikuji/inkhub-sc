// SPDX-License-Identifier: GPL-2.0
// Host only. Check calls and error propagation, never electrical behaviour.
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/types.h>
#include "lm3630a_bl.h"
#include "table.h"

struct delayed_work { int unused; };
struct backlight_device { struct { int brightness, power, max_brightness; } props; };
struct device_attribute;
static struct backlight_device *gptMain_BL_dev;
static struct { struct { int bFL_PWM, bFrontLight; } m_val; } hw = {{2, 1}}, *gptHWCFG = &hw;
static int giLastPercent, jiffies, rail, hwen, waits, after_off, fail_reg = -1;
static unsigned char regs[81] = {0xc0, 0x18, 0x38, 0, 0, 31, 31};
static char calls[128];

#define printk(...) ((void)0)
#define dev_err(...) ((void)0)
#define dev_get_drvdata(dev) gpchip[0]
#define simple_strtoul strtoul
#define gpio_is_valid(pin) 1
#define msleep(ms) do { assert((ms) == 50); waits++; } while (0)
#define usleep_range(lo, hi) assert((lo) == 1000 && (hi) == 2000)
#define backlight_update_status(...) abort()
#define fl_tlc5947_percentageEx(...) abort()
#define lm3630a_get_FL_EX(...) abort()
#define lm3630a_set_FL_EX(...) abort()

static void gpio_direction_output(int pin, int on)
{
	if (pin == 1) {
		assert(!hwen);
		rail = on;
	} else {
		assert(pin == 2 && rail);
		hwen = on;
	}
}

static int regmap_write(void *map, int reg, unsigned int value)
{
	if (!hwen) { after_off++; return -1; }
	assert(reg != 9 && reg != 10 && reg != 11);
	strcat(calls, reg == 80 ? "F" : (char[]){'0' + reg, 0});
	if (reg == fail_reg)
		return -1;
	if (reg == 0)  // Simulate immediate SLEEP_STATUS acknowledgement.
		value = value & 0x80 ? value | 0x40 : value & ~0x40;
	regs[reg] = value;
	return 0;
}

static int regmap_update_bits(void *map, int reg, int mask, int value)
{
	if (!hwen) { after_off++; return -1; }
	int next = (regs[reg] & ~mask) | (value & mask);
	return next == regs[reg] ? 0 : regmap_write(map, reg, next);
}

#include "mixer.h"

static int dispatch(unsigned long arg)
{
#define CONFIG_BACKLIGHT_LM3630A 1
#include "arg.h"
	switch (241) {
#include "dispatch.h"
	default: abort();
	}
	return 0; // ioctlDriver, imx_ntx_io.c:1288
}

static NTX_FW_LM3630FL_dualcolor_percent_tab rows[11];
static NTX_FW_LM3630FL_dualcolor_hdr hdr = {.dwTotalColors = 11};
NTX_FW_LM3630FL_dualcolor_percent_tab *gptLm3630fl_dualcolor_percent_tab = rows;
NTX_FW_LM3630FL_dualcolor_hdr *gptLm3630fl_dualcolor_tab_hdr = &hdr;

int main(void)
{
	struct lm3630a_platform_data pd = {.leda_ctrl = LM3630A_LEDA_ENABLE,
		.ledb_ctrl = LM3630A_LEDB_ENABLE};
	struct backlight_device a = {0}, b = {0}, aggregate = {0};
	struct lm3630a_chip chip = {.pdata = &pd, .bleda = &a, .bledb = &b,
		.bled = &aggregate, .pwr_on_gpio = 1, .hwen_gpio = 2, .frontlight_table = 10};
	char max[16];

	gpchip[0] = &chip;
	gilm3630a_chips = 1;
	// Synthetic indices for 21..24. No claim about the private 24% pair.
	hdr.bDefaultC1_Current = 3;
	hdr.bDefaultC2_Current = 2;
	for (int p = 21; p <= 24; p++)
		rows[10].bC2_BrightnessA[p-1] = p;
	rows[10].bC2_BrightnessA[19] = 149;
	rows[0].bC1_BrightnessA[19] = 148;
	assert(led_max_color_get(NULL, NULL, max) == 2 && !strcmp(max, "10"));
	assert(!dispatch(24) && waits == 1 && regs[4] == 24);
	// Filter, ramps, boost, selectors, arm A/B, zero codes, wake, A/I_A/B/I_B.
	assert(!strcmp(calls, "F78256003403546") && regs[0] == 6 && regs[2] == 0x63);
	for (int p = 23; p >= 20; p--) {
		calls[0] = 0;
		assert(!dispatch(p) && !strcmp(calls, "346"));
		assert(regs[4] == (p == 20 ? 149 : p));
	}
	assert(regs[3] == 0 && regs[5] == 3 && regs[6] == 2);
	assert(led_color_set(NULL, NULL, "0", 1) == 1 && waits == 1);
	assert(regs[3] == 148 && regs[4] == 0 && aggregate.props.brightness == 20);
	// A failed B write is invisible to both user-facing return paths.
	fail_reg = 4;
	assert(led_color_set(NULL, NULL, "10", 2) == 2 && regs[4] == 0);
	assert(!dispatch(21) && regs[4] == 0 && giLastPercent == 21);
	assert(!after_off);
	fail_reg = -1;
	assert(!dispatch(0) && !hwen && !rail && waits == 2 && after_off == 6);
	// A repeated zero skips the GPIO wait but still enters the register path.
	assert(!dispatch(0) && waits == 2 && after_off == 12);
	// Probe sets fl_en_status even at zero UI brightness. No second 50 ms
	// wait or chip_init when the next request sees this state.
	rail = hwen = fl_en_status = 1;
	regs[0] = 0xc0;
	assert(!lm3630a_chip_init(&chip));
	calls[0] = 0;
	assert(!dispatch(24) && waits == 2 && !strcmp(calls, "03546"));
	puts("Vendor mixer: manual sequence, hidden write error and six post-off calls per zero verified");
}
