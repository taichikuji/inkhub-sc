// SPDX-License-Identifier: GPL-2.0
#include <stdint.h>
#include "epdc_regs.h"
#define TEST_REFRESH
#include "panel.c"

typedef uint16_t u16;
typedef uint32_t u32;
typedef int8_t s8;
#define WIDTH 1680
#define HEIGHT 1264
#define BINS 14
#define UPDATE_MODE_FULL 1
#define BIT(n) (1u << (n))
#define wmb() ((void)0)
#define dev_info(dev, ...) ((void)(dev))
#define dev_err dev_info
#define msecs_to_jiffies(ms) ((ms)/10)
#define time_before(a,b) ((a)<(b))
struct device;
struct mxc_epdc {
	struct {struct device *dev;} drm;
	u16 *working_buffer_virt;
};
static unsigned char next[WIDTH*HEIGHT], last[WIDTH*HEIGHT];
struct trial {
	struct { unsigned int frames; unsigned char *next, *last; } fb;
	struct sy_b sy;
	struct gpio_desc *input, *en;
	struct mxc_epdc ep;
	unsigned char bounds[BINS];
};
static u16 wb[WIDTH*HEIGHT];
static unsigned int submits, irq, error, stuck;
static void epdc_write(struct mxc_epdc *p, u32 reg, u32 val)
{
	assert(p->working_buffer_virt == wb);
	if (reg == EPDC_IRQ1_CLEAR)
		irq &= ~val;
	if (reg == EPDC_UPD_CTRL) {
		assert(bias.value && pg.value && en.value && input.value);
		assert(val == (submits ? 0x80010201 : 0x80000001));
		irq = BIT(submits++);
	}
}
static u32 epdc_read(struct mxc_epdc *p, u32 reg)
{
	(void)p;
	if (reg == EPDC_IRQ)
		return error;
	if (reg == EPDC_STATUS_LUTS)
		return stuck;
	assert(reg == EPDC_IRQ1);
	return irq;
}
#include "../../mainline/phase2/try-b/panel/cycle.h"

int main(void)
{
	struct regmap map = { .bytes = { [8] = 21 } };
	struct trial t = {
		.sy = {&map, &pg, &bias, 147, false}, .en = &en, .input = &input,
		.ep.working_buffer_virt = wb, .bounds = {0, 10, 20, 25, 30, 35},
	};

	assert(cycle(&t, false) == 0 && !submits && !bias.value);
	assert(!cycle(&t, true) && submits == 2);
	assert(wb[0] == 0x40f && wb[WIDTH*100+100] == 0x4ff);
	for (int x = 16; x < WIDTH-16; x++)
		assert(wb[WIDTH*400+x] == (0x40f | ((x * 16 / WIDTH) << 4)));
	t.fb.next = next;
	t.fb.last = last;
	next[0] = 3;
	submits = 0;
	assert(!cycle(&t, true) && submits == 2 && wb[0] == 0x43f);
	assert(!input.value && !en.value && !pg.value && !bias.value);
	t.fb.frames = 1;
	last[0] = 3;
	next[0] = 8;
	submits = 1; /* expect LUT 1 directly, no INIT */
	assert(!cycle(&t, true) && submits == 2 && wb[0] == 0x483);
	assert(!input.value && !en.value && !pg.value && !bias.value);
	t.fb.frames = 0;
	for (int scenario = 0; scenario < 7; scenario++) {
		submits = 0;
		map.bytes[8] = scenario == 0 ? 0 : 20;
		timeout = scenario == 1;
		fault = scenario == 2;
		drop = scenario == 3;
		error = scenario == 4 ? EPDC_IRQ_TCE_UNDERRUN_IRQ : 0;
		stuck = scenario == 5 ? 1 : scenario == 6 ? 2 : 0;
		assert(cycle(&t, true) < 0);
		assert(submits == (scenario < 4 ? 0 : scenario == 6 ? 2 : 1));
		assert(!input.value && !en.value && !pg.value && !bias.value);
	}
	puts("Power-only, full GC16, 16 levels, consecutive UI frames and seven aborts OK");
}
