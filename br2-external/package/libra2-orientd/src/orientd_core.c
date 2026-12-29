/*
 * libra2-orientd's decisions. No files, no clock, no syscalls.
 *
 * Every number in here is stock's own, taken off the vendor driver's writes to
 * the KX122's tilt engine rather than chosen: 32 degrees of tilt before any
 * position is asserted, 15 degrees of hysteresis between positions. The one
 * addition is the three-sample hold, which stands in for the chip's TILT_TIMER
 * because a sysfs poll has no access to it. docs/orientation-survey.md 3.2.
 */

#include <math.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>

#include "orientd_core.h"

const char *od_orientation_token(enum od_orientation o)
{
	switch (o) {
	case OD_ORIENT_PORTRAIT_RIGHT:
		return "portrait-right";
	case OD_ORIENT_PORTRAIT_LEFT:
		return "portrait-left";
	case OD_ORIENT_LANDSCAPE_BUTTONS_DOWN:
		return "landscape-buttons-down";
	case OD_ORIENT_LANDSCAPE_BUTTONS_UP:
		return "landscape-buttons-up";
	case OD_ORIENT_NONE:
	default:
		return NULL;
	}
}

enum od_orientation od_orientation_from_token(const char *token)
{
	static const enum od_orientation all[] = {
		OD_ORIENT_PORTRAIT_RIGHT, OD_ORIENT_PORTRAIT_LEFT,
		OD_ORIENT_LANDSCAPE_BUTTONS_DOWN, OD_ORIENT_LANDSCAPE_BUTTONS_UP
	};
	size_t i;

	if (token == NULL)
		return OD_ORIENT_NONE;
	for (i = 0; i < sizeof(all) / sizeof(all[0]); i++)
		if (strcmp(token, od_orientation_token(all[i])) == 0)
			return all[i];
	return OD_ORIENT_NONE;
}

enum od_orientation od_orientation_from_rm_event_dir(int dir)
{
	switch (dir) {
	case 0: /* IIO_EV_DIR_EITHER, XH */
		return OD_ORIENT_LANDSCAPE_BUTTONS_UP;
	case 1: /* IIO_EV_DIR_RISING, XL */
		return OD_ORIENT_LANDSCAPE_BUTTONS_DOWN;
	case 2: /* IIO_EV_DIR_FALLING, YH */
		return OD_ORIENT_PORTRAIT_RIGHT;
	case 3: /* IIO_EV_DIR_NONE, YL */
		return OD_ORIENT_PORTRAIT_LEFT;
	default:
		return OD_ORIENT_NONE;
	}
}

int od_orientation_code(enum od_orientation o)
{
	switch (o) {
	case OD_ORIENT_PORTRAIT_RIGHT:
		return OD_MSC_RAW_PORTRAIT_UP;
	case OD_ORIENT_PORTRAIT_LEFT:
		return OD_MSC_RAW_PORTRAIT_DOWN;
	case OD_ORIENT_LANDSCAPE_BUTTONS_DOWN:
		return OD_MSC_RAW_LANDSCAPE_RIGHT;
	case OD_ORIENT_LANDSCAPE_BUTTONS_UP:
		return OD_MSC_RAW_LANDSCAPE_LEFT;
	case OD_ORIENT_NONE:
	default:
		return 0;
	}
}

int od_face_code(enum od_face f)
{
	switch (f) {
	case OD_FACE_UP:
		return OD_MSC_RAW_FRONT;
	case OD_FACE_DOWN:
		return OD_MSC_RAW_BACK;
	case OD_FACE_NONE:
	default:
		return 0;
	}
}

void od_matrix_identity(struct od_matrix *out)
{
	static const double id[9] = { 1, 0, 0, 0, 1, 0, 0, 0, 1 };

	memcpy(out->m, id, sizeof(id));
}

int od_matrix_parse(const char *text, struct od_matrix *out)
{
	const char *p = text;
	double v[9];
	int n = 0;

	if (text == NULL)
		return -1;

	/*
	 * Separator-agnostic on purpose. The kernel writes
	 * "0, -1, 0; -1, 0, 0; 0, 0, -1\n", but the shape of that string is
	 * the kernel's business and could gain or lose a space; the nine
	 * numbers and their order are the contract. Anything strtod does not
	 * start a number with is a separator.
	 */
	while (*p != '\0') {
		char *end = NULL;
		double d;

		if (*p != '+' && *p != '-' && *p != '.' &&
		    (*p < '0' || *p > '9')) {
			p++;
			continue;
		}
		d = strtod(p, &end);
		if (end == p) {
			/* A sign or a dot that did not begin a number. Skip it
			 * rather than looping on it for ever. */
			p++;
			continue;
		}
		if (n >= 9)
			return -1;
		v[n++] = d;
		p = end;
	}

	if (n != 9)
		return -1;
	memcpy(out->m, v, sizeof(v));
	return 0;
}

