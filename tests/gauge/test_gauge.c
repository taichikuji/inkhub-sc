/*
 * test_gauge.c: the BD71828 coulomb-counter gauge, driven on the build host
 * against a simulated pack.
 *
 * The gauge unit is drivers/power/supply/bd71828-gauge.h out of mainline
 * patch 0045, compiled here with tests/gauge/kernel-shim.h in place of the
 * kernel headers. The pack is tests/gauge/cell.c: a 1,400 mAh cell with a
 * real internal resistance the driver does not know exactly, a coulombic
 * efficiency under one, an ADC with a gain and an offset, a sense resistor
 * that may not be the one the driver was told, and the chip's own 28-bit
 * counter and DONE snapshot. The scenarios are the ones round 85's plan
 * lists, (a) to (s) and the review's additions, and every assertion is a
 * line of "ok" or "not ok" that tests/56b-bd71828-gauge.sh turns into the
 * suite's own.
 */
#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "kernel-shim.h"
#include "bd71828-gauge.h"
#include "cell.h"

#define K_FULL BD71828_GAUGE_K_FULL
#define C_TRUE 1400000.0

static int tests_run;
static int tests_failed;

#if defined(__GNUC__)
__attribute__((format(printf, 2, 3)))
#endif
static void check(int ok, const char *fmt, ...)
{
	char name[300];
	va_list ap;

	va_start(ap, fmt);
	vsnprintf(name, sizeof(name), fmt, ap);
	va_end(ap);
	tests_run++;
	if (ok) {
		printf("ok %s\n", name);
	} else {
		tests_failed++;
		printf("not ok %s\n", name);
	}
}

#if defined(__GNUC__)
__attribute__((format(printf, 3, 4)))
#endif
static void check_int(long long got, long long want, const char *fmt, ...)
{
	char name[300];
	va_list ap;

	va_start(ap, fmt);
	vsnprintf(name, sizeof(name), fmt, ap);
	va_end(ap);
	if (got == want)
		check(1, "%s", name);
	else
		check(0, "%s (expected %lld, got %lld)", name, want, got);
}

#if defined(__GNUC__)
__attribute__((format(printf, 4, 5)))
#endif
static void check_near(long long got, long long want, long long tol,
		       const char *fmt, ...)
{
	char name[300];
	long long d = got - want;
	va_list ap;

	va_start(ap, fmt);
	vsnprintf(name, sizeof(name), fmt, ap);
	va_end(ap);
	if (d < 0)
		d = -d;
	if (d <= tol)
		check(1, "%s (%lld)", name, got);
	else
		check(0, "%s (expected %lld within %lld, got %lld)", name, want,
		      tol, got);
}

/* ---------------------------------------------------------------- the log */

static char logbuf[1 << 20];
static size_t loglen;

static void log_append(const char *s)
{
	size_t n = strlen(s);

	if (loglen + n + 1 >= sizeof(logbuf))
		return;
	memcpy(logbuf + loglen, s, n);
	loglen += n;
	logbuf[loglen] = '\0';
}

static int log_count(const char *needle)
{
	const char *p = logbuf;
	int n = 0;

	while ((p = strstr(p, needle)) != NULL) {
		n++;
		p += strlen(needle);
	}
	return n;
}

static void log_clear(void)
{
	loglen = 0;
	logbuf[0] = '\0';
}

/* Scenario (n): every counter write, wherever it comes from, is inspected. */
static int window_violations;
static int lowbit_violations;
static int writes_seen;

/* ------------------------------------------------------------ the harness */

struct sim {
	struct cell c;
	struct bd71828_gauge g;
	struct bd71828_gauge_cfg cfg;
	double t;
	double last_tick_t;
	double fast_until;
	int dcin_edge;
	int resume_pending;
	s64 slept_ms;
	u32 cc_before_sleep;
	int rex_uv;
	unsigned int last_actions;

	/* Recorded across ticks. */
	int last_disp;
	int max_up;
	int max_down;
	int last_truth;
	int max_truth_step_unguarded;
	int ticks;
	int *disp_trace;
	int trace_len;
	int trace_cap;
};

static int harness_ocv2cap(void *ctx, int ocv_uv, int temp_c)
{
	(void)ctx;
	(void)temp_c;
	return cell_ocv2cap_kernel(ocv_uv);
}

static void sim_cfg(struct sim *s, u32 rsens_driver, u32 design_uah, u32 r_uohm)
{
	memset(&s->cfg, 0, sizeof(s->cfg));
	s->cfg.rsens_uohm = rsens_driver;
	s->cfg.design_uah = design_uah;
	s->cfg.r_uohm = r_uohm;
	s->cfg.ocv2cap = harness_ocv2cap;
	s->cfg.ctx = s;
	bd71828_gauge_init(&s->g, &s->cfg);
}

static void sim_reset_record(struct sim *s)
{
	s->last_disp = s->g.disp;
	s->max_up = 0;
	s->max_down = 0;
	s->last_truth = s->g.truth_pm;
	s->max_truth_step_unguarded = 0;
	s->ticks = 0;
	s->trace_len = 0;
}

static void sim_apply(struct sim *s, struct bd71828_gauge_out *out)
{
	struct bd71828_gauge_out o2;
	int guard = 0;
	unsigned int actions = out->actions;
	u32 cc_write = out->cc_write;
	u16 batcap_write = out->batcap_write;

	s->last_actions = actions;
	log_append(out->log);

	while ((actions & BD71828_GAUGE_ACT_WRITE_CC) && guard++ < 4) {
		u32 read_back;
		int err = 0;

		writes_seen++;
		if (!bd71828_gauge_in_window(&s->g, cc_write))
			window_violations++;
		if (cc_write & 0xFFFF)
			lowbit_violations++;
		if (s->c.cc_io_error) {
			err = -EIO;
			read_back = s->c.cc;
		} else {
			s->c.cc = (u32)(((s64)(cc_write & BD71828_GAUGE_WRITE_MASK) +
					 s->c.cc_write_offset) & CELL_CC_MASK);
			s->c.cc_frac = 0;
			read_back = s->c.cc;
		}
		memset(&o2, 0, sizeof(o2));
		bd71828_gauge_write_result(&s->g, BD71828_GAUGE_WR_CC, read_back,
					   err, &o2);
		log_append(o2.log);
		actions = o2.actions;
		cc_write = o2.cc_write;
	}
	if (out->actions & BD71828_GAUGE_ACT_WRITE_BATCAP) {
		if (!s->c.batcap_stuck)
			s->c.batcap = batcap_write & 0x0FFF;
		memset(&o2, 0, sizeof(o2));
		bd71828_gauge_write_result(&s->g, BD71828_GAUGE_WR_BATCAP,
					   s->c.batcap, 0, &o2);
		log_append(o2.log);
	}
	if ((out->actions & BD71828_GAUGE_ACT_CLEAR_FULL) && !s->c.full_clr_stuck)
		s->c.full_snap = 0;
}

static enum bd71828_gauge_status sim_status(const struct sim *s)
{
	switch (s->c.status) {
	case CELL_CHARGING: return BD71828_GAUGE_CHARGING;
	case CELL_FULL: return BD71828_GAUGE_FULL;
	default: return BD71828_GAUGE_DISCHARGING;
	}
}

static void sim_record(struct sim *s)
{
	int step = s->g.disp - s->last_disp;
	int tstep = s->g.truth_pm - s->last_truth;

	if (step > s->max_up)
		s->max_up = step;
	if (-step > s->max_down)
		s->max_down = -step;
	if (tstep < 0)
		tstep = -tstep;
	if (!s->g.ceiling_latched && !s->g.floor_latched &&
	    tstep > s->max_truth_step_unguarded)
		s->max_truth_step_unguarded = tstep;
	s->last_disp = s->g.disp;
	s->last_truth = s->g.truth_pm;
	s->ticks++;
	if (s->disp_trace && s->trace_len < s->trace_cap)
		s->disp_trace[s->trace_len++] = s->g.disp;
}

static void sim_tick(struct sim *s, int fast)
{
	struct bd71828_gauge_in in;
	struct bd71828_gauge_out out;

	memset(&in, 0, sizeof(in));
	in.cc = s->c.cc;
	in.full_snap = s->c.status == CELL_FULL ? s->c.full_snap : 0;
	in.vbat_uv = cell_vbat_uv(&s->c);
	in.ibat_ua = cell_ibat_ua(&s->c, s->cfg.rsens_uohm);
	in.ibat_avg_ua = cell_ibat_avg_ua(&s->c, s->cfg.rsens_uohm);
	in.temp_dc = s->c.temp_dc;
	in.dcin = s->c.cable;
	in.status = sim_status(s);
	in.rex_uv = s->rex_uv;
	in.elapsed_ms = (s64)((s->t - s->last_tick_t) * 1000.0 + 0.5);
	in.after_resume = s->resume_pending;
	in.slept_ms = s->slept_ms;
	in.cc_before_sleep = s->cc_before_sleep;
	in.after_dcin_edge = s->dcin_edge;
	in.fast_tick = fast;
	in.vbat_low = s->c.vbat_low_edge;
	s->c.vbat_low_edge = 0;
	s->dcin_edge = 0;
	s->resume_pending = 0;
	s->slept_ms = 0;
	s->last_tick_t = s->t;

	bd71828_gauge_tick(&s->g, &in, &out);
	sim_apply(s, &out);
	sim_record(s);
}

static void sim_probe(struct sim *s, int pon, int batcap_ok)
{
	struct bd71828_gauge_probe_in in;
	struct bd71828_gauge_out out;

	memset(&in, 0, sizeof(in));
	in.cc = s->c.cc;
	in.full_snap = s->c.full_snap;
	in.batcap_units = s->c.batcap;
	in.batcap_read_ok = batcap_ok;
	in.ocv_pwron_uv = (int)(floor(cell_ocv_of_soc(s->c.soc) / 1000.0) * 1000.0);
	in.vbat_uv = cell_vbat_uv(&s->c);
	in.ibat_ua = cell_ibat_ua(&s->c, s->cfg.rsens_uohm);
	in.ibat_avg_ua = cell_ibat_avg_ua(&s->c, s->cfg.rsens_uohm);
	in.temp_dc = s->c.temp_dc;
	in.dcin = s->c.cable;
	in.pon = pon;
	bd71828_gauge_probe(&s->g, &in, &out);
	sim_apply(s, &out);
	/* The driver runs the first tick before anything can read capacity. */
	s->last_tick_t = s->t;
	sim_tick(s, 0);
	sim_reset_record(s);
}

/* A fresh driver on the same chip: what a reboot is. */
static void sim_reboot(struct sim *s, int pon, int batcap_ok)
{
	bd71828_gauge_init(&s->g, &s->cfg);
	sim_probe(s, pon, batcap_ok);
}

static void sim_run(struct sim *s, double seconds, double load_ua)
{
	double end = s->t + seconds;

	while (s->t < end - 1e-9) {
		cell_step(&s->c, load_ua, 1.0);
		s->t += 1.0;
		if (s->t < s->fast_until) {
			if (s->t - s->last_tick_t >= 1.0 - 1e-9)
				sim_tick(s, 1);
		} else if (s->t - s->last_tick_t >= 5.0 - 1e-9) {
			sim_tick(s, 0);
		}
	}
}

static void sim_run_until_full(struct sim *s, double load_ua)
{
	int guard = 0;

	while (s->g.last_status != BD71828_GAUGE_FULL && guard++ < 200000)
		sim_run(s, 5.0, load_ua);
}

static void sim_plug(struct sim *s, int in)
{
	s->c.cable = in;
	if (in)
		s->c.status = CELL_CHARGING;
	else
		s->c.status = CELL_DISCHARGING;
	cell_step(&s->c, 100000.0, 0.5);
	s->t += 0.5;
	s->dcin_edge = 1;
	s->fast_until = s->t + 10.0;
	sim_tick(s, 0);
}

/* A mem sleep: the cell drains, no tick runs, the resume tick follows. */
static void sim_sleep(struct sim *s, double seconds, double load_ua)
{
	double done = 0;

	s->cc_before_sleep = s->c.cc;
	while (done < seconds - 1e-9) {
		double dt = seconds - done > 30.0 ? 30.0 : seconds - done;

		cell_step(&s->c, load_ua, dt);
		done += dt;
	}
	s->t += seconds;
	s->resume_pending = 1;
	s->slept_ms = (s64)(seconds * 1000.0);
	sim_tick(s, 0);
}

/*
 * A mem sleep at sleep_ua whose last second runs at wake_ua, so the resume
 * tick reads the pack under the wake current, then the resume tick.
 */
static void sim_sleep_wake(struct sim *s, double seconds, double sleep_ua,
			   double wake_ua)
{
	double done = 0;

	s->cc_before_sleep = s->c.cc;
	while (done < seconds - 1.0 - 1e-9) {
		double left = seconds - 1.0 - done;
		double dt = left > 30.0 ? 30.0 : left;

		cell_step(&s->c, sleep_ua, dt);
		done += dt;
	}
	cell_step(&s->c, wake_ua, 1.0);
	s->t += seconds;
	s->resume_pending = 1;
	s->slept_ms = (s64)(seconds * 1000.0);
	sim_tick(s, 0);
}

