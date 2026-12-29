/*
 * libra2-splash - put the splash on the panel, once, and get out.
 *
 * The product name under the mark is baked into the asset by
 * tools/gen-splash.py, which reads it from /usr/share/libra2-linux/os-name.
 * That file is the only place the name lives, this source included, so a
 * rename is one edit and a regenerated picture.
 *
 * Round 7c, and round 7c-2 for the flag. Three callers, one picture:
 *
 *   boot      S21libra2-splash's start, straight after the display stack
 *             comes up
 *   suspend   /usr/sbin/pm, before it writes the sleep state
 *   power off S21libra2-splash's stop, which rcK runs on every halt, and the
 *             only caller that passes --explicit, because by then something
 *             else holds the driver's update latch. The section below is
 *             about nothing but that.
 *
 * The panel holds its last frame with no power at all, so on a suspended or
 * powered-off device this image costs nothing to keep and is what the device
 * looks like on a shelf.
 *
 * ---------------------------------------------------------------------------
 * WHY THIS PROGRAM EXISTS AT ALL, AND WHY IT IS NOT FBINK
 * ---------------------------------------------------------------------------
 *
 * fbink is in the rootfs and can blit an image with -g, but not this build of
 * it: DEVIATIONS item 6 records it built MINIMAL with BITMAP and DRAW only, so
 * image support is not compiled in. That much is only a defconfig line.
 *
 * The reason it stays not-fbink is the flag policy, which is not bureaucracy:
 * FBInk hands getopt_long a single fixed optstring, so an option belonging to
 * a feature the build lacks PARSES CLEANLY and then fails inside its handler
 * at run time (DEVIATIONS 19a). Nothing about the failure looks like a bad
 * flag. tests/35-fbink-flags.sh therefore allows only flags a person has
 * watched draw on real hardware, and nobody has watched -g draw on this one.
 * Round 7c may not flash and may not test on the device, so adding -g would
 * mean shipping an unverified flag on the boot path.
 *
 * ---------------------------------------------------------------------------
 * THE ONE MXCFB IOCTL, AND WHY ONLY ON THE WAY DOWN
 * ---------------------------------------------------------------------------
 *
 * There are two ways of getting a picture onto this glass, and which one is
 * used is the caller's choice rather than this file's.
 *
 * WITHOUT --explicit this writes bytes and nothing else, exactly as fbink
 * does, and lets deferred-io drive. The waveform then comes from the driver's
 * content-derived AUTO (patch 0013): DU for a strictly two-level region, GC16
 * for anything else. The mark is antialiased, so the frame carries greys, so
 * it resolves to GC16. That is why the asset is antialiased rather than
 * thresholded, and it is the only reason the boot draw's "one GC16" is
 * satisfied without naming a waveform.
 *
 * WITH --explicit it then issues one MXCFB_SEND_UPDATE over the whole panel,
 * WAVEFORM_MODE_GC16, UPDATE_MODE_FULL, and waits for the driver to say the
 * panel has been driven.
 *
 * WHY THOSE TWO ARE NOT THE SAME CALL, which is the important part.
 *
 * The first client to issue SEND_UPDATE latches priv->mxcfb_explicit, and the
 * driver's deferred-io auto-refresh goes passive from that moment. The latch
 * is released in fb_release, when the LAST userspace opener of /dev/fb0 closes
 * it (mainline/patches/0012).
 *
 * Round 7c read that as a rule against this program ever sending one: the
 * launcher "never issues an ioctl", so a latch taken here and not released by
 * our close would leave the launcher rendering correct frames into a buffer
 * nothing would ever push to the glass. THAT PREMISE IS GONE. Since round 16a
 * the launcher takes the latch itself, because every paint it makes now ends
 * in its own SEND_UPDATE (the launcher's src/refresh.rs and src/mxcfb.rs), and
 * the driver says so in dmesg at every boot:
 *
 *   mxcfb: a client has taken explicit update control; deferred-io
 *   auto-refresh is now passive
 *
 * So the latch is the launcher's by design, and the consequence runs the other
 * way round from the one round 7c wrote down: a deferred-io draw reaches the
 * glass only while nothing holds the latch, which is to say only before the
 * launcher exists.
 *
 * AT BOOT that is exactly the case, and the boot draw is unchanged.
 *
 * AT POWER OFF it is not. The launcher is still an opener when rcK runs, so
 * the latch is still taken, so a frame written here is composed correctly into
 * a mapping the driver has been told to ignore. Measured on the dev unit,
 * build 317, 2026-09-03: the timer power off ran, the init script logged
 * "shutdown: drawn" to display.log at 11:55:22, and the glass showed nothing
 * of it. Every power-off path is affected, because they all meet at this
 * program's stop: the timer, the PMIC's mid push, the low-battery off, and a
 * person typing poweroff.
 *
 * --explicit is what answers that, and it can strand nothing. Taking the latch
 * costs two things: the frames a later writer makes go undriven, and the next
 * opener inherits a panel in explicit mode. A program running from rcK, after
 * init's ::shutdown actions have begun, has no later writer to strand and no
 * next opener, because the machine stops.
 *
 * SUSPEND HAS THE SAME FAULT AND IS NOT FIXED HERE. /usr/sbin/pm draws this
 * splash as its fallback when the launcher does not answer with a sleep card,
 * and that draw is swallowed by the same latch whenever the launcher, or
 * KOReader, still has the node open. pm is not this round's file and the
 * suspend path is not this round's change; DEVIATIONS item 396 says so out
 * loud rather than leaving it to be found on the bench.
 *
 * ONE UPDATE, NOT THREE. fb_defio coalesces every store landing inside its
 * window into a single damage rectangle, and that window is 50 ms
 * (defio_delay_ms, patch 0014). So the whole frame is composed in ordinary
 * heap memory first and then copied to the mapping in one pass: the copy is
 * ~8.5 MB at 32bpp on this panel, which fits the window, while composing
 * pixel by pixel into write-combining memory would not. If it ever did
 * overrun, the result is two full-width updates of the same final image
 * rather than a wrong picture.
 *
 * ---------------------------------------------------------------------------
 * THE ASSET
 * ---------------------------------------------------------------------------
 *
 * A binary netpbm greymap (P5) in the LOGICAL portrait orientation the reader
 * sees, generated at image build time by tools/gen-splash.py. Two consequences
 * worth stating:
 *
 *   - The turn is applied HERE, at run time, by the same rotation rule
 *     fb.rs::map_xy defines and from the same LIBRA2_FB_ROTATE environment
 *     variable. A pre-turned asset would be wrong the day someone sets that
 *     variable, and the launcher would then be portrait while the splash was
 *     sideways.
 *
 *   - It is grey, not "the framebuffer's depth". The bpp this driver reports
 *     is an open question in the tree and fb.rs deliberately refuses to
 *     assume it, so an asset baked at one depth would be a landmine. The
 *     conversion below is fb.rs::encode, arithmetic for arithmetic, so the
 *     splash and the launcher pack a pixel identically.
 *
 * Every failure exits non-zero and says what happened on stderr. There is no
 * path on which this hangs: a missing framebuffer is an immediate error rather
 * than a retry loop, and the one wait in the program, the --explicit one, is
 * bounded by the driver's own eight second flush timeout. Nothing here sleeps
 * and nothing here retries.
 */

