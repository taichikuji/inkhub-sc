/*
 * Unit tests for the libra2-orientd core, built and run on the BUILD HOST.
 *
 * No device, no accelerometer, no /dev/uinput: the classifier is fed gravity
 * vectors and its decisions are asserted, and the I/O layer is pointed at a
 * hand-built /sys/bus/iio and /proc tree in a temporary directory. That is the
 * whole point of orientd_core.c having no I/O in it.
 *
 * WHERE THE SIX VECTORS COME FROM, and this matters because it is the one
 * thing here that is not arithmetic. They are not a bench recording. The dev
 * unit has the sensor on the bus but no driver bound to it yet (round 8a owns
 * the device tree), so there was nothing to read this round, and reading raw
 * registers over i2c needs the owner's say-so. They are therefore DERIVED, in
 * the only way that can be checked: the KX122 datasheet says the part reports
 * +1g on whichever axis points up, and the vendor driver's bPCB=101 tilt table
 * (vendor kx122.c:668-758, transcribed in docs/orientation-survey.md 1.4) says
 * which chip axis is up in each of the six positions. So each vector below is
 * "gravity along that chip axis, plus a tenth of a g of hand-shake on the
 * other two", and what is really being asserted is that the mount matrix and
 * the classifier between them turn the chip's own definition of each position
 * into the launcher's word for it.
 *
 * The six-position probe on glass is still the acceptance
 * (docs/orientation-survey.md section 5.2, "libra2-orientd --probe"). These
 * tests prove the maths; the device proves the mounting.
 *
 * Output is one "ok NAME" or "not ok NAME" line per assertion, which
 * tests/61-orientd-core.sh turns into the suite's own pass and fail lines so a
 * failure names itself.
 */

#include <errno.h>
#include <math.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#include "orientd_core.h"
#include "orientd_sysfs.h"

static int tests_run;
static int tests_failed;

