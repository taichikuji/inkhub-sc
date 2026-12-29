/*
 * test_map - the splash tool's rotation arithmetic, and its pixel packing,
 * checked against the launcher's own definitions.
 *
 * WHY THIS TEST EXISTS
 *
 * libra2-splash turns a portrait picture onto a panel the kernel reports in
 * landscape. If that turn is wrong the splash is sideways or mirrored, and
 * nothing on the bench can see it: there is no framebuffer here, the panel is
 * on the other side of a flash, and this round may not flash.
 *
 * So the turn is checked algebraically instead, against the thing it has to
 * agree with. fb.rs::map_xy is the DEFINITION of what each rotation means in
 * this project - its own comment says so, and everything else in that file is
 * required to agree with it and is checked against it by tests there.
 * `panel_to_logical` in libra2-splash.c is that function's inverse. So:
 *
 *   map_xy is transcribed below, once, from
 *   mainline/src/libra2-launcher2/src/fb.rs (the four lines of the match in
 *   map_xy), and the test asserts that panel_to_logical undoes it for EVERY
 *   pixel of a small panel, in all four rotations, and that every panel pixel
 *   is claimed by exactly one logical pixel.
 *
 * The second half is what catches a mapping that is merely self-consistent: a
 * transform that sent two panel pixels to one logical pixel would pass a
 * round trip on one of them and leave a stripe of the screen unwritten.
 *
 * The pixel packing is checked the same way, against fb.rs::encode, because
 * the splash and the launcher paint the same glass and a disagreement there
 * is an inverted or colour-shifted splash on a device nobody can look at from
 * here.
 */

/*
 * The tool's own entry point is renamed out of the way by -Dmain (see
 * tests/splash/build.sh) so this file can supply the real one. The macro is
 * then undefined immediately, or it would rename OUR main too and the linker
 * would report no entry point rather than a duplicate.
 */
#include "libra2-splash.c"
#undef main

static int failures;
static int checks;

static void ok(int cond, const char *what)
{
	checks++;
	if (!cond) {
		failures++;
		printf("    FAIL  %s\n", what);
	}
}

/*
 * fb.rs::map_xy, transcribed. Logical (x, y) on a lw x lh surface, to the
 * panel pixel that shows it.
 *
 *   Rotation::None   => (x, y)
 *   Rotation::Cw90   => (self.xres - 1 - y, x)
 *   Rotation::Cw180  => (lw - 1 - x, lh - 1 - y)
 *   Rotation::Cw270  => (y, self.yres - 1 - x)
 */
static void map_xy(const struct panel *p, enum rotation rot, unsigned lw, unsigned lh,
		   unsigned x, unsigned y, unsigned *fx, unsigned *fy)
{
	switch (rot) {
	case ROT_0:
		*fx = x;
		*fy = y;
		break;
	case ROT_90:
		*fx = p->xres - 1 - y;
		*fy = x;
		break;
	case ROT_180:
		*fx = lw - 1 - x;
		*fy = lh - 1 - y;
		break;
	default:
		*fx = y;
		*fy = p->yres - 1 - x;
		break;
	}
}

static const char *rot_name(enum rotation r)
{
	switch (r) {
	case ROT_0:
		return "0";
	case ROT_90:
		return "90";
	case ROT_180:
		return "180";
	default:
		return "270";
	}
}