#include <errno.h>
#include <fcntl.h>
#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/stat.h>
#include <time.h>
#include <unistd.h>

#include <linux/fb.h>

#define DEFAULT_FB "/dev/fb0"
#define DEFAULT_ASSET "/usr/share/libra2-linux/splash.pgm"

/*
 * How the portrait picture is turned to meet a panel the kernel reports in
 * landscape. The values are the ones fb::Rotation::from_env accepts, and the
 * default is the same: Cw90, the platform ruling of portrait with the page
 * keys on the right.
 */
enum rotation { ROT_0 = 0, ROT_90 = 90, ROT_180 = 180, ROT_270 = 270 };

/* ----------------------------------------------------------- the mxcfb ABI */

/*
 * TRANSCRIBED, NOT REMEMBERED. Every number below is read off two files in
 * this tree, and both are named here because a constant with no source beside
 * it is a constant nobody can check:
 *
 *   mainline/src/libra2-launcher2/inkhub-platform-linux/src/mxcfb.rs
 *       the launcher's own copy of this ABI. The request numbers, the waveform
 *       and update modes, TEMP_USE_AMBIENT, the zero flags and the struct
 *       layout are all there, each cited in turn to the driver and to
 *       KOReader's generated FFI.
 *
 *   mainline/patches/0012-drm-mxc-epdc-mxcfb-ioctl-compat-surface.patch
 *       the driver half. It states the request numbers as _IOC() expressions
 *       and static_asserts them against these same literals, so the direction,
 *       the 'F' type, the number and the payload size are all legible on the
 *       kernel side.
 *
 * tests/36-splash.sh holds this block against mxcfb.rs, constant by constant
 * and offset by offset, so the two cannot drift apart: a change made there and
 * not here fails the suite rather than the panel.
 *
 * v1, the 64 byte revision, for mxcfb.rs's own reason: it is the one revision
 * whose tail carries no pointer, so its size is 64 on this armv7 device and 64
 * on the machine the tests build for, and the size is part of the request
 * number.
 */

