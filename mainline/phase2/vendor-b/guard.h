// SPDX-License-Identifier: GPL-2.0
/* Private to the 4.1 E70K10B build. GPIO setters in 4.1 return void.
 * Keep the independent level checks in io.h. */
#include <linux/gpio/consumer.h>
static int set_pin_41(struct gpio_desc *pin, int value)
{
	gpiod_set_value_cansleep(pin, value);
	return 0;
}
#define gpiod_set_value_cansleep set_pin_41
#include "sequence.h"
#undef gpiod_set_value_cansleep

static DEFINE_MUTEX(light_lock);
static struct lamp light;
static int applied_percent;

/* Lock held. Only a validated, immutable 11-row NTX catalogue may be bound.
 * Raw colour 0 is warm. A zero selector in the file means inherit, while
 * 255 explicitly selects current code 0 with the sink enabled. */
static int apply_ntx(int row, int percent)
{
	const NTX_FW_LM3630FL_dualcolor_hdr *h = gptLm3630fl_dualcolor_tab_hdr;
	const NTX_FW_LM3630FL_dualcolor_percent_tab *r;
	struct lamp_point point;
	int i = percent - 1;

	if (!percent || light.fault)
		return lamp_apply(&light, NULL);
	if (!light.map || !light.enable || !light.power)
		return -ENODEV;
	if (row < 0 || row >= 11 || !h || h->dwTotalColors != 11 || !gptLm3630fl_dualcolor_percent_tab)
		goto invalid;
	r = &gptLm3630fl_dualcolor_percent_tab[row];
	point.ia = r->bC1_CurrentA[i] ?: r->bDefaultC1_Current ?: h->bDefaultC1_Current;
	point.ib = r->bC2_CurrentA[i] ?: r->bDefaultC2_Current ?: h->bDefaultC2_Current;
	if (!point.ia || !point.ib)
		goto invalid;
	if (point.ia == 255) point.ia = 0;
	if (point.ib == 255) point.ib = 0;
	point.a = r->bC1_BrightnessA[i];
	point.b = r->bC2_BrightnessA[i];
	return lamp_apply(&light, &point);
invalid:
	reject(&light, "calibration", "ntx", -EINVAL, -1, -1, -1);
	return light.on ? cut(&light) : light.fault;
}

static int change_light(int index, int value, bool color)
{
	struct lm3630a_chip *chip;
	int row, percent, ret;

	if (index || gilm3630a_chips != 1 || !gpchip[0] || !gpchip[0]->bled)
		return -ENODEV;
	if (value < 0 || value > (color ? 10 : 100))
		return -EINVAL;
	mutex_lock(&light_lock);
	chip = gpchip[0];
	row = color ? value : chip->frontlight_table;
	percent = color ? applied_percent : value;
	ret = apply_ntx(row, percent);
	if (!ret) {
		chip->frontlight_table = row;
		applied_percent = percent;
	} else if (light.fault) {
		applied_percent = 0;
	}
	chip->bled->props.brightness = applied_percent;
	mutex_unlock(&light_lock);
	return ret;
}