void od_matrix_apply(const struct od_matrix *mx, const double in[3], double out[3])
{
	int r;

	for (r = 0; r < 3; r++)
		out[r] = mx->m[r * 3 + 0] * in[0] + mx->m[r * 3 + 1] * in[1] +
			 mx->m[r * 3 + 2] * in[2];
}

void od_config_defaults(struct od_config *cfg)
{
	cfg->dead_band_deg = 32.0;
	cfg->hysteresis_deg = 15.0;
	cfg->hold_samples = 3;
}

void od_core_init(struct od_core *core, const struct od_config *cfg)
{
	memset(core, 0, sizeof(*core));
	core->cfg = *cfg;
	core->orientation = OD_ORIENT_NONE;
	core->face = OD_FACE_NONE;
	core->candidate = OD_ORIENT_NONE;
	core->face_candidate = OD_FACE_NONE;
}

/*
 * How well a unit vector agrees with one orientation.
 *
 * Each of the four IS an axis direction in the device frame: portrait with the
 * page keys on the right is +y up, its opposite is -y, landscape with the keys
 * at the bottom is -x and with them at the top is +x
 * (docs/orientation-survey.md 1.4). So the score is just the component along
 * that direction, signed, and the best of the four is the candidate.
 *
 * Signed rather than absolute, deliberately. With absolute values the two
 * portraits would score identically and the winner would be decided by the
 * order of a loop.
 */
static double score(enum od_orientation o, const double u[3])
{
	switch (o) {
	case OD_ORIENT_PORTRAIT_RIGHT:
		return u[1];
	case OD_ORIENT_PORTRAIT_LEFT:
		return -u[1];
	case OD_ORIENT_LANDSCAPE_BUTTONS_DOWN:
		return -u[0];
	case OD_ORIENT_LANDSCAPE_BUTTONS_UP:
		return u[0];
	case OD_ORIENT_NONE:
	default:
		/*
		 * Nothing decided yet scores zero, which makes the hysteresis
		 * gate below read "the first orientation has to clear the
		 * hysteresis on its own". It always does: the dead band it has
		 * already cleared is a bigger number.
		 */
		return 0.0;
	}
}

void od_core_feed(struct od_core *core, const double g[3], struct od_decision *out)
{
	static const enum od_orientation all[] = {
		OD_ORIENT_PORTRAIT_RIGHT, OD_ORIENT_PORTRAIT_LEFT,
		OD_ORIENT_LANDSCAPE_BUTTONS_DOWN, OD_ORIENT_LANDSCAPE_BUTTONS_UP
	};
	double mag, u[3], in_plane, dead, hyst, best_score;
	enum od_orientation best = OD_ORIENT_NONE;
	enum od_face face_now = OD_FACE_NONE;
	size_t i;

	memset(out, 0, sizeof(*out));
	out->orientation = core->orientation;
	out->face = core->face;

	core->samples++;

	mag = sqrt(g[0] * g[0] + g[1] * g[1] + g[2] * g[2]);
	out->magnitude = mag;

	/*
	 * A vector of no length is not "flat", it is a reading that did not
	 * happen, and holding the last orientation because of it would be a
	 * bug wearing the dead band's clothes. Counted and ignored.
	 *
	 * The bound is deliberately generous rather than a check against 9.81:
	 * the caller may be feeding raw counts, g, or metres per second
	 * squared, and this function's whole promise is that it does not care.
	 * What it will not accept is zero, a negative that cannot occur, or a
	 * value that is not a number at all.
	 */
	if (!(mag > 0.0) || !isfinite(mag)) {
		core->implausible++;
		out->ignored = 1;
		return;
	}

	u[0] = g[0] / mag;
	u[1] = g[1] / mag;
	u[2] = g[2] / mag;
	out->unit[0] = u[0];
	out->unit[1] = u[1];
	out->unit[2] = u[2];

	dead = sin(core->cfg.dead_band_deg * M_PI / 180.0);
	hyst = sin(core->cfg.hysteresis_deg * M_PI / 180.0);

	in_plane = sqrt(u[0] * u[0] + u[1] * u[1]);

	/*
	 * THE DEAD BAND AND THE FACE ARE THE SAME TEST, seen from two sides.
	 * For a unit vector in_plane^2 + z^2 is 1, so "the device is tilted
	 * less than 32 degrees from flat" and "|z| is more than cos(32)" are
	 * the same statement. Below the band no orientation is asserted at all
	 * and the last one holds - that is the reader lying in bed - and the
	 * sign of z says which way up it is lying.
	 */
	if (in_plane < dead) {
		face_now = u[2] > 0.0 ? OD_FACE_UP : OD_FACE_DOWN;
		/* Any candidate the device was building towards is abandoned:
		 * it went flat instead of finishing the turn. */
		core->candidate = OD_ORIENT_NONE;
		core->candidate_held = 0;
	} else {
		best_score = score(all[0], u);
		best = all[0];
		for (i = 1; i < sizeof(all) / sizeof(all[0]); i++) {
			double s = score(all[i], u);

			if (s > best_score) {
				best_score = s;
				best = all[i];
			}
		}

		/*
		 * The hysteresis, and it is a comparison between two positions
		 * rather than a threshold on one. The new position has to LEAD
		 * the one being held by 15 degrees' worth of gravity. At the 45
		 * degree boundary between two orientations both score about
		 * 0.707, so a hand shaking by a tenth of a g moves the
		 * difference by at most 0.2 and the gate is 0.259: it cannot
		 * flap.
		 */
		if (best == core->orientation) {
			core->candidate = OD_ORIENT_NONE;
			core->candidate_held = 0;
		} else if (best_score - score(core->orientation, u) >= hyst) {
			if (best == core->candidate) {
				core->candidate_held++;
			} else {
				core->candidate = best;
				core->candidate_held = 1;
			}
			if (core->candidate_held >= core->cfg.hold_samples) {
				core->orientation = best;
				core->candidate = OD_ORIENT_NONE;
				core->candidate_held = 0;
				out->orientation_changed = 1;
			}
		} else {
			/* It leads, but not by enough. Not a candidate. */
			core->candidate = OD_ORIENT_NONE;
			core->candidate_held = 0;
		}

		/* Tilted past the dead band is not lying on anything. */
		face_now = OD_FACE_NONE;
	}

	/*
	 * The face gets the same hold as the orientation, for the same reason:
	 * a device being picked up passes through flat on its way to being
	 * read, and a face event for every pick-up is noise on a wire KOReader
	 * is listening to. OD_FACE_NONE is applied at once, because "it is no
	 * longer lying down" is not a claim that needs three samples.
	 */
	if (face_now == core->face) {
		core->face_candidate = OD_FACE_NONE;
		core->face_candidate_held = 0;
	} else if (face_now == OD_FACE_NONE) {
		core->face = OD_FACE_NONE;
		core->face_candidate = OD_FACE_NONE;
		core->face_candidate_held = 0;
		out->face_changed = 1;
	} else {
		if (face_now == core->face_candidate) {
			core->face_candidate_held++;
		} else {
			core->face_candidate = face_now;
			core->face_candidate_held = 1;
		}
		if (core->face_candidate_held >= core->cfg.hold_samples) {
			core->face = face_now;
			core->face_candidate = OD_FACE_NONE;
			core->face_candidate_held = 0;
			out->face_changed = 1;
		}
	}

	out->orientation = core->orientation;
	out->face = core->face;
}