/*
 * _IOC(dir, type, nr, size), spelled out, so the literals below are checked
 * here rather than trusted. Written out rather than taken from <linux/ioctl.h>
 * because this same source is compiled for the test host as well.
 */
#define LIBRA2_IOC(dir, ty, nr, size)                                          \
	(((unsigned long)(dir) << 30) | ((unsigned long)(size) << 16) |        \
	 ((unsigned long)(ty) << 8) | (unsigned long)(nr))
#define LIBRA2_IOC_WRITE 1

#define MXCFB_SEND_UPDATE_V1 0x4040462eUL
#define MXCFB_WAIT_FOR_UPDATE_COMPLETE_V1 0x4004462fUL

_Static_assert(MXCFB_SEND_UPDATE_V1 ==
		       LIBRA2_IOC(LIBRA2_IOC_WRITE, 'F', 0x2e, 64),
	       "the send request number is not _IOW('F', 0x2e, 64)");
_Static_assert(MXCFB_WAIT_FOR_UPDATE_COMPLETE_V1 ==
		       LIBRA2_IOC(LIBRA2_IOC_WRITE, 'F', 0x2f, 4),
	       "the wait request number is not _IOW('F', 0x2f, 4)");

/* GC16: sixteen levels, every pixel driven to black and back. The flash, and
 * therefore the clean. It is the only waveform this program names, and it
 * names it only on the way down. */
#define WAVEFORM_MODE_GC16 2
/* A full update. With GC16 this is the page-change flash. */
#define UPDATE_MODE_FULL 1
/* Let the driver read the panel's own temperature. It overwrites this field
 * with exactly this value anyway (0012, upd_desc->upd_data.temp). */
#define TEMP_USE_AMBIENT 4096
/* Nothing optional asked for. Every flag bit 0012 defines is refused with
 * -EINVAL, so this is the only value that reaches the panel. */
#define FLAGS_NONE 0

/*
 * The longest MXCFB_WAIT_FOR_UPDATE_COMPLETE can take to come back, and it is
 * not ours to choose. mxc_epdc_flush_updates waits on priv->updates_done with
 * wait_for_completion_timeout(..., msecs_to_jiffies(8000)) (patch 0022), then
 * returns whether or not the panel answered. The launcher names the same bound
 * for the same reason, as handover.rs::WAIT_BOUND, and says there what is also
 * true here: the kernel's wait is uninterruptible, so no signal and no timer in
 * this process could cut it short even if a shorter bound were wanted. It is
 * named here so the outcome line can say when it was reached.
 */
#define WAIT_BOUND_MS 8000

/*
 * A rectangle in the PANEL's own frame, in the order the kernel reads it: top
 * before left, which is the vendor's order and not the one anybody expects.
 */
struct mxcfb_rect {
	uint32_t top;
	uint32_t left;
	uint32_t width;
	uint32_t height;
};

/*
 * The v1 tail: an alternate buffer this driver refuses to read. Present
 * because the SIZE is the ABI, and zeroed because EPDC_FLAG_USE_ALT_BUFFER is
 * never set, so the driver never looks at it.
 */
struct mxcfb_alt_buffer_data {
	uint32_t phys_addr;
	uint32_t width;
	uint32_t height;
	struct mxcfb_rect alt_update_region;
};

/* struct mxcfb_update_data_v1: 64 bytes, of which the driver reads 36. */
struct mxcfb_update_data {
	struct mxcfb_rect update_region;
	uint32_t waveform_mode;
	uint32_t update_mode;
	uint32_t update_marker;
	int32_t temp;
	uint32_t flags;
	struct mxcfb_alt_buffer_data alt_buffer_data;
};

/*
 * 0012's struct mxcfb_update_head, field for field, and the same assertions
 * mxcfb.rs makes on the launcher's side. An offset that moved would be a
 * waveform read out of a marker, silently.
 */
_Static_assert(sizeof(struct mxcfb_update_data) == 64, "the v1 struct is 64 bytes");
_Static_assert(sizeof(struct mxcfb_alt_buffer_data) == 28, "the v1 tail is 28 bytes");
_Static_assert(offsetof(struct mxcfb_rect, top) == 0, "top is first");
_Static_assert(offsetof(struct mxcfb_rect, left) == 4, "left follows top");
_Static_assert(offsetof(struct mxcfb_rect, width) == 8, "width is third");
_Static_assert(offsetof(struct mxcfb_rect, height) == 12, "height is fourth");
_Static_assert(offsetof(struct mxcfb_update_data, update_region) == 0,
	       "the region is first");