#if defined(__GNUC__)
__attribute__((format(printf, 2, 3)))
#endif
static void check(int ok, const char *fmt, ...)
{
	char name[256];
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

static void check_near(double got, double want, double tol, const char *what)
{
	int ok = fabs(got - want) <= tol;

	tests_run++;
	if (ok) {
		printf("ok %s\n", what);
	} else {
		tests_failed++;
		printf("not ok %s (expected %.4f +/- %.4f, got %.4f)\n", what, want, tol,
		       got);
	}
}

static void check_str(const char *got, const char *want, const char *what)
{
	int same;

	if (got == NULL || want == NULL)
		same = (got == want);
	else
		same = (strcmp(got, want) == 0);

	tests_run++;
	if (same) {
		printf("ok %s\n", what);
	} else {
		tests_failed++;
		printf("not ok %s (expected \"%s\", got \"%s\")\n", what,
		       want ? want : "(null)", got ? got : "(null)");
	}
}

static void check_int(long long got, long long want, const char *what)
{
	tests_run++;
	if (got == want) {
		printf("ok %s\n", what);
	} else {
		tests_failed++;
		printf("not ok %s (expected %lld, got %lld)\n", what, want, got);
	}
}

/* THE MOUNT MATRIX THIS DEVICE'S DEVICE TREE CARRIES, and every test that
 * turns a chip vector into a device one goes through it rather than through a
 * shortcut. docs/plans/round-8d-dts-node.dts.snippet is the source. */
static const char *const DEVICE_MATRIX = "0, -1, 0; -1, 0, 0; 0, 0, -1\n";

static void device_matrix(struct od_matrix *mx)
{
	if (od_matrix_parse(DEVICE_MATRIX, mx) != 0) {
		fprintf(stderr, "test_core: the device matrix would not parse\n");
		exit(2);
	}
}

/* ------------------------------------------------------------------------ */

static void test_matrix(void)
{
	struct od_matrix mx;
	double id_in[3] = { 1.0, 2.0, 3.0 }, out[3];

	check(od_matrix_parse(DEVICE_MATRIX, &mx) == 0,
	      "the sysfs mount matrix form parses");
	check_near(mx.m[0], 0.0, 1e-9, "row 1 is 0");
	check_near(mx.m[1], -1.0, 1e-9, "row 1 is -1");
	check_near(mx.m[2], 0.0, 1e-9, "row 1 is 0 again");
	check_near(mx.m[3], -1.0, 1e-9, "row 2 starts -1");
	check_near(mx.m[8], -1.0, 1e-9, "row 3 ends -1");

	/* The determinant is +1: a proper rotation, not a reflection. This is
	 * the one check a single sign error cannot survive, and it is why the
	 * survey states it. */
	{
		const double *m = mx.m;
		double det = m[0] * (m[4] * m[8] - m[5] * m[7]) -
			     m[1] * (m[3] * m[8] - m[5] * m[6]) +
			     m[2] * (m[3] * m[7] - m[4] * m[6]);

		check_near(det, 1.0, 1e-9,
			   "the determinant is +1, so it is a rotation and not a reflection");
	}

	/* Separators are taken loosely, because the kernel's own printf shape
	 * is the kernel's business and the nine numbers are the contract. */
	check(od_matrix_parse("0 -1 0 -1 0 0 0 0 -1", &mx) == 0,
	      "spaces alone separate just as well as the kernel's commas");
	check(od_matrix_parse("1,0,0;0,1,0;0,0,1\n", &mx) == 0,
	      "and so do commas with no spaces");
	check(od_matrix_parse("0.9848, -0.1736, 0; 0.1736, 0.9848, 0; 0, 0, 1", &mx) == 0,
	      "a matrix of real numbers rather than integers parses");
	check_near(mx.m[0], 0.9848, 1e-9, "and keeps its decimals");

	/* REFUSED, not half applied. Eight numbers and a typo is not eight
	 * ninths of a matrix, and an identity fallback here would put the
	 * device the wrong way up in two of the four orientations. */
	check(od_matrix_parse("0, -1, 0; -1, 0, 0; 0, 0", &mx) != 0,
	      "eight numbers is refused");
	check(od_matrix_parse("0, -1, 0; -1, 0, 0; 0, 0, -1, 1", &mx) != 0,
	      "ten numbers is refused");
	check(od_matrix_parse("", &mx) != 0, "an empty string is refused");
	check(od_matrix_parse(NULL, &mx) != 0, "and so is nothing at all");

	od_matrix_identity(&mx);
	od_matrix_apply(&mx, id_in, out);
	check_near(out[0], 1.0, 1e-9, "the identity leaves x alone");
	check_near(out[1], 2.0, 1e-9, "and y");
	check_near(out[2], 3.0, 1e-9, "and z");

	device_matrix(&mx);
	od_matrix_apply(&mx, id_in, out);
	/* device x = -chip y, device y = -chip x, device z = -chip z. */
	check_near(out[0], -2.0, 1e-9, "the device matrix makes device x the negated chip y");
	check_near(out[1], -1.0, 1e-9, "and device y the negated chip x");
	check_near(out[2], -3.0, 1e-9, "and device z the negated chip z");
}

/* ------------------------------------------------------------------------ */

struct position {
	const char *what;
	double chip[3];
	enum od_orientation orientation;
	enum od_face face;
	/* Which device axis should carry gravity, and its sign. */
	int axis;
	double sign;
};

/*
 * The six positions, in the CHIP's frame, from the vendor's bPCB=101 tilt
 * table. See the note at the top of this file for how they were derived and
 * what they do and do not prove.
 */
static const struct position POSITIONS[6] = {
	/* LE: chip -X points up. Vendor MSC_RAW 0x18 PORTRAIT_UP. */
	{ "portrait, page keys right", { -9.79, 0.15, -0.22 },
	  OD_ORIENT_PORTRAIT_RIGHT, OD_FACE_NONE, 1, +1.0 },
	/* RI: chip +X up. Vendor 0x17 PORTRAIT_DOWN. */
	{ "portrait, page keys left", { 9.78, -0.10, 0.18 },
	  OD_ORIENT_PORTRAIT_LEFT, OD_FACE_NONE, 1, -1.0 },
	/* UP: chip +Y up. Vendor 0x19 LANDSCAPE_RIGHT, KOReader CLOCKWISE. */
	{ "landscape, page keys at the bottom", { 0.09, 9.80, -0.15 },
	  OD_ORIENT_LANDSCAPE_BUTTONS_DOWN, OD_FACE_NONE, 0, -1.0 },
	/* DO: chip -Y up. Vendor 0x1a LANDSCAPE_LEFT, KOReader COUNTER_CLOCKWISE. */
	{ "landscape, page keys at the top", { -0.12, -9.77, 0.20 },
	  OD_ORIENT_LANDSCAPE_BUTTONS_UP, OD_FACE_NONE, 0, +1.0 },
	/* FD: chip -Z up, glass upwards. Vendor 0x1c FRONT, "Face up". */
	{ "lying face up on a table", { 0.10, -0.08, -9.81 },
	  OD_ORIENT_NONE, OD_FACE_UP, 2, +1.0 },
	/* FU: chip +Z up, glass to the table. Vendor 0x1b BACK, "Face down". */
	{ "lying face down on a table", { -0.05, 0.11, 9.79 },
	  OD_ORIENT_NONE, OD_FACE_DOWN, 2, -1.0 }
};

/* Feed the same vector n times, which is what a device held still does. */
static struct od_decision hold(struct od_core *core, const double g[3], int n)
{
	struct od_decision dec;
	int i;

	memset(&dec, 0, sizeof(dec));
	for (i = 0; i < n; i++)
		od_core_feed(core, g, &dec);
	return dec;
}

static void test_six_positions(void)
{
	struct od_matrix mx;
	struct od_config cfg;
	size_t i;

	device_matrix(&mx);
	od_config_defaults(&cfg);

	for (i = 0; i < 6; i++) {
		const struct position *p = &POSITIONS[i];
		struct od_core core;
		struct od_decision dec;
		double dev[3];
		char what[160];
		int a;

		od_matrix_apply(&mx, p->chip, dev);

		/* First: the survey's own acceptance, which is that after the
		 * matrix the expected axis carries about 9.8 and the other two
		 * are near zero. A wrong sign or a swapped pair fails here
		 * before any classification happens. */
		snprintf(what, sizeof(what),
			 "%s: gravity lands on device %c at %+.0f", p->what,
			 "xyz"[p->axis], p->sign * 9.8);
		check_near(dev[p->axis], p->sign * 9.8, 0.3, what);
		for (a = 0; a < 3; a++) {
			if (a == p->axis)
				continue;
			snprintf(what, sizeof(what), "%s: device %c is near zero",
				 p->what, "xyz"[a]);
			check_near(dev[a], 0.0, 0.3, what);
		}
		snprintf(what, sizeof(what), "%s: the magnitude is one g", p->what);
		check_near(sqrt(dev[0] * dev[0] + dev[1] * dev[1] + dev[2] * dev[2]),
			   9.81, 0.98, what);

		/* Then the classification, from a fresh core held still. */
		od_core_init(&core, &cfg);
		dec = hold(&core, dev, cfg.hold_samples);

		snprintf(what, sizeof(what), "%s: classified", p->what);
		check_str(od_orientation_token(dec.orientation),
			  od_orientation_token(p->orientation), what);

		snprintf(what, sizeof(what), "%s: the face is right too", p->what);
		check_int(dec.face, p->face, what);

		if (p->orientation != OD_ORIENT_NONE) {
			snprintf(what, sizeof(what), "%s: and it emits the vendor's own code",
				 p->what);
			check(od_orientation_code(dec.orientation) != 0, "%s", what);
		}
	}
}

static void test_codes(void)
{
	/* The six numbers, against the vendor kernel's uapi. If any of these
	 * ever changes, KOReader stops understanding this device and nothing
	 * else in the tree would notice. */
	check_int(od_orientation_code(OD_ORIENT_PORTRAIT_RIGHT), 0x18,
		  "page keys right is MSC_RAW 0x18, PORTRAIT_UP");
	check_int(od_orientation_code(OD_ORIENT_PORTRAIT_LEFT), 0x17,
		  "page keys left is 0x17, PORTRAIT_DOWN");
	check_int(od_orientation_code(OD_ORIENT_LANDSCAPE_BUTTONS_DOWN), 0x19,
		  "keys at the bottom is 0x19, LANDSCAPE_RIGHT");
	check_int(od_orientation_code(OD_ORIENT_LANDSCAPE_BUTTONS_UP), 0x1a,
		  "keys at the top is 0x1a, LANDSCAPE_LEFT");
	check_int(od_face_code(OD_FACE_UP), 0x1c, "face up is 0x1c, FRONT");
	check_int(od_face_code(OD_FACE_DOWN), 0x1b, "face down is 0x1b, BACK");
	check_int(od_orientation_code(OD_ORIENT_NONE), 0,
		  "and nothing decided emits nothing");

	/* The tokens are the file's whole vocabulary, and they round trip. */
	check_str(od_orientation_token(OD_ORIENT_NONE), NULL,
		  "there is no word for \"not decided yet\": absence is how that is said");
	check_int(od_orientation_from_token("portrait-right"), OD_ORIENT_PORTRAIT_RIGHT,
		  "portrait-right reads back");
	check_int(od_orientation_from_token("landscape-buttons-up"),
		  OD_ORIENT_LANDSCAPE_BUTTONS_UP, "landscape-buttons-up reads back");
	check_int(od_orientation_from_token("sideways"), OD_ORIENT_NONE,
		  "a word that is not one of the four reads back as nothing");
	check_int(od_orientation_from_token(""), OD_ORIENT_NONE,
		  "and so does an empty line");
}

/* ------------------------------------------------------------------------ */

/* A unit gravity vector at an angle from flat, in the device's own frame, in
 * the plane between two orientations chosen by the direction (dx, dy). */
static void tilted(double out[3], double deg, double dx, double dy)
{
	double s = sin(deg * M_PI / 180.0);
	double c = cos(deg * M_PI / 180.0);
	double n = sqrt(dx * dx + dy * dy);

	out[0] = 9.81 * s * dx / n;
	out[1] = 9.81 * s * dy / n;
	out[2] = 9.81 * c;
}

static void test_dead_band(void)
{
	struct od_config cfg;
	struct od_core core;
	struct od_decision dec;
	double g[3];

	od_config_defaults(&cfg);
	check_near(cfg.dead_band_deg, 32.0, 1e-9,
		   "the dead band is the vendor's own 32 degrees, not the part's 22");
	check_near(cfg.hysteresis_deg, 15.0, 1e-9,
		   "the hysteresis is the chip's default 15 degrees");
	check_int(cfg.hold_samples, 3, "and a turn is held for three samples, 750 ms at 4 Hz");

	/* Flat on a table, held for a long time. NOTHING is ever decided: this
	 * is the whole "a reader lying down does not flip the page" rule. */
	od_core_init(&core, &cfg);
	tilted(g, 0.0, 0.0, 1.0);
	dec = hold(&core, g, 40);
	check_int(dec.orientation, OD_ORIENT_NONE,
		  "dead flat, for ten seconds: no orientation is ever asserted");
	check_int(dec.face, OD_FACE_UP, "but it does know it is lying face up");

	/* Just inside the band. Still nothing. */
	od_core_init(&core, &cfg);
	tilted(g, 31.0, 0.0, 1.0);
	dec = hold(&core, g, 40);
	check_int(dec.orientation, OD_ORIENT_NONE,
		  "31 degrees from flat is still inside the band");

	/* Just outside it. Now it decides. */
	od_core_init(&core, &cfg);
	tilted(g, 33.0, 0.0, 1.0);
	dec = hold(&core, g, 40);
	check_str(od_orientation_token(dec.orientation), "portrait-right",
		  "33 degrees is outside the band and the position is asserted");

	/*
	 * A SLOW TILT DECIDES EXACTLY ONCE. Raise the device a degree at a
	 * time from flat to upright and count the changes: a classifier that
	 * chattered on the way through would show up here as more than one.
	 */
	{
		int deg, changes = 0;

		od_core_init(&core, &cfg);
		for (deg = 0; deg <= 90; deg++) {
			int rep;

			tilted(g, (double)deg, 0.0, 1.0);
			for (rep = 0; rep < 4; rep++) {
				od_core_feed(&core, g, &dec);
				if (dec.orientation_changed)
					changes++;
			}
		}
		check_int(changes, 1, "a slow tilt from flat to upright decides once and once only");
		check_str(od_orientation_token(dec.orientation), "portrait-right",
			  "and ends up where it was pointed");
	}

	/* And back down again: going flat does NOT undo it. The last
	 * orientation holds, which is what the reader lying down needs. */
	tilted(g, 5.0, 0.0, 1.0);
	dec = hold(&core, g, 20);
	check_str(od_orientation_token(dec.orientation), "portrait-right",
		  "lying it back down holds the last orientation rather than clearing it");
	check_int(dec.face, OD_FACE_UP, "and reports the face instead");
}

static void test_hysteresis_and_hold(void)
{
	struct od_config cfg;
	struct od_core core;
	struct od_decision dec;
	double g[3];
	int i;

	od_config_defaults(&cfg);

	/* Settled in portrait-right. */
	od_core_init(&core, &cfg);
	tilted(g, 80.0, 0.0, 1.0);
	hold(&core, g, cfg.hold_samples);

	/*
	 * THE HOLD. Sitting square in the next orientation, the first two
	 * samples must change nothing and the third must change it. Two is
	 * not "nearly three": a two-sample switch is a device that turns when
	 * somebody shifts in a chair.
	 */
	tilted(g, 80.0, -1.0, 0.0); /* -x up: landscape, keys at the bottom */
	od_core_feed(&core, g, &dec);
	check_int(dec.orientation_changed, 0, "one sample of a new position changes nothing");
	check_str(od_orientation_token(dec.orientation), "portrait-right",
		  "and the old one still stands after it");
	od_core_feed(&core, g, &dec);
	check_int(dec.orientation_changed, 0, "two samples change nothing either");
	od_core_feed(&core, g, &dec);
	check_int(dec.orientation_changed, 1, "the third sample turns the screen");
	check_str(od_orientation_token(dec.orientation), "landscape-buttons-down",
		  "and it turns to the position that was held");

	/* THE CHANGE IS AN EDGE, not a state. Holding the same position must
	 * not keep reporting a change, or the daemon would write the file and
	 * flash the panel four times a second. */
	dec = hold(&core, g, 20);
	check_int(dec.orientation_changed, 0,
		  "holding it there reports no further change");

	/*
	 * THE HYSTERESIS. Sit exactly on the 45 degree boundary between two
	 * orientations and shake by a tenth of a g on each axis in turn. The
	 * gate is sin(15) = 0.259 on a DIFFERENCE of two scores, and the worst
	 * that jitter can do to that difference is 0.2, so nothing may move.
	 */
	od_core_init(&core, &cfg);
	tilted(g, 80.0, 0.0, 1.0);
	dec = hold(&core, g, cfg.hold_samples);
	check_str(od_orientation_token(dec.orientation), "portrait-right",
		  "a fresh core settles into the position it is handed");

	{
		int changes = 0;

		for (i = 0; i < 200; i++) {
			double j[3];
			double wobble = ((i % 2) ? 0.1 : -0.1) * 9.81;

			/* Halfway between portrait-right (+y) and landscape
			 * keys at the top (+x), with a hand shaking. */
			tilted(j, 80.0, 1.0, 1.0);
			j[0] += wobble;
			j[1] -= wobble;
			od_core_feed(&core, j, &dec);
			if (dec.orientation_changed)
				changes++;
		}
		check(changes <= 1,
		      "sitting on the boundary with a tenth of a g of shake settles once and never flaps (%d changes)",
		      changes);
	}

	/* A DELIBERATE TURN STILL WORKS. The hysteresis must gate noise, not
	 * intent: a full quarter turn is 90 degrees of lead and goes straight
	 * through. */
	od_core_init(&core, &cfg);
	tilted(g, 80.0, 0.0, 1.0);
	hold(&core, g, cfg.hold_samples);
	tilted(g, 80.0, 0.0, -1.0);
	dec = hold(&core, g, cfg.hold_samples);
	check_str(od_orientation_token(dec.orientation), "portrait-left",
		  "turning the device over goes through, hysteresis and all");

	/*
	 * AN INTERRUPTED TURN DOES NOT COUNT. Two samples of the new position
	 * and then one of the old is not a turn, and the counter has to start
	 * again rather than remembering two thirds of one.
	 */
	od_core_init(&core, &cfg);
	tilted(g, 80.0, 0.0, 1.0);
	hold(&core, g, cfg.hold_samples);
	{
		double back[3];

		tilted(g, 80.0, 0.0, -1.0);
		od_core_feed(&core, g, &dec);
		od_core_feed(&core, g, &dec);
		tilted(back, 80.0, 0.0, 1.0);
		od_core_feed(&core, back, &dec);
		check_int(dec.orientation_changed, 0, "going back cancels a part-made turn");
		od_core_feed(&core, g, &dec);
		check_int(dec.orientation_changed, 0, "and the count starts again from one");
		od_core_feed(&core, g, &dec);
		check_int(dec.orientation_changed, 0, "two");
		od_core_feed(&core, g, &dec);
		check_int(dec.orientation_changed, 1, "three, and only now does it turn");
	}
}

static void test_bad_samples(void)
{
	struct od_config cfg;
	struct od_core core;
	struct od_decision dec;
	double zero[3] = { 0.0, 0.0, 0.0 };
	double g[3];

	od_config_defaults(&cfg);
	od_core_init(&core, &cfg);

	tilted(g, 80.0, 0.0, 1.0);
	hold(&core, g, cfg.hold_samples);

	/*
	 * ZERO GRAVITY IS NOT FLAT. A reading of nothing at all is a reading
	 * that did not happen, and treating it as "lying on a table" would
	 * hold the last orientation for a reason that is a bug rather than a
	 * reader. It is counted and ignored.
	 */
	od_core_feed(&core, zero, &dec);
	check_int(dec.ignored, 1, "a vector of no length is ignored, not read as flat");
	check_int(core.implausible, 1, "and counted, so the log can say the sensor is dead");
	check_str(od_orientation_token(dec.orientation), "portrait-right",
		  "and it changes nothing");

	{
		double nan_v[3] = { 0.0, 0.0, 0.0 };

		nan_v[0] = strtod("nan", NULL);
		od_core_feed(&core, nan_v, &dec);
		check_int(dec.ignored, 1, "and so is a sample that is not a number");
	}

	/*
	 * UNITS DO NOT MATTER. The classifier normalises, so raw counts
	 * classify exactly as metres per second squared do - which is what
	 * lets the daemon carry on with a scale of 1.0 when in_accel_scale is
	 * unreadable.
	 */
	{
		struct od_core a, b;
		struct od_decision da, db;
		double raw[3], si[3];
		int i;

		tilted(si, 70.0, -1.0, 0.0);
		for (i = 0; i < 3; i++)
			raw[i] = si[i] * 1673.0; /* an arbitrary counts-per-g */
		od_core_init(&a, &cfg);
		od_core_init(&b, &cfg);
		da = hold(&a, si, cfg.hold_samples);
		db = hold(&b, raw, cfg.hold_samples);
		check_int(da.orientation, db.orientation,
			  "raw counts and m/s2 classify identically");
	}
}

static void test_wire(void)
{
	unsigned char buf[2 * OD_EVENT_WIRE_SIZE];
	unsigned type = 0, code = 0;
	int value = 0;
	size_t n;

	check_int(OD_EVENT_WIRE_SIZE, 16,
		  "the wire size is the device's 16 bytes and not this host's 24");

	n = od_pack_msc_raw(buf, sizeof(buf), OD_MSC_RAW_PORTRAIT_UP);
	check_int((long long)n, 32, "one rotation is two events, 32 bytes");

	od_unpack_event(buf, OD_EVENT_WIRE_SIZE, &type, &code, &value);
	check_int(type, 0x04, "the first is EV_MSC");
	check_int(code, 0x03, "code MSC_RAW");
	check_int(value, 0x18, "carrying the orientation");

	od_unpack_event(buf + OD_EVENT_WIRE_SIZE, OD_EVENT_WIRE_SIZE, &type, &code, &value);
	check_int(type, 0x00, "the second is EV_SYN");
	check_int(code, 0x00, "SYN_REPORT");
	check_int(value, 0, "with no value");

	/* The eight timestamp bytes are zero, deliberately: uinput stamps the
	 * event on the way through and nothing downstream reads ours. */
	{
		int i, zeros = 1;

		for (i = 0; i < 8; i++)
			if (buf[i] != 0)
				zeros = 0;
		check(zeros, "the timeval is left at zero for uinput to fill in");
	}

	check_int((long long)od_pack_msc_raw(buf, 31, OD_MSC_RAW_FRONT), 0,
		  "a buffer too small to hold both events packs nothing at all");
}

/* ------------------------------------------------------------------------ */
/* The I/O layer, against a tree built here                                 */
/* ------------------------------------------------------------------------ */

static char scratch[512];

static void write_file(const char *path, const char *text)
{
	FILE *f = fopen(path, "w");

	if (f == NULL) {
		fprintf(stderr, "test_core: cannot write %s: %s\n", path, strerror(errno));
		exit(2);
	}
	fputs(text, f);
	fclose(f);
}

static void mkdirp(const char *path)
{
	char buf[512];
	char *p;

	snprintf(buf, sizeof(buf), "%s", path);
	for (p = buf + 1; *p != '\0'; p++) {
		if (*p != '/')
			continue;
		*p = '\0';
		mkdir(buf, 0755);
		*p = '/';
	}
	mkdir(buf, 0755);
}

static void build_tree(const char *name)
{
	char path[640];

	snprintf(scratch, sizeof(scratch), "/tmp/libra2-orientd-core-%ld-%s",
		 (long)getpid(), name);
	snprintf(path, sizeof(path), "rm -rf '%s'", scratch);
	if (system(path) != 0) {
		/* Nothing there to remove is the ordinary case. */
	}

	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/iio:device0", scratch);
	mkdirp(path);
	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/iio:device0/name", scratch);
	write_file(path, "kx122-accel\n");
	snprintf(path, sizeof(path),
		 "%s/sys/bus/iio/devices/iio:device0/in_accel_mount_matrix", scratch);
	write_file(path, DEVICE_MATRIX);
	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/iio:device0/in_accel_scale",
		 scratch);
	write_file(path, "0.009806\n");
	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/iio:device0/in_accel_x_raw",
		 scratch);
	write_file(path, "-998\n");
	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/iio:device0/in_accel_y_raw",
		 scratch);
	write_file(path, "15\n");
	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/iio:device0/in_accel_z_raw",
		 scratch);
	write_file(path, "-22\n");

	/* The data-ready trigger the driver also registers. It has a name too,
	 * and the scan must not mistake it for the sensor. */
	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/trigger0", scratch);
	mkdirp(path);
	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/trigger0/name", scratch);
	write_file(path, "kx122-acceldata-rdy-dev0\n");
}

