// SPDX-License-Identifier: GPL-2.0
#define main sequence_suite
#include "../../../tests/libra2-b/sequence.c"
#undef main
#include "table.h"
static NTX_FW_LM3630FL_dualcolor_percent_tab rows[11], *gptLm3630fl_dualcolor_percent_tab = rows;
static NTX_FW_LM3630FL_dualcolor_hdr hdr, *gptLm3630fl_dualcolor_tab_hdr = &hdr;
static struct { struct { int brightness, max_brightness; } props; } bl;
static struct lm3630a_chip { int frontlight_table; typeof(bl) *bled; } chip = {10, &bl}, *gpchip[] = {&chip};
static int gilm3630a_chips = 1;
static int locked;
#define mutex_lock(p) assert(!locked++)
#define mutex_unlock(p) assert(!--locked)
#include <stdlib.h>
static typeof(bl) *gptMain_BL_dev;
static struct { struct { int bFL_PWM, bFrontLight; } m_val; } hw = {{2, 1}}, *gptHWCFG = &hw;
static int giLastPercent;
#define printk(...) ((void)0)
#define backlight_update_status(...) abort()
#define fl_tlc5947_percentageEx(...) abort()
#include "mixer.h"

static int dispatch(unsigned long arg)
{
#define CONFIG_BACKLIGHT_LM3630A 1
#include "arg.h"
	switch (241) {
#include "dispatch.h"
	default: abort();
	}
	return 0;
}

int main(void)
{
	hdr.dwTotalColors = 11;
	hdr.bDefaultC1_Current = 3;
	rows[10].bDefaultC2_Current = 2;
	rows[10].bC2_BrightnessA[19] = 149;
	rows[0].bC1_BrightnessA[19] = 148;
	rows[0].bC2_CurrentA[19] = 255;
	light = reset();
	assert(fl_lm3630a_percentageEx(-1, 0) == -ENODEV);
	assert(fl_lm3630a_percentageEx(0, 101) == -EINVAL);
	assert(fl_lm3630a_set_colorEx(0, -1) == -EINVAL);
	assert(fl_lm3630a_set_colorEx(0, 11) == -EINVAL && !bus);
	assert(!fl_lm3630a_percentageEx(0, 20));
	assert(map.bytes[4] == 149 && map.bytes[5] == 3 && map.bytes[6] == 2);
	int n = bus;
	/* Every transfer of the cold transaction must fail through ioctl 241,
	 * including B brightness, without advancing the NTX cache. */
	for (int step = 1; step <= n; step++) {
		light = reset();
		giLastPercent = 0;
		fail_bus = step;
		assert(dispatch(20) < 0 && !giLastPercent && bus == step && !power.high);
		assert(dispatch(0) == light.fault && bus == step);
	}
	fail_bus = 0;
	light = reset();
	assert(!dispatch(20) && giLastPercent == 20);
	assert(!fl_lm3630a_set_colorEx(0, 0));
	assert(map.bytes[3] == 148 && !map.bytes[4] && !map.bytes[6]);
	n = bus - n;
	assert(!fl_lm3630a_percentageEx(0, 0));
	int end = bus;
	assert(!fl_lm3630a_percentageEx(0, 0) && end == bus && !power.high);
	for (int step = 1; step <= n; step++) {
		light = reset();
		fail_bus = 0;
		assert(!fl_lm3630a_percentageEx(0, 20));
		fail_bus = bus + step;
		assert(fl_lm3630a_set_colorEx(0, 10) < 0 && bus == fail_bus);
		assert(!chip.frontlight_table && !bl.props.brightness && !power.high);
		assert(fl_lm3630a_percentageEx(0, 0) == light.fault && bus == fail_bus);
	}
	fail_bus = 0;
	light = reset();
	assert(!fl_lm3630a_percentageEx(0, 20));
	rows[10].bDefaultC2_Current = 0;
	assert(fl_lm3630a_set_colorEx(0, 10) == -EINVAL && !power.high && !locked);
	printf("Checked %d mixer update failures, selector inheritance and repeated OFF\n", n);
#ifdef __arm__
	_Static_assert(sizeof(rows[0]) == 844 && sizeof(hdr) == 16, "NTX ARM ABI");
	assert(fread(&hdr, sizeof hdr, 1, stdin) == 1);
	assert(fread(rows, sizeof rows, 1, stdin) == 1);
	for (int warmth = 0; warmth <= 100; warmth++) {
		light = reset();
		int row = getchar();
		assert(row == 10 - (warmth + 5) / 10);
		assert(!fl_lm3630a_set_colorEx(0, row) && !bus);
		for (int percent = 1; percent <= 100; percent++) {
			writes = 0;
			assert(!dispatch(percent));
			assert(map.bytes[3] == getchar() && map.bytes[4] == getchar());
			assert(map.bytes[5] == getchar() && map.bytes[6] == getchar());
		}
		assert(!dispatch(0) && !power.high);
	}
	assert(getchar() == EOF);
	puts("All 10201 synthetic brightness/warmth requests agree with Rust");
#endif
}