_Static_assert(offsetof(struct mxcfb_update_data, waveform_mode) == 16,
	       "the waveform is at 16");
_Static_assert(offsetof(struct mxcfb_update_data, update_mode) == 20,
	       "the update mode is at 20");
_Static_assert(offsetof(struct mxcfb_update_data, update_marker) == 24,
	       "the marker is at 24");
_Static_assert(offsetof(struct mxcfb_update_data, temp) == 28,
	       "the temperature is at 28");
_Static_assert(offsetof(struct mxcfb_update_data, flags) == 32,
	       "the flags are at 32");
_Static_assert(offsetof(struct mxcfb_update_data, alt_buffer_data) == 36,
	       "the head the driver reads is 36 bytes");

static const char *prog = "libra2-splash";

static void say_err(const char *fmt, ...)
	__attribute__((format(printf, 1, 2)));

static void say_err(const char *fmt, ...)
{
	va_list ap;
	fprintf(stderr, "%s: ", prog);
	va_start(ap, fmt);
	vfprintf(stderr, fmt, ap);
	va_end(ap);
	fputc('\n', stderr);
}

static void say_out(const char *fmt, ...) __attribute__((format(printf, 1, 2)));

/*
 * One line, on stdout, with no program name in front of it. The only caller
 * that reads it is S21libra2-splash, which quotes the line into display.log
 * under its own name, so a prefix here would be that name twice on every
 * shutdown line.
 */
static void say_out(const char *fmt, ...)
{
	va_list ap;
	va_start(ap, fmt);
	vprintf(fmt, ap);
	va_end(ap);
	fputc('\n', stdout);
	fflush(stdout);
}

/* ------------------------------------------------------------------ the asset */

struct grey {
	unsigned w;
	unsigned h;
	unsigned char *px; /* w * h bytes, one per pixel */
};

/*
 * Read one whitespace-separated unsigned field of a netpbm header, skipping
 * comment lines. Returns 0 on success.
 *
 * Written out rather than fscanf'd because the header is the only thing
 * standing between a truncated file and a screenful of whatever was next in
 * memory, and "%u" would happily accept a header this program should refuse.
 */
static int pnm_field(FILE *f, unsigned long *out)
{
	int c;

	for (;;) {
		c = fgetc(f);
		if (c == EOF)
			return -1;
		if (c == '#') {
			while (c != '\n' && c != EOF)
				c = fgetc(f);
			continue;
		}
		if (c == ' ' || c == '\t' || c == '\n' || c == '\r')
			continue;
		break;
	}
	if (c < '0' || c > '9')
		return -1;

	unsigned long v = 0;
	while (c >= '0' && c <= '9') {
		if (v > (100000000UL))
			return -1;
		v = v * 10 + (unsigned long)(c - '0');
		c = fgetc(f);
	}
	*out = v;
	return 0;
}

static int grey_load(const char *path, struct grey *g)
{
	FILE *f = fopen(path, "rb");
	if (!f) {
		say_err("cannot open the splash asset %s: %s", path, strerror(errno));
		return -1;
	}

	char magic[2];
	if (fread(magic, 1, 2, f) != 2 || magic[0] != 'P' || magic[1] != '5') {
		say_err("%s does not start with P5, so it is not a binary greymap", path);
		fclose(f);
		return -1;
	}

	unsigned long w = 0, h = 0, maxval = 0;
	if (pnm_field(f, &w) || pnm_field(f, &h) || pnm_field(f, &maxval)) {
		say_err("%s has a header this reader cannot parse", path);
		fclose(f);
		return -1;
	}
	if (maxval != 255) {
		say_err("%s says maxval %lu; this reader wants 8-bit grey, maxval 255",
			path, maxval);
		fclose(f);
		return -1;
	}
	if (w == 0 || h == 0) {
		say_err("%s is %lux%lu, which is not a picture", path, w, h);
		fclose(f);
		return -1;
	}

	/*
	 * Exactly one whitespace byte separates the header from the data, and
	 * pnm_field has already consumed the first byte after maxval. That is
	 * the format's rule, so nothing is skipped here.
	 */
	size_t n = (size_t)w * (size_t)h;
	unsigned char *px = malloc(n);
	if (!px) {
		say_err("cannot allocate %zu bytes for the splash asset", n);
		fclose(f);
		return -1;
	}
	size_t got = fread(px, 1, n, f);
	if (got != n) {
		say_err("%s is short: %zu of %zu pixel bytes", path, got, n);
		free(px);
		fclose(f);
		return -1;
	}
	/* A longer file means the header and the body disagree, which means the
	 * generator and this reader disagree, which is worth refusing. */
	if (fgetc(f) != EOF) {
		say_err("%s has more data after its %zu pixels", path, n);
		free(px);
		fclose(f);
		return -1;
	}
	fclose(f);

	g->w = (unsigned)w;
	g->h = (unsigned)h;
	g->px = px;
	return 0;
}

