/*
 * libra2-input - the one evdev reader the launcher and the apps share.
 *
 * Round 5c-1. The launcher of the day was a busybox-ash script (retired in
 * round 6b, deleted in round 7f) and the apps under mainline/apps still are,
 * and parsing 16-byte binary input_event structs in shell is exactly the kind
 * of cleverness that costs a field session. So the binary layer lives
 * here, in one small C program, and POLICY stays in the scripts: this
 * program never decides what a tap MEANS, it only says where it landed.
 *
 * Modes:
 *
 *   libra2-input find touch|pagekeys|powerkey
 *       Scan /dev/input/event0..31 and print the path of the first node
 *       whose capability bits match (EVIOCGBIT, not names: device names
 *       vary between stock and mainline, capabilities do not):
 *         touch     advertises ABS_MT_POSITION_X (the section 28 node)
 *         pagekeys  advertises KEY_F23 and KEY_F24 (the DTS keycodes,
 *                   mainline/dts/imx6sll-kobo-libra2.dts gpio_keys)
 *         powerkey  advertises KEY_POWER without ABS_MT (bd71828-pwrkey)
 *
 *   libra2-input next TOUCHDEV KEYDEV
 *       Block until one user action, print one line, exit 0:
 *         key pageup short|long
 *         key pagedown short|long
 *         tap X Y                  (percent of axis range, 0..99)
 *       Long/short is classified on RELEASE from the events' own
 *       timestamps (>= LONG_MS). A release with no recorded press is
 *       ignored: it belongs to a press a previous invocation consumed.
 *
 *   libra2-input powerwait POWERDEV HOLD_MS
 *       Block until KEY_POWER is held >= HOLD_MS, print "power long",
 *       exit 0. Short presses are ignored (v1: reserved, does nothing).
 *       Unlike "next", the long press fires WHILE HELD (poll timeout),
 *       because a poweroff that waits for the finger to leave feels
 *       broken. This is the system's key: apps never see this node.
 *
 *       ROUND 14g: NOTHING ON THIS DEVICE USES THIS ANY MORE, and the
 *       reason is hardware. The Libra 2's power key is bd71828-pwrkey,
 *       an IRQ-only gpio-keys button (.gpio = -1) with no
 *       debounce_interval, so the kernel reports its press and its
 *       release in the same instant - measured at thirty microseconds
 *       apart on build 294 - and a hold is not a thing this node can
 *       express. S46libra2-powerkey uses "keywait" below instead. The
 *       verb stays because it is still correct for any node whose key
 *       really does report a press and a release, and deleting a
 *       working verb is not what this round is for.
 *
 *   libra2-input keywait DEV CODE
 *       Block until an EV_KEY event with key code CODE and value 1
 *       arrives on DEV, print "key CODE press", exit 0. One key, one
 *       press, no timing: the primitive for a key whose MEANING is
 *       already decided by the time it is reported.
 *
 *       Round 14g wrote it for KEY_POWER2 (356), which mainline patch
 *       0031 puts on the BD71828's own MID push. The PMIC measures that
 *       hold in hardware and reports the answer as a key, so there is
 *       nothing here to time and nothing to classify. Repeats (value 2)
 *       and releases (value 0) are ignored: what is being waited for is
 *       the arrival, and on an IRQ-only button the release arrives in
 *       the same instant anyway.
 *
 *   libra2-input parse XMIN XMAX YMIN YMAX
 *       The test harness (tests/43-input-helper.sh): read native
 *       input_event structs on stdin until EOF, run the exact decode
 *       "next" runs, print every resulting token. No ioctls, no
 *       devices, so the bench can feed synthetic streams and assert.
 *
 *   libra2-input stamp DEV [DEV...]
 *       Round 6a-1's latency-harness half: hold the named nodes open
 *       and print one line per notable event, using the EVENT'S OWN
 *       kernel timestamp on CLOCK_MONOTONIC:
 *         stamp SEC.USEC DEVBASENAME key CODE VALUE
 *         stamp SEC.USEC DEVBASENAME mt VALUE
 *       (key = every EV_KEY: BTN_TOUCH 330, KEY_F23/F24 193/194,
 *       KEY_POWER 116...; mt = ABS_MT_TRACKING_ID, down != -1.)
 *       The clock, verified in the pinned tree: the input core stamps
 *       events with ktime_get() = CLOCK_MONOTONIC and converts
 *       (input_set_timestamp, drivers/input/input.c), but an evdev
 *       client DEFAULTS to the CLOCK_REALTIME conversion (the zeroed
 *       client's clk_type 0 = INPUT_CLK_REAL, drivers/input/evdev.c),
 *       so stamp issues EVIOCSCLOCKID(CLOCK_MONOTONIC) on every node
 *       -- after which these timestamps and the kernel's epdc-trace
 *       lines (patch 0010, ktime_get_ns) share one clock, ns for ns.
 *       Runs until killed; tools/latency-probe.sh holds it as a child
 *       and reaps it, the section 27 capture discipline.
 *
 * Timestamps: input_event carries struct timeval stamped by the kernel;
 * classification uses those, so "parse" is deterministic on the bench and
 * "next"/"powerwait" agree with the kernel's own clock in the field.
 */