static int sim_set_charge_full(struct sim *s, int uah)
{
	struct bd71828_gauge_out out;
	int rc = bd71828_gauge_set_charge_full(&s->g, uah, &out);

	sim_apply(s, &out);
	return rc;
}

/* Put the chip's counter where the gauge would have it for this soc. */
static void sim_seed_counter(struct sim *s, u32 c_full_counts)
{
	s->c.cc = (u32)(K_FULL - (u32)((1.0 - s->c.soc) * c_full_counts));
	s->c.cc_frac = 0;
}

static u32 counts_of_uah(u32 rsens, double uah)
{
	return (u32)bd71828_uah_to_cc(rsens, (s64)uah);
}

static void sim_new(struct sim *s, double soc, u32 rsens_true, u32 rsens_driver,
		    double r_true, u16 batcap_units)
{
	memset(s, 0, sizeof(*s));
	sim_cfg(s, rsens_driver, 1500000, 130000);
	cell_init(&s->c, C_TRUE, r_true, rsens_true, soc);
	s->c.batcap = batcap_units;
}

/* The pack's real capacity in the chip's counts, ADC gain included. */
static double counted_truth(const struct sim *s)
{
	return C_TRUE * s->c.adc_gain * cell_counts_per_uah(&s->c);
}

/* ------------------------------------------------------------- scenarios */

struct discharge_result {
	int steps_ok;
	int zero_early;
	int disp_at_5;
	int disp_at_2;
	int ocv_when_5;
	int ocv_when_2;
	int reached_5;
	int reached_2;
	int anchor_before_2;	/* the empty anchor fired before the display read 2 */
	int soc_pm_at_anchor;	/* the pack's true state, per mille, when it did */
};

/*
 * (a) A discharge from a pin at 100 mA to 3.60 V terminal. The sim is left
 * at the bottom so (b) can charge it back.
 */
static void run_discharge(struct sim *s, struct discharge_result *r)
{
	int crossed5 = 0, crossed2 = 0;

	memset(r, 0, sizeof(*r));
	r->steps_ok = 1;
	r->disp_at_5 = -1;
	r->disp_at_2 = -1;
	sim_reset_record(s);
	while (s->c.vbat_uv > 3600000.0) {
		int before = s->g.disp;
		double soc_before = s->c.soc;

		sim_run(s, 5.0, 100000.0);
		if (s->g.disp - before > 0 || s->g.disp - before < -1)
			r->steps_ok = 0;
		if (s->g.disp == 0 && s->c.soc > 0.04)
			r->zero_early = 1;
		if (!r->reached_5 && s->g.disp <= 5) {
			r->reached_5 = 1;
			r->ocv_when_5 = (int)cell_ocv_of_soc(s->c.soc);
		}
		if (!r->reached_2 && s->g.disp <= 2) {
			r->reached_2 = 1;
			r->ocv_when_2 = (int)cell_ocv_of_soc(s->c.soc);
			r->anchor_before_2 = log_count("empty at 0x") > 0;
		}
		if (!r->soc_pm_at_anchor && log_count("empty at 0x") > 0)
			r->soc_pm_at_anchor = (int)(s->c.soc * 1000.0 + 0.5);
		if (!crossed5 && soc_before > 0.05 && s->c.soc <= 0.05) {
			crossed5 = 1;
			r->disp_at_5 = s->g.disp;
		}
		if (!crossed2 && soc_before > 0.02 && s->c.soc <= 0.02) {
			crossed2 = 1;
			r->disp_at_2 = s->g.disp;
		}
	}
}

static void check_bottom(const struct discharge_result *r, const char *label)
{
	check(r->steps_ok, "%s: every displayed step while discharging is 0 or -1", label);
	check(!r->zero_early, "%s: the display never reads 0 while the pack is above 4 percent", label);
	check_near(r->disp_at_5, 5, 3, "%s: within 3 points of 5 when the pack crosses 5", label);
	check_near(r->disp_at_2, 2, 3, "%s: within 3 points of 2 when the pack crosses 2", label);
	check(r->reached_5 && r->ocv_when_5 >= 3660000 && r->ocv_when_5 <= 3700000,
	      "%s: capacity reaches 5 with the true OCV in 3.660 to 3.700 V (%d uV)",
	      label, r->ocv_when_5);
	check(r->reached_2 && r->ocv_when_2 >= 3607000 && r->ocv_when_2 <= 3660000,
	      "%s: capacity reaches 2 with the true OCV in 3.607 to 3.660 V (%d uV)",
	      label, r->ocv_when_2);
}

static void pin_at_full(struct sim *s)
{
	s->c.cable = 1;
	s->c.status = CELL_CHARGING;
	sim_run_until_full(s, 100000.0);
}

static void scenario_a_and_b(void)
{
	struct sim s;
	struct discharge_result r;
	double truth;
	s64 learned;
	int before, n;

	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 150000.0, 0);
	s.c.cable = 1;
	s.c.status = CELL_CHARGING;
	sim_probe(&s, 0, 1);
	check_int(s.g.learn_state, BD71828_GAUGE_UNLEARNED, "(a) a zero BATCAP starts unlearned on the design figure");
	sim_run_until_full(&s, 100000.0);
	check_int(s.g.cc, K_FULL, "(a) the first Full pins the counter at K_FULL");
	check_int(s.g.disp, 100, "(a) and the display reads 100 at Full");
	check(log_count("no empty anchor this cycle") == 1,
	      "(a) a full with no empty before it says it teaches nothing");

	sim_plug(&s, 0);
	sim_run(&s, 30.0, 100000.0);
	run_discharge(&s, &r);
	check_bottom(&r, "(a) design seed, 15 percent R error");
	check(log_count("empty at 0x") == 1, "(a) the empty anchor line appears once");
	check(log_count("charge_full learned") == 1, "(a) and the discharge learns once");
	truth = counted_truth(&s);
	check_near((long long)s.g.c_full, (long long)truth, (long long)(truth * 0.04),
		   "(a) c_full is within 4 percent of the counted truth after one discharge");
	check_int(s.g.learn_state, BD71828_GAUGE_LEARNED, "(a) the state is learned");
	check_int(s.c.batcap, s.g.c_full >> 16, "(a) and the chip holds the learned figure in units of 65536 counts");

	/* (b) The charge back, at up to 400 mA, to DONE. */
	before = s.g.disp;
	learned = s.g.c_full;
	sim_reset_record(&s);
	sim_plug(&s, 1);
	sim_run(&s, 20.0, 100000.0);
	sim_reset_record(&s);
	n = 0;
	while (s.g.last_status != BD71828_GAUGE_FULL && n++ < 100000) {
		int d = s.g.disp;

		sim_run(&s, 5.0, 100000.0);
		if (s.g.disp - d < 0 || s.g.disp - d > 1) {
			if (s.g.last_status != BD71828_GAUGE_FULL)
				check(0, "(b) a step of %d while charging at %d", s.g.disp - d, d);
		}
	}
	check(s.g.disp >= before, "(b) the display climbed while charging");
	check_int(s.g.disp, 100, "(b) the display snaps to 100 on the Full edge");
	check_int(s.g.cc, K_FULL, "(b) the counter is pinned at K_FULL again");
	check(s.c.cc - K_FULL < 2000, "(b) and the chip's counter sits at the pin (%u above)", s.c.cc - K_FULL);
	check(log_count("charge_full learned") == 2, "(b) the charge learns");
	truth = counted_truth(&s);
	check_near((long long)s.g.c_full, (long long)truth, (long long)(truth * 0.05),
		   "(b) c_full is within 5 percent of the counted truth after the charge");
	check(log_count("(charge, cycle depth") == 1, "(b) and the learn names the charge and its depth");
	check((s64)s.g.c_full != learned, "(b) the charge learn moved the figure");

	/* A recharge blip: the charger restarts 3 percent below Full and DONEs. */
	sim_run(&s, 60.0, 100000.0);
	s.c.soc -= 0.03;
	s.c.status = CELL_CHARGING;
	sim_run(&s, 5.0, 100000.0);
	sim_run_until_full(&s, 100000.0);
	check(log_count("no empty anchor this cycle") >= 2,
	      "(b) a recharge blip re-pins and says it teaches nothing");
	check_int(s.g.cc, K_FULL, "(b) the blip's Full pins at K_FULL");
	check(log_count("charge_full learned") == 2, "(b) and learns nothing from it");
}

/*
 * (a) again on the seeds the review and the critic asked for, and with a 4
 * percent R error. The under-estimates are the ones that can stall: the
 * counter reads under the table, the floor needs five points of
 * disagreement to engage, and if the display reaches powerd's off at 2
 * before the table reaches the empty anchor, nothing ever learns. The
 * anchor sits at 50 per mille so that a 0.96 seed anchors first; 0.95 does
 * not, and that is pinned here as the stall the record documents.
 */
static void scenario_a_seeds(void)
{
	struct sim s;
	struct discharge_result r;

	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 150000.0, 0);
	sim_probe(&s, 0, 1);
	check_int(sim_set_charge_full(&s, 1820000), 0, "(a) 1.3 x the pack is accepted as a seed");
	pin_at_full(&s);
	sim_plug(&s, 0);
	sim_run(&s, 30.0, 100000.0);
	run_discharge(&s, &r);
	check_bottom(&r, "(a) seed 1.3 x C_true");
	check(r.anchor_before_2, "(a) seed 1.3 x C_true: the empty anchor fires before the display reads 2");

	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 150000.0, 0);
	sim_probe(&s, 0, 1);
	/* The seeds are fractions of the COUNTED pack, the ADC gain included. */
	check_int(sim_set_charge_full(&s, (int)(0.96 * C_TRUE * 1.01)), 0, "(a) 0.96 x the pack is accepted as a seed");
	pin_at_full(&s);
	sim_plug(&s, 0);
	sim_run(&s, 30.0, 100000.0);
	run_discharge(&s, &r);
	check(r.anchor_before_2, "(a) seed 0.96 x C_true: the empty anchor fires before the display reads 2 (pack at %d per mille)",
	      r.soc_pm_at_anchor);
	check(log_count("charge_full learned") == 1, "(a) seed 0.96 x C_true: and the discharge learns");
	check_int(log_count("floor engaged"), 0, "(a) seed 0.96 x C_true: a four point under-estimate is under the floor's band");
	/*
	 * The first cycle on an under-estimate reads 2 a little early: the
	 * learn lands at a true 6 percent and halves the error, and the
	 * display, which never climbs on a discharge, holds until the truth
	 * comes down to it. The early side is the safe side of the off.
	 */
	check(r.steps_ok, "(a) seed 0.96 x C_true: every displayed step while discharging is 0 or -1");
	check(r.reached_5 && r.ocv_when_5 >= 3660000 && r.ocv_when_5 <= 3700000,
	      "(a) seed 0.96 x C_true: capacity reaches 5 with the true OCV in 3.660 to 3.700 V (%d uV)", r.ocv_when_5);
	check(r.reached_2 && r.ocv_when_2 >= 3607000 && r.ocv_when_2 <= 3672000,
	      "(a) seed 0.96 x C_true: the first cycle reaches 2 with the true OCV in 3.607 to 3.672 V, at most a point early (%d uV)", r.ocv_when_2);
	sim_plug(&s, 1);
	sim_run_until_full(&s, 100000.0);
	sim_plug(&s, 0);
	sim_run(&s, 30.0, 100000.0);
	run_discharge(&s, &r);
	check_bottom(&r, "(a) seed 0.96 x C_true, second cycle");
	check(log_count("charge_full learned") == 3, "(a) seed 0.96 x C_true: the charge and the second discharge learned too");

	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 150000.0, 0);
	sim_probe(&s, 0, 1);
	sim_set_charge_full(&s, (int)(0.95 * C_TRUE * 1.01));
	pin_at_full(&s);
	sim_plug(&s, 0);
	sim_run(&s, 30.0, 100000.0);
	run_discharge(&s, &r);
	check(!r.anchor_before_2, "(a) seed 0.95 x C_true: the display reads 2 before the anchor, the stall the record documents");
	check_int(log_count("floor engaged"), 0, "(a) seed 0.95 x C_true: and the floor does not engage either");

	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 135200.0, 0);
	sim_probe(&s, 0, 1);
	pin_at_full(&s);
	sim_plug(&s, 0);
	sim_run(&s, 30.0, 100000.0);
	run_discharge(&s, &r);
	check_bottom(&r, "(a) design seed, 4 percent R error");
}

/* (a2) Several cycles at the wrong resistor converge on the counted truth. */
static void scenario_cycles_converge(void)
{
	struct sim s;
	struct discharge_result r;
	double truth;
	int cycle;

	log_clear();
	sim_new(&s, 0.995, 27000, 30000, 150000.0, 0);
	sim_probe(&s, 0, 1);
	pin_at_full(&s);
	for (cycle = 0; cycle < 4; cycle++) {
		sim_plug(&s, 0);
		sim_run(&s, 30.0, 100000.0);
		run_discharge(&s, &r);
		sim_plug(&s, 1);
		sim_run_until_full(&s, 100000.0);
	}
	truth = counted_truth(&s);
	check_near((long long)s.g.c_full, (long long)truth, (long long)(truth * 0.04),
		   "(a2) four cycles at a 27 mOhm resistor the driver thinks is 30 converge within 4 percent of the counted truth");
	check(log_count("charge_full learned") == 8, "(a2) each of the eight anchors learned once");
	check_bottom(&r, "(a2) fourth discharge");
}