/* --------------------------------------------------------------- the panel */

struct panel {
	int fd;
	unsigned char *map;
	size_t map_len;
	unsigned xres;
	unsigned yres;
	unsigned bpp;
	unsigned px_bytes;
	unsigned line_length;
};

/*
 * fb.rs::supported_bpp. The list is short on purpose: the old launcher
 * computed its stride as (bpp + 7) / 8 and then wrote a full u32 for anything
 * it did not recognise, which walks off the end of a 12bpp or 15bpp row.
 */
static int supported_bpp(unsigned bpp)
{
	return bpp == 8 || bpp == 16 || bpp == 24 || bpp == 32;
}

static int panel_open(const char *path, struct panel *p)
{
	struct fb_var_screeninfo var;
	struct fb_fix_screeninfo fix;

	memset(p, 0, sizeof(*p));
	p->fd = open(path, O_RDWR);
	if (p->fd < 0) {
		say_err("cannot open %s: %s", path, strerror(errno));
		return -1;
	}
	if (ioctl(p->fd, FBIOGET_VSCREENINFO, &var) < 0) {
		say_err("FBIOGET_VSCREENINFO on %s: %s", path, strerror(errno));
		close(p->fd);
		return -1;
	}
	if (ioctl(p->fd, FBIOGET_FSCREENINFO, &fix) < 0) {
		say_err("FBIOGET_FSCREENINFO on %s: %s", path, strerror(errno));
		close(p->fd);
		return -1;
	}
	if (!supported_bpp(var.bits_per_pixel)) {
		say_err("%s reports %u bits per pixel; this writes 8, 16, 24 or 32 and "
			"refuses to guess a pixel format",
			path, var.bits_per_pixel);
		close(p->fd);
		return -1;
	}

	p->xres = var.xres;
	p->yres = var.yres;
	p->bpp = var.bits_per_pixel;
	p->px_bytes = (var.bits_per_pixel + 7) / 8;
	p->line_length = fix.line_length;

	if (p->xres == 0 || p->yres == 0) {
		say_err("%s reports a %ux%u screen", path, p->xres, p->yres);
		close(p->fd);
		return -1;
	}
	if (p->line_length < p->xres * p->px_bytes) {
		say_err("%s reports line_length %u, shorter than one %u pixel row at %u bpp",
			path, p->line_length, p->xres, p->bpp);
		close(p->fd);
		return -1;
	}

	p->map_len = (size_t)p->line_length * (size_t)p->yres;
	/* MAP_SHARED, because a private mapping would take our writes and show
	 * the panel nothing. */
	p->map = mmap(NULL, p->map_len, PROT_READ | PROT_WRITE, MAP_SHARED, p->fd, 0);
	if (p->map == MAP_FAILED) {
		say_err("cannot map %zu bytes of %s: %s", p->map_len, path, strerror(errno));
		close(p->fd);
		return -1;
	}
	return 0;
}

static void panel_close(struct panel *p)
{
	if (p->map && p->map != MAP_FAILED)
		munmap(p->map, p->map_len);
	if (p->fd >= 0)
		close(p->fd);
}

/*
 * The monotonic clock in milliseconds, or -1 if this machine will not answer.
 * Only the outcome line uses it, so an unanswered clock costs a number in a
 * log rather than a picture, and it says so rather than printing a zero.
 */
static long long monotonic_ms(void)
{
	struct timespec t;

	if (clock_gettime(CLOCK_MONOTONIC, &t) != 0)
		return -1;
	return (long long)t.tv_sec * 1000 + (long long)(t.tv_nsec / 1000000);
}

/*
 * One GC16 over the whole panel, and do not come back until the driver says it
 * has been driven. Only the power-off draw asks for this; the header is about
 * nothing but why.
 *
 * Called with the framebuffer still open, because the wait is on that same
 * descriptor, and after the frame is in the mapping, because this is what
 * tells the driver to read it.
 *
 * Neither answer changes the exit status. The frame is in the mapping whatever
 * the driver said, and a program that is powering the device off has nothing
 * better to offer than a true sentence about which of the two happened.
 */