static void test_rotation(unsigned xres, unsigned yres)
{
	static const enum rotation rots[4] = { ROT_0, ROT_90, ROT_180, ROT_270 };
	struct panel p;
	unsigned i;

	memset(&p, 0, sizeof(p));
	p.xres = xres;
	p.yres = yres;

	for (i = 0; i < 4; i++) {
		enum rotation rot = rots[i];
		unsigned lw, lh, x, y, fx, fy, bx, by;
		char what[160];

		logical_size(&p, rot, &lw, &lh);

		snprintf(what, sizeof(what),
			 "%ux%u panel, rotate %s: the logical surface is %ux%u",
			 xres, yres, rot_name(rot), lw, lh);
		if (rot == ROT_90 || rot == ROT_270)
			ok(lw == yres && lh == xres, what);
		else
			ok(lw == xres && lh == yres, what);

		/* Every logical pixel lands on the panel, and comes back. */
		unsigned char *hit = calloc((size_t)xres * yres, 1);
		int roundtrip = 1, inside = 1;
		for (y = 0; y < lh; y++) {
			for (x = 0; x < lw; x++) {
				map_xy(&p, rot, lw, lh, x, y, &fx, &fy);
				if (fx >= xres || fy >= yres) {
					inside = 0;
					continue;
				}
				hit[(size_t)fy * xres + fx]++;
				panel_to_logical(&p, rot, lw, lh, fx, fy, &bx, &by);
				if (bx != x || by != y)
					roundtrip = 0;
			}
		}
		snprintf(what, sizeof(what),
			 "%ux%u panel, rotate %s: every logical pixel lands on the panel",
			 xres, yres, rot_name(rot));
		ok(inside, what);
		snprintf(what, sizeof(what),
			 "%ux%u panel, rotate %s: panel_to_logical undoes map_xy everywhere",
			 xres, yres, rot_name(rot));
		ok(roundtrip, what);

		/* And exactly once: a transform that doubled up would leave a
		 * stripe of the panel unwritten and still pass a round trip. */
		int once = 1;
		for (unsigned k = 0; k < xres * yres; k++)
			if (hit[k] != 1)
				once = 0;
		snprintf(what, sizeof(what),
			 "%ux%u panel, rotate %s: every panel pixel is written exactly once",
			 xres, yres, rot_name(rot));
		ok(once, what);
		free(hit);
	}
}

/*
 * fb.rs::encode with r = g = b = v, transcribed. The launcher's source is
 * kept beside each case so a reader can check the two without leaving this
 * file.
 */
static void test_encode(void)
{
	static const unsigned char vals[] = { 0, 1, 15, 16, 127, 128, 200, 254, 255 };
	unsigned i;
	int bad8 = 0, bad16 = 0, bad24 = 0, bad32 = 0;

	for (i = 0; i < sizeof(vals); i++) {
		unsigned char v = vals[i];
		unsigned char out[8];

		/* 8bpp: Rec.601 luma of a grey is the grey itself, and this is
		 * the arithmetic fb.rs does: (v*77 + v*150 + v*29) >> 8. */
		memset(out, 0xAA, sizeof(out));
		encode(8, v, out);
		if (out[0] != (unsigned char)(((unsigned)v * 77 + (unsigned)v * 150 +
					       (unsigned)v * 29) >> 8))
			bad8++;

		/* 16bpp: (r & 0xf8) << 8 | (g & 0xfc) << 3 | b >> 3. */
		memset(out, 0xAA, sizeof(out));
		encode(16, v, out);
		uint16_t want16 = (uint16_t)(((v & 0xf8) << 8) | ((v & 0xfc) << 3) | (v >> 3));
		uint16_t got16;
		memcpy(&got16, out, sizeof(got16));
		if (got16 != want16)
			bad16++;

		/* 24bpp: b, g, r in that order. */
		memset(out, 0xAA, sizeof(out));
		encode(24, v, out);
		if (out[0] != v || out[1] != v || out[2] != v || out[3] != 0xAA)
			bad24++;

		/* 32bpp: 0xff000000 | r << 16 | g << 8 | b. */
		memset(out, 0xAA, sizeof(out));
		encode(32, v, out);
		uint32_t want32 = 0xff000000u | ((uint32_t)v << 16) | ((uint32_t)v << 8) | v;
		uint32_t got32;
		memcpy(&got32, out, sizeof(got32));
		if (got32 != want32)
			bad32++;
	}

	ok(bad8 == 0, "8bpp packs a grey as fb.rs does");
	ok(bad16 == 0, "16bpp packs RGB565 as fb.rs does");
	ok(bad24 == 0, "24bpp packs b, g, r and writes exactly three bytes");
	ok(bad32 == 0, "32bpp packs opaque ARGB8888 as fb.rs does");
}

static void test_supported_bpp(void)
{
	ok(supported_bpp(8) && supported_bpp(16) && supported_bpp(24) && supported_bpp(32),
	   "the four depths fb.rs supports are accepted");
	ok(!supported_bpp(0) && !supported_bpp(1) && !supported_bpp(12) &&
		   !supported_bpp(15) && !supported_bpp(64),
	   "and nothing else is: an unrecognised depth would be written as a guess");
}

int main(void)
{
	/* The device's own geometry, and a small odd one where an off-by-one
	 * cannot hide behind a square. */
	test_rotation(1680, 1264);
	test_rotation(13, 7);
	test_encode();
	test_supported_bpp();

	printf("test_map: %d checks, %d failed\n", checks, failures);
	return failures == 0 ? 0 : 1;
}