/* (c) Cable and load steps at 40, 60 and 15 percent. */
static int max_change_over(struct sim *s, double seconds, double load_ua)
{
	int d0 = s->g.disp;
	int worst = 0;
	double end = s->t + seconds;

	while (s->t < end - 1e-9) {
		int d;

		sim_run(s, 1.0, load_ua);
		d = s->g.disp - d0;
		if (d < 0)
			d = -d;
		if (d > worst)
			worst = d;
	}
	return worst;
}

static void scenario_c(void)
{
	static const double levels[] = { 0.40, 0.60, 0.15 };
	u16 units = (u16)(counts_of_uah(30000, C_TRUE) >> 16);
	int i;

	for (i = 0; i < 3; i++) {
		struct sim s;
		int worst;
		double soc = levels[i];

		log_clear();
		if (i == 2) {
			/*
			 * The 15 percent leg on the design seed: the counter
			 * reads 22 on a pack at 15, so the ceiling is engaged
			 * and has to hold through the cable events.
			 */
			sim_new(&s, soc, 30000, 30000, 150000.0, 0);
			s.c.cc = K_FULL - (u32)(0.78 * counts_of_uah(30000, 1500000));
			sim_probe(&s, 0, 1);
			check_int(s.g.learn_state, BD71828_GAUGE_UNLEARNED,
				  "(c) 15 percent: on the design seed, unlearned");
		} else {
			sim_new(&s, soc, 30000, 30000, 150000.0, units);
			sim_seed_counter(&s, (u32)units << 16);
			sim_probe(&s, 0, 1);
			check_int(s.g.learn_state, BD71828_GAUGE_PROVISIONAL,
				  "(c) %d percent: a BATCAP figure in range is provisional", (int)(soc * 100));
		}
		sim_run(&s, 600.0, 100000.0);
		if (i == 2)
			check(s.g.ceiling_latched, "(c) 15 percent: the ceiling engaged on the over-estimate before the cable");
		sim_reset_record(&s);

		sim_plug(&s, 1);
		worst = max_change_over(&s, 60.0, 100000.0);
		check(worst <= 1, "(c) %d percent: cable in moves the display by at most 1 in 60 s (moved %d)",
		      (int)(soc * 100), worst);
		if (i == 2) {
			check(s.g.ceiling_latched, "(c) 15 percent: the ceiling stays latched while charging");
			check(s.g.disp - s.last_disp <= 1, "(c) 15 percent: and the display climbed by at most 1");
		}
		sim_run(&s, 60.0, 100000.0);
		sim_plug(&s, 0);
		worst = max_change_over(&s, 60.0, 100000.0);
		check(worst <= 1, "(c) %d percent: cable out moves the display by at most 1 in 60 s (moved %d)",
		      (int)(soc * 100), worst);
		sim_run(&s, 60.0, 100000.0);

		worst = max_change_over(&s, 60.0, 140000.0);
		check(worst <= 1, "(c) %d percent: a 40 mA frontlight step moves it by at most 1 (moved %d)",
		      (int)(soc * 100), worst);
		worst = max_change_over(&s, 20.0, 350000.0);
		if (max_change_over(&s, 40.0, 100000.0) > worst)
			worst = 2;
		check(worst <= 1, "(c) %d percent: a 250 mA Wi-Fi burst for 20 s moves it by at most 1 (moved %d)",
		      (int)(soc * 100), worst);
		check(s.max_truth_step_unguarded < 10,
		      "(c) %d percent: the largest one-tick movement of truth outside the guards is under 10 per mille (%d)",
		      (int)(soc * 100), s.max_truth_step_unguarded);
		check(log_count("R sample") >= 1, "(c) %d percent: the cable steps yielded R samples", (int)(soc * 100));
		if (s.g.r_count > 0)
			check_near(s.g.r_samples[0], 150000, 30000,
				   "(c) %d percent: the first R sample is near the pack's 150 mOhm", (int)(soc * 100));
	}
}

/* (d) A reboot mid-discharge at 55 percent. */
static void scenario_d(void)
{
	struct sim s;
	u16 units = (u16)(counts_of_uah(30000, C_TRUE) >> 16);
	int before;

	log_clear();
	sim_new(&s, 0.56, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 600.0, 100000.0);
	before = s.g.disp;

	sim_reboot(&s, 0, 1);
	check(log_count("counter kept") >= 1, "(d) a warm reboot keeps the counter");
	check_near(s.g.disp, before, 1, "(d) and the display after the reboot is within a point of before");
	check_int(s.g.learn_state, BD71828_GAUGE_PROVISIONAL, "(d) the chip's figure is taken as provisional");

	sim_reboot(&s, 0, 0);
	check(log_count("not usable on this chip") >= 1, "(d) an unreadable BATCAP is said");
	check_int(s.g.batcap_usable, 0, "(d) and marks the register unusable");
	check_int(sim_set_charge_full(&s, 1400000), 0, "(d) the card's figure is restored through charge_full");
	check_near(s.g.disp, before, 1, "(d) and the display is within a point of before once restored");
	check(log_count("restored from userspace") == 1, "(d) the restore is logged");
}

/* (e) Counters that cannot be believed, and one that only looks believable. */
static void scenario_e(void)
{
	static const u32 bad[] = { 0, 0x0FFFFFFFu, K_FULL + 53084160u };
	int i;

	for (i = 0; i < 3; i++) {
		struct sim s;
		int table;

		log_clear();
		sim_new(&s, 0.96, 30000, 30000, 150000.0, 0);
		s.c.cc = bad[i];
		cell_step(&s.c, 300000.0, 1.0);
		s.c.cc = bad[i];
		sim_probe(&s, 0, 1);
		table = cell_ocv2cap_kernel((int)cell_ocv_of_soc(s.c.soc));
		check(log_count("reason: outside window") == 1,
		      "(e) counter 0x%08x re-initialises as outside the window", bad[i]);
		check_near(s.g.disp, table, 3, "(e) counter 0x%08x lands within 3 points of the table", bad[i]);
	}

	{
		struct sim s;
		int table;

		log_clear();
		sim_new(&s, 0.96, 30000, 30000, 150000.0, 0);
		s.c.cc = 120586896u;
		cell_step(&s.c, 300000.0, 1.0);
		s.c.cc = 120586896u;
		sim_probe(&s, 0, 1);
		table = cell_ocv2cap_kernel((int)cell_ocv_of_soc(s.c.soc));
		check(log_count("disagreed with the boot voltage") == 1,
		      "(e) the vendor's 120,586,896 at a rested 4.13 V is caught by the boot disagreement");
		check_near(s.g.disp, table, 3, "(e) and lands within 3 points of the table");
	}
	{
		struct sim s;

		log_clear();
		sim_new(&s, 0.96, 30000, 30000, 150000.0, 0);
		s.c.cc = 120586896u;
		cell_step(&s.c, 600000.0, 1.0);
		s.c.cc = 120586896u;
		sim_probe(&s, 0, 1);
		check(log_count("counter kept") == 1,
		      "(e) the same counter under a 600 mA boot draw is kept: the disagreement test needs 500 mA or less");
	}
	{
		struct sim s;

		log_clear();
		sim_new(&s, 0.40, 30000, 30000, 150000.0, 0);
		s.c.cc = 120586896u;
		cell_step(&s.c, 100000.0, 1.0);
		s.c.cc = 120586896u;
		sim_probe(&s, 0, 1);
		check(log_count("counter kept") == 1,
		      "(e) the vendor's counter on the shelf at 3.79 V is kept, the documented gap");
		check_near(s.g.disp, 24, 2, "(e) and reads about 24 on the design seed");
		sim_plug(&s, 1);
		sim_run_until_full(&s, 100000.0);
		check_int(s.g.cc, K_FULL, "(e) until the next Full pins it");
		check_int(s.g.disp, 100, "(e) and the display reads 100 there");
	}
}

/* (f) The learned figure is wrong; the guards and the write rules. */
static void scenario_f(void)
{
	struct sim s;
	struct discharge_result r;
	int floor_seen_at = -1;
	int reinit_seen_at = -1;
	int bad_low = 0;
	int n = 0;

	/* Over: 1.3 x the pack, the ceiling's job; the bottom checks are (a)'s. */
	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 150000.0, 0);
	sim_probe(&s, 0, 1);
	sim_set_charge_full(&s, 1820000);
	pin_at_full(&s);
	sim_plug(&s, 0);
	sim_run(&s, 30.0, 100000.0);
	run_discharge(&s, &r);
	check_bottom(&r, "(f) c_full 1.3 x C_true");
	check(log_count("ceiling engaged") >= 1, "(f) the ceiling engaged on the over-estimate");

	/*
	 * Under: 0.87 x the pack, the floor's job. The floor engages under
	 * the 100 mA reading load and the display follows the table's low
	 * reading; the forget, which throws the learned figure away, waits
	 * for 60 s of rest: three minutes more under the load forget
	 * nothing, then a rest at 20 mA does it inside 13 ticks.
	 */
	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 150000.0, 0);
	sim_probe(&s, 0, 1);
	check_int(sim_set_charge_full(&s, 1218000), 0, "(f) 0.87 x the pack is accepted as a seed");
	pin_at_full(&s);
	sim_plug(&s, 0);
	sim_run(&s, 30.0, 100000.0);
	while (s.c.vbat_uv > 3600000.0 && n++ < 100000) {
		sim_run(&s, 5.0, 100000.0);
		if (s.g.disp <= 2 && cell_ocv_of_soc(s.c.soc) > 3660000.0)
			bad_low = 1;
		if (floor_seen_at < 0 && log_count("floor engaged") > 0)
			floor_seen_at = n;
		if (reinit_seen_at < 0 && log_count("reason: floor") > 0)
			reinit_seen_at = n;
		if (floor_seen_at > 0 && n - floor_seen_at >= 36)
			break;
	}
	check(floor_seen_at > 0, "(f) the floor engaged under the 100 mA load");
	check(reinit_seen_at < 0, "(f) and three minutes more under the load forgot nothing");
	check_int(s.g.learn_state, BD71828_GAUGE_PROVISIONAL, "(f) the figure is still held under load");
	check(s.g.disp >= 5, "(f) while the display follows the table's low reading (%d)", s.g.disp);
	n = 0;
	while (log_count("reason: floor") == 0 && n++ < 40) {
		sim_run(&s, 5.0, 20000.0);
		if (s.g.disp <= 2 && cell_ocv_of_soc(s.c.soc) > 3660000.0)
			bad_low = 1;
	}
	check(n >= 12 && n <= 14, "(f) at rest the forget came after 60 s (%d ticks of 5 s)", n);
	check(log_count("reason: floor") >= 1, "(f) the re-initialisation names the floor");
	check_int(s.g.learn_state, BD71828_GAUGE_UNLEARNED, "(f) and the figure is forgotten");
	check_int(s.c.batcap, 0, "(f) in the chip too");
	n = 0;
	while (s.c.vbat_uv > 3600000.0 && n++ < 100000) {
		sim_run(&s, 5.0, 100000.0);
		if (s.g.disp <= 2 && cell_ocv_of_soc(s.c.soc) > 3660000.0)
			bad_low = 1;
	}
	check(!bad_low, "(f) c_full 0.87 x C_true: capacity never reads 2 or under while the true OCV is above 3.660 V");

	/* The write rules. */
	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, 0);
	sim_seed_counter(&s, counts_of_uah(30000, 1500000));
	sim_probe(&s, 0, 1);
	check_int(sim_set_charge_full(&s, 700000), -EINVAL, "(f) 700,000 uAh is refused");
	check_int(sim_set_charge_full(&s, 1950001), -EINVAL, "(f) 1,950,001 uAh is refused");
	check(log_count("outside 750000..1950000") == 2, "(f) both refusals name the range");
	check_int(sim_set_charge_full(&s, 1600000), 0, "(f) 1,600,000 uAh is accepted while unlearned");
	check_int(s.g.learn_state, BD71828_GAUGE_PROVISIONAL, "(f) and the state is provisional, not learned");
	check_int(sim_set_charge_full(&s, 1600000), 0, "(f) the same value again is a no-op");
	check(log_count("restored from userspace") == 1, "(f) that logged once, not twice");
	check_int(sim_set_charge_full(&s, 1400000), 0, "(f) a different value is accepted while provisional");
	check_int(s.c.batcap, s.g.c_full >> 16, "(f) and reaches the chip");
	s.g.learn_state = BD71828_GAUGE_LEARNED;
	check_int(sim_set_charge_full(&s, 1500000), -EINVAL, "(f) any value is refused once learned this boot");
	check(log_count("learned this boot") == 1, "(f) and says why");
	check_int(sim_set_charge_full(&s, 0), 0, "(f) 0 forgets in the learned state");
	check_int(s.g.learn_state, BD71828_GAUGE_UNLEARNED, "(f) leaving it unlearned");
	check(log_count("reason: forget") == 1, "(f) and re-initialises from the voltage");
	check_int(s.c.batcap, 0, "(f) with the chip's store cleared");
	check_int(sim_set_charge_full(&s, 0), 0, "(f) 0 is accepted in the unlearned state too");
	check(log_count("reason: forget") == 2, "(f) and re-initialises again");
}