static void explicit_update(const struct panel *p, int partial)
{
	struct mxcfb_update_data u;
	long long began, waited;
	/*
	 * Any non-zero number would do. The driver keeps no marker bookkeeping
	 * and waits for every outstanding update instead (0012, and mxcfb.rs
	 * says the same), so this names our update for the log and fills the
	 * field the ABI has rather than selecting anything. A zero would be a
	 * client claiming it meant no update in particular.
	 */
	const uint32_t marker = 1;

	memset(&u, 0, sizeof(u));
	u.update_region.top = 0;
	u.update_region.left = 0;
	u.update_region.width = p->xres;
	u.update_region.height = p->yres;
	u.waveform_mode = WAVEFORM_MODE_GC16;
	u.update_mode = partial ? 0 : UPDATE_MODE_FULL;
	u.update_marker = marker;
	u.temp = TEMP_USE_AMBIENT;
	u.flags = FLAGS_NONE;

	/*
	 * This is also what takes the latch, and on a kernel that has patch
	 * 0012 it is what makes deferred-io passive. See the header for why
	 * that is safe from here and only from here.
	 */
	if (ioctl(p->fd, MXCFB_SEND_UPDATE_V1, &u) < 0) {
		say_out("MXCFB_SEND_UPDATE was refused (%s), so nothing was asked "
			"of the driver. The frame is written and deferred-io "
			"drives it, which is what this program did before round "
			"7c-2 and what a kernel without patch 0012 needs.",
			strerror(errno));
		return;
	}

	began = monotonic_ms();
	if (ioctl(p->fd, MXCFB_WAIT_FOR_UPDATE_COMPLETE_V1, &marker) < 0) {
		say_out("explicit update %u: GC16 over the whole %ux%u panel, but "
			"MXCFB_WAIT_FOR_UPDATE_COMPLETE was refused (%s), so this "
			"is not waited for and the panel may still be drawing.",
			marker, p->xres, p->yres, strerror(errno));
		return;
	}
	waited = monotonic_ms();

	if (began < 0 || waited < 0) {
		say_out("explicit update %u: GC16 over the whole %ux%u panel, "
			"driven, and this machine's monotonic clock would not "
			"say how long it took.",
			marker, p->xres, p->yres);
		return;
	}
	waited -= began;

	if (waited >= WAIT_BOUND_MS) {
		say_out("explicit update %u: GC16 over the whole %ux%u panel, and "
			"the wait came back at %lld ms, which is the driver's %d "
			"ms flush timeout. The panel did not answer, so this "
			"frame may not have been driven.",
			marker, p->xres, p->yres, waited, WAIT_BOUND_MS);
		return;
	}

	say_out("explicit update %u: GC16 over the whole %ux%u panel, on the "
		"glass, the driver took %lld ms.",
		marker, p->xres, p->yres, waited);
}

/*
 * One grey as the bytes this panel wants, which is fb.rs::encode with r, g and
 * b all equal. Kept in the same shape as that function, including the byte
 * order of the 24bpp case, so the two cannot drift apart unnoticed.
 */
static void encode(unsigned bpp, unsigned char v, unsigned char *out)
{
	switch (bpp) {
	case 8:
		out[0] = v;
		break;
	case 16: {
		uint16_t px = (uint16_t)(((v & 0xf8) << 8) | ((v & 0xfc) << 3) | (v >> 3));
		memcpy(out, &px, sizeof(px));
		break;
	}
	case 24:
		out[0] = v; /* b */
		out[1] = v; /* g */
		out[2] = v; /* r */
		break;
	default: {
		uint32_t px = 0xff000000u | ((uint32_t)v << 16) | ((uint32_t)v << 8) | v;
		memcpy(out, &px, sizeof(px));
		break;
	}
	}
}

/*
 * The logical surface this rotation presents, which is what the asset has to
 * match: a quarter turn swaps the axes and the other two do not.
 */
static void logical_size(const struct panel *p, enum rotation rot, unsigned *lw, unsigned *lh)
{
	if (rot == ROT_90 || rot == ROT_270) {
		*lw = p->yres;
		*lh = p->xres;
	} else {
		*lw = p->xres;
		*lh = p->yres;
	}
}

/*
 * The inverse of fb.rs::map_xy: given a panel pixel, which logical pixel is
 * it. fb.rs calls the same function touch_to_logical and the two are
 * algebraic inverses there; this is that inverse, written the same way round.
 */
static void panel_to_logical(const struct panel *p, enum rotation rot, unsigned lw,
			     unsigned lh, unsigned fx, unsigned fy, unsigned *lx,
			     unsigned *ly)
{
	switch (rot) {
	case ROT_0:
		*lx = fx;
		*ly = fy;
		break;
	case ROT_90:
		*lx = fy;
		*ly = p->xres - 1 - fx;
		break;
	case ROT_180:
		*lx = lw - 1 - fx;
		*ly = lh - 1 - fy;
		break;
	default:
		*lx = p->yres - 1 - fy;
		*ly = fx;
		break;
	}
}