static void test_sysfs(void)
{
	struct od_paths paths;
	struct od_matrix mx;
	char dir[512], name[128];
	double scale = 0.0, g[3];
	char cmd[640];

	build_tree("sysfs");
	od_paths_defaults(&paths);
	paths.root = scratch;

	check(od_find_device(&paths, dir, sizeof(dir), name, sizeof(name)) == 0,
	      "the accelerometer is found by walking the iio devices");
	check_str(dir, "/sys/bus/iio/devices/iio:device0", "at the directory it is in");
	check_str(name, "kx122-accel", "under the name the patched driver gives it");

	check(od_read_scale(&paths, dir, &scale) == 0, "in_accel_scale reads");
	check_near(scale, 0.009806, 1e-9, "and is the number in the file");

	check(od_read_mount_matrix(&paths, dir, &mx) == 0, "in_accel_mount_matrix reads");
	check_near(mx.m[1], -1.0, 1e-9, "and parses to the device tree's matrix");

	check(od_read_sample(&paths, dir, scale, g) == 0, "a sample reads");
	check_near(g[0], -998 * 0.009806, 1e-6, "with x scaled");
	check_near(g[1], 15 * 0.009806, 1e-6, "and y");
	check_near(g[2], -22 * 0.009806, 1e-6, "and z");

	/*
	 * EITHER NAME. Without mainline/patches/0021 the same chip binds
	 * through the node's fallback compatible and the driver calls it
	 * kx022-accel. The daemon has to work either way, so that the patch
	 * stays an improvement to the kernel's honesty rather than a thing
	 * userland depends on.
	 */
	snprintf(cmd, sizeof(cmd),
		 "printf 'kx022-accel\\n' > '%s/sys/bus/iio/devices/iio:device0/name'",
		 scratch);
	if (system(cmd) != 0)
		fprintf(stderr, "test_core: could not rewrite the name file\n");
	check(od_find_device(&paths, dir, sizeof(dir), name, sizeof(name)) == 0,
	      "the unpatched kernel's name is found too");
	check_str(name, "kx022-accel", "and reported as what it is");
	{
		char file[640];
		snprintf(file, sizeof(file), "%s/sys/bus/iio/devices/iio:device0/name", scratch);
		write_file(file, "lis2dw12_accel\n");
		check(od_find_device(&paths, dir, sizeof(dir), name, sizeof(name)) == 0,
		      "Paper Pure accelerometer is discovered by name");
		snprintf(file, sizeof(file), "%s/sys/bus/iio/devices/iio:device0/in_accel_scale", scratch);
		unlink(file);
		snprintf(file, sizeof(file), "%s/sys/bus/iio/devices/iio:device0/in_accel_x_scale", scratch);
		write_file(file, "0.002392\n");
		check(od_read_scale(&paths, dir, &scale) == 0, "per-axis IIO scale reads");
		check_near(scale, 0.002392, 1e-9, "Paper Pure scale is retained");
	}

	/* And nothing else. A tree with an unrelated IIO device in it must not
	 * produce a match. */
	snprintf(cmd, sizeof(cmd),
		 "printf 'bd71828-adc\\n' > '%s/sys/bus/iio/devices/iio:device0/name'",
		 scratch);
	if (system(cmd) != 0)
		fprintf(stderr, "test_core: could not rewrite the name file\n");
	check(od_find_device(&paths, dir, sizeof(dir), name, sizeof(name)) != 0,
	      "some other iio device is not adopted as the accelerometer");

	/* A missing attribute is refused rather than guessed at. */
	snprintf(cmd, sizeof(cmd),
		 "rm -f '%s/sys/bus/iio/devices/iio:device0/in_accel_mount_matrix'",
		 scratch);
	if (system(cmd) != 0)
		fprintf(stderr, "test_core: could not remove the matrix file\n");
	check(od_read_mount_matrix(&paths, "/sys/bus/iio/devices/iio:device0", &mx) != 0,
	      "a device with no mount matrix says so rather than inventing one");

	snprintf(cmd, sizeof(cmd), "rm -rf '%s'", scratch);
	if (system(cmd) != 0) {
		/* The temporary directory is under /tmp; a failure to remove
		 * it is not worth failing a test over. */
	}
}