/* (g) The DONE snapshot. */
static void scenario_g(void)
{
	struct sim s;
	struct bd71828_gauge_in in;
	struct bd71828_gauge_out out;
	s64 want;

	log_clear();
	sim_new(&s, 0.70, 30000, 30000, 150000.0, 0);
	sim_seed_counter(&s, counts_of_uah(30000, 1500000));
	s.c.full_snap = s.c.cc + 30000000u;
	sim_probe(&s, 0, 1);
	check(log_count("a full charge was seen while this driver was not running") == 1,
	      "(g) a snapshot above the counter at probe is consumed");
	want = bd71828_cc_to_uah(30000, (s64)s.g.c_full - 30000000);
	check_near(s.g.props.charge_now_uah, want, 1000,
		   "(g) charge_now is c_full less the 30 M counts drawn since the snapshot");
	check_int(s.c.full_snap, 0, "(g) and the snapshot is cleared");

	/* A runtime Full noticed 5 M counts after DONE. */
	sim_run(&s, 30.0, 100000.0);
	memset(&in, 0, sizeof(in));
	in.cc = s.c.cc;
	in.full_snap = s.c.cc + 5000000u;
	in.vbat_uv = 4190000;
	in.ibat_ua = 50000;
	in.ibat_avg_ua = 50000;
	in.temp_dc = 250;
	in.dcin = 1;
	in.status = BD71828_GAUGE_FULL;
	in.elapsed_ms = 5000;
	bd71828_gauge_tick(&s.g, &in, &out);
	sim_apply(&s, &out);
	check_near(s.g.cc, (long long)K_FULL - 5000000, 65536,
		   "(g) a Full 5 M counts after DONE pins at K_FULL less 5 M");
	check(log_count("pinned at Full") == 1, "(g) and says so");
	check_int(s.g.disp, 100, "(g) reading 100");
}

/* (h) Counter writes that do not land. */
static void scenario_h(void)
{
	struct sim s;
	int table;

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, 0);
	sim_seed_counter(&s, counts_of_uah(30000, 1500000));
	sim_probe(&s, 0, 1);
	sim_run(&s, 30.0, 100000.0);
	s.c.cc_write_offset = 100000;
	sim_set_charge_full(&s, 0);
	check(log_count("counter write did not land") == 1, "(h) two read-backs 100,000 counts off give up on the counter");
	check_int(s.g.cc_trusted, 0, "(h) and the counter is not trusted");
	sim_run(&s, 300.0, 100000.0);
	table = cell_ocv2cap_kernel(bd71828_gauge_ocv_est(&s.g, cell_vbat_uv(&s.c),
							  cell_ibat_ua(&s.c, 30000)));
	check_near(s.g.disp, table, 1, "(h) capacity then equals the slewed table lookup");
	s.c.cc_write_offset = 0;
	s.c.cable = 1;
	s.c.status = CELL_CHARGING;
	sim_run_until_full(&s, 100000.0);
	check(log_count("trusted again") == 1, "(h) the next Full pin that lands restores trust");
	check_int(s.g.cc_trusted, 1, "(h) and the flag says so");

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, 0);
	sim_seed_counter(&s, counts_of_uah(30000, 1500000));
	sim_probe(&s, 0, 1);
	s.c.cc_write_offset = 65536;
	sim_set_charge_full(&s, 0);
	sim_set_charge_full(&s, 0);
	check(log_count("65536-count granularity") == 1, "(h) a read-back one quantum off logs the granularity line once");
	check_int(s.g.cc_trusted, 1, "(h) and keeps the counter trusted");
	check_int(log_count("did not land"), 0, "(h) without giving up on it");

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, 0);
	sim_seed_counter(&s, counts_of_uah(30000, 1500000));
	sim_probe(&s, 0, 1);
	s.c.cc_io_error = 1;
	sim_set_charge_full(&s, 0);
	check(log_count("did not land") == 1, "(h) an I/O error on the write gives up after the retry");
	check_int(s.g.cc_trusted, 0, "(h) and untrusts the counter");
}

/* (i) Rest anchors. */
static void scenario_i(void)
{
	struct sim s;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);
	s64 want;

	log_clear();
	sim_new(&s, 0.40, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	s.c.cc -= (u32)(0.05 * c_full);
	sim_probe(&s, 0, 1);
	sim_run(&s, 2400.0, 5000.0);
	check_int(log_count("anchor at"), 0, "(i) a 40-minute rest on the shelf at 3.79 V anchors nothing");

	log_clear();
	sim_new(&s, 0.63, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	s.c.cc -= (u32)(0.05 * c_full);
	sim_probe(&s, 0, 1);
	sim_run(&s, 2400.0, 5000.0);
	check_int(log_count("weak anchor at"), 1, "(i) a 40-minute rest at 3.90 V gives one weak anchor");
	want = (s64)(0.025 * c_full);
	check_near(s.g.anchor_since_pin, want, 65536 + (s64)(0.005 * c_full),
		   "(i) of half the disagreement");

	log_clear();
	sim_new(&s, 0.63, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	s.c.cc -= (u32)(0.05 * c_full);
	sim_probe(&s, 0, 1);
	sim_run(&s, 4200.0, 5000.0);
	check_int(log_count("strong anchor at"), 1, "(i) a 70-minute rest gives one strong anchor");
	want = (s64)(0.05 * c_full);
	/* The kernel's table lookup truncates, so a point of it is noise. */
	check_near(s.g.anchor_since_pin, want, 65536 + (s64)(0.012 * c_full),
		   "(i) of the whole disagreement");

	log_clear();
	sim_new(&s, 0.63, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	s.c.cc -= (u32)(0.05 * c_full);
	sim_probe(&s, 0, 1);
	s.rex_uv = 3900000;
	sim_run(&s, 30.0, 5000.0);
	check_int(log_count("anchor at"), 0, "(i) a changed VBAT_REX_AVG alone does not prove fresh relaxation");
	sim_run(&s, 60.0, 400000.0);
	sim_run(&s, 600.0, 5000.0);
	check_int(log_count("anchor at"), 0, "(i) a retained relaxation sample cannot move counted charge");

	/* Bench regression, 24 Sep: retained REX read 4.087 V at a full pack. */
	log_clear();
	sim_new(&s, 1.0, 30000, 30000, 130000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	s.rex_uv = 4087000;
	sim_sleep_wake(&s, 3784.0, 118.0, 144670.0);
	check_int(log_count("anchor at 4087000"), 0,
	          "(i) retained 4.087 V cannot remove nine points on waking a full pack");
	check(s.g.disp >= 99, "(i) negligible measured sleep drain keeps the full pack at 99 or 100");
	sim_probe(&s, 0, 1);
	sim_run(&s, 30.0, 144670.0);
	check_int(log_count("anchor at 4087000"), 0,
	          "(i) reboot does not turn the same retained voltage into fresh evidence");

	/* A 26 point disagreement arriving through a sleep is more than the cap. */
	log_clear();
	sim_new(&s, 0.63, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 30.0, 100000.0);
	s.cc_before_sleep = s.c.cc;
	s.c.cc -= (u32)(0.26 * c_full);
	s.t += 1200.0;
	s.resume_pending = 1;
	s.slept_ms = 1200000;
	sim_tick(&s, 0);
	check_int(log_count("reason: moved"), 0, "(i) 26 points over a 20-minute sleep is inside the jump allowance");
	sim_run(&s, 4200.0, 5000.0);
	check_int(log_count("rest disagreed by"), 1, "(i) and the rest re-initialises on a disagreement over the cap");
}

/* (j) Sleep: the rest credit, the drain and the snap. */
static void scenario_j(void)
{
	struct sim s;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);
	int before;
	u32 cc0;
	double drained;
	int truth_pct;

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 60.0, 100000.0);
	before = s.g.disp;
	cc0 = s.c.cc;
	sim_sleep(&s, 1200.0, 13000.0);
	check_int(s.g.rest_s, 1200, "(j) a 20-minute sleep at 13 mA is credited as rest");
	drained = 13000.0 * 1.01 * 1200.0 / 3600.0 * cell_counts_per_uah(&s.c);
	check_near((long long)cc0 - (long long)s.c.cc, (long long)drained, (long long)(drained * 0.03),
		   "(j) the counter fell by the sleep's drain");
	check_int(log_count("gauge: resumed after 1200 s, counter moved -"), 1,
		  "(j) the resume is logged with the seconds slept and a negative movement");
	check_int(log_count(", rest 1200 s"), 1, "(j) and the rest credited");
	{
		const char *line = strstr(logbuf, "gauge: resumed after");
		long long moved = line ? atoll(strstr(line, "moved ") + 6) : 0;
		long long want = -(long long)(13000.0 * 1.01 * 1200.0 / 3600.0);

		check_near(moved, want, want < 0 ? -want / 20 : 1, "(j) the movement in the line is the drain in uAh");
	}
	truth_pct = bd71828_gauge_pct(s.g.truth_pm);
	check_int(s.g.disp, truth_pct, "(j) the display snapped to the truth at the resume");
	check_near(s.g.disp, before, 1, "(j) which is under a point away");

	/* Eight hours at 13 mA with a reboot at hour four. */
	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 60.0, 100000.0);
	before = s.g.disp;
	sim_sleep(&s, 4.0 * 3600.0, 13000.0);
	check_int(s.g.disp, bd71828_gauge_pct(s.g.truth_pm), "(j) the first resume snaps");
	check_int(log_count("gauge: resumed after 14400 s"), 1, "(j) and logs the four hours");
	sim_reboot(&s, 0, 1);
	check(log_count("counter kept") == 2, "(j) the reboot at hour four keeps the counter");
	sim_sleep(&s, 4.0 * 3600.0, 13000.0);
	check_int(s.g.disp, bd71828_gauge_pct(s.g.truth_pm), "(j) the second resume snaps too");
	check_near(before - s.g.disp, 7, 1, "(j) and eight hours at 13 mA cost the 7 points they cost");
}

/* (k) Units, and the bench figure. */
static void scenario_k(void)
{
	struct bd71828_gauge g;
	struct bd71828_gauge_cfg cfg;
	s64 bench;

	check_int(bd71828_cc_to_uah(30000, 65536), 926, "(k) 65,536 counts are 926 uAh at 30 mOhm");
	check_int(bd71828_cc_to_uah(27000, 65536), 1029, "(k) and 1,029 uAh at 27 mOhm");
	check_near(bd71828_uah_to_cc(30000, 926), 65536, 60, "(k) 926 uAh round-trip to 65,536 counts");
	check_int(bd71828_cc_to_uah(30000, 70779), 1000, "(k) 70,779 counts are one mAh at 30 mOhm");
	check_int(bd71828_gauge_quantise(0x0ABCDEF1), 0x0ABC0000, "(k) a write keeps bits 27:16 only");
	check_int(bd71828_gauge_quantise(-5), 0, "(k) and cannot go below zero");
	check_int(bd71828_gauge_quantise((s64)0x1FFFFFFF), 0x0FFF0000, "(k) or above the 28-bit ceiling");

	memset(&cfg, 0, sizeof(cfg));
	cfg.rsens_uohm = 30000;
	cfg.design_uah = 1500000;
	cfg.r_uohm = 130000;
	bd71828_gauge_init(&g, &cfg);
	check_int(g.c_design, 106168320, "(k) the design capacity is 106,168,320 counts at 30 mOhm");
	check_int(g.c_min, 53084160, "(k) C_MIN is half of it");
	check_int(g.c_max, 138018816, "(k) C_MAX is 1.3 times it");
	check_int(g.win_lo, 21902132, "(k) the window opens at 21,902,132");
	check_int(g.win_hi, 233177088, "(k) and closes at 233,177,088");
	check(bd71828_gauge_in_window(&g, K_FULL), "(k) K_FULL is inside the window at 30 mOhm");
	check(!bd71828_gauge_in_window(&g, 0), "(k) zero is outside it");
	cfg.rsens_uohm = 27000;
	bd71828_gauge_init(&g, &cfg);
	check(bd71828_gauge_in_window(&g, K_FULL), "(k) K_FULL is inside the window at 27 mOhm");
	check_int(24000 * 5 + 131072, 251072, "(k) the jump allowance for 5 s is 251,072 counts");
	check(19661 * 5 < 251072, "(k) and a 1 A tick is inside it");

	bench = bd71828_cc_to_uah(30000, 439792);
	check_near(bench, 6236, 62, "(k) the bench's 439,792 counts in 61 s at 368 mA are 6,236 uAh within 1 percent");
}

/* (l) The sign fix in bd71828_get_current_ds_adc, reproduced. */
static void ds_adc(const u16 regs[2], int fixed, int *vals)
{
	int dir = 1;
	int i;

	for (i = 0; i < 2; i++) {
		u16 raw = regs[i];

		if (fixed)
			dir = 1;
		if (raw & 0x8000)
			dir = -1;
		raw &= 0x3FFF;
		vals[i] = dir * (int)raw * 333;
	}
}

static void scenario_l(void)
{
	const u16 regs[2] = { 0x8100, 0x0100 };
	int v[2];

	ds_adc(regs, 1, v);
	check(v[0] < 0 && v[1] > 0, "(l) fixed: a discharging ibat and a charging average read (-, +)");
	ds_adc(regs, 0, v);
	check(v[0] < 0 && v[1] < 0, "(l) the pinned loop carried the sign into the second register, which is the bug");
}

/* (m) The percentage is immune to the sense resistor; the uAh are not. */
static void scenario_m(void)
{
	struct sim a, b;
	static int trace_a[40000], trace_b[40000];
	u32 c_full_counts = (u32)(C_TRUE * 1.0 * 27000.0 * 2359296.0 / 1e9);
	u16 units = (u16)(c_full_counts >> 16);
	int i, worst = 0, n;
	double ratio;

	sim_new(&a, 0.995, 27000, 27000, 150000.0, units);
	sim_new(&b, 0.995, 27000, 30000, 150000.0, units);
	a.disp_trace = trace_a;
	a.trace_cap = 40000;
	b.disp_trace = trace_b;
	b.trace_cap = 40000;
	sim_probe(&a, 0, 1);
	sim_probe(&b, 0, 1);
	pin_at_full(&a);
	pin_at_full(&b);
	ratio = (double)b.g.props.charge_full_uah / (double)a.g.props.charge_full_uah;
	check(fabs(ratio - 27.0 / 30.0) < 0.01, "(m) charge_full at driver 30 is the 27 mOhm figure less 10 percent (%.3f)", ratio);
	sim_plug(&a, 0);
	sim_plug(&b, 0);
	sim_run(&a, 30.0, 100000.0);
	sim_run(&b, 30.0, 100000.0);
	sim_reset_record(&a);
	sim_reset_record(&b);
	while (a.c.vbat_uv > 3600000.0) {
		sim_run(&a, 5.0, 100000.0);
		sim_run(&b, 5.0, 100000.0);
	}
	n = a.trace_len < b.trace_len ? a.trace_len : b.trace_len;
	for (i = 0; i < n; i++) {
		int d = trace_a[i] - trace_b[i];

		if (d < 0)
			d = -d;
		if (d > worst)
			worst = d;
	}
	check(n > 1000 && worst <= 1, "(m) the display at driver 27 and driver 30 agrees within a point at every one of %d ticks (worst %d)", n, worst);
	ratio = (double)b.g.props.charge_now_uah / (double)a.g.props.charge_now_uah;
	check(fabs(ratio - 27.0 / 30.0) < 0.02 || (a.g.props.charge_now_uah == 0 && b.g.props.charge_now_uah == 0),
	      "(m) while charge_now differs by 10 percent (%.3f)", ratio);
}

/* (o) The ADC offset over a month. */
static void scenario_o(void)
{
	struct sim s;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);
	int worst = 0;
	int day;

	log_clear();
	sim_new(&s, 0.15, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	s.c.adc_offset_ua = -500.0;
	s.c.adc_gain = 1.0;
	sim_probe(&s, 0, 1);
	for (day = 0; day < 30; day++) {
		int hour;

		for (hour = 0; hour < 24; hour++) {
			int e;

			sim_run(&s, 3600.0, 0.0);
			e = s.g.disp - 15;
			if (e < 0)
				e = -e;
			if (e > worst)
				worst = e;
		}
	}
	check(worst <= 5, "(o) a -500 uA offset for 30 days at rest at 15 percent never puts the display more than 5 points out (worst %d)", worst);
	check(log_count("anchor at") >= 30, "(o) because the rest anchors kept correcting it (%d anchors)", log_count("anchor at"));

	/* On the shelf no anchor can, and the drift is the offset's 12 mAh a day. */
	log_clear();
	sim_new(&s, 0.40, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	s.c.adc_offset_ua = -500.0;
	s.c.adc_gain = 1.0;
	sim_probe(&s, 0, 1);
	for (day = 0; day < 30; day++)
		sim_run(&s, 86400.0, 0.0);
	check(40 - s.g.disp >= 20 && 40 - s.g.disp <= 30,
	      "(o) on the shelf at 40 percent the same month drifts the documented 20 to 30 points (%d), until a Full or a steep rest", 40 - s.g.disp);
	check_int(log_count("anchor at"), 0, "(o) with no anchor possible there");
}

/* (p) The harness's table agrees with the kernel's arithmetic. */
static void scenario_p(void)
{
	int v, worst = 0, at = 0;

	for (v = 3600000; v <= 4210000; v += 250) {
		int d = cell_ocv2cap_kernel(v) - cell_ocv2cap_float(v);

		if (d < 0)
			d = -d;
		if (d > worst) {
			worst = d;
			at = v;
		}
	}
	check(worst <= 1, "(p) the kernel's ocv2cap and the harness's float lookup agree to the point at every 250 uV (worst %d at %d)", worst, at);
	check_int(cell_ocv2cap_kernel(3845310), 55, "(p)3.845 V is 55 percent");
	check_int(cell_ocv2cap_kernel(3749035), 20, "(p) 3.749 V is 20 percent");
	check_int(cell_ocv2cap_kernel(3607301), 0, "(p) 3.607 V is 0");
	check_int(cell_ocv2cap_kernel(4200000), 100, "(p) 4.200 V is 100");
}

/* (q) Time to empty. */
static void scenario_q(void)
{
	struct sim s;
	double true_h;
	int want;

	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 150000.0, 0);
	sim_probe(&s, 0, 1);
	sim_set_charge_full(&s, 1400000);
	pin_at_full(&s);
	check_int(s.g.props.time_to_empty_s, -1, "(q) no estimate while Full");
	sim_plug(&s, 0);
	sim_run(&s, 600.0, 100000.0);
	true_h = s.c.soc * C_TRUE / 100000.0;
	want = (int)(true_h * 3600.0);
	check_near(s.g.props.time_to_empty_s, want, want / 20, "(q) ten minutes into a 100 mA discharge the estimate is within 5 percent of the truth");
	sim_run(&s, 3600.0, 3000.0);
	check_int(s.g.props.time_to_empty_s, -1, "(q) and none once the average is under 5 mA");
	sim_plug(&s, 1);
	sim_run(&s, 60.0, 100000.0);
	check_int(s.g.props.time_to_empty_s, -1, "(q) or while charging");
}

/* (r) The chip's VBAT alarm. */
static void scenario_r(void)
{
	struct sim s;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);

	log_clear();
	sim_new(&s, 0.02, 30000, 30000, 400000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 60.0, 20000.0);
	sim_run(&s, 10.0, 700000.0);
	check(s.g.vbat_low_pending, "(r) a 700 mA burst on an aged pack at 2 percent reaches the 3.392 V alarm, and the edge waits for a low-load tick");
	sim_run(&s, 10.0, 20000.0);
	check_int(log_count("vbat-low alarm confirmed"), 1, "(r) the alarm is confirmed on the next low-load tick");
	check_int(s.g.disp, 0, "(r) capacity reads 0");
	check_int(s.g.props.capacity_level, BD71828_GAUGE_LEVEL_CRITICAL, "(r) and the level is Critical");
	sim_run(&s, 60.0, 20000.0);
	check_int(s.g.disp, 0, "(r) still 0 a minute after the load released");
	sim_plug(&s, 1);
	sim_run(&s, 20.0, 20000.0);
	check_int(log_count("released by charging"), 1, "(r) and released only by charging");
	check(s.g.disp >= 1, "(r) after which the display reads the pack again (%d)", s.g.disp);

	log_clear();
	sim_new(&s, 0.20, 30000, 30000, 400000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 60.0, 20000.0);
	sim_run(&s, 10.0, 1000000.0);
	sim_run(&s, 10.0, 20000.0);
	check_int(log_count("vbat-low alarm dropped"), 1, "(r) the same alarm at a true 20 percent is dropped");
	check_near(s.g.disp, 20, 3, "(r) and the display stays at the pack");
	check(s.g.props.capacity_level != BD71828_GAUGE_LEVEL_CRITICAL, "(r) not Critical");
}

