/*
 * libra2-orientd - the orientation daemon for libra2-linux.
 *
 * One program owns the accelerometer and two things read what it decides. It
 * polls the KX122 through IIO sysfs at 4 Hz, applies the mount matrix the
 * device tree exports, classifies the gravity vector with stock's own tilt
 * numbers, and on every change - and only on a change - it does three things:
 *
 *   1. writes the orientation to /run/libra2-orientation, atomically,
 *   2. sends SIGUSR1 to the launcher, which means "the panel is not where you
 *      left it, draw one whole frame",
 *   3. emits the NTX EV_MSC MSC_RAW code from its own uinput device, which is
 *      the vocabulary KOReader already speaks.
 *
 * Every decision comes out of orientd_core.c, which has no I/O in it and is
 * unit tested on the build host; this file is the loop and the actions. The
 * contract both consumers read is docs/apps.md section 10, and the research
 * behind every number is docs/orientation-survey.md.
 *
 * IT DOES NOT DRAW, and it does not decide whether the screen should turn.
 * The reader's "Auto rotate" switch is the launcher's, held on the card
 * (docs/apps.md section 10); S48libra2-orientd reads the same switch to decide
 * whether to start this daemon at all. A daemon that is running publishes what
 * the device is doing; what is done about it belongs to whoever is drawing.
 *
 * Nothing here blocks the boot: S48libra2-orientd starts it in the background
 * and does not wait for it.
 */

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

#include <linux/input.h>
#include <linux/uinput.h>

#include "orientd_core.h"
#include "orientd_sysfs.h"

#ifndef LIBRA2_ORIENTD_VERSION
#define LIBRA2_ORIENTD_VERSION "unknown"
#endif

/*
 * 250 ms, four samples a second.
 *
 * The chip's own output data rate at the driver default is well above this and
 * it draws tens of microamps, so the cost of the poll is the wake-up, not the
 * reading. Four a second with the three-sample hold in the core makes a
 * deliberate turn take 750 ms to act on, which is about the time this panel
 * needs to redraw anyway.
 */
#define OD_DEFAULT_INTERVAL_MS 250

struct od_opts {
	const char *log_path;
	const char *orientation_file;
	const char *launcher_name;
	const char *uinput_path;
	const char *pidfile;
	int interval_ms;
	int background;
	int dry_run;
	int verbose;
	int probe;
	/* -E: never use the accelerometer's own orientation event, poll. */
	int no_events;
	/*
	 * TEST MODE, and it says so in the log every time it is used.
	 *
	 * With this set the uinput path is opened and written to but the
	 * UI_SET_EVBIT / UI_DEV_SETUP / UI_DEV_CREATE sequence is skipped, so
	 * the path can be a fifo on a build host that has no /dev/uinput and
	 * no right to create input devices. It exists because the alternative
	 * - deciding to skip the ioctls when they fail - would mean a device
	 * whose real uinput node was broken looked exactly like a working one.
	 */
	int uinput_raw;
};

static volatile sig_atomic_t want_stop;

static FILE *log_stream;
static int log_to_stderr = 1;

static void on_stop(int sig)
{
	(void)sig;
	want_stop = 1;
}

static void timestamp(char *buf, size_t len)
{
	time_t now = time(NULL);
	struct tm tm;

	if (localtime_r(&now, &tm) == NULL || strftime(buf, len, "%Y-%m-%dT%H:%M:%S", &tm) == 0)
		snprintf(buf, len, "0000-00-00T00:00:00");
}

#if defined(__GNUC__)
__attribute__((format(printf, 1, 2)))
#endif
static void say(const char *fmt, ...)
{
	char stamp[32];
	va_list ap;

	timestamp(stamp, sizeof(stamp));

	if (log_to_stderr) {
		va_start(ap, fmt);
		fprintf(stderr, "%s orientd: ", stamp);
		vfprintf(stderr, fmt, ap);
		fputc('\n', stderr);
		va_end(ap);
	}
	if (log_stream != NULL) {
		va_start(ap, fmt);
		fprintf(log_stream, "%s orientd: ", stamp);
		vfprintf(log_stream, fmt, ap);
		fputc('\n', log_stream);
		fflush(log_stream);
		va_end(ap);
	}
}