/*
 * Compose the whole frame in heap memory and then hand it to the panel in one
 * pass. See "ONE UPDATE, NOT THREE" in the header for why the two halves are
 * separated rather than written straight through.
 */
static int draw(struct panel *p, const struct grey *g, enum rotation rot)
{
	unsigned lw, lh, fx, fy, lx, ly;

	logical_size(p, rot, &lw, &lh);
	if (g->w != lw || g->h != lh) {
		say_err("the asset is %ux%u but this panel's logical surface is %ux%u "
			"(%ux%u framebuffer, rotate %d). Refusing to draw a picture that "
			"is not this screen.",
			g->w, g->h, lw, lh, p->xres, p->yres, (int)rot);
		return -1;
	}

	unsigned char *frame = malloc(p->map_len);
	if (!frame) {
		say_err("cannot allocate %zu bytes to compose the frame", p->map_len);
		return -1;
	}
	/* Every byte of every row is written below, padding included, so there
	 * is nothing to initialise and no stale gap between rows. */
	for (fy = 0; fy < p->yres; fy++) {
		unsigned char *row = frame + (size_t)fy * p->line_length;
		for (fx = 0; fx < p->xres; fx++) {
			panel_to_logical(p, rot, lw, lh, fx, fy, &lx, &ly);
			encode(p->bpp, g->px[(size_t)ly * g->w + lx],
			       row + (size_t)fx * p->px_bytes);
		}
		memset(row + (size_t)p->xres * p->px_bytes, 0,
		       p->line_length - p->xres * p->px_bytes);
	}

	memcpy(p->map, frame, p->map_len);
	free(frame);
	return 0;
}

/* ---------------------------------------------------------------- the front */

static enum rotation rotation_from_env(void)
{
	const char *v = getenv("LIBRA2_FB_ROTATE");

	/* The same four values fb::Rotation::from_env accepts, and the same
	 * default for everything else: Cw90. An unset variable is the normal
	 * case, not an error. */
	if (v) {
		if (!strcmp(v, "0"))
			return ROT_0;
		if (!strcmp(v, "180"))
			return ROT_180;
		if (!strcmp(v, "270"))
			return ROT_270;
	}
	return ROT_90;
}

/* Progress shares the splash's tested portrait mapping. A small pre-rasterized
 * font atlas avoids loading font libraries or anything from the replaced root. */
static void progress_text(struct grey *g, const struct grey *font, const char *s, unsigned y)
{
	unsigned width = 0;
	for (const unsigned char *c = (const unsigned char *)s; *c; c++) {
		if (*c < 32 || *c > 126) continue;
		unsigned n = *c - 32;
		width += font->px[(n / 16 * 64) * font->w + n % 16 * 64];
	}
	if (width > g->w - 80) return;
	unsigned x = (g->w - width) / 2;
	for (const unsigned char *c = (const unsigned char *)s; *c; c++) {
		if (*c < 32 || *c > 126) continue;
		unsigned n = *c - 32, fx = n % 16 * 64, fy = n / 16 * 64;
		for (unsigned row = 1; row < 64 && y + row < g->h; row++)
			for (unsigned col = 0; col < 64 && x + col < g->w; col++) {
				unsigned char ink = font->px[(fy + row) * font->w + fx + col];
				unsigned char *pixel = &g->px[(y + row) * g->w + x + col];
				if (ink < *pixel) *pixel = ink;
			}
		x += font->px[fy * font->w + fx];
	}
}

static int progress_frame(struct grey *font, unsigned percent, unsigned elapsed, const char *message)
{
	if (font->w != 1024 || font->h != 384 || percent > 100) return -1;
	struct grey g = {1264, 1680, malloc(1264 * 1680)};
	if (!g.px) return -1;
	memset(g.px, 255, g.w * g.h);
	char text[80];
	int failed = !strncmp(message, "Stopped:", 8);
	progress_text(&g, font, failed ? "INSTALLATION STOPPED" :
		percent == 100 ? "UPDATE COMPLETE" : "INSTALLING INKHUB", 480);
	progress_text(&g, font, message, 620);
	for (unsigned y = 750; y < 798; y++)
		for (unsigned x = 120; x < 1144; x++)
			if (y < 753 || y >= 795 || x < 123 || x >= 1141 ||
			    x < 123 + 1018 * percent / 100)
				g.px[y * g.w + x] = 0;
	snprintf(text, sizeof(text), "%u%%  |  Elapsed: %u seconds", percent, elapsed);
	progress_text(&g, font, text, 850);
	progress_text(&g, font, "Keep the device powered on.", 1030);
	progress_text(&g, font, failed ? "The update log has the details." :
		"It will restart when finished.", 1100);
	free(font->px);
	*font = g;
	return 0;
}