/* (s) The jump check. */
static void scenario_s(void)
{
	struct sim s;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 30.0, 100000.0);
	s.c.cc += 3000000u;
	sim_run(&s, 5.0, 100000.0);
	check_int(log_count("reason: moved"), 1, "(s) 3 M counts in one tick re-initialises");
	check(log_count("counts in 5 s") == 1, "(s) and the line carries the count and the seconds");

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 30.0, 100000.0);
	s.cc_before_sleep = s.c.cc;
	s.c.cc += 3000000u;
	s.t += 1200.0;
	s.resume_pending = 1;
	s.slept_ms = 1200000;
	sim_tick(&s, 0);
	check_int(log_count("reason: moved"), 0, "(s) the same 3 M over a 20-minute sleep is inside the allowance");
}

/* (t) The resume order: the drain snaps, the anchor slews. */
static void scenario_t(void)
{
	struct sim s;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);
	int counter_pct, after;

	log_clear();
	sim_new(&s, 0.63, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	s.c.cc -= (u32)(0.08 * c_full);
	sim_probe(&s, 0, 1);
	sim_run(&s, 30.0, 100000.0);
	counter_pct = s.g.disp;
	sim_sleep(&s, 4200.0, 5000.0);
	check_int(log_count("strong anchor at"), 1, "(t) a 70-minute sleep at 5 mA anchors at the resume");
	after = s.g.disp;
	check_near(after, counter_pct, 1, "(t) but the display snapped to the counter's truth, not the anchor's");
	sim_run(&s, 55.0, 100000.0);
	check_int(s.g.disp - after, 1, "(t) and the anchor's eight points climb in at the honest rate, one a minute");
}

/* (u) BATCAP_MON_LIMIT at probe. */
static void scenario_u(void)
{
	struct sim s;

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, 0x007E);
	sim_seed_counter(&s, counts_of_uah(30000, 1500000));
	sim_probe(&s, 0, 1);
	check(log_count("outside the pack's range, cleared") == 1, "(u) the BD71815's reset default 0x007E is out of range and cleared");
	check_int(s.c.batcap, 0, "(u) the chip reads 0 after");
	check_int(s.g.batcap_usable, 1, "(u) and the register stays usable");
	check_int(s.g.learn_state, BD71828_GAUGE_UNLEARNED, "(u) on the design figure");

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, 1715);
	sim_seed_counter(&s, 1715u << 16);
	sim_probe(&s, 0, 1);
	check(log_count("from the PMIC (provisional") == 1, "(u) stock's leftover 1715 units is taken as provisional");
	check_int(s.g.learn_state, BD71828_GAUGE_PROVISIONAL, "(u) in the state that a card restore may replace");
	check_int(sim_set_charge_full(&s, 1400000), 0, "(u) and the card's 1,400,000 replaces it");
	check_int(s.g.c_full >> 16, counts_of_uah(30000, 1400000) >> 16, "(u) in the chip's units");

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, 0);
	sim_seed_counter(&s, counts_of_uah(30000, 1500000));
	s.c.batcap_stuck = 1;
	sim_probe(&s, 0, 1);
	sim_set_charge_full(&s, 1400000);
	check(log_count("does not hold a write") == 1, "(u) a BATCAP write that does not read back marks the register unusable");
	check_int(s.g.batcap_usable, 0, "(u) in the flag");
	check_int(s.g.c_full >> 16, counts_of_uah(30000, 1400000) >> 16, "(u) while the figure itself is kept");

	log_clear();
	sim_new(&s, 0.50, 30000, 30000, 150000.0, 0);
	sim_seed_counter(&s, counts_of_uah(30000, 1500000));
	sim_probe(&s, 1, 1);
	check(log_count("reason: power-on reset") == 1, "(u) a power-on reset re-initialises from OCV_PWRON");
	check(log_count("from OCV_PWRON") == 1, "(u) naming the source");
	check_int(s.g.learn_state, BD71828_GAUGE_UNLEARNED, "(u) and forgets the figure");
}

/*
 * (v) The bench, 16 September 2026, 13:23 UTC. A pack whose resistance
 * rises towards 40 percent (the gauge's own R samples from the cable steps
 * read 82 to 300 mOhm that day), a 250 to 280 mA load, and a driver that
 * corrects the terminal voltage with the device tree's fixed 130 mOhm. The
 * counter was right at 41 percent, 636 mAh from the pin; the corrected
 * voltage was 40 mV short of the open-circuit one, the table read it as 20
 * percent, the ceiling engaged ("counter 406 and table 200 per mille") and
 * the display fell from 41 to 27 in 65 seconds, one point a tick.
 *
 * Here the pack is 130 mOhm at the top, 280 at 45 percent and below, the
 * counter is honest (a provisional charge_full equal to the pack) and the
 * driver assumes 130 mOhm throughout. A cable cycle at 47 percent gives the
 * gauge an R sample near 250 mOhm, which it logs and does not use. The
 * discharge at 270 mA then crosses 40 percent. A gauge that is right about
 * the pack engages no ceiling, keeps the display within a few points of the
 * pack, and never falls faster than the drain.
 */
