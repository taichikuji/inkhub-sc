/*
 * cell.h: a Kobo Libra 2 pack, its sense resistor and the BD71828's coulomb
 * counter, simulated for the gauge harness. Nothing here is the gauge: this
 * is the thing the gauge is measured against.
 */
#ifndef GAUGE_CELL_H
#define GAUGE_CELL_H

#include "kernel-shim.h"

#define CELL_CC_MASK 0x0FFFFFFFu

/* The gauge's status words, so the cell can say what the charger is doing. */
enum cell_status { CELL_DISCHARGING = 0, CELL_CHARGING, CELL_FULL };

struct cell {
	/* The truth. */
	double c_true_uah;	/* what the pack really holds */
	double r_true_uohm;	/* its real internal resistance, at the top */
	/*
	 * A resistance that rises as the pack empties, the way the bench's
	 * did on 16 September 2026 (130 mOhm at the top, 250 to 300 in the
	 * 40 percent region). Above r_ramp_soc the resistance is r_true_uohm;
	 * at and below r_low_soc it is r_low_uohm; between them it is linear.
	 * r_low_uohm of 0 (the default) keeps the resistance flat.
	 */
	double r_low_uohm;
	double r_low_soc;
	double r_ramp_soc;
	double eff_charge;	/* coulombic efficiency on charge, 0.99 */
	double soc;		/* 0..1 */
	double ocv_floor_uv;	/* below which the pack is treated as dead */

	/* The chip. */
	double rsens_true_uohm;	/* the resistor really fitted */
	double adc_offset_ua;	/* +300 uA */
	double adc_gain;	/* 1.01 */
	u32 cc;			/* CCNTD, 28 bits */
	double cc_frac;		/* the fraction of a count not yet counted */
	u32 full_snap;		/* FULL_CCNTD */
	u16 batcap;		/* BATCAP_MON_LIMIT, 12 bits */
	double ibat_avg_ua;	/* the chip's averaged current, an EMA */
	int vbat_low_armed;	/* the alarm fires once per crossing */
	int vbat_low_edge;	/* an alarm edge waiting for the next tick */

	/* The moment. */
	double i_ua;		/* battery current, positive charging */
	double vbat_uv;		/* terminal voltage, 1 mV steps */
	int cable;
	enum cell_status status;
	double charger_max_ua;
	int temp_dc;

	/* Faults the harness can inject. */
	int cc_write_offset;	/* added to every counter write's landing */
	int full_clr_stuck;	/* FULL_CC_CLR does nothing */
	int batcap_stuck;	/* BATCAP_MON_LIMIT keeps its old value */
	int cc_io_error;	/* every counter write reports an I/O error */
};

/* The 22-row table, as a float lookup and as a copy of the kernel's. */
double cell_ocv_of_soc(double soc);
int cell_ocv2cap_float(int ocv_uv);
int cell_ocv2cap_kernel(int ocv_uv);
int cell_table_rows(void);
void cell_table_row(int i, int *ocv_uv, int *cap);

void cell_init(struct cell *c, double c_true_uah, double r_true_uohm,
	       double rsens_true_uohm, double soc);
/* The pack's resistance now, in micro-ohms, at its present state of charge. */
double cell_r_uohm(const struct cell *c);
/* Advance dt seconds with the system drawing load_ua from the pack or the
 * charger; the charger, when the cable is in, feeds the pack and the load. */
void cell_step(struct cell *c, double load_ua, double dt_s);

/* The chip's registers as the driver would read them at rsens_driver. */
int cell_ibat_ua(const struct cell *c, u32 rsens_driver);
int cell_ibat_avg_ua(const struct cell *c, u32 rsens_driver);
int cell_vbat_uv(const struct cell *c);

/* Counts per uAh at the true resistor, for asserting against the truth. */
double cell_counts_per_uah(const struct cell *c);

#endif