static void usage(FILE *out)
{
	fprintf(out,
		"usage: %s [--fb PATH] [--asset PATH] [--explicit] [--check]\n"
		"\n"
		"  Draw the splash on the panel: the whole screen, once.\n"
		"\n"
		"  --fb PATH     the framebuffer (default %s)\n"
		"  --asset PATH  the grey P5 greymap to draw (default %s)\n"
		"  --explicit    after writing the frame, ask the driver for one GC16\n"
		"                over the whole panel and wait for it. For the power\n"
		"                off, where something else holds the update latch and\n"
		"                a written frame would never be driven. Not for the\n"
		"                boot draw, and the header says why at length.\n"
		"  --check       read and validate the asset, touch no framebuffer\n"
		"  --progress P SECONDS MESSAGE  draw install progress using --asset as a font atlas\n"
		"\n"
		"  LIBRA2_FB_ROTATE  0, 90, 180 or 270; the quarter turn that puts the\n"
		"                    portrait picture on a landscape panel. Default 90,\n"
		"                    the same default the launcher uses.\n"
		"\n"
		"Exits non-zero on any failure, and never waits for anything.\n",
		prog, DEFAULT_FB, DEFAULT_ASSET);
}

int main(int argc, char **argv)
{
	const char *fb_path = DEFAULT_FB;
	const char *asset_path = DEFAULT_ASSET;
	int check_only = 0;
	int explicit_mode = 0;
	int progress_mode = 0;
	unsigned percent = 0, elapsed = 0;
	const char *message = "";
	int i;

	for (i = 1; i < argc; i++) {
		if (!strcmp(argv[i], "--fb") && i + 1 < argc) {
			fb_path = argv[++i];
		} else if (!strcmp(argv[i], "--asset") && i + 1 < argc) {
			asset_path = argv[++i];
		} else if (!strcmp(argv[i], "--progress") && i + 3 < argc) {
			char *end;
			unsigned long value = strtoul(argv[++i], &end, 10);
			if (*end || value > 100) return 2;
			percent = (unsigned)value;
			value = strtoul(argv[++i], &end, 10);
			if (*end || value > 864000) return 2;
			elapsed = (unsigned)value;
			message = argv[++i];
			progress_mode = 1;
			explicit_mode = 1;
		} else if (!strcmp(argv[i], "--explicit")) {
			explicit_mode = 1;
		} else if (!strcmp(argv[i], "--check")) {
			check_only = 1;
		} else if (!strcmp(argv[i], "-h") || !strcmp(argv[i], "--help")) {
			usage(stdout);
			return 0;
		} else {
			say_err("unknown argument: %s", argv[i]);
			usage(stderr);
			return 2;
		}
	}

	struct grey g;
	if (grey_load(asset_path, &g) != 0)
		return 1;
	if (progress_mode && progress_frame(&g, percent, elapsed, message) != 0) {
		free(g.px);
		return 1;
	}

	if (check_only) {
		/* Loud rather than quietly ignored: --check opens no framebuffer,
		 * so there is nothing for --explicit to ask the driver about. */
		if (explicit_mode)
			say_err("--check touches no framebuffer, so --explicit has "
				"nothing to update here");
		printf("%s: %s is %ux%u 8-bit grey, %zu pixels\n", prog, asset_path, g.w,
		       g.h, (size_t)g.w * g.h);
		free(g.px);
		return 0;
	}

	struct panel p;
	if (panel_open(fb_path, &p) != 0) {
		free(g.px);
		return 1;
	}

	enum rotation rot = rotation_from_env();
	int rc = draw(&p, &g, rot);

	/* Before panel_close, because the wait is on this descriptor, and only
	 * when the frame really is in the mapping. */
	if (rc == 0 && explicit_mode)
		explicit_update(&p, progress_mode);

	panel_close(&p);
	free(g.px);

	if (rc != 0)
		return 1;

	/*
	 * No sleep and no retry, on either path. Without --explicit deferred-io
	 * has the frame and will drive it within its window; with it, the wait
	 * has already happened above and its outcome is on stdout. Saying so
	 * here as well, because "the program exits before the panel has
	 * finished" is exactly the shape of thing someone adds a sleep to
	 * later.
	 */
	return 0;
}