static long long now_ms(void)
{
	struct timespec ts;

	if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
		return 0;
	return (long long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

/* ------------------------------------------------------------------------ */
/* The uinput device                                                        */
/* ------------------------------------------------------------------------ */

/*
 * EV_MSC with MSC_RAW and nothing else.
 *
 * DELIBERATELY NOT a keyboard. It would be easy to add KEY_F23 and KEY_F24
 * here and be adopted by KOReader's scan with no patch at all, and it would be
 * wrong twice: a second device claiming to be the page buttons could win the
 * ntx_fd slot where KOReader tweaks key repeat, and it would be a lie about
 * what this device is. FBInk classifies a node that advertises MSC_RAW as
 * INPUT_ROTATION_EVENT (fbink_input_scan.c:317-331), which is what it is, and
 * the one-token change to KOReader patch 0002 is what lets that class through.
 *
 * The launcher will not pick it up either: its scan wants KEY_F23/F24 or the
 * touch bits (src/input.rs:41-42, :392), and this device has neither.
 */
/*
 * THE OLD uinput API, and that is a decision rather than an oversight.
 *
 * Since 4.5 there has been UI_DEV_SETUP with struct uinput_setup, which is
 * tidier. It cannot be used here: Buildroot's sysroot for this rootfs carries
 * the VENDOR kernel's 4.1.15 headers, and neither the ioctl nor the struct
 * exists in them, so a build with UI_DEV_SETUP in it does not compile at all
 * (MEASURED, round 8d). The legacy sequence below - declare the bits, write a
 * struct uinput_user_dev, then UI_DEV_CREATE - is understood by every kernel
 * from 2.6 to the 7.1 this device runs, so it is the one that works on both
 * sides of the headers question.
 *
 * struct uinput_user_dev is sized by ABS_CNT, which the kernel and these
 * headers both put at 64, so the write is the size the kernel expects. If that
 * ever stops being true the write fails with EINVAL and this says so.
 */
static int uinput_open(const struct od_opts *opts)
{
	struct uinput_user_dev dev;
	ssize_t w;
	int fd;

	/* File-only consumers need no synthetic input device. */
	if (opts->uinput_path[0] == '\0')
		return -1;
	fd = open(opts->uinput_path, O_WRONLY | O_NONBLOCK);
	if (fd < 0) {
		say("cannot open %s: %s - no rotation events will be emitted, and KOReader will not follow the device",
		    opts->uinput_path, strerror(errno));
		return -1;
	}

	if (opts->uinput_raw) {
		say("TEST MODE: writing raw event records to %s and creating no input device",
		    opts->uinput_path);
		return fd;
	}

	if (ioctl(fd, UI_SET_EVBIT, EV_MSC) < 0 ||
	    ioctl(fd, UI_SET_MSCBIT, MSC_RAW) < 0) {
		say("cannot declare EV_MSC/MSC_RAW on %s: %s", opts->uinput_path,
		    strerror(errno));
		close(fd);
		return -1;
	}

	memset(&dev, 0, sizeof(dev));
	dev.id.bustype = BUS_VIRTUAL;
	/*
	 * Zeros for vendor, product and version. This is not a Kionix part
	 * pretending to be on a bus; it is a virtual node carrying decisions,
	 * and inventing an identifier for it would put a made-up number in
	 * every input listing on the device.
	 */
	snprintf(dev.name, sizeof(dev.name), "libra2-orientation");

	w = write(fd, &dev, sizeof(dev));
	if (w != (ssize_t)sizeof(dev)) {
		say("cannot describe the uinput device on %s: %s", opts->uinput_path,
		    w < 0 ? strerror(errno) : "short write");
		close(fd);
		return -1;
	}
	if (ioctl(fd, UI_DEV_CREATE) < 0) {
		say("UI_DEV_CREATE failed on %s: %s", opts->uinput_path, strerror(errno));
		close(fd);
		return -1;
	}
	say("created the uinput device \"libra2-orientation\", EV_MSC MSC_RAW only");
	return fd;
}

static void uinput_close(const struct od_opts *opts, int fd)
{
	if (fd < 0)
		return;
	if (!opts->uinput_raw)
		ioctl(fd, UI_DEV_DESTROY);
	close(fd);
}

/*
 * One MSC_RAW code out of the node, packed by the core so the byte layout is
 * the tested one.
 */
static void uinput_emit(const struct od_opts *opts, int fd, int code, const char *what)
{
	unsigned char buf[2 * OD_EVENT_WIRE_SIZE];
	size_t n;
	ssize_t w;

	if (code == 0)
		return;
	if (opts->dry_run) {
		say("dry run, not emitting: MSC_RAW 0x%02x (%s)", code, what);
		return;
	}
	if (fd < 0)
		return;

	n = od_pack_msc_raw(buf, sizeof(buf), code);
	if (n == 0) {
		say("could not pack an MSC_RAW event, which cannot happen with a fixed buffer");
		return;
	}
	w = write(fd, buf, n);
	if (w < 0)
		say("cannot write MSC_RAW 0x%02x to %s: %s", code, opts->uinput_path,
		    strerror(errno));
	else if ((size_t)w != n)
		say("short write of an MSC_RAW event: %ld of %lu bytes", (long)w,
		    (unsigned long)n);
	else
		say("MSC_RAW 0x%02x emitted (%s)", code, what);
}

/* ------------------------------------------------------------------------ */
/* The file and the signal                                                  */
/* ------------------------------------------------------------------------ */

static void signal_launcher(const struct od_opts *opts, const struct od_paths *paths)
{
	int pid;

	if (opts->launcher_name == NULL || opts->launcher_name[0] == '\0')
		return;

	pid = od_find_process(paths, opts->launcher_name);
	if (pid < 0) {
		say("no %s is running, so nothing was signalled; the file is there for whoever starts next",
		    opts->launcher_name);
		return;
	}
	if (opts->dry_run) {
		say("dry run, not signalling: SIGUSR1 to %s (pid %d)",
		    opts->launcher_name, pid);
		return;
	}
	if (kill(pid, SIGUSR1) != 0)
		say("could not send SIGUSR1 to %s (pid %d): %s", opts->launcher_name,
		    pid, strerror(errno));
	else
		say("SIGUSR1 sent to %s (pid %d)", opts->launcher_name, pid);
}

/*
 * Publish the orientation and poke the launcher.
 *
 * Written to a sibling file and renamed, so a reader woken by the signal
 * cannot catch a half-written token: rename is atomic within a directory and
 * /run is one tmpfs. One line, one token, and nothing else, because the
 * launcher has to parse it and a format with room for opinions is a format
 * that will grow one. This is the same shape libra2-powerd publishes a low
 * battery in (docs/apps.md section 7) and deliberately so.
 */
static void publish(const struct od_opts *opts, const struct od_paths *paths,
		    enum od_orientation o)
{
	const char *token = od_orientation_token(o);
	char tmp[PATH_MAX];
	FILE *f;

	if (token == NULL)
		return;

	if (opts->orientation_file == NULL || opts->orientation_file[0] == '\0')
		return;

	if (opts->dry_run) {
		say("dry run, not writing: %s = %s", opts->orientation_file, token);
		signal_launcher(opts, paths);
		return;
	}

	if (snprintf(tmp, sizeof(tmp), "%s.new", opts->orientation_file) >=
	    (int)sizeof(tmp)) {
		say("%s is too long a path to write atomically", opts->orientation_file);
		return;
	}

	f = fopen(tmp, "w");
	if (f == NULL) {
		say("cannot write %s: %s", tmp, strerror(errno));
		return;
	}
	fprintf(f, "%s\n", token);
	if (fclose(f) != 0) {
		say("cannot finish writing %s: %s", tmp, strerror(errno));
		unlink(tmp);
		return;
	}
	if (rename(tmp, opts->orientation_file) != 0) {
		say("cannot rename %s to %s: %s", tmp, opts->orientation_file,
		    strerror(errno));
		unlink(tmp);
		return;
	}
	say("wrote %s to %s", token, opts->orientation_file);
	signal_launcher(opts, paths);
}

/* ------------------------------------------------------------------------ */
/* Startup                                                                  */
/* ------------------------------------------------------------------------ */

/* ------------------------------------------------------------------------ */
/* The Paper Pure's orientation event                                        */
/* ------------------------------------------------------------------------ */

/*
 * NO POLLING WHERE THE CHIP WILL SAY (23 September 2026).
 *
 * Measured awake on the Paper Pure, this daemon's 4 Hz poll was about sixty
 * wakes a second: the ST driver's one-shot read powers the LIS2DW12 up and
 * sleeps 3/ODR per axis, so the sensor was on about three quarters of the time
 * and the I2C controller never runtime-suspended. reMarkable's driver runs the
 * chip's own 4D orientation engine instead and reports each change as an
 * event on the lis2dw12_orientation device, which is what stock rotates on.
 * Where that device exists this daemon enables the event, decides the
 * starting orientation from a few ordinary samples, and then sleeps in poll()
 * until the chip reports a turn. Polling stays for every other board.
 */
#define OD_RM_ORIENTATION_DEVICE "lis2dw12_orientation"
/* The most ordinary samples taken to decide the starting orientation before
 * the daemon hands over to the chip's event: three seconds at 4 Hz. */
#define OD_EVENT_START_SAMPLES 12
#ifndef IIO_GET_EVENT_FD_IOCTL
#define IIO_GET_EVENT_FD_IOCTL _IOR('i', 0x90, int)
#endif

struct od_iio_event {
	unsigned long long id;
	long long timestamp;
};

struct od_event_source {
	char dir[512];
	char enable_rel[1024];
	int dev_fd;
	int event_fd;
};

static int event_start(const struct od_paths *paths, struct od_event_source *ev)
{
	const char *base;
	char node[PATH_MAX];

	ev->dev_fd = -1;
	ev->event_fd = -1;
	if (od_find_named(paths, OD_RM_ORIENTATION_DEVICE, ev->dir, sizeof(ev->dir)) != 0)
		return -1;
	if (od_find_event_switch(paths, ev->dir, ev->enable_rel, sizeof(ev->enable_rel)) != 0) {
		say("%s has no event switch: %s - polling instead", ev->dir, strerror(errno));
		return -1;
	}
	base = strrchr(ev->dir, '/');
	base = base != NULL ? base + 1 : ev->dir;
	if (snprintf(node, sizeof(node), "%s/dev/%s", paths->root, base) >= (int)sizeof(node))
		return -1;
	ev->dev_fd = open(node, O_RDONLY | O_CLOEXEC);
	if (ev->dev_fd < 0) {
		say("cannot open %s: %s - polling instead", node, strerror(errno));
		return -1;
	}
	if (ioctl(ev->dev_fd, IIO_GET_EVENT_FD_IOCTL, &ev->event_fd) < 0 || ev->event_fd < 0) {
		say("no event descriptor from %s: %s - polling instead", node, strerror(errno));
		close(ev->dev_fd);
		ev->dev_fd = -1;
		ev->event_fd = -1;
		return -1;
	}
	if (od_write_file(paths->root, ev->enable_rel, "1\n") != 0) {
		say("cannot enable %s: %s - polling instead", ev->enable_rel, strerror(errno));
		close(ev->event_fd);
		close(ev->dev_fd);
		ev->dev_fd = -1;
		ev->event_fd = -1;
		return -1;
	}
	say("the chip reports turns itself: %s enabled, so this daemon waits for them rather than polling",
	    ev->enable_rel);
	return 0;
}

static void event_stop(const struct od_paths *paths, struct od_event_source *ev)
{
	if (ev->event_fd >= 0) {
		if (od_write_file(paths->root, ev->enable_rel, "0\n") != 0)
			say("cannot disable %s: %s", ev->enable_rel, strerror(errno));
		close(ev->event_fd);
	}
	if (ev->dev_fd >= 0)
		close(ev->dev_fd);
	ev->event_fd = -1;
	ev->dev_fd = -1;
}

static void usage(FILE *out)
{
	fprintf(out,
		"libra2-orientd %s - the orientation daemon for libra2-linux\n"
		"\n"
		"usage: libra2-orientd [options]\n"
		"\n"
		"  -r DIR    prefix every sysfs and proc path with DIR (testing)\n"
		"  -d DIR    the IIO devices directory (default /sys/bus/iio/devices)\n"
		"  -o FILE   where the orientation is published\n"
		"  -L NAME   the launcher process signalled with SIGUSR1 about it\n"
		"  -U FILE   the uinput node (default /dev/uinput)\n"
		"  -R        write raw event records to -U and create no device (testing)\n"
		"  -t MS     poll interval in milliseconds (default %d)\n"
		"  -E        poll even where the chip reports turns as events\n"
		"  -l FILE   a log to append to\n"
		"  -p FILE   write the pid here\n"
		"  -B        fork into the background\n"
		"  -n        decide and log, but write, signal and emit nothing\n"
		"  -v        print every sample, not only the changes\n"
		"  -P        --probe: print one reading and the decision, then exit\n"
		"  -V        print the version and exit\n"
		"  -h        this\n"
		"\n"
		"SIGTERM and SIGINT stop cleanly.\n",
		LIBRA2_ORIENTD_VERSION, OD_DEFAULT_INTERVAL_MS);
}

static int write_pidfile(const char *path)
{
	FILE *f = fopen(path, "w");

	if (f == NULL) {
		say("cannot write the pidfile %s: %s", path, strerror(errno));
		return -1;
	}
	fprintf(f, "%ld\n", (long)getpid());
	fclose(f);
	return 0;
}

/*
 * --probe: what the sensor says right now, in every frame it is said in.
 *
 * This is the acceptance tool for the six-position check in
 * docs/orientation-survey.md section 5.2. Turning the device by hand and
 * reading three raw counts tells nobody whether the mount matrix is right;
 * printing the raw vector, the matrixed one and the decision in one line does.
 */
static int run_probe(const struct od_opts *opts, const struct od_paths *paths)
{
	char dir[512], name[128];
	struct od_matrix mx;
	struct od_config cfg;
	struct od_core core;
	struct od_decision dec;
	double scale = 1.0;
	double raw[3], dev[3];

	if (od_find_device(paths, dir, sizeof(dir), name, sizeof(name)) != 0) {
		fprintf(stderr, "orientd: no accelerometer under %s: %s\n",
			paths->iio_dir, strerror(errno));
		return 1;
	}
	printf("device   %s (%s)\n", dir, name);

	if (od_read_scale(paths, dir, &scale) != 0) {
		printf("scale    unreadable (%s), using 1.0\n", strerror(errno));
		scale = 1.0;
	} else {
		printf("scale    %g\n", scale);
	}

	if (od_read_mount_matrix(paths, dir, &mx) != 0) {
		printf("matrix   unreadable (%s), using the identity\n", strerror(errno));
		od_matrix_identity(&mx);
	} else {
		printf("matrix   %g %g %g / %g %g %g / %g %g %g\n", mx.m[0], mx.m[1],
		       mx.m[2], mx.m[3], mx.m[4], mx.m[5], mx.m[6], mx.m[7], mx.m[8]);
	}

	if (od_read_sample(paths, dir, scale, raw) != 0) {
		fprintf(stderr, "orientd: cannot read a sample: %s\n", strerror(errno));
		return 1;
	}
	od_matrix_apply(&mx, raw, dev);

	printf("chip     %8.3f %8.3f %8.3f\n", raw[0], raw[1], raw[2]);
	printf("device   %8.3f %8.3f %8.3f\n", dev[0], dev[1], dev[2]);

	od_config_defaults(&cfg);
	/*
	 * One sample is all a probe takes, so the hold has to be one too or
	 * the probe would print "nothing decided" for a device being held
	 * perfectly still in an unambiguous orientation. The dead band and the
	 * hysteresis are untouched: those are the numbers being checked.
	 */
	cfg.hold_samples = 1;
	od_core_init(&core, &cfg);
	od_core_feed(&core, dev, &dec);

	printf("magnitude %.3f\n", dec.magnitude);
	printf("decision %s%s\n",
	       od_orientation_token(dec.orientation) != NULL
		       ? od_orientation_token(dec.orientation)
		       : "none (inside the dead band, so the last one would hold)",
	       dec.face == OD_FACE_UP ? ", lying face up"
	       : dec.face == OD_FACE_DOWN ? ", lying face down"
					  : "");
	(void)opts;
	return 0;
}

int main(int argc, char **argv)
{
	struct od_opts opts;
	struct od_paths paths;
	struct od_config cfg;
	struct od_core core;
	struct od_matrix mx;
	char dir[512], name[128];
	double scale = 1.0;
	int uinput_fd = -1;
	int opt;
	long long complained_at = 0;
	int read_failures = 0;
	struct od_event_source ev;
	int events;

	memset(&opts, 0, sizeof(opts));
	opts.orientation_file = "/run/libra2-orientation";
	opts.launcher_name = "libra2-launcher2";
	opts.uinput_path = "/dev/uinput";
	opts.interval_ms = OD_DEFAULT_INTERVAL_MS;
	od_paths_defaults(&paths);

	while ((opt = getopt(argc, argv, "r:d:o:L:U:Rt:El:p:BnvPVh")) != -1) {
		switch (opt) {
		case 'r': paths.root = optarg; break;
		case 'd': paths.iio_dir = optarg; break;
		case 'o': opts.orientation_file = optarg; break;
		case 'L': opts.launcher_name = optarg; break;
		case 'U': opts.uinput_path = optarg; break;
		case 'R': opts.uinput_raw = 1; break;
		case 't': opts.interval_ms = atoi(optarg); break;
		case 'E': opts.no_events = 1; break;
		case 'l': opts.log_path = optarg; break;
		case 'p': opts.pidfile = optarg; break;
		case 'B': opts.background = 1; break;
		case 'n': opts.dry_run = 1; break;
		case 'v': opts.verbose = 1; break;
		case 'P': opts.probe = 1; break;
		case 'V':
			printf("libra2-orientd %s\n", LIBRA2_ORIENTD_VERSION);
			return 0;
		case 'h':
			usage(stdout);
			return 0;
		default:
			usage(stderr);
			return 2;
		}
	}
	if (optind < argc) {
		fprintf(stderr, "orientd: unexpected argument: %s\n", argv[optind]);
		usage(stderr);
		return 2;
	}
	if (opts.interval_ms <= 0) {
		fprintf(stderr, "orientd: -t wants a positive number of milliseconds\n");
		return 2;
	}

	if (opts.probe)
		return run_probe(&opts, &paths);

	if (opts.background) {
		pid_t pid = fork();

		if (pid < 0) {
			fprintf(stderr, "orientd: fork failed: %s\n", strerror(errno));
			return 1;
		}
		if (pid > 0)
			return 0;
		if (setsid() < 0)
			fprintf(stderr, "orientd: setsid failed: %s\n", strerror(errno));
		log_to_stderr = 0;
		if (freopen("/dev/null", "r", stdin) == NULL ||
		    freopen("/dev/null", "w", stdout) == NULL ||
		    freopen("/dev/null", "w", stderr) == NULL) {
			/* Nowhere left to complain to, which is the point of the
			 * log file opened immediately after this. */
		}
	}

	if (opts.log_path != NULL && opts.log_path[0] != '\0') {
		log_stream = fopen(opts.log_path, "a");
		if (log_stream == NULL && log_to_stderr)
			fprintf(stderr,
				"orientd: cannot append to %s: %s - logging to stderr only\n",
				opts.log_path, strerror(errno));
	}

	if (opts.pidfile != NULL)
		write_pidfile(opts.pidfile);

	say("libra2-orientd %s starting%s", LIBRA2_ORIENTD_VERSION,
	    opts.dry_run ? " in dry-run mode: it will decide but publish nothing" : "");

	/*
	 * NO SENSOR IS FATAL, and loudly so.
	 *
	 * Without an IIO device there is nothing to poll, and a process that
	 * sat in a loop finding nothing would be a daemon pretending to watch
	 * the device. S48libra2-orientd logs this and carries on booting; the
	 * launcher then never sees a file and behaves exactly as it did before
	 * this round.
	 */
	if (od_find_device(&paths, dir, sizeof(dir), name, sizeof(name)) != 0) {
		size_t i;

		say("no accelerometer under %s: %s", paths.iio_dir, strerror(errno));
		for (i = 0; i < od_iio_name_count(); i++)
			say("  looked for an iio device named %s", od_iio_names[i]);
		say("there is nothing to poll, so there is nothing to do");
		if (opts.pidfile != NULL)
			unlink(opts.pidfile);
		return 1;
	}
	say("accelerometer at %s, named %s", dir, name);

	if (od_read_scale(&paths, dir, &scale) != 0) {
		say("cannot read in_accel_scale under %s: %s - using 1.0, which changes no decision because the classifier normalises, but --probe will print counts rather than m/s2",
		    dir, strerror(errno));
		scale = 1.0;
	} else {
		say("in_accel_scale %g", scale);
	}

	/*
	 * A MISSING MATRIX IS SAID OUT LOUD.
	 *
	 * The identity is the right thing to fall back to - it is what the
	 * kernel itself substitutes for a device with no mount-matrix property
	 * - but on THIS device the glass is not mounted square to the chip,
	 * so the identity means two of the four orientations come out
	 * backwards. That is a device tree that has lost a property, not a
	 * quirk to absorb quietly.
	 */
	if (od_read_mount_matrix(&paths, dir, &mx) != 0) {
		say("cannot read in_accel_mount_matrix under %s: %s", dir, strerror(errno));
		say("falling back to the identity, which on this device is WRONG: the chip is not mounted square to the glass, so two of the four orientations will come out reversed. Check the mount-matrix property on the accelerometer node.");
		od_matrix_identity(&mx);
	} else {
		say("mount matrix %g %g %g / %g %g %g / %g %g %g", mx.m[0], mx.m[1],
		    mx.m[2], mx.m[3], mx.m[4], mx.m[5], mx.m[6], mx.m[7], mx.m[8]);
	}

	uinput_fd = uinput_open(&opts);

	od_config_defaults(&cfg);
	od_core_init(&core, &cfg);
	say("dead band %g degrees, hysteresis %g degrees, %d samples of hold at %d ms",
	    cfg.dead_band_deg, cfg.hysteresis_deg, cfg.hold_samples, opts.interval_ms);
	say("publishing to %s and signalling %s with SIGUSR1", opts.orientation_file,
	    opts.launcher_name);

	signal(SIGTERM, on_stop);
	signal(SIGINT, on_stop);
	signal(SIGPIPE, SIG_IGN);

	ev.dev_fd = -1;
	ev.event_fd = -1;
	events = !opts.no_events && event_start(&paths, &ev) == 0;

	while (!want_stop) {
		struct od_decision dec;
		double raw[3], dev[3];
		struct timespec wait;

		/*
		 * With the chip's event on, a few ordinary samples decide where
		 * the device starts (three seconds at most: flat on a table there
		 * is no answer to wait for), and then this sleeps until a turn.
		 */
		if (events && (core.orientation != OD_ORIENT_NONE ||
			       core.samples >= OD_EVENT_START_SAMPLES)) {
			struct pollfd pfd;
			struct od_iio_event e;
			enum od_orientation o;
			ssize_t n;

			pfd.fd = ev.event_fd;
			pfd.events = POLLIN;
			pfd.revents = 0;
			if (poll(&pfd, 1, -1) < 0) {
				if (errno == EINTR)
					continue;
				say("waiting for the chip's event failed: %s - polling from here", strerror(errno));
				event_stop(&paths, &ev);
				events = 0;
				continue;
			}
			n = read(ev.event_fd, &e, sizeof(e));
			if (n != (ssize_t)sizeof(e)) {
				if (n < 0 && (errno == EINTR || errno == EAGAIN))
					continue;
				say("reading the chip's event failed: %s - polling from here",
				    n < 0 ? strerror(errno) : "short read");
				event_stop(&paths, &ev);
				events = 0;
				continue;
			}
			o = od_orientation_from_rm_event_dir((int)((e.id >> 48) & 0x7f));
			if (o == OD_ORIENT_NONE || o == core.orientation)
				continue;
			/* The core keeps the answer, so a fall back to polling
			 * starts from where the chip left it. */
			core.orientation = o;
			say("orientation is %s (the chip's own event)", od_orientation_token(o));
			publish(&opts, &paths, o);
			uinput_emit(&opts, uinput_fd, od_orientation_code(o), od_orientation_token(o));
			continue;
		}

		if (od_read_sample(&paths, dir, scale, raw) != 0) {
			long long t = now_ms();

			read_failures++;
			/*
			 * Once, and then once a minute. A sensor that has gone
			 * away fills a log at four lines a second otherwise,
			 * and the log lives on the reader's card.
			 */
			if (read_failures == 1 || t - complained_at >= 60000) {
				say("cannot read a sample from %s: %s (%d failure(s) so far)",
				    dir, strerror(errno), read_failures);
				complained_at = t;
			}
		} else {
			if (read_failures > 0) {
				say("reading again after %d failure(s)", read_failures);
				read_failures = 0;
			}

			od_matrix_apply(&mx, raw, dev);
			od_core_feed(&core, dev, &dec);

			if (opts.verbose)
				say("chip %.3f %.3f %.3f -> device %.3f %.3f %.3f, |g| %.3f, %s%s",
				    raw[0], raw[1], raw[2], dev[0], dev[1], dev[2],
				    dec.magnitude,
				    od_orientation_token(dec.orientation) != NULL
					    ? od_orientation_token(dec.orientation)
					    : "undecided",
				    dec.ignored ? " (sample ignored)" : "");

			if (dec.orientation_changed) {
				say("orientation is %s", od_orientation_token(dec.orientation));
				publish(&opts, &paths, dec.orientation);
				uinput_emit(&opts, uinput_fd,
					    od_orientation_code(dec.orientation),
					    od_orientation_token(dec.orientation));
			}

			/*
			 * The face codes go on the wire and NOT into the file.
			 * The file answers "which way up is the reader holding
			 * it", and "flat on a table" is not one of the answers
			 * to that question - the last orientation still holds.
			 * KOReader discards FRONT and BACK too
			 * (input.lua:1336-1338); they are emitted because the
			 * vendor emits them and a listener that wants them
			 * should be able to have them.
			 */
			if (dec.face_changed && dec.face != OD_FACE_NONE) {
				say("lying face %s", dec.face == OD_FACE_UP ? "up" : "down");
				uinput_emit(&opts, uinput_fd, od_face_code(dec.face),
					    dec.face == OD_FACE_UP ? "face up" : "face down");
			}
		}

		wait.tv_sec = opts.interval_ms / 1000;
		wait.tv_nsec = (long)(opts.interval_ms % 1000) * 1000000L;
		/* One sleep, interrupted by a signal and not resumed: a
		 * SIGTERM during the wait should stop the daemon now rather
		 * than a quarter of a second from now. */
		nanosleep(&wait, NULL);
	}

	event_stop(&paths, &ev);
	say("stopping after %lld sample(s), %lld of them unusable", core.samples,
	    core.implausible);

	uinput_close(&opts, uinput_fd);
	if (opts.pidfile != NULL)
		unlink(opts.pidfile);
	if (log_stream != NULL)
		fclose(log_stream);
	return 0;
}