#include <errno.h>
#include <fcntl.h>
#include <linux/input.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#define LONG_MS 800 /* press >= this is "long" (launch / back gestures) */

#define BITS_PER_LONG_BITS (8 * sizeof(unsigned long))
#define NLONGS(x) (((x) + BITS_PER_LONG_BITS - 1) / BITS_PER_LONG_BITS)

static int bit_set(const unsigned long *bits, unsigned int bit)
{
	return (bits[bit / BITS_PER_LONG_BITS] >>
		(bit % BITS_PER_LONG_BITS)) & 1UL;
}

/* --- find ------------------------------------------------------------- */

static int node_matches(int fd, const char *what)
{
	unsigned long absbits[NLONGS(ABS_MAX + 1)];
	unsigned long keybits[NLONGS(KEY_MAX + 1)];

	memset(absbits, 0, sizeof(absbits));
	memset(keybits, 0, sizeof(keybits));
	/* A node with no EV_ABS/EV_KEY support answers with empty sets. */
	(void)ioctl(fd, EVIOCGBIT(EV_ABS, sizeof(absbits)), absbits);
	(void)ioctl(fd, EVIOCGBIT(EV_KEY, sizeof(keybits)), keybits);

	if (strcmp(what, "touch") == 0)
		return bit_set(absbits, ABS_MT_POSITION_X);
	if (strcmp(what, "pagekeys") == 0)
		return bit_set(keybits, KEY_F23) && bit_set(keybits, KEY_F24);
	if (strcmp(what, "powerkey") == 0)
		return bit_set(keybits, KEY_POWER) &&
		       !bit_set(absbits, ABS_MT_POSITION_X);
	return 0;
}

static int cmd_find(const char *what)
{
	char path[32];
	int i;

	for (i = 0; i < 32; i++) {
		int fd;

		snprintf(path, sizeof(path), "/dev/input/event%d", i);
		fd = open(path, O_RDONLY | O_NONBLOCK);
		if (fd < 0)
			continue;
		if (node_matches(fd, what)) {
			close(fd);
			printf("%s\n", path);
			return 0;
		}
		close(fd);
	}
	fprintf(stderr, "libra2-input: no %s device found\n", what);
	return 1;
}

/* --- the decode core (shared by next and parse) ------------------------ */

struct decode_state {
	/* touch */
	int have_x, have_y;
	int32_t x, y;
	int touch_down;
	/* page keys: press timestamps in ms, 0 = not pressed */
	int64_t f23_down_ms;
	int64_t f24_down_ms;
	/* axis ranges for the percent conversion */
	int32_t xmin, xmax, ymin, ymax;
};

static int64_t ev_ms(const struct input_event *ev)
{
	return (int64_t)ev->input_event_sec * 1000 +
	       (int64_t)ev->input_event_usec / 1000;
}

