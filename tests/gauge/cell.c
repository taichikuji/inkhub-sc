/*
 * cell.c: the simulated pack. See cell.h.
 *
 * The pack is a state of charge and an OCV curve; the terminal voltage is
 * the OCV plus the current across the real internal resistance. The chip
 * measures that current with a gain and an offset, counts it into a 28-bit
 * register at the true sense resistor's rate, and snapshots the register
 * when its charger reaches DONE. The driver under test never sees soc: it
 * sees the registers and nothing else.
 */
#include <math.h>
#include <stdlib.h>

#include "cell.h"

/* mainline/dts/imx6sll-kobo-libra2.dts, ocv-capacity-table-0. */
static const struct { int ocv_uv; int cap; } table[] = {
	{ 4200000, 100 }, { 4166349, 99 }, { 4114949, 95 }, { 4072016, 90 },
	{ 4031575, 85 }, { 3995353, 80 }, { 3963956, 75 }, { 3935650, 70 },
	{ 3910161, 65 }, { 3883395, 60 }, { 3845310, 55 }, { 3817535, 50 },
	{ 3801354, 45 }, { 3789708, 40 }, { 3781393, 35 }, { 3774994, 30 },
	{ 3765230, 25 }, { 3749035, 20 }, { 3726707, 15 }, { 3699147, 10 },
	{ 3671953, 5 }, { 3607301, 0 },
};
#define ROWS ((int)(sizeof(table) / sizeof(table[0])))

int cell_table_rows(void)
{
	return ROWS;
}

void cell_table_row(int i, int *ocv_uv, int *cap)
{
	*ocv_uv = table[i].ocv_uv;
	*cap = table[i].cap;
}

/* The curve inverted: a state of charge to an open-circuit voltage. */
double cell_ocv_of_soc(double soc)
{
	double pct = soc * 100.0;
	int i;

	if (pct >= table[0].cap)
		return table[0].ocv_uv +
		       (pct - table[0].cap) * (table[0].ocv_uv - table[1].ocv_uv) /
		       (table[0].cap - table[1].cap);
	for (i = 0; i < ROWS - 1; i++) {
		if (pct <= table[i].cap && pct >= table[i + 1].cap) {
			double span = table[i].cap - table[i + 1].cap;
			double f = (pct - table[i + 1].cap) / span;

			return table[i + 1].ocv_uv +
			       f * (table[i].ocv_uv - table[i + 1].ocv_uv);
		}
	}
	/* Below the table: keep the last segment's slope. */
	return table[ROWS - 1].ocv_uv +
	       (pct - table[ROWS - 1].cap) *
	       (table[ROWS - 2].ocv_uv - table[ROWS - 1].ocv_uv) /
	       (table[ROWS - 2].cap - table[ROWS - 1].cap);
}

int cell_ocv2cap_float(int ocv_uv)
{
	int i;

	if (ocv_uv >= table[0].ocv_uv)
		return table[0].cap;
	if (ocv_uv <= table[ROWS - 1].ocv_uv)
		return table[ROWS - 1].cap;
	for (i = 0; i < ROWS - 1; i++) {
		if (ocv_uv <= table[i].ocv_uv && ocv_uv >= table[i + 1].ocv_uv) {
			double span = table[i].ocv_uv - table[i + 1].ocv_uv;
			double f = (ocv_uv - table[i + 1].ocv_uv) / span;

			return (int)floor(table[i + 1].cap +
					  f * (table[i].cap - table[i + 1].cap) + 0.5);
		}
	}
	return 0;
}

/* include/linux/fixp-arith.h, as the pinned tree has it. */
static s32 fixp_linear_interpolate(s32 x0, s32 y0, s32 x1, s32 y1, s32 x)
{
	if (y0 == y1 || x == x0)
		return y0;
	if (x1 == x0 || x == x1)
		return y1;
	return y0 + ((y1 - y0) * (x - x0) / (x1 - x0));
}

/* drivers/power/supply/power_supply_core.c, power_supply_ocv2cap_simple. */
int cell_ocv2cap_kernel(int ocv_uv)
{
	int i, high, low;

	for (i = 0; i < ROWS; i++)
		if (ocv_uv > table[i].ocv_uv)
			break;
	if (i == 0)
		high = low = i;
	else if (i == ROWS)
		high = low = i - 1;
	else
		high = (low = i) - 1;
	return fixp_linear_interpolate(table[low].ocv_uv, table[low].cap,
				       table[high].ocv_uv, table[high].cap,
				       ocv_uv);
}