size_t od_pack_msc_raw(unsigned char *buf, size_t len, int code)
{
	size_t need = 2 * OD_EVENT_WIRE_SIZE;
	static const struct {
		unsigned type;
		unsigned code_off;
		int value_is_code;
	} shape[2] = { { OD_EV_MSC, OD_MSC_RAW, 1 }, { OD_EV_SYN, OD_SYN_REPORT, 0 } };
	size_t e;

	if (buf == NULL || len < need)
		return 0;

	memset(buf, 0, need);
	for (e = 0; e < 2; e++) {
		unsigned char *p = buf + e * OD_EVENT_WIRE_SIZE;
		int value = shape[e].value_is_code ? code : 0;

		/* Bytes 0..7 are the timeval and stay zero: uinput stamps the
		 * event on the way through and nothing downstream reads what
		 * we put here. Little endian, which is this SoC and this
		 * build host both. */
		p[8] = (unsigned char)(shape[e].type & 0xff);
		p[9] = (unsigned char)((shape[e].type >> 8) & 0xff);
		p[10] = (unsigned char)(shape[e].code_off & 0xff);
		p[11] = (unsigned char)((shape[e].code_off >> 8) & 0xff);
		p[12] = (unsigned char)((unsigned)value & 0xff);
		p[13] = (unsigned char)(((unsigned)value >> 8) & 0xff);
		p[14] = (unsigned char)(((unsigned)value >> 16) & 0xff);
		p[15] = (unsigned char)(((unsigned)value >> 24) & 0xff);
	}
	return need;
}

int od_unpack_event(const unsigned char *buf, size_t len, unsigned *type,
		    unsigned *code, int *value)
{
	unsigned v;

	if (buf == NULL || len < OD_EVENT_WIRE_SIZE)
		return -1;
	if (type != NULL)
		*type = (unsigned)buf[8] | ((unsigned)buf[9] << 8);
	if (code != NULL)
		*code = (unsigned)buf[10] | ((unsigned)buf[11] << 8);
	v = (unsigned)buf[12] | ((unsigned)buf[13] << 8) |
	    ((unsigned)buf[14] << 16) | ((unsigned)buf[15] << 24);
	if (value != NULL)
		*value = (int)v;
	return 0;
}