static int pct(int32_t v, int32_t lo, int32_t hi)
{
	int64_t span = (int64_t)hi - lo;
	int64_t p;

	if (span <= 0)
		return 0;
	p = ((int64_t)v - lo) * 100 / span;
	if (p < 0)
		p = 0;
	if (p > 99)
		p = 99;
	return (int)p;
}

/*
 * Feed one event; if it completes a user action, write the token into out
 * (size outsz) and return 1. Returns 0 otherwise.
 */
static int decode_event(struct decode_state *st, const struct input_event *ev,
			char *out, size_t outsz)
{
	if (ev->type == EV_ABS) {
		/* Single-touch emulation, present per section 28. */
		if (ev->code == ABS_X) {
			st->x = ev->value;
			st->have_x = 1;
		} else if (ev->code == ABS_Y) {
			st->y = ev->value;
			st->have_y = 1;
		}
		return 0;
	}

	if (ev->type != EV_KEY)
		return 0;

	if (ev->code == BTN_TOUCH) {
		if (ev->value == 1) {
			st->touch_down = 1;
			return 0;
		}
		/* Release: a tap is where the finger last was. */
		if (st->touch_down && st->have_x && st->have_y) {
			st->touch_down = 0;
			snprintf(out, outsz, "tap %d %d",
				 pct(st->x, st->xmin, st->xmax),
				 pct(st->y, st->ymin, st->ymax));
			return 1;
		}
		st->touch_down = 0;
		return 0;
	}

	if (ev->code == KEY_F23 || ev->code == KEY_F24) {
		int64_t *down = (ev->code == KEY_F23) ? &st->f23_down_ms
						      : &st->f24_down_ms;
		const char *name = (ev->code == KEY_F23) ? "pageup"
							 : "pagedown";

		if (ev->value == 1) {
			*down = ev_ms(ev);
			return 0;
		}
		if (ev->value == 2) /* autorepeat: not a new press */
			return 0;
		/* Release without a seen press: an earlier invocation
		 * consumed the press; not ours to report. */
		if (*down == 0)
			return 0;
		snprintf(out, outsz, "key %s %s", name,
			 (ev_ms(ev) - *down >= LONG_MS) ? "long" : "short");
		*down = 0;
		return 1;
	}

	return 0;
}

/* --- next -------------------------------------------------------------- */

static void axis_range(int fd, unsigned int axis, int32_t *lo, int32_t *hi)
{
	struct input_absinfo info;

	if (ioctl(fd, EVIOCGABS(axis), &info) == 0 &&
	    info.maximum > info.minimum) {
		*lo = info.minimum;
		*hi = info.maximum;
	} else {
		*lo = 0;
		*hi = 1; /* pct() degrades to 0 rather than dividing by 0 */
	}
}

static int cmd_next(const char *touchpath, const char *keypath)
{
	struct decode_state st;
	struct pollfd fds[2];
	char token[64];

	memset(&st, 0, sizeof(st));

	fds[0].fd = open(touchpath, O_RDONLY);
	fds[1].fd = open(keypath, O_RDONLY);
	if (fds[0].fd < 0 && fds[1].fd < 0) {
		fprintf(stderr, "libra2-input: cannot open %s nor %s\n",
			touchpath, keypath);
		return 1;
	}
	fds[0].events = POLLIN;
	fds[1].events = POLLIN;

	if (fds[0].fd >= 0) {
		axis_range(fds[0].fd, ABS_X, &st.xmin, &st.xmax);
		axis_range(fds[0].fd, ABS_Y, &st.ymin, &st.ymax);
	}

	for (;;) {
		int i, n;

		n = poll(fds, 2, -1);
		if (n < 0) {
			if (errno == EINTR)
				continue;
			return 1;
		}
		for (i = 0; i < 2; i++) {
			struct input_event ev;
			ssize_t r;

			if (fds[i].fd < 0 || !(fds[i].revents & POLLIN))
				continue;
			r = read(fds[i].fd, &ev, sizeof(ev));
			if (r != (ssize_t)sizeof(ev))
				continue;
			if (decode_event(&st, &ev, token, sizeof(token))) {
				printf("%s\n", token);
				return 0;
			}
		}
	}
}