void cell_init(struct cell *c, double c_true_uah, double r_true_uohm,
	       double rsens_true_uohm, double soc)
{
	memset(c, 0, sizeof(*c));
	c->c_true_uah = c_true_uah;
	c->r_true_uohm = r_true_uohm;
	c->rsens_true_uohm = rsens_true_uohm;
	c->eff_charge = 0.99;
	c->adc_offset_ua = 300.0;
	c->adc_gain = 1.01;
	c->soc = soc;
	c->ocv_floor_uv = 3300000.0;
	c->charger_max_ua = 400000.0;
	c->temp_dc = 250;
	c->status = CELL_DISCHARGING;
	c->vbat_low_armed = 1;
	c->cc = 0x0A000000u;
	c->vbat_uv = cell_ocv_of_soc(soc);
}

double cell_counts_per_uah(const struct cell *c)
{
	return c->rsens_true_uohm * 2359296.0 / 1e9;
}

double cell_r_uohm(const struct cell *c)
{
	double f;

	if (c->r_low_uohm <= 0.0 || c->soc >= c->r_ramp_soc)
		return c->r_true_uohm;
	if (c->soc <= c->r_low_soc || c->r_ramp_soc <= c->r_low_soc)
		return c->r_low_uohm;
	f = (c->r_ramp_soc - c->soc) / (c->r_ramp_soc - c->r_low_soc);
	return c->r_true_uohm + f * (c->r_low_uohm - c->r_true_uohm);
}

static double measured_ua(const struct cell *c)
{
	return c->i_ua * c->adc_gain + c->adc_offset_ua;
}

void cell_step(struct cell *c, double load_ua, double dt_s)
{
	double ocv = cell_ocv_of_soc(c->soc);
	double counts;

	if (c->cable) {
		if (c->status == CELL_FULL) {
			/* DONE: the charger is off and the load is the cable's. */
			c->i_ua = 0.0;
		} else {
			/* CC into CV: 4.2 V at the terminals limits the current. */
			double cv_ua = (4200000.0 - ocv) / cell_r_uohm(c) * 1e6;
			double i = cv_ua < c->charger_max_ua ? cv_ua : c->charger_max_ua;

			if (i < 0)
				i = 0;
			c->i_ua = i;
			c->status = CELL_CHARGING;
		}
	} else {
		c->i_ua = -load_ua;
		c->status = CELL_DISCHARGING;
	}

	/* The pack. */
	if (c->i_ua > 0)
		c->soc += c->i_ua * c->eff_charge * dt_s / 3600.0 / c->c_true_uah;
	else
		c->soc += c->i_ua * dt_s / 3600.0 / c->c_true_uah;
	ocv = cell_ocv_of_soc(c->soc);
	c->vbat_uv = floor((ocv + c->i_ua * cell_r_uohm(c) / 1e6) / 1000.0) * 1000.0;

	/* DONE when the taper is under 100 mA at 4.19 V. */
	if (c->cable && c->status == CELL_CHARGING && c->i_ua < 100000.0 &&
	    c->vbat_uv >= 4190000.0) {
		c->status = CELL_FULL;
		c->full_snap = c->cc;
		c->i_ua = 0.0;
	}

	/* The chip. */
	counts = measured_ua(c) * dt_s * cell_counts_per_uah(c) / 3600.0 +
		 c->cc_frac;
	{
		double whole = counts < 0 ? ceil(counts) : floor(counts);

		c->cc_frac = counts - whole;
		c->cc = (u32)(((s64)c->cc + (s64)whole) & CELL_CC_MASK);
	}
	c->ibat_avg_ua += (measured_ua(c) - c->ibat_avg_ua) * (dt_s / 10.0 > 1 ? 1 : dt_s / 10.0);

	/* The VBAT alarm at 0x00D4 x 16 mV = 3.392 V. */
	if (c->vbat_uv < 3392000.0) {
		if (c->vbat_low_armed) {
			c->vbat_low_edge = 1;
			c->vbat_low_armed = 0;
		}
	} else {
		c->vbat_low_armed = 1;
	}
}

/* raw = i x rsens_true / 1e7 in the register; the driver multiplies back by
 * 1e7 / rsens_driver, so a wrong rsens scales every current it reads. */
static int driver_ua(double ua, double rsens_true, u32 rsens_driver)
{
	double raw = floor(fabs(ua) * rsens_true / 1e7 + 0.5);
	double out = raw * (1e7 / rsens_driver);

	return (int)(ua < 0 ? -out : out);
}

int cell_ibat_ua(const struct cell *c, u32 rsens_driver)
{
	return driver_ua(measured_ua(c), c->rsens_true_uohm, rsens_driver);
}

int cell_ibat_avg_ua(const struct cell *c, u32 rsens_driver)
{
	return driver_ua(c->ibat_avg_ua, c->rsens_true_uohm, rsens_driver);
}

int cell_vbat_uv(const struct cell *c)
{
	return (int)c->vbat_uv;
}