static void test_find_process(void)
{
	struct od_paths paths;
	char path[640];
	FILE *f;

	build_tree("proc");
	od_paths_defaults(&paths);
	paths.root = scratch;

	snprintf(path, sizeof(path), "%s/proc/185", scratch);
	mkdirp(path);
	snprintf(path, sizeof(path), "%s/proc/185/cmdline", scratch);
	f = fopen(path, "wb");
	if (f == NULL) {
		fprintf(stderr, "test_core: cannot write a fake cmdline\n");
		exit(2);
	}
	/* NUL separated, exactly as the kernel writes one. */
	fwrite("/usr/bin/libra2-launcher2\0--flag\0", 1, 33, f);
	fclose(f);

	check_int(od_find_process(&paths, "libra2-launcher2"), 185,
		  "the launcher is found by the BASENAME of argv[0]");

	/*
	 * AND NOT BY comm. comm is TASK_COMM_LEN, sixteen bytes including the
	 * terminator, so the launcher appears there as "libra2-launcher" -
	 * fifteen characters, and a different program's name. Measured on the
	 * dev unit, /proc/185/comm, 2026-09-01.
	 */
	snprintf(path, sizeof(path), "%s/proc/185/comm", scratch);
	write_file(path, "libra2-launcher\n");
	check_int(od_find_process(&paths, "libra2-launcher"), -1,
		  "and the truncated comm name matches nothing, which is the point");

	check_int(od_find_process(&paths, "nothing-like-that"), -1,
		  "a process that is not running is not found");

	snprintf(path, sizeof(path), "rm -rf '%s'", scratch);
	if (system(path) != 0) {
		/* As above. */
	}
}