/* --- powerwait --------------------------------------------------------- */

static int cmd_powerwait(const char *path, long hold_ms)
{
	int fd = open(path, O_RDONLY);
	int64_t down_ms = 0;

	if (fd < 0) {
		fprintf(stderr, "libra2-input: cannot open %s\n", path);
		return 1;
	}

	for (;;) {
		struct pollfd pfd = { .fd = fd, .events = POLLIN };
		int timeout = -1;
		int n;

		if (down_ms != 0)
			timeout = (int)hold_ms; /* re-armed on each event */
		n = poll(&pfd, 1, timeout);
		if (n < 0) {
			if (errno == EINTR)
				continue;
			close(fd);
			return 1;
		}
		if (n == 0) {
			/* Timeout while held: quiet this long means the key
			 * is still down and the hold threshold has passed. */
			if (down_ms != 0) {
				printf("power long\n");
				close(fd);
				return 0;
			}
			continue;
		}
		{
			struct input_event ev;
			ssize_t r = read(fd, &ev, sizeof(ev));

			if (r != (ssize_t)sizeof(ev))
				continue;
			if (ev.type != EV_KEY || ev.code != KEY_POWER)
				continue;
			if (ev.value == 1) {
				down_ms = ev_ms(&ev);
			} else if (ev.value == 0) {
				if (down_ms != 0 &&
				    ev_ms(&ev) - down_ms >= hold_ms) {
					printf("power long\n");
					close(fd);
					return 0;
				}
				down_ms = 0;
			}
		}
	}
}

/* --- keywait ----------------------------------------------------------- */

/*
 * Block until one press of one key code.
 *
 * A blocking read rather than a poll, because there is no timeout to wait
 * for: unlike powerwait, nothing here is measured, so there is no clock in
 * it at all. A read that fails is reported and is fatal to this invocation;
 * the caller decides whether to try again, which is what S46libra2-powerkey's
 * loop does.
 */
static int cmd_keywait(const char *path, unsigned int code)
{
	int fd = open(path, O_RDONLY);

	if (fd < 0) {
		fprintf(stderr, "libra2-input: cannot open %s\n", path);
		return 1;
	}

	for (;;) {
		struct input_event ev;
		ssize_t r = read(fd, &ev, sizeof(ev));

		if (r != (ssize_t)sizeof(ev)) {
			if (r < 0 && errno == EINTR)
				continue;
			fprintf(stderr,
				"libra2-input: %s stopped reading cleanly\n",
				path);
			close(fd);
			return 1;
		}
		if (ev.type != EV_KEY || ev.code != code || ev.value != 1)
			continue;
		printf("key %u press\n", code);
		close(fd);
		return 0;
	}
}

/* --- stamp (the round 6a-1 latency harness) ---------------------------- */

#define STAMP_MAX_DEVS 8

static const char *base_name(const char *path)
{
	const char *s = strrchr(path, '/');

	return s ? s + 1 : path;
}

/* Set from the SIGTERM/SIGINT handler and read by the stamp loop. Nothing
 * else may be done in a handler: volatile sig_atomic_t is the only thing
 * the C standard lets one touch. */
static volatile sig_atomic_t stamp_stopping;

static void stamp_stop(int sig)
{
	(void)sig;
	stamp_stopping = 1;
}