static void scenario_v(void)
{
	struct sim s;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);
	int worst_under = 0, worst_fall = 0, first_ceiling_pct = -1;
	int r_best = 0, i, n = 0;
	int trace[4096];

	log_clear();
	sim_new(&s, 0.55, 30000, 30000, 130000.0, units);
	s.c.r_low_uohm = 280000.0;
	s.c.r_low_soc = 0.45;
	s.c.r_ramp_soc = 0.55;
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	check_int(s.g.learn_state, BD71828_GAUGE_PROVISIONAL,
		  "(v) the counter is honest: charge_full is the pack's own figure");

	/* Down to 47 percent at the load script's current. */
	while (s.c.soc > 0.47)
		sim_run(&s, 5.0, 270000.0);
	check_int(log_count("ceiling engaged"), 0,
		  "(v) no ceiling on the way down to 47 percent");

	/* The cable cycle the bench made at 60 percent, here at 47. */
	sim_plug(&s, 1);
	sim_run(&s, 30.0, 100000.0);
	sim_plug(&s, 0);
	sim_run(&s, 60.0, 100000.0);
	for (i = 0; i < s.g.r_count; i++)
		if (s.g.r_samples[i] > r_best)
			r_best = s.g.r_samples[i];
	check(log_count("R sample") >= 1, "(v) the cable steps yielded R samples");
	check(r_best >= 200000,
	      "(v) and the gauge's own sample says the pack is over 200 mOhm here (%d uOhm)", r_best);
	check(s.g.r_est_uohm >= 200000,
	      "(v) the estimate the IR correction uses followed the samples (%d uOhm)", s.g.r_est_uohm);
	check(log_count("R estimate") >= 1, "(v) and said so");

	/* The discharge through the 40 percent region under the load. */
	sim_reset_record(&s);
	while (s.c.soc > 0.36 && n < (int)(sizeof(trace) / sizeof(trace[0]))) {
		int true_pct;

		sim_run(&s, 5.0, 270000.0);
		true_pct = (int)floor(s.c.soc * 100.0 + 0.5);
		if (true_pct - s.g.disp > worst_under)
			worst_under = true_pct - s.g.disp;
		trace[n++] = s.g.disp;
		/* 13 ticks is 65 s, the bench's window. */
		if (n > 13 && trace[n - 14] - trace[n - 1] > worst_fall)
			worst_fall = trace[n - 14] - trace[n - 1];
		if (first_ceiling_pct < 0 && s.g.ceiling_latched)
			first_ceiling_pct = true_pct;
	}
	check_int(log_count("ceiling engaged"), 0,
		  "(v) no ceiling engages under a 270 mA load on a pack at 40 percent whose R is 280 mOhm (engaged at a true %d percent)",
		  first_ceiling_pct);
	check(worst_under <= 4,
	      "(v) the display never reads more than 4 points under the pack (read %d under)",
	      worst_under);
	check(worst_fall <= 2,
	      "(v) and never falls more than 2 points in 65 s at a steady load (fell %d)",
	      worst_fall);
	check(s.max_down <= 1, "(v) one point a tick at most, as before (%d)", s.max_down);
}

/*
 * (w) A pack whose resistance is 300 mOhm throughout, on the design seed
 * (the counter six percent over the counted pack), from a pin at Full to
 * the bottom at the load script's 270 mA, with the bench protocol's five
 * cable cycles a minute apart at 60 percent on the way. The cable steps
 * teach the resistance; no ceiling engages while the pack is above 20
 * percent; the display under the load never reads under the pack; and at
 * rest, where the table is the truth, the display reads within 3 points
 * of it at 5 and at 2, so powerd's warn and off land on the pack.
 */
static void scenario_w(void)
{
	struct sim s;
	int first_ceiling_pct = -1, worst_under = 0, worst_over = 0;
	int table, i, reinits;

	log_clear();
	sim_new(&s, 0.995, 30000, 30000, 300000.0, 0);
	s.c.cable = 1;
	s.c.status = CELL_CHARGING;
	sim_probe(&s, 0, 1);
	sim_run_until_full(&s, 100000.0);
	check_int(s.g.cc, K_FULL, "(w) a 300 mOhm pack pins at Full");
	/* The probe's own re-initialisation (the cell's default counter) is not the discharge's. */
	reinits = log_count("counter initialised");
	sim_plug(&s, 0);
	sim_run(&s, 60.0, 270000.0);
	check(s.g.r_est_uohm >= 200000,
	      "(w) the cable pull at Full moved the estimate towards the pack's 300 mOhm (%d uOhm)",
	      s.g.r_est_uohm);
	while (s.c.soc > 0.60)
		sim_run(&s, 5.0, 270000.0);
	for (i = 0; i < 5; i++) {
		sim_plug(&s, 1);
		sim_run(&s, 60.0, 100000.0);
		sim_plug(&s, 0);
		sim_run(&s, 60.0, 270000.0);
	}
	check_near(s.g.r_est_uohm, 300000, 30000,
		   "(w) five cable cycles at 60 percent put the estimate at the pack");
	check(log_count("R estimate") >= 1, "(w) and the moves were logged");
	check_int(log_count("ceiling engaged"), 0, "(w) no ceiling on the way down to 60 percent");

	sim_reset_record(&s);
	while (s.c.soc > 0.20) {
		int true_pct;

		sim_run(&s, 5.0, 270000.0);
		true_pct = (int)floor(s.c.soc * 100.0 + 0.5);
		if (first_ceiling_pct < 0 && s.g.ceiling_latched)
			first_ceiling_pct = true_pct;
		if (true_pct - s.g.disp > worst_under)
			worst_under = true_pct - s.g.disp;
	}
	check_int(log_count("ceiling engaged"), 0,
		  "(w) no ceiling engages above a true 20 percent at 270 mA (engaged at a true %d)",
		  first_ceiling_pct);
	check(worst_under <= 2, "(w) and the display never reads more than 2 under the pack down to 20 (read %d under)",
	      worst_under);
	check(s.max_down <= 1, "(w) one point a tick at most (%d)", s.max_down);

	/* Down to a true 5 percent under the load, then a rest of 15 minutes. */
	while (s.c.soc > 0.05) {
		int true_pct;

		sim_run(&s, 5.0, 270000.0);
		true_pct = (int)floor(s.c.soc * 100.0 + 0.5);
		if (true_pct - s.g.disp > worst_under)
			worst_under = true_pct - s.g.disp;
		if (s.g.disp - true_pct > worst_over)
			worst_over = s.g.disp - true_pct;
	}
	check(worst_under <= 2, "(w) under the load the display never reads more than 2 under the pack (read %d under)",
	      worst_under);
	check(worst_over <= 8, "(w) nor more than 8 over it, the design seed's error plus the allowance at 270 mA (read %d over)",
	      worst_over);
	check(s.g.disp >= 3, "(w) at a true 5 percent under 270 mA the display reads 3 or more (%d)", s.g.disp);
	sim_run(&s, 900.0, 5000.0);
	table = cell_ocv2cap_kernel((int)cell_ocv_of_soc(s.c.soc));
	check_near(s.g.disp, table, 3, "(w) after 15 minutes at rest near 5 percent the display is within 3 points of the table (table %d)",
		   table);
	check(log_count("floor engaged") == 0, "(w) no floor on the way");

	/* On to a true 2 percent, and the same rest. */
	while (s.c.soc > 0.02) {
		int true_pct;

		sim_run(&s, 5.0, 270000.0);
		true_pct = (int)floor(s.c.soc * 100.0 + 0.5);
		if (true_pct - s.g.disp > worst_under)
			worst_under = true_pct - s.g.disp;
	}
	check(worst_under <= 2, "(w) down to 2 the display never reads more than 2 under the pack (read %d under)",
	      worst_under);
	check(s.g.disp >= 1, "(w) at a true 2 percent under 270 mA the display reads 1 or more (%d)", s.g.disp);
	sim_run(&s, 900.0, 5000.0);
	table = cell_ocv2cap_kernel((int)cell_ocv_of_soc(s.c.soc));
	check_near(s.g.disp, table, 3, "(w) after 15 minutes at rest near 2 percent the display is within 3 points of the table (table %d)",
		   table);
	check(s.g.disp >= 1, "(w) and reads 1 or more, so powerd's off at 2 was not early (%d)", s.g.disp);
	check(log_count("empty at 0x") == 1, "(w) the empty anchor fired once on the way");
	check(log_count("charge_full learned") == 1, "(w) and the discharge learned");
	check_int(log_count("counter initialised"), reinits,
		  "(w) with no re-initialisation after the pin");
}

/*
 * (x) The resistance estimate is bounded. Twenty cable cycles a minute
 * apart on a 150 mOhm pack put it at the pack and never outside 60 to
 * 500 mOhm; then steps fed to the gauge directly that read as 900 mOhm and
 * as 20 mOhm are refused, and a run of eight at 480 moves the median
 * there and no further, so no sequence of samples can take the IR
 * correction outside the band.
 */
static void scenario_x(void)
{
	struct sim s;
	struct bd71828_gauge_in in;
	struct bd71828_gauge_out out;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);
	int i, lo = 1 << 30, hi = 0, count;

	log_clear();
	sim_new(&s, 0.60, 30000, 30000, 150000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 60.0, 100000.0);
	check_int(s.g.r_est_uohm, 130000, "(x) before any step the estimate is the device tree's 130 mOhm");
	for (i = 0; i < 20; i++) {
		sim_plug(&s, 1);
		sim_run(&s, 60.0, 100000.0);
		sim_plug(&s, 0);
		sim_run(&s, 60.0, 100000.0);
		if (s.g.r_est_uohm < lo)
			lo = s.g.r_est_uohm;
		if (s.g.r_est_uohm > hi)
			hi = s.g.r_est_uohm;
	}
	check_near(s.g.r_est_uohm, 150000, 20000, "(x) twenty cable cycles on a 150 mOhm pack put the estimate at the pack");
	check(lo >= 60000 && hi <= 500000, "(x) and it never left 60 to 500 mOhm (%d to %d)", lo, hi);
	check(log_count("R estimate") >= 1 && log_count("R estimate") <= 21,
	      "(x) the moves were logged, at most one a minute (%d lines)", log_count("R estimate"));
	check_int(s.g.r_count, BD71828_GAUGE_R_SAMPLES, "(x) the ring is full");

	/* A step the gauge reads as 900 mOhm, then one as 20 mOhm: refused. */
	count = s.g.r_count;
	memset(&in, 0, sizeof(in));
	in.cc = s.c.cc;
	in.temp_dc = 250;
	in.status = BD71828_GAUGE_DISCHARGING;
	in.elapsed_ms = 1000;
	in.fast_tick = 1;
	in.after_dcin_edge = 1;
	in.ibat_ua = s.g.last_ibat - 200000;
	in.ibat_avg_ua = in.ibat_ua;
	in.vbat_uv = s.g.last_vbat - 180000;
	bd71828_gauge_tick(&s.g, &in, &out);
	sim_apply(&s, &out);
	in.ibat_ua = s.g.last_ibat + 200000;
	in.ibat_avg_ua = in.ibat_ua;
	in.vbat_uv = s.g.last_vbat + 4000;
	bd71828_gauge_tick(&s.g, &in, &out);
	sim_apply(&s, &out);
	check_int(s.g.r_count, count, "(x) a step read as 900 mOhm and one as 20 mOhm add no sample");
	check_near(s.g.r_est_uohm, 150000, 20000, "(x) and leave the estimate at the pack");

	/* Eight at 480 mOhm: the median goes there and no further. */
	for (i = 0; i < 8; i++) {
		int step = (i & 1) ? 200000 : -200000;

		in.ibat_ua = s.g.last_ibat + step;
		in.ibat_avg_ua = in.ibat_ua;
		in.vbat_uv = s.g.last_vbat + (int)((s64)step * 480000 / 1000000);
		bd71828_gauge_tick(&s.g, &in, &out);
		sim_apply(&s, &out);
		check(s.g.r_est_uohm >= 60000 && s.g.r_est_uohm <= 500000,
		      "(x) after %d steps at 480 mOhm the estimate is inside the band (%d)", i + 1, s.g.r_est_uohm);
	}
	check_near(s.g.r_est_uohm, 480000, 1000, "(x) eight samples at 480 mOhm put the median there");
	check_int(s.g.r_count, BD71828_GAUGE_R_SAMPLES, "(x) and the ring is still eight deep");
}

/* A pack of a given capacity and resistance on the driver's own resistor. */
static void sim_new_pack(struct sim *s, double soc, double c_true_uah,
			 double r_true, u16 batcap_units)
{
	memset(s, 0, sizeof(*s));
	sim_cfg(s, 30000, 1500000, 130000);
	cell_init(&s->c, c_true_uah, r_true, 30000, soc);
	s->c.batcap = batcap_units;
}