/*
 * 23 September 2026: the Paper Pure's driver reports turns as the direction of
 * an orientation event (st_lis2dw12_embfunc.c), and the daemon waits for them.
 */
static void test_paper_pure_event(void)
{
	struct od_paths paths;
	char path[1024], dir[512], rel[1024], text[16];

	check_int(od_orientation_from_rm_event_dir(0), OD_ORIENT_LANDSCAPE_BUTTONS_UP,
		  "the Pure's EITHER is XH, device +x up");
	check_int(od_orientation_from_rm_event_dir(1), OD_ORIENT_LANDSCAPE_BUTTONS_DOWN,
		  "RISING is XL, device -x up");
	check_int(od_orientation_from_rm_event_dir(2), OD_ORIENT_PORTRAIT_RIGHT,
		  "FALLING is YH, device +y up");
	check_int(od_orientation_from_rm_event_dir(3), OD_ORIENT_PORTRAIT_LEFT,
		  "NONE is YL, device -y up");
	check_int(od_orientation_from_rm_event_dir(4), OD_ORIENT_NONE,
		  "a tap direction is no orientation");

	build_tree("event");
	od_paths_defaults(&paths);
	paths.root = scratch;
	check(od_find_named(&paths, "lis2dw12_orientation", dir, sizeof(dir)) != 0,
	      "a board without the orientation device has none");

	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/iio:device6/events", scratch);
	mkdirp(path);
	snprintf(path, sizeof(path), "%s/sys/bus/iio/devices/iio:device6/name", scratch);
	write_file(path, "lis2dw12_orientation\n");
	snprintf(path, sizeof(path),
		 "%s/sys/bus/iio/devices/iio:device6/events/in_rot_change_either_en", scratch);
	write_file(path, "0\n");
	check(od_find_named(&paths, "lis2dw12_orientation", dir, sizeof(dir)) == 0,
	      "the Pure's orientation device is found by name");
	check_str(dir, "/sys/bus/iio/devices/iio:device6", "at its own directory");
	check(od_find_event_switch(&paths, dir, rel, sizeof(rel)) == 0,
	      "and its event switch");
	check_str(rel, "/sys/bus/iio/devices/iio:device6/events/in_rot_change_either_en",
		  "is the _en file under events");
	check(od_write_file(paths.root, rel, "1\n") == 0, "the switch can be turned on");
	check(od_read_file(paths.root, rel, text, sizeof(text)) == 2 && strcmp(text, "1\n") == 0,
	      "and reads back on");
}

int main(int argc, char **argv)
{
	if (argc > 1) {
		fprintf(stderr, "usage: %s\n", argv[0]);
		return 2;
	}

	test_matrix();
	test_six_positions();
	test_codes();
	test_dead_band();
	test_hysteresis_and_hold();
	test_bad_samples();
	test_wire();
	test_sysfs();
	test_find_process();
	test_paper_pure_event();

	printf("# %d assertions, %d failed\n", tests_run, tests_failed);
	return tests_failed == 0 ? 0 : 1;
}