static int cmd_stamp(int ndev, char **paths)
{
	struct pollfd fds[STAMP_MAX_DEVS];
	const char *names[STAMP_MAX_DEVS];
	int clk = CLOCK_MONOTONIC;
	int opened = 0;
	int i;

	if (ndev > STAMP_MAX_DEVS)
		ndev = STAMP_MAX_DEVS;

	for (i = 0; i < ndev; i++) {
		fds[i].fd = open(paths[i], O_RDONLY);
		fds[i].events = POLLIN;
		names[i] = base_name(paths[i]);
		if (fds[i].fd < 0) {
			fprintf(stderr, "libra2-input: cannot open %s\n",
				paths[i]);
			continue;
		}
		/* The whole point: without this the node hands out the
		 * CLOCK_REALTIME conversion (evdev's zeroed default) and
		 * nothing correlates with the kernel's ktime_get_ns
		 * trace. A node that refuses is unusable for latency
		 * work, so refusal is fatal, not degraded. */
		if (ioctl(fds[i].fd, EVIOCSCLOCKID, &clk) != 0) {
			fprintf(stderr,
				"libra2-input: EVIOCSCLOCKID(CLOCK_MONOTONIC) failed on %s\n",
				paths[i]);
			return 1;
		}
		opened++;
	}
	if (opened == 0) {
		fprintf(stderr, "libra2-input: stamp opened no devices\n");
		return 1;
	}

	/* Line-buffered: the runner kills this process to end a capture
	 * window, and a block-buffered tail would die with it.
	 *
	 * ROUND 7d, MEASURED. The round 7d brief carried this as a known
	 * defect -- "stamp block-buffers stdout and loses it on SIGTERM" --
	 * and on the flown image it does not reproduce. Driven on the dev
	 * unit with stdout redirected to a file and two injected key events:
	 * the file held all 70 bytes BEFORE the kill, and held the same 70
	 * bytes after it. This setvbuf works, on this musl.
	 *
	 * It is still not enough on its own, which is why the handler below
	 * exists. Line buffering is a property of a mode that any future
	 * edit can change without noticing, and the failure it would cause
	 * is silent: a capture that is simply short. The teardown below
	 * makes the guarantee structural instead -- SIGTERM and SIGINT end
	 * the loop and the stream is flushed on the way out -- so nothing is
	 * lost even if the buffering mode is ever wrong again. */
	setvbuf(stdout, NULL, _IOLBF, 0);

	/* The runner ends a capture window by killing this process, so the
	 * signal is the normal exit path and not an error. Default
	 * disposition terminates the process outright, which is what would
	 * discard a pending buffer; a flag plus the EINTR the poll below
	 * already handles turns it into an orderly return. Nothing but the
	 * flag is touched from the handler. */
	if (signal(SIGTERM, stamp_stop) == SIG_ERR ||
	    signal(SIGINT, stamp_stop) == SIG_ERR) {
		fprintf(stderr, "libra2-input: cannot install the stamp teardown handler\n");
		return 1;
	}

	while (!stamp_stopping) {
		int n = poll(fds, (nfds_t)ndev, -1);

		if (n < 0) {
			if (errno == EINTR)
				continue;
			break;
		}
		for (i = 0; i < ndev; i++) {
			struct input_event ev;
			ssize_t r;

			if (fds[i].fd < 0)
				continue;
			/* A node that goes away -- the device unbinds, or
			 * the driver is rmmod'ed mid-capture -- reports
			 * POLLERR/POLLHUP for ever and never POLLIN. The
			 * old loop treated that as "nothing to read" and
			 * spun at 100% CPU on the very core whose speed
			 * the capture is measuring. Close it instead:
			 * poll ignores a negative fd, so the remaining
			 * nodes carry on. */
			if (fds[i].revents & (POLLERR | POLLHUP | POLLNVAL)) {
				fprintf(stderr,
					"libra2-input: %s went away mid-capture\n",
					names[i]);
				close(fds[i].fd);
				fds[i].fd = -1;
				opened--;
				continue;
			}
			if (!(fds[i].revents & POLLIN))
				continue;
			r = read(fds[i].fd, &ev, sizeof(ev));
			if (r != (ssize_t)sizeof(ev)) {
				if (r < 0 && (errno == EAGAIN || errno == EINTR))
					continue;
				/* A short or failed read on an evdev node
				 * means the node is not usable any more;
				 * the same reasoning as the hangup above. */
				fprintf(stderr,
					"libra2-input: %s stopped reading cleanly\n",
					names[i]);
				close(fds[i].fd);
				fds[i].fd = -1;
				opened--;
				continue;
			}
			if (ev.type == EV_KEY)
				printf("stamp %lld.%06lld %s key %u %d\n",
				       (long long)ev.input_event_sec,
				       (long long)ev.input_event_usec,
				       names[i], ev.code, ev.value);
			else if (ev.type == EV_ABS &&
				 ev.code == ABS_MT_TRACKING_ID)
				printf("stamp %lld.%06lld %s mt %d\n",
				       (long long)ev.input_event_sec,
				       (long long)ev.input_event_usec,
				       names[i], ev.value);
		}
		/* Every node closed: there is nothing left to stamp, and
		 * blocking in poll() on an empty set would hang the runner
		 * until it resorted to SIGKILL -- which is the one signal
		 * the teardown cannot catch. */
		if (opened == 0) {
			fprintf(stderr,
				"libra2-input: every stamped node has gone\n");
			break;
		}
	}

	/* The point of all of the above. */
	fflush(stdout);
	return 0;
}