/* Feed the gauge n steps of 200 mA that read as r_uohm, an instant apart. */
static void feed_r(struct sim *s, int n, int r_uohm)
{
	struct bd71828_gauge_in in;
	struct bd71828_gauge_out out;
	int i;

	for (i = 0; i < n; i++) {
		int step = (i & 1) ? 200000 : -200000;

		memset(&in, 0, sizeof(in));
		in.cc = s->c.cc;
		in.temp_dc = 250;
		in.status = BD71828_GAUGE_DISCHARGING;
		in.elapsed_ms = 1000;
		in.fast_tick = 1;
		in.after_dcin_edge = 1;
		in.ibat_ua = s->g.last_ibat + step;
		in.ibat_avg_ua = in.ibat_ua;
		in.vbat_uv = s->g.last_vbat + (int)((s64)step * r_uohm / 1000000);
		bd71828_gauge_tick(&s->g, &in, &out);
		sim_apply(s, &out);
		s->t += 1.0;
		s->last_tick_t = s->t;
	}
}

/*
 * An honest load step the gauge samples on its fast ticks: 200 mA more
 * for 2 s, then the load again. The sample is whatever the cell's real
 * resistance makes of it.
 */
static void honest_step(struct sim *s, double load_ua)
{
	s->fast_until = s->t + 3.0;
	sim_run(s, 2.0, load_ua + 200000.0);
	sim_run(s, 2.0, load_ua);
	s->fast_until = 0;
	sim_run(s, 5.0, load_ua);
}

struct death {
	int table_at_5;		/* the table's reading at rest when the display first read 5, -1 never */
	int table_at_2;
	int soc_pm_at_5;
	int soc_pm_at_2;
	int disp_before_death;	/* the display the tick before the alarm latched or the pack died */
	int ceiling_at;		/* true percent when the ceiling engaged, -1 never */
	int max_down;
	int died;
};

/* A steady load to the chip's 3.392 V alarm, or the pack's end. */
static void discharge_to_death(struct sim *s, double load_ua, struct death *d)
{
	int n = 0, prev;

	memset(d, 0, sizeof(*d));
	d->table_at_5 = d->table_at_2 = d->soc_pm_at_5 = d->soc_pm_at_2 = -1;
	d->disp_before_death = -1;
	d->ceiling_at = -1;
	sim_reset_record(s);
	while (n++ < 400000) {
		int true_pct;

		prev = s->g.disp;
		sim_run(s, 5.0, load_ua);
		true_pct = (int)floor(s->c.soc * 100.0 + 0.5);
		if (d->ceiling_at < 0 && s->g.ceiling_latched)
			d->ceiling_at = true_pct;
		if (d->table_at_5 < 0 && s->g.disp <= 5) {
			d->table_at_5 = cell_ocv2cap_kernel((int)cell_ocv_of_soc(s->c.soc));
			d->soc_pm_at_5 = (int)(s->c.soc * 1000.0 + 0.5);
		}
		if (d->table_at_2 < 0 && s->g.disp <= 2) {
			d->table_at_2 = cell_ocv2cap_kernel((int)cell_ocv_of_soc(s->c.soc));
			d->soc_pm_at_2 = (int)(s->c.soc * 1000.0 + 0.5);
		}
		if (s->g.vbat_low_latched || s->c.vbat_uv < 3300000.0 || s->c.soc < -0.05) {
			d->disp_before_death = prev;
			d->died = 1;
			break;
		}
	}
	d->max_down = s->max_down;
}

/*
 * (y) The review of 16 September: an over-seeded pack under a heavy load.
 * The design figure of 1,500 mAh on an aged pack of 900 to 1,070 mAh is a
 * learned figure 40 to 67 percent over, and it persists for four to eight
 * learn events. At 230 to 270 mA the ceiling engages at a true 14 to 16
 * percent with the counter 20 to 35 points over, and a display that may
 * only fall a point a minute against a pack losing half a point a minute
 * never closed the gap: 22 at a true 5 and 15 at 2 on the 1,000 mAh pack,
 * the chip's alarm before the warn. Now an engaged ceiling (its case
 * held 60 s at the high edge of the band) is followed at a point per 5 s,
 * so on every pack at every load the display reads 5 and 2 within 3
 * points of what the table says at rest, both before the alarm, and
 * still never falls more than a point a tick. The engage line says the
 * display follows.
 *
 * The second review's (8), the same assertions: the design seed on
 * 1,000 and 1,200 mAh packs whose eight honest step samples agree at
 * 300, 350 and 400 mOhm, at 150 to 270 mA. With the allowance's
 * distance term on both edges of the band a correct estimate of 350 on
 * such a pack widened the high edge by 220 mOhm, the ceiling engaged at
 * a true 8 with the counter at 39 (1,000 mAh at 270 mA) and the off at
 * 2 never came before the alarm in 16 of the 24 runs; signed, the high
 * edge keeps its 100 mOhm, the ceiling engages at a true 14 to 17 and
 * the warn and the off land on the table.
 */
static void scenario_y(void)
{
	static const double packs[] = { 900000.0, 1000000.0, 1070000.0 };
	static const double loads[] = { 200000.0, 230000.0, 270000.0 };
	static const double packs2[] = { 1000000.0, 1200000.0 };
	static const double rs2[] = { 300000.0, 350000.0, 400000.0 };
	static const double loads2[] = { 150000.0, 200000.0, 230000.0, 270000.0 };
	int ip, il, ir, k;

	for (ip = 0; ip < 3; ip++)
	for (il = 0; il < 3; il++) {
		struct sim s;
		struct death d;
		char label[64];

		snprintf(label, sizeof(label), "(y) %.0f mAh pack on the design seed at %.0f mA",
			 packs[ip] / 1000, loads[il] / 1000);
		log_clear();
		sim_new_pack(&s, 0.995, packs[ip], 150000.0, 0);
		s.c.cable = 1;
		s.c.status = CELL_CHARGING;
		sim_probe(&s, 0, 1);
		sim_run_until_full(&s, 100000.0);
		sim_plug(&s, 0);
		sim_run(&s, 60.0, loads[il]);
		discharge_to_death(&s, loads[il], &d);
		check(d.ceiling_at >= 8 && d.ceiling_at <= 20,
		      "%s: the ceiling engaged between a true 8 and 20 percent (%d)", label, d.ceiling_at);
		check(log_count("follows it at a point per 5 s") >= 1,
		      "%s: and the engage line says the display follows it", label);
		check(d.table_at_5 >= 0 && d.table_at_5 >= 2 && d.table_at_5 <= 8,
		      "%s: the display read 5 with the table at rest within 3 of it (table %d, true %d pm)",
		      label, d.table_at_5, d.soc_pm_at_5);
		check(d.table_at_2 >= 0 && d.table_at_2 <= 5,
		      "%s: and 2 with the table at rest within 3 of it (table %d, true %d pm)",
		      label, d.table_at_2, d.soc_pm_at_2);
		check(d.died && d.disp_before_death >= 0 && d.disp_before_death <= 2,
		      "%s: both before the alarm, which found the display at %d", label, d.disp_before_death);
		check(d.max_down <= 1, "%s: never more than a point a tick (%d)", label, d.max_down);
	}

	for (ir = 0; ir < 3; ir++)
	for (ip = 0; ip < 2; ip++)
	for (il = 0; il < 4; il++) {
		struct sim s;
		struct death d;
		char label[96];

		snprintf(label, sizeof(label), "(y) %.0f mAh pack at %.0f mOhm agreed on the design seed at %.0f mA",
			 packs2[ip] / 1000, rs2[ir] / 1000, loads2[il] / 1000);
		log_clear();
		sim_new_pack(&s, 0.995, packs2[ip], rs2[ir], 0);
		s.c.cable = 1;
		s.c.status = CELL_CHARGING;
		sim_probe(&s, 0, 1);
		sim_run_until_full(&s, 100000.0);
		sim_plug(&s, 0);
		sim_run(&s, 60.0, loads2[il]);
		for (k = 0; k < 8; k++)
			honest_step(&s, loads2[il]);
		check(s.g.r_count == BD71828_GAUGE_R_SAMPLES &&
		      s.g.r_est_uohm >= (int)(rs2[ir] * 0.9) && s.g.r_est_uohm <= (int)(rs2[ir] * 1.1),
		      "%s: eight honest samples agree and are believed (estimate %d)", label, s.g.r_est_uohm);
		check_int(bd71828_gauge_r_unc_edge(&s.g, true), BD71828_GAUGE_R_UNC_UOHM,
			  "%s: and the estimate above the board's figure leaves the high edge at 100 mOhm", label);
		discharge_to_death(&s, loads2[il], &d);
		check(d.ceiling_at >= 8 && d.ceiling_at <= 20,
		      "%s: the ceiling engaged between a true 8 and 20 percent (%d)", label, d.ceiling_at);
		check(log_count("follows it at a point per 5 s") >= 1,
		      "%s: and the engage line says the display follows it", label);
		check(d.table_at_5 >= 0 && d.table_at_5 >= 2 && d.table_at_5 <= 8,
		      "%s: the display read 5 with the table at rest within 3 of it (table %d, true %d pm)",
		      label, d.table_at_5, d.soc_pm_at_5);
		check(d.table_at_2 >= 0 && d.table_at_2 <= 5,
		      "%s: and 2 with the table at rest within 3 of it (table %d, true %d pm)",
		      label, d.table_at_2, d.soc_pm_at_2);
		check(d.died && d.disp_before_death >= 0 && d.disp_before_death <= 2,
		      "%s: both before the alarm, which found the display at %d", label, d.disp_before_death);
		check(d.max_down <= 1, "%s: never more than a point a tick (%d)", label, d.max_down);
	}
}

/*
 * (z) The review's other reproduction: an honest counter on a 130 mOhm
 * pack, eight step samples fed at 350 mOhm (V and I read an instant
 * apart across a step do this on the device), a 270 mA discharge. The
 * old allowance of 100 mOhm left the corrected voltage 60 mV high, the
 * floor fired at a true 5 percent, re-initialised the counter at 17 and
 * forgot the learned figure. Now the allowance is at least the
 * estimate's distance from the device tree's figure, so the band's low
 * edge sits on the truth and the floor has nothing to say; the counter
 * carries the display to 5 and 2 on the pack. And the bound: fewer than
 * eight agreeing samples cannot take the estimate further than a factor
 * of two from the device tree's figure, and that is said.
 */
static void scenario_z(void)
{
	struct sim s;
	struct death d;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);
	int i, n;

	log_clear();
	sim_new(&s, 0.30, 30000, 30000, 130000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 60.0, 270000.0);
	feed_r(&s, 8, 350000);
	check_int(s.g.r_est_uohm, 350000, "(z) eight agreeing samples at 350 mOhm are believed");
	check_int(bd71828_gauge_r_unc(&s.g), 220000,
		  "(z) and the allowance is their distance from the device tree's 130");
	sim_run(&s, 60.0, 270000.0);
	discharge_to_death(&s, 270000.0, &d);
	check_int(log_count("floor engaged"), 0, "(z) no floor fires on the honest counter at 270 mA");
	check_int(log_count("counter initialised"), 0, "(z) and nothing re-initialises it");
	check_int(s.g.learn_state, BD71828_GAUGE_PROVISIONAL, "(z) the figure is kept");
	check(d.table_at_5 >= 2 && d.table_at_5 <= 8,
	      "(z) the display read 5 with the table within 3 of it (table %d)", d.table_at_5);
	check(d.table_at_2 >= 0 && d.table_at_2 <= 5,
	      "(z) and 2 with the table within 3 of it (table %d)", d.table_at_2);
	check(d.died && d.disp_before_death <= 2, "(z) before the alarm (%d)", d.disp_before_death);

	/* The same eight at 480, the harness's old (x) case, under 295 mA. */
	log_clear();
	sim_new(&s, 0.30, 30000, 30000, 130000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 60.0, 295000.0);
	feed_r(&s, 8, 480000);
	sim_run(&s, 60.0, 295000.0);
	discharge_to_death(&s, 295000.0, &d);
	check_int(log_count("floor engaged"), 0, "(z) eight at 480 mOhm under 295 mA fire no floor either");
	check_int(log_count("counter initialised"), 0, "(z) and re-initialise nothing");

	/* The bound: three samples at 400 on a 130 mOhm device tree figure. */
	log_clear();
	sim_new(&s, 0.60, 30000, 30000, 130000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 60.0, 100000.0);
	feed_r(&s, 3, 400000);
	check_int(s.g.r_est_uohm, 260000, "(z) three samples at 400 mOhm take the estimate to twice the device tree's figure and no further");
	check(log_count("held within a factor of 2") >= 1, "(z) and the bound is said");
	check_int(bd71828_gauge_r_unc(&s.g), 130000, "(z) the allowance is the 130 mOhm the bound let through");
	n = log_count("R estimate");
	sim_run(&s, 60.0, 100000.0);	/* the estimate line is said once a minute */
	feed_r(&s, 5, 400000);
	check_int(s.g.r_count, BD71828_GAUGE_R_SAMPLES, "(z) five more fill the ring");
	check_int(s.g.r_est_uohm, 400000, "(z) and eight within 20 percent of each other are believed");
	check(log_count("R estimate") > n, "(z) which is said too");
	/* Eight that do not agree: 300 and 400 alternating stay bounded. */
	for (i = 0; i < 8; i++)
		feed_r(&s, 1, (i & 1) ? 300000 : 400000);
	check_int(s.g.r_est_uohm, 260000, "(z) eight alternating 300 and 400 (a third apart) are held at 260");
	check_int(bd71828_gauge_r_unc(&s.g), 130000, "(z) with the allowance at the distance from 130, over half the spread of 50");
	(void)n;
}