/* --- parse (the bench harness) ----------------------------------------- */

static int cmd_parse(int32_t xmin, int32_t xmax, int32_t ymin, int32_t ymax)
{
	struct decode_state st;
	struct input_event ev;
	char token[64];

	memset(&st, 0, sizeof(st));
	st.xmin = xmin;
	st.xmax = xmax;
	st.ymin = ymin;
	st.ymax = ymax;

	while (fread(&ev, sizeof(ev), 1, stdin) == 1) {
		if (decode_event(&st, &ev, token, sizeof(token)))
			printf("%s\n", token);
	}
	return 0;
}

/* --- main -------------------------------------------------------------- */

static void usage(void)
{
	fprintf(stderr,
		"usage: libra2-input find touch|pagekeys|powerkey\n"
		"       libra2-input next TOUCHDEV KEYDEV\n"
		"       libra2-input powerwait POWERDEV HOLD_MS\n"
		"       libra2-input keywait DEV CODE\n"
		"       libra2-input parse XMIN XMAX YMIN YMAX\n"
		"       libra2-input stamp DEV [DEV...]\n");
}

int main(int argc, char **argv)
{
	if (argc >= 3 && strcmp(argv[1], "find") == 0)
		return cmd_find(argv[2]);
	if (argc >= 4 && strcmp(argv[1], "next") == 0)
		return cmd_next(argv[2], argv[3]);
	if (argc >= 4 && strcmp(argv[1], "powerwait") == 0) {
		long ms = strtol(argv[3], NULL, 10);

		if (ms <= 0) {
			usage();
			return 2;
		}
		return cmd_powerwait(argv[2], ms);
	}
	if (argc >= 4 && strcmp(argv[1], "keywait") == 0) {
		char *end = NULL;
		long code = strtol(argv[3], &end, 10);

		/* KEY_RESERVED is 0 and nothing ever reports it, so the range
		 * starts at 1. KEY_MAX is the kernel's own ceiling: a code
		 * above it cannot be in an evdev event at all, and a caller
		 * that asks for one has made a mistake worth saying so. */
		if (end == argv[3] || *end != '\0' || code < 1 ||
		    code > KEY_MAX) {
			usage();
			return 2;
		}
		return cmd_keywait(argv[2], (unsigned int)code);
	}
	if (argc >= 3 && strcmp(argv[1], "stamp") == 0)
		return cmd_stamp(argc - 2, argv + 2);
	if (argc >= 6 && strcmp(argv[1], "parse") == 0)
		return cmd_parse((int32_t)strtol(argv[2], NULL, 10),
				 (int32_t)strtol(argv[3], NULL, 10),
				 (int32_t)strtol(argv[4], NULL, 10),
				 (int32_t)strtol(argv[5], NULL, 10));
	usage();
	return 2;
}