/*
 * (aa) The second review's (6c): the guards' holds count ticks of the
 * poll, never a sleep. An honest counter on a 280 mOhm pack the gauge
 * takes for 130 (no samples yet), a 30-minute sleep at 13 mA from a true
 * 17, the resume tick under a 280 mA wake current. The under-estimate at
 * that current puts the table's high reading 3 to 4 points under the
 * counter, and the hold, which counted the 1,800 s of sleep as elapsed
 * time, engaged the ceiling on that one tick and took the display 18 to
 * 13 in a minute against a pack at 17. Now the resume tick resets both
 * holds and counts for nothing itself: no guard engages on the resume
 * tick nor in the 59 s of ticks after it, and the display stays within
 * 2 of the pack.
 */
static void scenario_aa(void)
{
	struct sim s;
	u32 c_full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(c_full >> 16);
	int true_pct, i, engaged = 0;

	log_clear();
	sim_new(&s, 0.175, 30000, 30000, 280000.0, units);
	sim_seed_counter(&s, (u32)units << 16);
	sim_probe(&s, 0, 1);
	sim_run(&s, 30.0, 100000.0);
	sim_sleep_wake(&s, 1800.0, 13000.0, 280000.0);
	true_pct = (int)floor(s.c.soc * 100.0 + 0.5);
	check_int(log_count("resumed after 1800 s"), 1, "(aa) the resume line is said");
	check(!s.g.ceiling_latched && !s.g.floor_latched,
	      "(aa) no guard engages on the resume tick under 280 mA");
	check_int(log_count("engaged"), 0, "(aa) and no engage line is said on it");
	check_int(s.g.ceiling_hold_s + s.g.floor_hold_s, 0,
		  "(aa) the holds counted nothing of the 1,800 s of sleep");
	check_near(s.g.disp, true_pct, 2,
		   "(aa) the display is within 2 of the pack at the wake (%d, true %d)", s.g.disp, true_pct);
	for (i = 1; i <= 11 && !engaged; i++) {
		sim_run(&s, 5.0, 280000.0);
		engaged = s.g.ceiling_latched || s.g.floor_latched;
	}
	check(!engaged, "(aa) nor within the 59 s of ticks after it (%d s)", (i - 1) * 5);
	check_int(log_count("engaged"), 0, "(aa) with no engage line in that minute");
	check_near(s.g.disp, true_pct, 2,
		   "(aa) and the display is still within 2 of the pack (%d, true %d)", s.g.disp, true_pct);
	sim_run(&s, 5.0, 280000.0);
	printf("# (aa) 60 s of ticks after the wake under 280 mA: display %d, counter %d per mille, ceiling %d, true %d\n",
	       s.g.disp, s.g.truth_pm, s.g.ceiling_latched, true_pct);
}

/*
 * (ab) The mirror: a fair over-seeded counter (the design figure on the
 * chip, the counter at 32 with the 1,400 mAh pack at 18), a 30-minute
 * sleep at 13 mA and the wake at rest. The resume snap still puts the
 * display on the counted drain at once (6 mAh of the 1,500 figure, under
 * a point, so 32 stays 32; the weak anchor's move lands on the ticks
 * after), and the ceiling, whose case holds at rest, engages not on the
 * resume tick but once the ticks after the wake complete the 60 s hold,
 * the 30 s built before the sleep carried through it; from there the
 * display follows it at a point per 5 s.
 */
static void scenario_ab(void)
{
	struct sim s;
	int disp0, i, table, engaged = 0;

	log_clear();
	sim_new_pack(&s, 0.18, 1400000.0, 150000.0, 0);
	s.c.cc = (u32)(K_FULL - (u32)(0.68 * counts_of_uah(30000, 1500000.0)));
	sim_probe(&s, 0, 1);
	sim_run(&s, 30.0, 100000.0);
	disp0 = s.g.disp;
	check_near(disp0, 32, 1, "(ab) the over-seeded counter reads 32 before the sleep (%d)", disp0);
	sim_sleep_wake(&s, 1800.0, 13000.0, 13000.0);
	check(!s.g.ceiling_latched, "(ab) the ceiling does not engage on the resume tick at rest");
	check_int(log_count("ceiling engaged"), 0, "(ab) and no engage line is said on it");
	check_int(log_count("resumed after 1800 s, counter moved -6"), 1,
		  "(ab) the resume line counts the sleep's 6 mAh drain");
	check_int(s.g.disp, disp0,
		  "(ab) and the resume snap puts the display on the counted drain, under a point of the 1,500 mAh figure (%d from %d)",
		  s.g.disp, disp0);
	for (i = 1; i <= 12 && !engaged; i++) {
		sim_run(&s, 5.0, 20000.0);
		engaged = s.g.ceiling_latched;
	}
	check(engaged, "(ab) the ceiling engages within 60 s of ticks after the wake (%d s)", (i - 1) * 5);
	check(engaged && (i - 1) * 5 >= 25 && (i - 1) * 5 <= 35,
	      "(ab) once the ticks after the wake complete the hold carried from before the sleep (%d s)", (i - 1) * 5);
	check_int(log_count("follows it at a point per 5 s"), 1,
		  "(ab) and the engage line says the display follows it");
	sim_reset_record(&s);
	sim_run(&s, 300.0, 20000.0);
	table = cell_ocv2cap_kernel((int)cell_ocv_of_soc(s.c.soc));
	check_near(s.g.disp, table, 3,
		   "(ab) five minutes on, the display is within 3 of the table (%d, table %d)", s.g.disp, table);
	check(s.max_down <= 1, "(ab) never more than a point a tick (%d)", s.max_down);
}

/*
 * (ac) The third review's short sleeps: the design figure over a 1,000
 * mAh pack, pinned at Full and run down at 350 mA (no refresh tick) to a
 * true 12 with the counter at 41, then a minute asleep at 13 mA and 55 s
 * awake at 150 mA, over and over, to the bottom. A hold reset at every
 * wake never reached 60 s: no ceiling ever engaged and the display read
 * 33 at a true 5 and 31 at 2. The hold carries through a sleep whose
 * wake still holds the case, so the ceiling engages in the first cycles
 * and the warn and the off land near the table.
 */
static void scenario_ac(void)
{
	struct sim s;
	int cycle, engaged_at = 0, disp_at_5 = -1, disp_at_2 = -1, disp0;

	log_clear();
	sim_new_pack(&s, 0.995, 1000000.0, 150000.0, 0);
	s.c.cable = 1;
	s.c.status = CELL_CHARGING;
	sim_probe(&s, 0, 1);
	sim_run_until_full(&s, 100000.0);
	sim_plug(&s, 0);
	while (s.c.soc > 0.12)
		sim_run(&s, 60.0, 350000.0);
	disp0 = s.g.disp;
	check_near(disp0, 41, 3, "(ac) the over-seeded counter reads about 41 with the pack at 12 (%d)", disp0);
	check_int(log_count("ceiling engaged"), 0, "(ac) and nothing has engaged under 350 mA");
	for (cycle = 1; cycle <= 400 && s.c.soc > 0.015; cycle++) {
		double soc_before = s.c.soc;

		sim_sleep_wake(&s, 60.0, 13000.0, 150000.0);
		sim_run(&s, 55.0, 150000.0);
		if (!engaged_at && s.g.ceiling_latched)
			engaged_at = cycle;
		if (disp_at_5 < 0 && soc_before > 0.05 && s.c.soc <= 0.05)
			disp_at_5 = s.g.disp;
		if (disp_at_2 < 0 && soc_before > 0.02 && s.c.soc <= 0.02)
			disp_at_2 = s.g.disp;
	}
	check(engaged_at > 0 && engaged_at <= 3,
	      "(ac) the ceiling engages within the first three sleep cycles (cycle %d)", engaged_at);
	check(log_count("follows it at a point per 5 s") >= 1,
	      "(ac) and the engage line says the display follows it");
	check_near(disp_at_5, 5, 3, "(ac) within 3 points of 5 when the pack crosses 5 (%d)", disp_at_5);
	check_near(disp_at_2, 2, 3, "(ac) within 3 points of 2 when the pack crosses 2 (%d)", disp_at_2);
}

/* A rested sleep does not make a loaded wake voltage an open-circuit one. */
static void scenario_ad(void)
{
	struct sim s;
	u32 full = counts_of_uah(30000, C_TRUE);
	u16 units = (u16)(full >> 16);
	int i;

	for (i = 0; i < 2; i++) {
		log_clear();
		sim_new(&s, 0.175, 30000, 30000, 280000.0, units);
		sim_seed_counter(&s, (u32)units << 16);
		sim_probe(&s, 0, 1);
		sim_run(&s, 30.0, 100000.0);
		sim_sleep_wake(&s, i ? 4200.0 : 1800.0, 13000.0, 280000.0);
		check_int(log_count("anchor at"), 0,
			  "(ad) %s rest anchor does not use the loaded wake voltage",
			  i ? "strong" : "weak");
		check_int(s.g.anchor_since_pin, 0,
			  "(ad) the loaded wake leaves the counted charge unadjusted");
	}
}

/* Bounded recovery of a negative retained estimate. The 20-21 Sep charge
 * log validates normal charging, not this boot-only branch: keep its
 * boundaries independently covered rather than fitting the capacity table. */
static void scenario_ae(void)
{
	struct sim s;
	struct bd71828_gauge_probe_in in;
	struct bd71828_gauge_out out;
	u16 units = (u16)(counts_of_uah(30000, 1470446) >> 16);
	u32 full = (u32)units << 16;
	int variant;
	for (variant = 0; variant < 10; variant++) {
		sim_new(&s, 0.02, 30000, 30000, 130000, units);
		memset(&in, 0, sizeof(in));
		in.cc = K_FULL - full - counts_of_uah(30000, 41000);
		in.batcap_units = units;
		in.batcap_read_ok = 1;
		in.vbat_uv = 3650000;
		in.ibat_ua = variant == 2 ? -100000 : 200000;
		in.temp_dc = 250;
		in.dcin = variant != 1;
		if (variant == 3) in.cc = K_FULL - full + counts_of_uah(30000, 20000);
		if (variant == 4) in.ibat_ua = 5000;
		if (variant == 5) in.cc = K_FULL - full - full / 10 - 1;
		if (variant == 6) in.vbat_uv = 3850000;
		if (variant == 7) in.full_snap = 1; /* even an unusable snapshot excludes it */
		if (variant == 8) in.cc = K_FULL - full - full / 10;
		if (variant == 9) in.cc = K_FULL - full - 1;
		bd71828_gauge_probe(&s.g, &in, &out);
		check_int(s.g.c_full, full, "(ae) learned capacity survives variant %d", variant);
		if (!variant || variant == 8 || variant == 9) {
			check(out.actions & BD71828_GAUGE_ACT_WRITE_CC, "(ae) charging boot removes the negative estimate");
			check(s.g.cc >= K_FULL - full && s.g.cc < K_FULL - full + 65536,
			      "(ae) corrected estimate is empty within one write quantum");
			check(s.g.anchor_since_pin, "(ae) adjustment cannot masquerade as an unadjusted learning cycle");
		} else {
			check(!(out.actions & BD71828_GAUGE_ACT_WRITE_CC),
			      "(ae) no adjustment outside the bounded charging-empty case, variant %d", variant);
		}
	}
}

int main(void)
{
	scenario_ae();
	scenario_k();
	scenario_p();
	scenario_l();
	scenario_a_and_b();
	scenario_a_seeds();
	scenario_cycles_converge();
	scenario_c();
	scenario_d();
	scenario_e();
	scenario_f();
	scenario_g();
	scenario_h();
	scenario_i();
	scenario_j();
	scenario_m();
	scenario_o();
	scenario_q();
	scenario_r();
	scenario_s();
	scenario_t();
	scenario_u();
	scenario_v();
	scenario_w();
	scenario_x();
	scenario_y();
	scenario_z();
	scenario_aa();
	scenario_ab();
	scenario_ac();
	scenario_ad();

	/* (n) Wrap safety, over every write every scenario made. */
	check(writes_seen > 50, "(n) the scenarios wrote the counter %d times", writes_seen);
	check_int(window_violations, 0, "(n) and never outside the window");
	check_int(lowbit_violations, 0, "(n) nor with a non-zero low 16 bits");

	printf("# %d assertions, %d failed\n", tests_run, tests_failed);
	return tests_failed ? 1 : 0;
}
