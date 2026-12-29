/*
 * libra2-powerd - the power manager for libra2-linux.
 *
 * Watches the power key and the other input devices, keeps an idle clock,
 * watches the battery, and asks "pm suspend" to do the sleeping. Every
 * decision it makes comes out of powerd_core.c, which has no I/O in it and is
 * unit tested on the build host; this file is the loop and the actions.
 *
 * What it does, in one paragraph. A power key press shorter than
 * long_press_ms suspends the device; a longer one is left alone, because
 * holding the button is the hardware poweroff gesture and the PMIC handles
 * that without us. Shutting the sleep cover suspends it too, and opening the
 * cover is what brings it back. Anything else that wants a sleep asks for one
 * with "libra2-powerd sleep", which signals the running daemon rather than
 * sleeping the device behind its back. Any input on any watched device resets
 * the idle clock, and so does "libra2-powerd activity", which is how a program
 * says somebody is here when no device event would say it for them.
 *
 * THE TWO IDLE TIMERS. idle_minutes of nothing sleeps the device, and
 * power_off_minutes of nothing - awake or asleep, counted from the same last
 * thing a person did - stops it altogether. Either is held off by the nosuspend
 * hook file, by the card being a drive on somebody's computer, and by an
 * established ssh session; the power-off timer is held off by external power as
 * well, because a device left charging should still be there in the morning.
 * Either is turned off by setting it to never.
 *
 * At or below low_battery_warn_percent it publishes the percentage for the
 * launcher to show; at or below low_battery_off_percent while discharging it
 * powers the device off cleanly, which is the difference between a flat
 * battery and a corrupted filesystem.
 *
 * It does not draw. Until round 7f the warning was an fbink line, and on this
 * kernel that was a hazard as well as a landscape smear across a portrait UI:
 * fbink's post-string MXCFB refresh ioctl succeeds here (patch 0012) and
 * succeeding latches explicit-update mode away from deferred-io until the last
 * opener of /dev/fb0 closes it, which the launcher never does (DEVIATIONS
 * 240). So the warning is a state file plus a signal now, and the launcher
 * owns the picture. The contract is docs/apps.md section 7.
 *
 * Nothing here blocks the boot: S45libra2-power starts it in the background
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
#include <sys/epoll.h>
#include <sys/stat.h>
#include <sys/timerfd.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#include "powerd_core.h"
#include "powerd_input.h"
#include "powerd_sysfs.h"
#include "powerd_idle.h"
#include "powerd_idle_exec.h"
#include "powerd_idle_lock.h"

#ifndef LIBRA2_POWERD_VERSION
#define LIBRA2_POWERD_VERSION "unknown"
#endif

/* MEASURED (docs/plans/round-2b.md): event0 Elan touchscreen, event3 gpio-keys
 * page buttons, event4 bd71828-pwrkey. event1 is the accelerometer and event2
 * the USB-C controller; neither is a person touching the device, so neither
 * counts as activity. S45libra2-power passes the list from layout.conf; these
 * are the fallbacks for running powerd by hand. */
static const char *const default_inputs[] = {
	"/dev/input/event0", "/dev/input/event3", "/dev/input/event4"
};

struct pd_opts {
	const char *config_path;
	const char *log_path;
	const char *pm_command;
	const char *poweroff_command;
	const char *pidfile;
	/* Where the low-battery percentage is published, and the argv[0]
	 * basename of the process told about it. Both come from layout.conf by
	 * way of S45libra2-power; the compiled-in defaults are for running the
	 * daemon by hand. */
	const char *low_battery_file;
	const char *launcher_name;
	/* Round 85: where the kernel's learned charge_full is copied to on the
	 * card, so a PMIC reset can have it back (S45libra2-power restores it).
	 * From layout.conf by way of S45; the default is for running by hand. */
	const char *gauge_state_path;
	char **inputs;
	size_t input_count;
	int external_power_key;
	int background;
	int dry_run;
	int verbose;
};

struct pd_input {
	char *path;
	int fd;
	int complained;
	/* Set when read() returned end of file, which for an evdev node cannot
	 * happen. When it does, the thing on the other end is not an evdev node,
	 * and reopening it every poll would spin at full speed for ever. */
	int at_eof;
};

static volatile sig_atomic_t want_stop;
static volatile sig_atomic_t want_reload;
static volatile sig_atomic_t want_sleep;
static volatile sig_atomic_t want_activity;

static FILE *log_stream;   /* the power log, or NULL */
static const char *log_path;   /* the file underneath it, for the rotation */
/* What this process has put in that file, counted as it writes rather than
 * asked of the filesystem: the check below runs on the battery path and a stat
 * per line would be the metadata read this round exists to stop. */
static long long log_bytes;
static int log_rotate_failed;  /* a rename this card refused, said once */
static int log_to_stderr = 1;

static void on_stop(int sig)
{
	(void)sig;
	want_stop = 1;
}

static void on_reload(int sig)
{
	(void)sig;
	want_reload = 1;
}

/*
 * SIGUSR1: sleep now. This is the daemon's half of the sleep verb.
 *
 * A flag and nothing else, because a signal handler may not fork, exec or
 * write a log line; the loop picks it up on its next pass, which is the same
 * discipline the launcher's own SIGUSR1 handler follows.
 *
 * SIGUSR1 rather than SIGUSR2 because SIGUSR2 already means something in the
 * other direction: it is what THIS daemon sends the launcher about a low
 * battery (docs/apps.md 7). Two meanings for one number in one system is how
 * the wrong one gets sent.
 */
static void on_sleep_request(int sig)
{
	(void)sig;
	want_sleep = 1;
}

/*
 * SIGCONT: somebody is using this device. The activity notice.
 *
 * SIGCONT and not another USR, and the reason is what happens when the signal
 * arrives at a daemon that does not know about it. SIGUSR1 already means sleep
 * here and SIGUSR2 is what this daemon SENDS the launcher, so neither number is
 * free; and the default disposition of both is to kill the process, which is
 * exactly how a low battery killed the launcher for two rounds (DEVIATIONS
 * 361). A wrapper poking a powerd that predates this verb must not take the
 * power manager down with it, and SIGCONT's default is to carry on running.
 *
 * Nothing in this system stops or continues this daemon, so there is no other
 * sender of SIGCONT to be confused with a notice.
 */
static void on_activity_notice(int sig)
{
	(void)sig;
	want_activity = 1;
}

static void timestamp(char *buf, size_t len)
{
	time_t now = time(NULL);
	struct tm tm;

	if (localtime_r(&now, &tm) == NULL || strftime(buf, len, "%Y-%m-%dT%H:%M:%S", &tm) == 0)
		snprintf(buf, len, "0000-00-00T00:00:00");
}

/* One line into the power log, verbatim after the timestamp. This is what
 * writes the battery readings the spec asks for:
 *   TIMESTAMP CAPACITY STATUS CURRENT_NOW VOLTAGE_NOW
 * so field 2 of a battery line is a number and field 2 of every other line
 * this system writes is a word. That is the whole grammar of power.log, and
 * round 67 is what made it load bearing: it decides which lines are flushed. */

/*
 * HOW BIG power.log MAY GET.
 *
 * 262144 bytes and one generation, the same shape libra2-session gives
 * launcher.log. At about 60 bytes a line and 288 battery lines a day that is a
 * fortnight in power.log, a month across the pair, and half a megabyte is the
 * whole of what this daemon can ever cost the card.
 *
 * The check cannot live at start, which is where every other log on this
 * device rotates: the launcher is respawned and so every respawn is a start,
 * while this daemon runs from boot to power off. So it happens at the open and
 * then on the battery path, which is the only line written on a cadence.
 */
#define PD_LOG_MAX_BYTES 262144

/*
 * WHICH LINES REACH THE CARD AT ONCE, AND WHICH WAIT.
 *
 * The file's own grammar decides it. A word in field 2 is an event - a press,
 * a sleep, a warning, a complaint - and events are sparse and worth having on
 * the card the moment they happen. A number in field 2 is the battery diary,
 * one line every battery_log_minutes for the life of the device, and a diary
 * can sit in the stdio buffer: power.log is on vfat mounted `flush`, so every
 * fflush is a FAT metadata storm, and 288 of them a day for the life of the
 * card is wear bought for nothing.
 *
 * WHAT A CRASH COSTS, said plainly because this is where the fflush used to
 * be: up to a buffer of battery numbers, which is about 4 KB, so roughly a
 * hundred lines and roughly eight hours at the default cadence. Nothing else.
 * Every event line flushes, and a flushed event line carries whatever diary is
 * behind it out with it, which is stdio's ordinary behaviour and needs no code
 * here. The orderly ends - a suspend, a power off, the daemon stopping - flush
 * as well, so a battery pulled out of a working device loses the buffer and a
 * device that was switched off properly loses nothing.
 */
static void log_write(const char *line, int flush)
{
	char ts[32];
	int n;

	timestamp(ts, sizeof(ts));
	if (log_stream != NULL) {
		n = fprintf(log_stream, "%s %s\n", ts, line);
		if (n > 0)
			log_bytes += n;
		if (flush)
			fflush(log_stream);
	}
	if (log_to_stderr)
		fprintf(stderr, "%s %s\n", ts, line);
}

/* An event line: on the card before this function returns. */
static void log_line(const char *line)
{
	log_write(line, 1);
}

/* Everything buffered, out to the card now. */
static void log_flush(void)
{
	if (log_stream != NULL)
		fflush(log_stream);
}

#if defined(__GNUC__)
__attribute__((format(printf, 1, 2)))
#endif
static void say(const char *fmt, ...)
{
	char msg[512];
	char line[600];
	va_list ap;

	va_start(ap, fmt);
	vsnprintf(msg, sizeof(msg), fmt, ap);
	va_end(ap);

	snprintf(line, sizeof(line), "powerd: %s", msg);
	log_line(line);
}

/*
 * THE MONOTONIC STAMP, in the shape every other log on this device uses
 * (round 14o).
 *
 * "[   281.091]": a bracket, the seconds right aligned in six columns, a full
 * stop, three digits of milliseconds. It is dmesg's shape, it is what the
 * crate's log::line() puts in front of every line the launcher and the reader
 * write, and since round 14k it is what pm puts in front of every line it
 * writes into this same file. The point of it is subtraction: a press stamped
 * here and a frame stamped in launcher.log are two readings of one clock.
 *
 * The clock is CLOCK_MONOTONIC, which is what now_ms() reads and what
 * /proc/timer_list's "now at N nsecs" prints from. CLOCK_BOOTTIME is NOT that
 * clock and is not used here: it counts the time the device spends asleep, so
 * on a device that has slept the two drift apart by every second of it.
 *
 * ONLY THE LINES A ROUND MEASURES CARRY IT, and that is deliberate. This file
 * also writes the battery readings, whose grammar is TIMESTAMP CAPACITY STATUS
 * CURRENT VOLTAGE with a number in field 2 and nothing else in this log
 * allowed one there. A stamp on every line would either break that or make
 * every reading a special case. The ones that carry it are round 14o's two -
 * the press, and the exec of pm - round 14p's two drop lines, stamped with the
 * instant the events were read, and round 14q's dropped sleep, stamped where a
 * second pm would have started.
 */
#if defined(__GNUC__)
__attribute__((format(printf, 2, 3)))
#endif
static void say_at(long long ms, const char *fmt, ...)
{
	char msg[512];
	char line[640];
	va_list ap;

	va_start(ap, fmt);
	vsnprintf(msg, sizeof(msg), fmt, ap);
	va_end(ap);

	snprintf(line, sizeof(line), "[%6lld.%03lld] powerd: %s",
		 ms / 1000, ms % 1000, msg);
	log_line(line);
}

/*
 * Set the log aside and carry on writing.
 *
 * libra2-session's rotate(), in C and against a held stream: the file that has
 * reached the bound is MOVED rather than truncated, so the lines that explain
 * whatever went wrong are still in power.log.1 while power.log fills again.
 *
 * TOLERANT OF EVERY FAILURE, and specifically of a card that will not take the
 * rename. That is said once and then never attempted again for the life of the
 * process: the alternative is a close, a rename and an open per battery line,
 * on the card, for ever. A daemon appending to an oversized power.log is the
 * lesser harm by a distance.
 *
 * The reopen happens before anything is said about it, because a line written
 * with no stream open is a line only stderr sees, and a detached daemon has no
 * stderr.
 */
static void rotate_log(void)
{
	char old[PATH_MAX];
	int renamed;
	int why;

	if (log_stream == NULL || log_path == NULL || log_rotate_failed)
		return;

	if (snprintf(old, sizeof(old), "%s.1", log_path) >= (int)sizeof(old)) {
		log_rotate_failed = 1;
		say("%s is too long a path to set aside, so this log now grows without a bound",
		    log_path);
		return;
	}

	fflush(log_stream);
	fclose(log_stream);
	log_stream = NULL;
	renamed = rename(log_path, old) == 0;
	why = errno;

	/* "ae" and not "a", for the reason open_log gives at length: the
	 * reopened stream is the one a resume hands to wpa_supplicant, and on
	 * the bench it was power.log.1 - this rename's own product - that the
	 * radio was found holding. */
	log_stream = fopen(log_path, "ae");
	if (log_stream == NULL) {
		log_rotate_failed = 1;
		if (log_to_stderr)
			fprintf(stderr,
				"powerd: cannot reopen %s after setting it aside: %s\n",
				log_path, strerror(errno));
		return;
	}

	if (renamed) {
		log_bytes = 0;
		say("power.log had reached %d bytes, so it is now %s", PD_LOG_MAX_BYTES,
		    old);
	} else {
		/* The byte count is deliberately left where it was: it is past
		 * the bound and stays past it, and the flag above is what stops
		 * that being asked again. */
		log_rotate_failed = 1;
		say("%s has reached %d bytes and could not be set aside (%s) - is the card read only? It will keep being appended to, and this is said once",
		    log_path, PD_LOG_MAX_BYTES, strerror(why));
	}
}

/*
 * A battery reading: buffered, and the one line that checks the bound.
 *
 * It is the only line written on a cadence, so it is the only one that can
 * grow this file on its own, and the check costs a comparison of two numbers
 * this process already holds.
 */
static void log_battery_line(const char *line)
{
	if (log_bytes >= PD_LOG_MAX_BYTES)
		rotate_log();
	log_write(line, 0);
}

static void warn_from_config(void *ctx, const char *message)
{
	(void)ctx;
	say("%s", message);
}

/*
 * The clock that counts the time the device spends asleep.
 *
 * CLOCK_MONOTONIC stops for the whole of a suspend to RAM, which is right for
 * the sleep timer and useless for the power-off one: an hour asleep advances it
 * by nothing at all. CLOCK_BOOTTIME is the same clock with the suspended time
 * added back, so the difference between the two across a "pm suspend" call IS
 * the sleep, measured rather than assumed.
 *
 * Returns -1 rather than exiting when the kernel has no CLOCK_BOOTTIME. The
 * daemon says so, once, and the power-off timer then counts only the time the
 * device was awake: a smaller claim, said out loud, rather than a quiet one.
 */
static long long boot_ms(void)
{
	struct timespec ts;

	if (clock_gettime(CLOCK_BOOTTIME, &ts) != 0)
		return -1;
	return (long long)ts.tv_sec * 1000LL + ts.tv_nsec / 1000000LL;
}

static long long now_ms(void)
{
	struct timespec ts;

	if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) {
		/* There is no sane way to keep an idle clock without a
		 * monotonic clock, and pretending otherwise would make every
		 * timing decision below a lie. */
		fprintf(stderr, "powerd: clock_gettime(CLOCK_MONOTONIC) failed: %s\n",
			strerror(errno));
		exit(1);
	}
	return (long long)ts.tv_sec * 1000LL + ts.tv_nsec / 1000000LL;
}

/* Sample boot then monotonic. The core retains a high-water baseline and
 * tolerates clock rounding; reading in order alone cannot remove jitter. */
static int read_clocks(long long *boot_out, long long *mono_out)
{
	int attempt;
	for (attempt = 0; attempt < 5; attempt++) {
		long long first = now_ms();
		long long boot = boot_ms();
		int err = errno;
		*mono_out = now_ms();
		*boot_out = boot;
		if (boot < 0) {
			errno = err;
			return 0;
		}
		if (*mono_out - first <= 1)
			return 1;
	}
	/* Do not let scheduler delays contaminate the suspend baseline. */
	*boot_out = -1;
	errno = EAGAIN;
	return 0;
}

/* ------------------------------------------------------------------------ */
/* Running other programs                                                   */
/* ------------------------------------------------------------------------ */

static int run_command(char *const argv[], int dry_run)
{
	pid_t pid;
	int status = 0;

	if (dry_run) {
		char joined[512];
		size_t n = 0;
		int i;

		joined[0] = '\0';
		for (i = 0; argv[i] != NULL && n < sizeof(joined) - 1; i++) {
			int w = snprintf(joined + n, sizeof(joined) - n, "%s%s",
					 i ? " " : "", argv[i]);
			if (w < 0)
				break;
			if ((size_t)w >= sizeof(joined) - n) {
				n = sizeof(joined) - 1;
				break;
			}
			n += (size_t)w;
		}
		say("dry run, not running: %s", joined);
		return 0;
	}

	pid = fork();
	if (pid < 0) {
		say("fork failed: %s", strerror(errno));
		return -1;
	}
	if (pid == 0) {
		execvp(argv[0], argv);
		fprintf(stderr, "powerd: exec %s failed: %s\n", argv[0], strerror(errno));
		_exit(127);
	}

	for (;;) {
		if (waitpid(pid, &status, 0) >= 0)
			break;
		if (errno == EINTR)
			continue;
		say("waitpid failed: %s", strerror(errno));
		return -1;
	}

	if (WIFEXITED(status))
		return WEXITSTATUS(status);
	if (WIFSIGNALED(status)) {
		say("%s was killed by signal %d", argv[0], WTERMSIG(status));
		return -1;
	}
	return -1;
}

/* ------------------------------------------------------------------------ */
/* Inputs                                                                   */
/* ------------------------------------------------------------------------ */

static int open_inputs(struct pd_input *in, size_t count)
{
	size_t opened = 0;
	size_t i;

	for (i = 0; i < count; i++) {
		if (in[i].fd >= 0) {
			opened++;
			continue;
		}
		if (in[i].at_eof)
			continue;
		in[i].fd = open(in[i].path, O_RDONLY | O_NONBLOCK);
		if (in[i].fd < 0) {
			if (!in[i].complained) {
				say("cannot open %s: %s", in[i].path, strerror(errno));
				in[i].complained = 1;
			}
			continue;
		}
		in[i].complained = 0;
		opened++;
	}
	return (int)opened;
}

/*
 * Everything the watched devices have to say right now, read and fed to the
 * core, and the number of events the core dropped because a sleep this daemon
 * ran was still open when they were fed.
 *
 * This is the reading that closes round 14p. While "pm suspend" runs, this
 * process is blocked in waitpid and the kernel is holding whatever the reader
 * did in the evdev buffers; the press that ends the sleep is in there, and so
 * is the release that would classify it as a short press. Reading them here,
 * with own_suspend_running still set, is what makes them the end of one sleep
 * rather than the start of the next.
 *
 * They are FED rather than thrown away, and that is the whole reason this is
 * not a two-line loop that discards bytes: the sleep cover is a state, and a
 * cover opened during the sleep has to be adopted or the next close reads as a
 * repeat and sleeps nothing (pd_handle_cover). The core decides what each
 * event is worth; this only decides when it is read.
 *
 * A read error is left alone rather than acted on. EAGAIN is the ordinary end
 * of the queue, and a device that has genuinely gone away is closed and
 * reported by the poll loop a moment later, which is where that sentence is
 * already written.
 */
static long long drain_inputs(struct pd_core *core, struct pd_input *in,
			      size_t count, long long now_ms)
{
	long long dropped_before = core->suspend_dropped_events;
	size_t i;

	for (i = 0; i < count; i++) {
		unsigned char buf[sizeof(struct pd_input_event) * 64];
		ssize_t n;

		if (in[i].fd < 0)
			continue;

		for (;;) {
			n = read(in[i].fd, buf, sizeof(buf));
			if (n < 0) {
				if (errno == EINTR)
					continue;
				break;
			}
			if (n == 0)
				break;
			if (pd_feed_native(core, buf, (size_t)n, now_ms))
				say("refused an incomplete native input event");
			if ((size_t)n < sizeof(buf))
				break;
		}
	}

	return core->suspend_dropped_events - dropped_before;
}

/* ------------------------------------------------------------------------ */
/* Actions                                                                  */
/* ------------------------------------------------------------------------ */

/*
 * How much less than the alarm it armed a sleep may run and still count as
 * having reached it.
 *
 * The alarm is written against rtc1's own counter a moment BEFORE the write to
 * /sys/power/state, and `slept` below counts only the time the SoC was down, so
 * the two are never the same number: between them sit pm's sync, the radio
 * teardown and the frontlight. Three seconds covers that with room, and being
 * wrong is not symmetric. Counting a sleep as having reached its alarm when it
 * did not costs one extra sleep, which the next press undoes; failing to count
 * one that did means a device standing awake for a whole idle_minutes after
 * waking itself for nothing, which is the battery this round is here to save.
 */
#define PD_ALARM_SLACK_MS 3000

/*
 * The battery at a moment that matters, on one line in this daemon's log:
 * start, each sleep, each wake, each power off. The drain across a sleep or
 * across a power off is then the difference of two lines, which is what the
 * reMarkables could not give on 23 September 2026: none of their logs held a
 * reading from before a 41-hour power off.
 */
static void say_battery(const struct pd_paths *paths, const struct pd_env *env,
			const char *moment)
{
	char detail[512];

	pd_battery_detail(paths, env->battery_node, detail, sizeof(detail));
	say("battery %s: %s", moment, detail);
}

/*
 * KERNEL AUTOSLEEP, the Paper Pure's (23 September 2026).
 *
 * Its stock firmware arms /sys/power/autosleep, and InkHub now leaves it on
 * and holds wake locks while it works (inkhub-platform-linux/src/wakelock.rs).
 * Two things change for this daemon while autosleep is on, and nothing
 * changes anywhere it is off, which is every other board: the Kobo's kernel
 * has no autosleep and the reMarkable 1 and 2 have no wake locks.
 *
 * 1. A clock gap this daemon did not cause is autosleep sleeping between
 *    uses, not a sleep somebody asked for. It is credited the way the Kobo's
 *    transparent idle credits its own: the time counts towards powering off
 *    and the idle clock keeps running, so "Sleep after 5 minutes" still falls
 *    due five minutes after the last touch. A real return brings input with
 *    it, and input restarts the idle clock as it always has.
 * 2. Nothing runs while the tablet is asleep, so the next deadline, the
 *    sleep or the power off, is armed on a CLOCK_BOOTTIME_ALARM timer, which
 *    wakes the device, in an epoll set with EPOLLWAKEUP, which keeps it awake
 *    until this daemon has taken a wake lock of its own.
 */
struct autosleep_alarm {
	int tfd;
	int epfd;
	int failed;
};

static int autosleep_on(const struct pd_paths *paths)
{
	char buf[32];

	if (pd_read_file(paths->root, "/sys/power/autosleep", buf, sizeof(buf)) < 0)
		return 0;
	if (strncmp(buf, "off", 3) == 0)
		return 0;
	return pd_file_exists(paths->root, "/sys/power/wake_lock");
}

static void autosleep_wake_lock(const struct pd_paths *paths, const char *line)
{
	char full[1024];
	int fd;
	ssize_t n;

	if (snprintf(full, sizeof(full), "%s/sys/power/wake_lock",
		     paths->root != NULL ? paths->root : "") >= (int)sizeof(full))
		return;
	fd = open(full, O_WRONLY | O_CLOEXEC);
	if (fd < 0)
		return;
	do
		n = write(fd, line, strlen(line));
	while (n < 0 && errno == EINTR);
	close(fd);
}

/* The epoll instance is made again after every firing rather than kept:
 * closing it is the one sure way to let go of the kernel's wakeup source
 * once the lock below is held. */
static int autosleep_alarm_open(struct autosleep_alarm *a)
{
	struct epoll_event ev;

	if (a->failed)
		return -1;
	if (a->tfd < 0) {
		a->tfd = timerfd_create(CLOCK_BOOTTIME_ALARM, TFD_CLOEXEC | TFD_NONBLOCK);
		if (a->tfd < 0) {
			say("autosleep: no wake alarm here (timerfd on CLOCK_BOOTTIME_ALARM: %s), so a sleep or power off that falls due while autosleep has the device asleep waits for the next wake",
			    strerror(errno));
			a->failed = 1;
			return -1;
		}
	}
	if (a->epfd < 0) {
		a->epfd = epoll_create1(EPOLL_CLOEXEC);
		if (a->epfd < 0)
			return -1;
		memset(&ev, 0, sizeof(ev));
		ev.events = EPOLLIN | EPOLLWAKEUP;
		ev.data.fd = a->tfd;
		if (epoll_ctl(a->epfd, EPOLL_CTL_ADD, a->tfd, &ev) != 0) {
			close(a->epfd);
			a->epfd = -1;
			return -1;
		}
	}
	return 0;
}

static void autosleep_alarm_arm(struct autosleep_alarm *a, long long left_ms)
{
	struct itimerspec its;

	memset(&its, 0, sizeof(its));
	if (left_ms > 0) {
		its.it_value.tv_sec = (time_t)(left_ms / 1000);
		its.it_value.tv_nsec = (long)(left_ms % 1000) * 1000000L;
	}
	/* Zero disarms, which is what "no deadline" is. */
	(void)timerfd_settime(a->tfd, 0, &its, NULL);
}

static void autosleep_alarm_fired(const struct pd_paths *paths,
				  struct autosleep_alarm *a)
{
	unsigned long long expirations;

	/* The lock first: the kernel's own wakeup source is still held by the
	 * epoll instance, and it goes with the close below. A minute is a
	 * ceiling for the sleep or the power off this pass is about to run,
	 * and it lapses by itself. */
	autosleep_wake_lock(paths, "inkhub-powerd 60000000000");
	while (read(a->tfd, &expirations, sizeof(expirations)) == (ssize_t)sizeof(expirations))
		;
	close(a->epfd);
	a->epfd = -1;
	say("autosleep: woke at a deadline to act on it, and holds the device awake while it does");
}

static void do_suspend(struct pd_core *core, const struct pd_opts *opts,
		       const struct pd_paths *paths, const struct pd_env *env,
		       enum pd_suspend_reason reason, long long button_ms,
		       int *boottime_warned, int *armed_seconds,
		       struct pd_input *inputs, size_t input_count)
{
	char *argv[5];
	char wake_arg[24];
	int argc = 0;
	int wake_s;
	long long before, after;
	long long before_boot, after_boot;
	long long slept = 0;
	long long dropped = 0;
	int rc;
	int lock_holder;

	/*
	 * IS A SLEEP ALREADY ON ITS WAY? (round 14q)
	 *
	 * Asked before the line that announces this one, because a press that
	 * is dropped did not suspend anything and "suspending, reason button"
	 * above it would be a sentence the log has to take back.
	 *
	 * THE RACE, from the bench of 6 September 2026. A press inside a book
	 * is the launcher's sleep: the reader parks, the launcher runs pm
	 * itself, and the park RELEASES the inhibitor hook, so the power key
	 * comes back to this daemon while that pm is still tearing the device
	 * down. A second press in those two seconds is a fresh short press
	 * here, and this daemon started a second pm on top of the first: two
	 * suspend entries, two resumes, two restores, two gadget rebinds.
	 * Round 14p's window covers the sleeps THIS daemon runs; round 14l's
	 * covers the second after any resume; neither covers a sleep somebody
	 * else has started and not finished, which is what the lock says.
	 *
	 * NO FORK AND NO SIGNAL: pd_pm_lock_holder reads the file and asks
	 * /proc whether that pid is still there.
	 *
	 * The press is dropped and nothing else happens: no pm, no child
	 * window, no bookkeeping. pd_decide has already taken the pending flag
	 * that led here, so the press is spent, which is what it should be -
	 * the sleep it asked for is on its way from somewhere else.
	 */
	lock_holder = pd_pm_lock_holder(paths);
	if (lock_holder > 0) {
		say_at(now_ms(),
		       "a sleep is already on its way, pid %d holds %s, so this %s is dropped and no second %s is run. (one pm at a time: it takes that lock before it draws anything and drops it on every path out, and two of them racing is two suspends, two resumes and two restores for one press)",
		       lock_holder, paths->pm_lock_file,
		       pd_suspend_reason_name(reason), opts->pm_command);
		return;
	}

	/*
	 * THE PRESS, STAMPED (round 14o), AND HERE BECAUSE HERE IS WHERE A
	 * SLEEP ACTUALLY STARTS (round 14q).
	 *
	 * pd_handle_event raises the short-press flag on the RELEASE of a power
	 * key that went down and came up again inside long_press_ms, and
	 * pd_decide consumes it on the same pass, so button_ms is a press
	 * classified microseconds ago and never anything older. The loop hands
	 * it in rather than this function reading it back out of the core,
	 * because by the time we are here the flag it came from is spent.
	 *
	 * NOTHING WAITS ON A TIMER TO DECIDE THAT, which is the question round
	 * 14o asked. The daemon acts on the release: it cannot tell a short
	 * press from a hold before the key comes up, and it does not have to,
	 * because the hold is not its business at all - the PMIC classifies
	 * each push itself and the poweroff hold arrives as KEY_POWER2 on a
	 * different code (round 14g, mainline patch 0031). long_press_ms is
	 * read AFTER the release, from a timestamp already taken, and costs
	 * nothing in front of the press. The poll() in the loop returns on the
	 * event rather than at the end of an interval, so the pass that reads
	 * the release is the pass that acts on it.
	 *
	 * WHY IT MOVED. It used to be written the instant the release was
	 * classified, whatever happened next, and on the bench of 6 September
	 * 2026 it appeared at 195.659 while the reader in front held the
	 * inhibitor hook and this daemon did nothing at all. "A sleep starts
	 * here" for a sleep that started somewhere else is a line the log has
	 * to take back. Below the lock check and above the announcement is the
	 * one place in this program where a sleep really is about to start, so
	 * that is where the sentence lives now.
	 */
	if (reason == PD_SUSPEND_BUTTON)
		say_at(button_ms,
		       "the power key came back up inside %d ms, so this is a short press and a sleep starts here",
		       core->cfg.long_press_ms);

	say("suspending, reason %s", pd_suspend_reason_name(reason));
	say_battery(paths, env, "before the sleep");

	/*
	 * A computer has the card, and this sleep takes it away from them.
	 *
	 * The idle timers will not do this at all (pd_timer_hold), but a person
	 * who pressed the button, shut the cover or typed the verb has decided,
	 * and the daemon's job then is to say what it costs rather than to
	 * argue. A suspend drops the device off the USB bus, so the drive
	 * disappears from the computer mid-copy if there was one.
	 */
	if (env->card_shared)
		say("The card is a drive on a computer, and this sleep takes it away from them. (a suspend drops the device off the USB bus; anything half copied will be half copied)");

	/*
	 * WHAT DOES NOT SURVIVE THIS, said before it happens rather than
	 * discovered afterwards.
	 *
	 * USB POWER survives: the charger keeps charging through a suspend,
	 * because charging is the PMIC's job and the PMIC is not the thing
	 * going to sleep.
	 *
	 * SSH OVER THE CABLE DOES NOT, and it cannot. The only network on the
	 * cable is the USB gadget, and a deep suspend drops the device off the
	 * bus: the host sees the disconnect, and on resume the gadget
	 * re-enumerates as a new device with a new address and a new lease. A
	 * TCP session cannot cross that. pm rebinds the gadget on the way back
	 * up so the NEXT ssh works within a few seconds, and that is the whole
	 * of what can be promised.
	 *
	 * So a session on the cable is warned, once, at the moment it is about
	 * to be cut. ssh_inhibits already keeps the IDLE clock from doing this
	 * behind somebody's back; what it deliberately does not do is stop a
	 * person who pressed the button, shut the cover or typed the verb.
	 */
	if (env->ssh_sessions > 0 && reason != PD_SUSPEND_IDLE)
		say("%d ssh session(s) are open and will be dropped: the USB gadget re-enumerates across a suspend, so the link comes back but this connection does not",
		    env->ssh_sessions);

	/*
	 * "pm suspend", and from round 14i with --wake-in when there is a
	 * power-off deadline to wake at.
	 *
	 * THE DEPTH DOES NOT CHANGE. It is the deep sleep to RAM either way.
	 * Until this round --wake-in switched pm to standby, because a mem
	 * suspend was measured on the STOCK 4.1.15 kernel to wake on the power
	 * button alone; on 2026-09-03 both RTCs were measured ending a mem
	 * suspend on this kernel, twice each, and pm arms the alarm at the
	 * depth it is asked for now (docs/power/sleep.md 15).
	 *
	 * THE NUMBER IS THE CORE'S. pd_core_poweroff_in_seconds runs the same
	 * arithmetic pd_decide expires the timer on, so the device wakes at the
	 * deadline rather than near it, and it answers PD_UNKNOWN when there is
	 * no deadline to wake at: the timer off, or a cable holding the power
	 * off. Nothing is armed then, and the sleep is what it always was.
	 */
	/* Boot clock first, monotonic second, the same order and for the same
	 * reason as the loop's own reading: the baseline this pair leaves
	 * behind (pd_core_baseline_clocks below) is what the next pass measures
	 * its gap against, and the two must be sampled the same way or the
	 * difference between them would be a few milliseconds of nothing. */
	(void)read_clocks(&before_boot, &before);

	wake_s = pd_core_poweroff_in_seconds(core, env, before);
	*armed_seconds = 0;

	argv[argc++] = (char *)opts->pm_command;
	argv[argc++] = (char *)"suspend";
	if (wake_s > 0) {
		snprintf(wake_arg, sizeof(wake_arg), "%d", wake_s);
		argv[argc++] = (char *)"--wake-in";
		argv[argc++] = wake_arg;
		*armed_seconds = wake_s;
		say("The device will wake itself in %d minutes to switch off, unless somebody comes back to it first. (power_off_minutes=%d, so pm arms rtc1 at the deadline and this sleep ends there or at a press, the cover or the cable)",
		    (wake_s + 59) / 60, core->cfg.power_off_minutes);
	} else if (core->cfg.power_off_minutes > 0 && pd_on_external_power(env)) {
		say("The device will not switch itself off while it is on a cable, so no alarm was armed and this sleep lasts until somebody ends it. (power_off_minutes=%d, and external power holds the power-off timer with no key to turn that off)",
		    core->cfg.power_off_minutes);
	}
	argv[argc] = NULL;

	/*
	 * THE EXEC, STAMPED (round 14o). The next thing this process does is
	 * fork and exec pm, and pm's own first stamped line is written after
	 * it has read its config and chosen a depth. The two subtracted are
	 * what starting the program costs; this line against the press above
	 * is the whole of what the daemon adds between a finger and a sleep.
	 *
	 * It is written BEFORE the fork rather than after the wait, because a
	 * line written after the wait is stamped at the end of the sleep and
	 * says nothing about its start.
	 */
	/*
	 * AND THE KEY IS NOT LISTENED TO AGAIN UNTIL THE FAR SIDE (round 14p).
	 *
	 * Opened before the fork rather than after it, because the window has
	 * to cover the program starting as well as the sleep itself, and
	 * closed by pd_core_notice_resume below. Nothing is read while it is
	 * open: this process is inside waitpid for the whole of it.
	 */
	pd_core_notice_suspend_start(core);

	say_at(now_ms(), "running %s suspend, which is the next thing this process does",
	       opts->pm_command);
	/* And the diary goes to the card before the device goes down. The line
	 * above flushes it out as the code stands; saying it here as well means
	 * a sleep does not depend on there being an event line in front of it. */
	log_flush();
	rc = run_command(argv, opts->dry_run);
	(void)read_clocks(&after_boot, &after);

	/*
	 * WHAT THE READER DID WHILE WE WERE GONE, read now and answered as the
	 * end of this sleep rather than as the start of another.
	 *
	 * The press that ends a sleep is delivered to this daemon as well as
	 * to the app in front, and the kernel has been holding it in the evdev
	 * buffer since the resume. Feeding it here, while the window opened
	 * above is still open, is what stops the release being classified as a
	 * short press: on the bench that classification started a second sleep
	 * while the launcher was still drawing the wake.
	 *
	 * Read BEFORE the log lines below rather than after them, so that a
	 * slow line to a card cannot let the settle window carry the weight of
	 * this on its own.
	 */
	dropped = drain_inputs(core, inputs, input_count, after);

	/*
	 * How long the device was actually suspended, as opposed to how long
	 * pm took: the boot clock counts the sleep and the monotonic one does
	 * not, so the difference between the two is the sleep and nothing else.
	 * Handed to the core because the core reads no clock, and it goes to
	 * the power-off timer alone.
	 */
	if (before_boot >= 0 && after_boot >= 0) {
		slept = (after_boot - before_boot) - (after - before);
		if (slept < 0)
			slept = 0;
	} else if (!*boottime_warned) {
		say("This kernel has no boot clock, so time spent asleep does not count towards powering off. (clock_gettime(CLOCK_BOOTTIME) failed: %s)",
		    strerror(errno));
		*boottime_warned = 1;
	}

	say_battery(paths, env, "after the wake");
	if (rc != 0)
		say("%s suspend exited %d - the device did not sleep", opts->pm_command, rc);
	else
		/*
		 * The monotonic clock stops for the sleep, so this is the time
		 * pm spent awake either side of it, the teardown and the way
		 * back up, and NOT the sleep. The line used to call it wall
		 * clock, which read as the sleep's length on the reMarkable's
		 * journal (3788 ms against a 14 minute sleep); the sleep is the
		 * line below, from the boot clock.
		 */
		say("awake again after %lld ms awake inside pm suspend, the teardown and the wake and not the sleep itself",
		    after - before);

	/*
	 * ONE LINE WHEN SOMETHING WAS DROPPED, and none when nothing was.
	 *
	 * Stamped with the moment the child returned, which is the instant the
	 * events were read at, so it subtracts against pm's own stamped lines
	 * and against the press line above.
	 */
	if (dropped > 0)
		say_at(after, "%lld input event(s) arrived while %s suspend was running and were dropped: that is the press which ended this sleep, coming back to us. (the power key is ignored for the whole of a sleep this daemon runs and for the %d ms after it returns, which is the window a sleep somebody else ran has had since round 14l; acting on it here starts a second sleep while the launcher is still drawing the wake)",
		       dropped, opts->pm_command, core->cfg.resume_settle_ms);

	if (slept > 0)
		say("The device was asleep for %lld minutes, and that time counts towards powering off. (%lld ms of boot clock with the monotonic clock stopped)",
		    slept / 60000, slept);

	/* The sleep is recorded BEFORE the resume, because the resume carries
	 * the idle across and the sleep is part of what it carries. */
	pd_core_notice_slept(core, slept);

	/* Whether or not it slept, the idle clock restarts and the settle
	 * window opens: if it did sleep, the press that woke us is about to be
	 * delivered and must not be read as a request to sleep again. */
	pd_core_notice_resume(core, after);

	/*
	 * And the clock gap is rebased, because this sleep has now been counted
	 * once and must not be counted again.
	 *
	 * The loop watches that gap for a sleep somebody else ran (round 14l,
	 * pd_core_notice_clocks). This one was ours: the two notices above are
	 * the whole of what it owed, and without this line the very next pass
	 * would find the same seconds sitting in the gap and open a second
	 * settle window over them.
	 */
	if (after_boot >= 0)
		pd_core_baseline_clocks(core, after_boot - after);

	/*
	 * DID THE ALARM WE ARMED HAVE TIME TO FIRE?
	 *
	 * Asked of our own two numbers - the seconds we asked for and the sleep
	 * we measured - and not of the kernel. It is deliberately NOT the same
	 * question as "what woke the device", which pm answers from
	 * /sys/power/pm_wakeup_irq and writes in the log, and which round 14h
	 * stopped anything here guessing at. This one only has to be right
	 * enough to decide whether there is anything left to be awake for, and
	 * a sleep that ended early is a sleep something else ended.
	 */
	if (*armed_seconds > 0 &&
	    slept + PD_ALARM_SLACK_MS >= (long long)*armed_seconds * 1000LL)
		pd_core_notice_alarm_wake(core);
}

/*
 * Tell the launcher the panel has something to say.
 *
 * Best effort and never fatal: the launcher may not be running (a field
 * session over SSH, an app in the foreground that replaced it, a boot that has
 * not got there yet), and a battery warning is not a reason to stop watching
 * the battery. Every outcome is logged, because a signal that silently went
 * nowhere is exactly the kind of thing that looks like a broken launcher.
 */
/* ------------------------------------------------------------------------ */
/* Round 91: transparent idle                                               */
/*                                                                          */
/* Stock suspends through every reading pause with the screen still showing */
/* and comes back on the first tap. InkHub never did, which is why we idle  */
/* at about 65 mA against stock's 12.8 falling to 1.96. The policy          */
/* (powerd_idle.c) and the suspend itself (powerd_idle_exec.c) were written */
/* and unit-tested rounds ago; nothing ever called them. This is the caller.*/
/* ------------------------------------------------------------------------ */

/*
 * THE RADIO IS TAKEN DOWN ONCE, NOT ONCE PER IDLE.
 *
 * Ruled by Justin on 22 September 2026, "take the link down, then sleep",
 * after measuring both of stock's idle regimes on the same unit: holding the
 * association makes it surface every 79 s and costs 19.7 mA, while letting
 * the link go costs 1.96. Ten times, same device.
 *
 * But a link dropped and raised around every fifteen-second idle would be far
 * worse than never idling: association takes seconds and costs more than the
 * idle saves. Stock does not do that either. It drops the link once and
 * leaves it down until somebody uses the device. So this takes the radio down
 * on the first pass that would otherwise idle, does NOT idle on that pass
 * (the takedown is itself activity), and puts the radio back only when a
 * person returns.
 */
static int radio_is_up(const struct pd_paths *paths)
{
	char full[1024];
	struct stat st;
	int n;

	n = snprintf(full, sizeof(full), "%s/sys/class/net/wlan0",
		     paths->root != NULL ? paths->root : "");
	if (n < 0 || (size_t)n >= sizeof(full))
		return -1;
	if (stat(full, &st) == 0)
		return 1;
	return errno == ENOENT ? 0 : -1;
}

/*
 * "idle-off" and not the init script's "stop", because the helper already
 * knows two things this daemon does not. It asks libra2-radiod whether
 * anything is USING Wi-Fi and refuses if so, and it leaves the switch file
 * saying on, so the status bar still reads enabled while the link is down.
 * That is exactly the state stock sits in between uses: the icon shows Wi-Fi
 * enabled and crossed out.
 *
 * NOTHING HERE EVER TURNS IT BACK ON. Stock reconnects when the reader taps
 * the Wi-Fi icon and opens the drop-down, not when they turn a page, and a
 * daemon that raised the radio on the first input after every idle would
 * spend more than every idle saved. The bring-up belongs to whoever shows
 * that intent.
 */
static int radio_idle_off(const struct pd_opts *opts)
{
	char *argv[3];

	argv[0] = (char *)"/usr/sbin/libra2-wifi";
	argv[1] = (char *)"idle-off";
	argv[2] = NULL;
	return run_command(argv, opts->dry_run);
}

/* Every attribute the executor needs, or a refusal. Missing capability is
 * never an implied idle: a path this daemon cannot name is a daemon that does
 * not idle, which is the safe way to be wrong. */
static int idle_capable(const struct pd_paths *p)
{
	return p->pm_lock_file && p->pm_lock_file[0] && p->touch_wake &&
	       p->touch_wake[0] && p->rtc_alarm && p->rtc_alarm[0] &&
	       p->rtc_seconds && p->rtc_seconds[0] && p->wakeup_count &&
	       p->wakeup_count[0] && p->power_state && p->power_state[0];
}

/*
 * WHY A TRANSPARENT IDLE IS NOT HAPPENING, said when it changes (round 97).
 *
 * The policy answers with a reason on every pass and nothing used to say it,
 * so a device that never idled in a book looked exactly like one that did and
 * the bench could not tell which. One line when the reason changes, at most
 * once a minute: the work lease comes and goes with every page the launcher
 * draws, and a line per flicker would fill the card. A NULL hold is an idle
 * going ahead, which re-arms the next line.
 */
static void say_idle_hold(const char *hold, const char *work_hold, long long t)
{
	static const char *said;
	static long long said_at = -60000;
	const char *why = hold;

	if (hold == NULL) {
		said = NULL;
		return;
	}
	/* The policy's own word for this hold is generic; the core's says
	 * which hook or which timer it was. */
	if (work_hold != NULL && strcmp(hold, "input or work pending") == 0)
		why = work_hold;
	if (why == said || t - said_at < 60000)
		return;
	said = why;
	said_at = t;
	say("transparent idle: holding off: %s", why);
}

/*
 * One pass of transparent idle. Returns 1 if the device actually slept.
 *
 * ORDER MATTERS AND IS NOT ARBITRARY. The lease is taken before the decision,
 * because "can I sleep" and "am I the one who may" are the same question
 * asked once. The radio is dealt with BEFORE the sleep and on its own pass,
 * because taking a link down is itself activity and a device should not
 * suspend in the same breath. And the executor re-checks input after every
 * step it takes, so nothing here needs to guess whether a finger arrived
 * while we were deciding.
 */
static int try_transparent_idle(struct pd_core *core, const struct pd_config *cfg,
				const struct pd_opts *opts,
				const struct pd_paths *paths,
				const struct pd_env *env,
				const struct pd_decision *decision,
				struct pd_idle_state *state,
				struct pd_input *inputs, size_t input_count,
				long long t)
{
	struct pd_idle_env ie;
	struct pd_idle_plan plan;
	struct pd_idle_files files;
	char lock_path[1024];
	char pm_lock[1024], touch[1024], alarm[1024], rtcs[1024], wcount[1024], state_p[1024];
	char accel[1024];
	const char *root = paths->root != NULL ? paths->root : "";
	const char *work_hold;
	int lease = -1, rc = 0, up, off_s, slept_any = 0;
	int fds[32];
	size_t nfd = 0, i;
	long long wake_s = 0, boot_after, mono_after, slept;

	memset(&ie, 0, sizeof(ie));
	ie.enabled = 1;
	ie.capable = idle_capable(paths);
	/* Set below, from the work lock's existence. */
	ie.pending_input = 0;
	/*
	 * ROUND 97: A HOOK THAT SAYS SO IS NOT WORK. The reader in a book holds
	 * the hook to own its sleep and the power key, and marks it
	 * "transparent-idle": it takes part in the work lock, so the lock is
	 * what says whether it is quiet. Every other hook still holds the idle
	 * off, and so does whatever held a timer, as before.
	 */
	work_hold = pd_core_transparent_hold(core, env, decision);
	ie.active_work = work_hold != NULL;
	ie.external_power = pd_on_external_power(env) != 0;
	ie.now_ms = t;
	ie.last_input_ms = t - (long long)decision->idle_seconds * 1000;
	if (ie.last_input_ms < 0)
		ie.last_input_ms = 0;
	ie.quiet_ms = (long long)cfg->transparent_idle_seconds * 1000;
	/* No app deadline exists yet; an app that wants one will publish it. */
	ie.app_deadline_ms = -1;
	ie.sleep_deadline_ms = cfg->idle_minutes > 0
		? ie.last_input_ms + (long long)cfg->idle_minutes * 60000
		: -1;
	off_s = pd_core_poweroff_in_seconds(core, env, t);
	ie.off_deadline_ms = (off_s == PD_UNKNOWN || off_s < 0)
		? -1 : t + (long long)off_s * 1000;

	/*
	 * READINESS IS THE FILE EXISTING, and it is checked BEFORE the lock,
	 * because pd_idle_try_sleep_lock creates the file and would otherwise
	 * answer its own question. No file means no app has ever taken the
	 * work lock, which means nothing is participating and this daemon has
	 * no business suspending behind a screen somebody may be drawing on.
	 */
	if (paths->idle_work_lock == NULL || paths->idle_work_lock[0] == '\0' ||
	    snprintf(lock_path, sizeof(lock_path), "%s%s", root,
		     paths->idle_work_lock) >= (int)sizeof(lock_path))
		return 0;
	{
		struct stat wst;
		ie.participants_ready = stat(lock_path, &wst) == 0 &&
					S_ISREG(wst.st_mode);
	}
	/*
	 * AND WE RETURN HERE RATHER THAN TAKING THE LOCK, which is not a
	 * shortcut: pd_idle_try_sleep_lock opens with O_CREAT, so asking for
	 * the lease would CREATE the very file whose existence is the
	 * readiness signal. Found on the bench, 22 September 2026: the daemon
	 * started, made its file, and from the next pass onwards believed the
	 * apps were participating when nothing was. A readiness test that the
	 * test itself satisfies is no test.
	 */
	if (!ie.participants_ready)
		return 0;
	lease = pd_idle_try_sleep_lock(lock_path);
	ie.exclusive_lease = lease >= 0;

	/* Asked with the radio counted as already down, because the answer
	 * decides whether taking it down is worth doing at all. */
	ie.radios_up_after_takedown = 0;
	plan = pd_idle_decide(state, &ie);
	if (!plan.suspend) {
		say_idle_hold(plan.hold, work_hold, t);
		goto out;
	}
	say_idle_hold(NULL, NULL, t);

	up = radio_is_up(paths);
	if (up != 0) {
		if (up > 0 && cfg->wifi_on_suspend == PD_WIFI_DOWN &&
		    radio_idle_off(opts) == 0) {
			say("transparent idle: the radio is down and the switch still says on, which is the state stock sits in between uses: Wi-Fi enabled, icon crossed out. It comes back when somebody opens the Wi-Fi drop-down, not on the next page turn.");
		} else if (up > 0 && cfg->wifi_on_suspend != PD_WIFI_DOWN) {
			say("transparent idle: holding off, wifi_on_suspend is keep and a held link makes this cost ten times more. (stock drops the link and sleeps at 1.96 mA; holding it up costs 19.7)");
		} else if (up < 0) {
			say("transparent idle: holding off, the radio's state could not be read and an unknown radio is an unknown drain");
		}
		goto out;
	}

	for (i = 0; i < input_count && nfd < sizeof(fds) / sizeof(fds[0]); i++)
		if (inputs[i].fd >= 0)
			fds[nfd++] = inputs[i].fd;
	if (nfd == 0)
		goto out;

	if (snprintf(pm_lock, sizeof(pm_lock), "%s%s", root, paths->pm_lock_file) >= (int)sizeof(pm_lock) ||
	    snprintf(touch, sizeof(touch), "%s%s", root, paths->touch_wake) >= (int)sizeof(touch) ||
	    snprintf(alarm, sizeof(alarm), "%s%s", root, paths->rtc_alarm) >= (int)sizeof(alarm) ||
	    snprintf(rtcs, sizeof(rtcs), "%s%s", root, paths->rtc_seconds) >= (int)sizeof(rtcs) ||
	    snprintf(wcount, sizeof(wcount), "%s%s", root, paths->wakeup_count) >= (int)sizeof(wcount) ||
	    snprintf(state_p, sizeof(state_p), "%s%s", root, paths->power_state) >= (int)sizeof(state_p))
		goto out;
	files.pm_lock = pm_lock;
	files.touch_wake = touch;
	/* Optional, round 97: no file there is an idle on touch alone. */
	files.accel_wake = NULL;
	if (paths->accel_wake != NULL && paths->accel_wake[0] != '\0') {
		if (snprintf(accel, sizeof(accel), "%s%s", root, paths->accel_wake) >=
		    (int)sizeof(accel))
			goto out;
		files.accel_wake = accel;
	}
	files.alarm = alarm;
	files.rtc_seconds = rtcs;
	files.wakeup_count = wcount;
	files.state = state_p;

	if (plan.wake_deadline_ms >= 0) {
		wake_s = (plan.wake_deadline_ms - t + 999) / 1000;
		if (wake_s < 1)
			wake_s = 1;
	}

	if (opts->dry_run) {
		say("transparent idle: would suspend behind the screen now%s (dry run)",
		    wake_s ? ", with an alarm" : ", waking on touch only");
		goto out;
	}

	/*
	 * THE SHALLOW TIER, ASSERTED AND NOT ASSUMED.
	 *
	 * Patch 0052 gates every "sleep" pinctrl state on this flag, so a
	 * shallow suspend taken with it left high would park the pads of
	 * peripherals that are still powered. That is the six milliamps round
	 * 90 measured, and a deep sleep that ended badly is all it would take
	 * to leave the flag set. pm puts it back to 0 itself; this is the
	 * belt. Best effort: a kernel without the node is a kernel with no
	 * tiers, where there is nothing to get wrong.
	 */
	if (paths->suspend_tier != NULL && paths->suspend_tier[0] != '\0') {
		char tier[1024];
		int fd;

		if (snprintf(tier, sizeof(tier), "%s%s", root, paths->suspend_tier)
		    < (int)sizeof(tier) &&
		    (fd = open(tier, O_WRONLY | O_CLOEXEC)) >= 0) {
			if (write(fd, "0\n", 2) != 2)
				say("transparent idle: could not ask for the shallow suspend tier (%s); going on, because a tier that will not move is a kernel that has none",
				    strerror(errno));
			close(fd);
		}
	}

	rc = pd_idle_execute(&files, fds, nfd, wake_s);
	if (rc < 0) {
		say("transparent idle: did not suspend (%s). Backing off before the next attempt.",
		    strerror(errno));
		pd_idle_result(state, t, 1, 0);
		goto out;
	}

	/*
	 * boot_after >= 0 IS THE SUCCESS TEST, not the return value, and this
	 * cost a bench run. read_clocks returns 1 on success and 0 on
	 * failure, the opposite way round from most of this file, and it sets
	 * *boot_out to -1 when it gives up. The first draft here read
	 * "== 0" as success, so every GOOD reading took the failure branch:
	 * the transparent resume was never recorded, the clock was never
	 * rebased, nothing was logged, and the next pass found the whole
	 * thirty-minute gap and announced a sleep this daemon had in fact run
	 * itself. do_suspend above tests boot >= 0 for exactly this reason; do
	 * the same.
	 */
	(void)read_clocks(&boot_after, &mono_after);
	if (boot_after >= 0) {
		slept = pd_core_notice_transparent_resume(core, boot_after - mono_after);
		if (slept > 0) {
			slept_any = 1;
			say("transparent idle: asleep for %lld ms behind the screen, and the idle clock kept running, so a sleep somebody set still falls due on time",
			    slept);
		} else {
			/* The core had no clock baseline yet, so this first
			 * one is only recorded, not measured. Said out loud
			 * so a silent pass is never mistaken for not idling. */
			say("transparent idle: suspended behind the screen and came back; this one set the clock baseline, so its length is not reported. The next one is measured.");
		}
		/* A sleep that ended almost at once was ended by something we
		 * did not expect; the policy backs off rather than spinning. */
		pd_idle_result(state, t, 0, slept <= 1000);

		/*
		 * ROUND 97: A TURN IS SOMEBODY HANDLING THE DEVICE. It arrives
		 * as no input event, so it is asked of the kernel: the
		 * interrupt that ended the sleep, by name. Without this the
		 * next pass would find the device as idle as before and sleep
		 * it again before libra2-orientd had read the new position.
		 */
		if (pd_wake_irq_named(root, paths->wakeup_irq, paths->interrupts,
				      paths->accel_irq_name) == 1) {
			pd_core_notice_turned(core, mono_after);
			say("transparent idle: woken by a turn of the device, so the idle clock starts again and the page has time to follow the turn");
		}
	} else {
		pd_idle_result(state, t, 0, 0);
	}

out:
	if (lease >= 0)
		close(lease);
	return slept_any;
}

static void signal_launcher(const struct pd_opts *opts, const struct pd_paths *paths)
{
	int pid;

	if (opts->launcher_name == NULL || opts->launcher_name[0] == '\0')
		return;

	pid = pd_find_process(paths, opts->launcher_name);
	if (pid < 0) {
		say("no %s is running, so nothing was signalled; the state file is there for whoever starts next",
		    opts->launcher_name);
		return;
	}
	if (opts->dry_run) {
		say("dry run, not signalling: SIGUSR2 to %s (pid %d)",
		    opts->launcher_name, pid);
		return;
	}
	if (kill(pid, SIGUSR2) != 0)
		say("could not send SIGUSR2 to %s (pid %d): %s", opts->launcher_name,
		    pid, strerror(errno));
	else
		say("SIGUSR2 sent to %s (pid %d)", opts->launcher_name, pid);
}

/*
 * Publish the percentage and poke the launcher.
 *
 * Written to a sibling file and renamed, so a reader woken by the signal
 * cannot catch a half-written number: rename is atomic within a directory, and
 * /run is one tmpfs. The file is one line and one line only, the percentage in
 * decimal with a newline, because the launcher has to parse it and a format
 * with room for opinions is a format that will grow one.
 */
static void do_low_battery(const struct pd_opts *opts, const struct pd_paths *paths,
			   int capacity)
{
	char tmp[PATH_MAX];
	FILE *f;

	say("battery is at %d%%", capacity);

	if (opts->low_battery_file == NULL || opts->low_battery_file[0] == '\0')
		return;

	if (opts->dry_run) {
		say("dry run, not writing: %s = %d", opts->low_battery_file, capacity);
		signal_launcher(opts, paths);
		return;
	}

	if (snprintf(tmp, sizeof(tmp), "%s.new", opts->low_battery_file) >=
	    (int)sizeof(tmp)) {
		say("%s is too long a path to write atomically", opts->low_battery_file);
		return;
	}

	f = fopen(tmp, "w");
	if (f == NULL) {
		say("cannot write %s: %s", tmp, strerror(errno));
		return;
	}
	fprintf(f, "%d\n", capacity);
	if (fclose(f) != 0) {
		say("cannot finish writing %s: %s", tmp, strerror(errno));
		unlink(tmp);
		return;
	}
	if (rename(tmp, opts->low_battery_file) != 0) {
		say("cannot rename %s to %s: %s", tmp, opts->low_battery_file,
		    strerror(errno));
		unlink(tmp);
		return;
	}
	say("wrote %d to %s", capacity, opts->low_battery_file);
	signal_launcher(opts, paths);
}

/* The other edge: the battery came back up, so take the file away and say so.
 * Absence of the file is the whole "no warning outstanding" signal. */
static void do_clear_low_battery(const struct pd_opts *opts,
				 const struct pd_paths *paths, int capacity)
{
	say("battery is back to %d%%, above the warning threshold", capacity);

	if (opts->low_battery_file == NULL || opts->low_battery_file[0] == '\0')
		return;

	if (opts->dry_run) {
		say("dry run, not removing: %s", opts->low_battery_file);
		signal_launcher(opts, paths);
		return;
	}

	if (unlink(opts->low_battery_file) != 0 && errno != ENOENT) {
		say("cannot remove %s: %s", opts->low_battery_file, strerror(errno));
		return;
	}
	say("removed %s", opts->low_battery_file);
	signal_launcher(opts, paths);
}

/*
 * Round 85: gauge.state, the card's copy of the kernel's learned charge_full.
 *
 * The kernel keeps the figure in the PMIC's own register across a warm reboot;
 * the card is for the day the PMIC resets and forgets. One line, five fields,
 * self-checking (powerd_core.h says how), written to a sibling and renamed
 * like the low-battery file, and only when the kernel's number differs from
 * the one already on the card: a learn is a handful of events a month, and
 * vfat mounted flush turns every write into a metadata storm. Never while
 * the card is a drive on a computer, because the computer owns the
 * filesystem then; the write is retried each poll and the deferral said once.
 * This daemon never writes the kernel's charge_full; S45libra2-power does
 * that, once, at boot, from this file.
 */
static int seed_gauge_state(const struct pd_opts *opts)
{
	char line[160];
	const char *reason = NULL;
	int uah = PD_UNKNOWN;
	FILE *f;

	if (opts->gauge_state_path == NULL || opts->gauge_state_path[0] == '\0')
		return PD_UNKNOWN;
	f = fopen(opts->gauge_state_path, "r");
	if (f == NULL) {
		say("gauge: no gauge.state at %s yet, so the first charge_full the kernel publishes will be written there",
		    opts->gauge_state_path);
		return PD_UNKNOWN;
	}
	if (fgets(line, sizeof(line), f) == NULL)
		line[0] = '\0';
	fclose(f);
	if (pd_gauge_parse(line, &uah, &reason) == 0) {
		say("gauge: gauge.state holds %d uAh", uah);
		return uah;
	}
	say("gauge: gauge.state is unreadable (%s), ignored; it will be rewritten when the kernel says a figure",
	    reason != NULL ? reason : "no reason");
	return PD_UNKNOWN;
}

static void save_gauge_state(const struct pd_opts *opts, int uah, int *last,
			     int *deferred_said, int card_shared)
{
	char tmp[PATH_MAX];
	char ts[32];
	FILE *f;

	if (opts->gauge_state_path == NULL || opts->gauge_state_path[0] == '\0')
		return;
	if (card_shared) {
		if (!*deferred_said) {
			*deferred_said = 1;
			say("gauge: charge_full %d uAh not saved, the card is shared; it will be once the card is back",
			    uah);
		}
		return;
	}
	*deferred_said = 0;
	if (opts->dry_run) {
		say("dry run, not writing: %s = %d", opts->gauge_state_path, uah);
		*last = uah;
		return;
	}
	if (snprintf(tmp, sizeof(tmp), "%s.new", opts->gauge_state_path) >=
	    (int)sizeof(tmp)) {
		say("%s is too long a path to write atomically", opts->gauge_state_path);
		return;
	}
	f = fopen(tmp, "w");
	if (f == NULL) {
		say("cannot write %s: %s", tmp, strerror(errno));
		return;
	}
	timestamp(ts, sizeof(ts));
	fprintf(f, "libra2-gauge 1 %d %s %d\n", uah, ts, pd_gauge_check(uah));
	if (fclose(f) != 0) {
		say("cannot finish writing %s: %s", tmp, strerror(errno));
		unlink(tmp);
		return;
	}
	if (rename(tmp, opts->gauge_state_path) != 0) {
		say("cannot rename %s to %s: %s", tmp, opts->gauge_state_path,
		    strerror(errno));
		unlink(tmp);
		return;
	}
	if (*last == PD_UNKNOWN)
		say("gauge charge_full %d uAh saved to %s", uah, opts->gauge_state_path);
	else
		say("gauge charge_full %d uAh (was %d) saved", uah, *last);
	*last = uah;
}

/* The one place that runs the poweroff command, whatever asked for it. The
 * caller says why first, because the two reasons are not the same event: a
 * flat battery is a fault to look into and the timer is the device doing what
 * the reader set it to do. */
static void do_poweroff(const struct pd_opts *opts)
{
	char *argv[2];

	/* Before the sync, because sync() is the kernel's buffers and not
	 * this process's: a battery diary sitting in stdio would go down with
	 * the device otherwise. */
	log_flush();
	sync();

	argv[0] = (char *)opts->poweroff_command;
	argv[1] = NULL;
	run_command(argv, opts->dry_run);
}

static void do_poweroff_battery(const struct pd_opts *opts, int capacity)
{
	say("battery is at %d%% and discharging - powering off cleanly while there is still charge to do it with",
	    capacity);
	do_poweroff(opts);
}

/*
 * The power-off timer expired.
 *
 * Two sentences rather than one, because the second is the one a reader looking
 * at this log will be looking for: it says which clock gave the daemon the pass
 * it acted on. Round 14i made that a real question with two answers. The daemon
 * is blocked inside "pm suspend" for the whole of a sleep either way, so it
 * never gets a pass while the device is down; what it has now is an RTC alarm
 * armed at this deadline before the sleep, and the ordinary case is that the
 * alarm is what brought the device back. The other case is the sleep the daemon
 * could not arm an alarm for, because a cable was holding the power off when it
 * went down, and there the power off still lands at whatever woke the device.
 */
static void do_poweroff_timer(const struct pd_opts *opts, int minutes,
			      int away_seconds, int slept, int armed_seconds)
{
	say("Nobody has used this device for %d minutes, so it is switching off. (power_off_minutes=%d, and the idle clock reads %d seconds counting the time it spent asleep)",
	    away_seconds / 60, minutes, away_seconds);
	if (slept && armed_seconds > 0)
		say("It woke itself at the deadline to do this, so the switch off happened while nobody was here. (the alarm pm armed on rtc1 for %d seconds before the sleep, docs/power/sleep.md 15)",
		    armed_seconds);
	else if (slept)
		say("No alarm was armed for this sleep, so the switch off waited for whatever woke the device. (the power off was being held when it went down, most likely by a cable, and pm arms nothing it cannot act on)");
	do_poweroff(opts);
}

static void do_log_battery(struct pd_core *core, const struct pd_env *env,
			   long long when)
{
	char line[160];
	char cap[16], cur[24], vol[24];

	if (env->battery_capacity == PD_UNKNOWN)
		snprintf(cap, sizeof(cap), "?");
	else
		snprintf(cap, sizeof(cap), "%d", env->battery_capacity);
	if (env->battery_current_now == PD_UNKNOWN)
		snprintf(cur, sizeof(cur), "?");
	else
		snprintf(cur, sizeof(cur), "%d", env->battery_current_now);
	if (env->battery_voltage_now == PD_UNKNOWN)
		snprintf(vol, sizeof(vol), "?");
	else
		snprintf(vol, sizeof(vol), "%d", env->battery_voltage_now);

	/* The spec's shape exactly: capacity, status, current_now, voltage_now.
	 * Status has a space in it for "Not charging", so it is written with an
	 * underscore to keep the line five fields wide. */
	{
		const char *st = pd_batt_status_name(env->battery_status);
		char tidy[24];
		size_t i;

		snprintf(tidy, sizeof(tidy), "%s", st);
		for (i = 0; tidy[i] != '\0'; i++)
			if (tidy[i] == ' ')
				tidy[i] = '_';
		snprintf(line, sizeof(line), "%s %s %s %s", cap, tidy, cur, vol);
	}

	log_battery_line(line);
	pd_core_notice_battery_logged(core, when);
}

/*
 * What was found to read the battery from, said once per change.
 *
 * Once, and not once per poll, because these lines go to a log on the card
 * that a device writes to for weeks. But loudly, and again the moment the
 * answer changes, because the failure this replaces was silent: the daemon
 * read a node that did not exist, reported PD_UNKNOWN forever, and the low
 * battery warning and the clean power-off could never fire (DEVIATIONS 296).
 */
struct pd_battery_report {
	int said;
	enum pd_supply_source source;
	char node[PD_SUPPLY_NAME_MAX];
	int capacity_unknown;
};

static void report_battery(struct pd_battery_report *r, const struct pd_env *env)
{
	int node_changed = !r->said || r->source != env->battery_source ||
			   strcmp(r->node, env->battery_node) != 0;
	int unknown = env->battery_capacity == PD_UNKNOWN;

	if (node_changed) {
		switch (env->battery_source) {
		case PD_SUPPLY_SRC_TYPE:
			say("battery: reading %s, the node whose type is Battery",
			    env->battery_node);
			break;
		case PD_SUPPLY_SRC_NAME:
			say("battery: no power supply reports type Battery, so falling back to the configured name %s",
			    env->battery_node);
			break;
		case PD_SUPPLY_SRC_NONE:
		default:
			say("battery: there is no battery node to read and no name to fall back to, so there is no percentage and no low-battery action on this device");
			break;
		}
		r->said = 1;
		r->source = env->battery_source;
		snprintf(r->node, sizeof(r->node), "%s", env->battery_node);
		/* A new node is a new question, so the state of the last one
		 * says nothing about this one. */
		r->capacity_unknown = 0;
		if (!unknown)
			return;
	}

	if (unknown && !r->capacity_unknown) {
		if (env->battery_source == PD_SUPPLY_SRC_NONE)
			say("battery: no percentage, so nothing will warn at low_battery_warn_percent and nothing will power off at low_battery_off_percent");
		else if (!env->battery_capacity_present)
			say("battery: %s has no capacity file, so this kernel offers no percentage at all - nothing will warn at low_battery_warn_percent and nothing will power off at low_battery_off_percent",
			    env->battery_node);
		else
			say("battery: %s has a capacity file that does not read as a number - nothing will warn at low_battery_warn_percent and nothing will power off at low_battery_off_percent",
			    env->battery_node);
		r->capacity_unknown = 1;
	} else if (!unknown && r->capacity_unknown) {
		say("battery: %s reads %d%% now, so the low-battery actions are live again",
		    env->battery_node, env->battery_capacity);
		r->capacity_unknown = 0;
	}
}

/*
 * The same, for the cable: which node the mains and USB readings come from,
 * and whether either can be read at all.
 *
 * Said once per change for the same reason as the battery's. The failure it
 * replaces was silent in the same way: the daemon read nodes called ac and usb
 * that the mainline kernel does not have, decided the device was off the
 * cable, and idle-suspended it while it charged (DEVIATIONS 301).
 */
struct pd_supply_report {
	int said;
	enum pd_supply_source source;
	char node[PD_SUPPLY_NAME_MAX];
	int online_unknown;
};

static void report_supply(struct pd_supply_report *r, const char *what,
			  const char *type, enum pd_supply_source source,
			  const char *node, int online)
{
	int node_changed = !r->said || r->source != source ||
			   strcmp(r->node, node) != 0;
	int unknown = online == PD_UNKNOWN;

	if (node_changed) {
		switch (source) {
		case PD_SUPPLY_SRC_TYPE:
			say("%s: reading %s, the node whose type is %s", what,
			    node, type);
			break;
		case PD_SUPPLY_SRC_CONTROLLER:
			say("%s: reading %s attachment and runtime power state", what, node);
			break;
		case PD_SUPPLY_SRC_NAME:
			say("%s: no power supply reports type %s, so falling back to the configured name %s",
			    what, type, node);
			break;
		case PD_SUPPLY_SRC_NONE:
		default:
			say("%s: there is no %s node to read and no name to fall back to",
			    what, type);
			break;
		}
		r->said = 1;
		r->source = source;
		snprintf(r->node, sizeof(r->node), "%s", node);
		r->online_unknown = 0;
		if (!unknown)
			return;
	}

	if (unknown && !r->online_unknown) {
		if (source == PD_SUPPLY_SRC_CONTROLLER)
			say("%s: controller state is unknown; automatic timers are held", what);
		else
			say("%s: nothing here has a readable online file, so the %s state is UNKNOWN and not \"off the cable\" - whether the device is on power is decided by the supplies that can be read",
			    what, what);
		r->online_unknown = 1;
	} else if (!unknown && r->online_unknown) {
		say("%s: %s reads online %d now", what, node, online);
		r->online_unknown = 0;
	}
}

static void report_supplies(struct pd_supply_report *mains,
			    struct pd_supply_report *usb,
			    const struct pd_env *env)
{
	report_supply(mains, "mains", "Mains", env->ac_source, env->ac_node,
		      env->ac_online);
	report_supply(usb, "usb", "USB", env->usb_source, env->usb_node,
		      env->usb_online);
}

/* An online reading in words. -1 in a log line is not a state anyone reads. */
static const char *online_word(int online)
{
	if (online == PD_UNKNOWN)
		return "unknown";
	return online ? "yes" : "no";
}

/* ------------------------------------------------------------------------ */
/* Config                                                                   */
/* ------------------------------------------------------------------------ */

static int load_config(const char *path, struct pd_config *cfg, int loud)
{
	char *text = NULL;
	long size;
	FILE *f;
	struct pd_config_report report;

	pd_config_defaults(cfg);

	f = fopen(path, "r");
	if (f == NULL) {
		if (loud)
			say("no %s, using the built-in defaults", path);
		return 0;
	}

	if (fseek(f, 0, SEEK_END) != 0 || (size = ftell(f)) < 0 ||
	    fseek(f, 0, SEEK_SET) != 0) {
		say("cannot measure %s: %s - using the built-in defaults", path,
		    strerror(errno));
		fclose(f);
		return -1;
	}

	text = malloc((size_t)size + 1);
	if (text == NULL) {
		say("out of memory reading %s - using the built-in defaults", path);
		fclose(f);
		return -1;
	}
	if (fread(text, 1, (size_t)size, f) != (size_t)size && ferror(f)) {
		say("cannot read %s: %s - using the built-in defaults", path,
		    strerror(errno));
		free(text);
		fclose(f);
		return -1;
	}
	text[size] = '\0';
	fclose(f);

	pd_config_parse(cfg, text, warn_from_config, NULL, &report);
	free(text);

	if (loud || report.errors > 0)
		say("read %s: %d setting(s) applied, %d line(s) rejected", path,
		    report.keys_set, report.errors);
	return report.errors;
}

/* What the daemon believes right now. Written at startup and again after every
 * SIGHUP, so the log answers "what settings is it actually running with"
 * without anyone having to work it out from the file. */
static void minutes_word(int minutes, char *buf, size_t len)
{
	if (minutes <= 0)
		snprintf(buf, len, "never");
	else
		snprintf(buf, len, "%d", minutes);
}

static void log_settings(const struct pd_config *cfg)
{
	char sleep_after[16];
	char power_off_after[16];

	minutes_word(cfg->idle_minutes, sleep_after, sizeof(sleep_after));
	minutes_word(cfg->power_off_minutes, power_off_after,
		     sizeof(power_off_after));

	/* The sentence first and the settings after it, so the log answers
	 * "what is this device going to do" before it answers "with which
	 * values". */
	if (cfg->idle_minutes > 0 && cfg->power_off_minutes > 0)
		say("The device sleeps after %d minutes with nobody using it, and switches off after %d. (both counted from the last thing a person did, and the second one counts the time it spends asleep)",
		    cfg->idle_minutes, cfg->power_off_minutes);
	else if (cfg->idle_minutes > 0)
		say("The device sleeps after %d minutes with nobody using it, and never switches itself off. (power_off_minutes=never)",
		    cfg->idle_minutes);
	else if (cfg->power_off_minutes > 0)
		say("The device never sleeps on its own, and switches off after %d minutes with nobody using it. (idle_minutes=never)",
		    cfg->power_off_minutes);
	else
		say("The device neither sleeps nor switches off on its own, so only the power key and the cover do. (idle_minutes=never power_off_minutes=never)");

	/*
	 * The arithmetic the alarm is armed from, said at startup rather than
	 * only when it happens, because a reader wondering whether their device
	 * is going to switch itself off overnight should be able to read the
	 * answer out of the first ten lines of the log.
	 */
	if (cfg->power_off_minutes > 0)
		say("The switch off happens while you are away, not at your next press: before each sleep the device arms an RTC alarm for whatever is left of the %d minutes. (power_off_minutes less the time already spent away, rounded up to the second; nothing is armed while the device is on a cable, because the power off does not fire there)",
		    cfg->power_off_minutes);

	/*
	 * Round 14i-2, and it is said at startup for the same reason the line
	 * above is: a reader who plugs the device in overnight should be able
	 * to read what it will do out of the top of the log rather than work it
	 * out from a hold line four hours down.
	 */
	if (cfg->power_off_minutes > 0 && cfg->idle_minutes > 0)
		say("On a cable it keeps sleeping on the %d minute timer once those %d minutes have passed, rather than standing awake waiting to switch off. (a charger stops the power off and nothing else)",
		    cfg->idle_minutes, cfg->power_off_minutes);

	/*
	 * A power off that is due before the sleep is not an error and is not
	 * corrected, because it is a thing somebody can mean: a device that
	 * stops rather than sleeps. It is said out loud because the more likely
	 * cause is two rows set the wrong way round on the settings page.
	 */
	if (cfg->power_off_minutes > 0 && cfg->idle_minutes > 0 &&
	    cfg->power_off_minutes <= cfg->idle_minutes)
		say("This device will switch off rather than sleep, because it is set to power off no later than it sleeps. (power_off_minutes=%d is not greater than idle_minutes=%d)",
		    cfg->power_off_minutes, cfg->idle_minutes);

	say("idle_minutes=%s power_off_minutes=%s suspend_on_power=%s ssh_inhibits=%s ssh_port=%d warn=%d%% off=%d%% wifi_on_suspend=%s transparent_idle=%s transparent_idle_seconds=%d",
	    sleep_after, power_off_after, cfg->suspend_on_power ? "yes" : "no",
	    cfg->ssh_inhibits ? "yes" : "no", cfg->ssh_port,
	    cfg->low_battery_warn_percent, cfg->low_battery_off_percent,
	    cfg->wifi_on_suspend == PD_WIFI_KEEP ? "keep" : "down",
	    cfg->transparent_idle ? "yes" : "no", cfg->transparent_idle_seconds);

	/*
	 * Said in words as well as in the key list, because the two sleep
	 * settings mean different things and a reader of this log should not
	 * have to know that. "Sleep after" governs the sleep COVER and the
	 * device going away; transparent idle is the device suspending behind
	 * whatever is on the screen and coming back on the first tap, which is
	 * what stock does at EVERY sleep setting including Never. A unit set
	 * to never sleep still idles, and that is not a contradiction.
	 */
	if (cfg->transparent_idle)
		say("Transparent idle is on: after %d seconds of quiet this device suspends behind whatever is on the screen and the first tap brings it back. That happens whatever \"Sleep after\" says, including Never, which is what stock does. (transparent_idle_seconds)",
		    cfg->transparent_idle_seconds);
	else
		say("Transparent idle is off, so this device stays awake between uses and only the timers above put it to sleep. (transparent_idle=no)");

	/*
	 * Round 85: the gate on the flat-battery power off, said at startup for
	 * the reason the lines above are: a reader whose device switched off
	 * at a percentage they did not believe should find the rule here.
	 */
	if (cfg->low_battery_off_max_voltage_uv > 0)
		say("The power off at %d%% is refused while voltage_now is above %d uV, and the refusal is written here, because a percentage is the gauge's opinion and a flat pack is a voltage. (low_battery_off_max_voltage_uv; 0 disables the gate)",
		    cfg->low_battery_off_percent, cfg->low_battery_off_max_voltage_uv);
	else
		say("low_battery_off_max_voltage_uv is 0, so the power off at %d%% trusts the percentage alone",
		    cfg->low_battery_off_percent);
}

/* ------------------------------------------------------------------------ */
/* Startup                                                                  */
/* ------------------------------------------------------------------------ */

/*
 * The sleep verb: "libra2-powerd sleep".
 *
 * It does not sleep the device. It finds the running daemon and asks it to,
 * and that indirection is the whole point of the verb existing at all. The
 * daemon owns the resume settle window, the debounce clock and the idle clock,
 * and a second process writing /sys/power/state behind its back would come
 * back to a daemon that thinks the device never slept: the wake press would
 * then read as a fresh request and the device would sleep again, which is the
 * exact failure pd_core_notice_resume exists to prevent.
 *
 * ROUND 14L: that second process exists and always did. The launcher runs "pm
 * suspend" itself for a sleep that came from a book, and this daemon watched
 * it happen without knowing. It is not fixed by taking the sleep away from the
 * launcher, which owns the frame and must; it is fixed by the daemon noticing
 * the resume for itself, out of its own two clocks, before it reads a single
 * event (pd_core_notice_clocks). The verb is still the right way to ask.
 *
 * So this is a signal, and it refuses loudly when there is nobody to signal
 * rather than quietly doing the dangerous thing instead. A field session with
 * no daemon running has "pm suspend", which is the supported way to sleep a
 * device by hand and says so in its own help.
 *
 * The pidfile is preferred over the /proc scan because it is what
 * S45libra2-power wrote and is therefore the daemon this system started, not
 * merely a daemon.
 */
static int read_pidfile(const char *path)
{
	FILE *f;
	long pid = 0;
	int got;

	if (path == NULL || path[0] == '\0')
		return -1;
	f = fopen(path, "r");
	if (f == NULL)
		return -1;
	got = fscanf(f, "%ld", &pid);
	fclose(f);
	if (got != 1 || pid <= 0)
		return -1;
	return (int)pid;
}

/*
 * The three verbs, which are one mechanism: find the running daemon and send it
 * one signal.
 *
 *   sleep      SIGUSR1  sleep the device now
 *   activity   SIGCONT  somebody is here, restart both idle timers
 *   reload     SIGHUP   reread power.conf, which is how a settings row reaches
 *                       the daemon (docs/apps.md section 7)
 *
 * One function for all three so that a verb cannot come to find the daemon
 * differently from its siblings, and so the refusal when there is nobody to ask
 * reads the same whichever was typed.
 */
struct pd_verb {
	const char *name;
	int sig;
	/* "asked libra2-powerd (pid N, found by X) " + this. */
	const char *asked;
	/* What to do instead when no daemon is running, or NULL when there is
	 * nothing to suggest. */
	const char *by_hand;
};

static const struct pd_verb pd_verbs[] = {
	{ "sleep", SIGUSR1, "to sleep",
	  "to sleep the device by hand from here, run: pm suspend" },
	{ "activity", SIGCONT, "to restart its idle timers", NULL },
	{ "reload", SIGHUP, "to reread its settings", NULL }
};

static const struct pd_verb *find_verb(const char *word)
{
	size_t i;

	for (i = 0; i < sizeof(pd_verbs) / sizeof(pd_verbs[0]); i++)
		if (strcmp(word, pd_verbs[i].name) == 0)
			return &pd_verbs[i];
	return NULL;
}

static int cmd_verb(const struct pd_opts *opts, const struct pd_paths *paths,
		    const struct pd_verb *verb)
{
	int pid = read_pidfile(opts->pidfile);
	const char *how = "the pidfile";

	if (pid > 0 && kill(pid, 0) != 0 && errno == ESRCH) {
		say("%s names pid %d, which is not running any more", opts->pidfile, pid);
		pid = -1;
	}
	if (pid < 0) {
		pid = pd_find_process_except(paths, "libra2-powerd", (int)getpid());
		how = "a scan of /proc";
	}

	if (pid < 0) {
		say("no libra2-powerd is running, so there is nothing to ask");
		if (verb->by_hand != NULL)
			say("%s", verb->by_hand);
		return 1;
	}

	if (opts->dry_run) {
		say("dry run, not signalling: signal %d to libra2-powerd (pid %d, found by %s)",
		    verb->sig, pid, how);
		return 0;
	}

	if (kill(pid, verb->sig) != 0) {
		say("could not signal libra2-powerd (pid %d, found by %s): %s",
		    pid, how, strerror(errno));
		return 1;
	}

	say("asked libra2-powerd (pid %d, found by %s) %s", pid, how, verb->asked);
	return 0;
}

/* Publish a boot-clock deadline for sleeps started by a resident reader.
 * Its foreground inhibitor owns the input key, not the timer while asleep.
 * A manual sleep also ends SSH, so neither suppresses this published alarm.
 * External power and a shared card still suppress it. Only changed deadlines
 * are written, to tmpfs, with rename so pm cannot see a partial record. */
static void publish_deadline(const struct pd_paths *paths,
                             const struct pd_core *core,
                             const struct pd_env *env,
                             long long boot, long long mono)
{
	static long long previous = LLONG_MIN;
	static int previous_minutes = -1;
	struct pd_env sleeping = *env;
	char path[PATH_MAX], tmp[PATH_MAX];
	long long deadline = 0;
	int seconds;
	FILE *f;

	if (boot < 0)
		return;
	sleeping.inhibit_file_present = 0;
	sleeping.ssh_sessions = 0;
	seconds = pd_core_poweroff_in_seconds(core, &sleeping, mono);
	if (boot >= 0 && seconds >= 0)
		deadline = (boot + (long long)seconds * 1000 + 999) / 1000;
	/* Whole-second rounding can alternate by one second without activity. */
	if (previous_minutes == core->cfg.power_off_minutes &&
	    (deadline == previous || (deadline > 0 && previous > 0 &&
	                             llabs(deadline - previous) <= 1)))
		return;
	if (snprintf(path, sizeof(path), "%s%s.deadline", paths->root,
	             paths->pm_lock_file) >= (int)sizeof(path) ||
	    snprintf(tmp, sizeof(tmp), "%s.new", path) >= (int)sizeof(tmp))
		return;
	f = fopen(tmp, "we");
	if (!f)
		return;
	fprintf(f, "%ld %lld %d\n", (long)getpid(), deadline,
	        core->cfg.power_off_minutes);
	if (fclose(f) != 0 || rename(tmp, path) != 0) {
		unlink(tmp);
		return;
	}
	previous = deadline;
	previous_minutes = core->cfg.power_off_minutes;
}

static void usage(FILE *out)
{
	fprintf(out,
		"libra2-powerd %s - power management for libra2-linux\n"
		"\n"
		"usage: libra2-powerd [options]\n"
		"       libra2-powerd sleep|activity|reload [-p PIDFILE] [-n]\n"
		"\n"
		"  sleep     ask the running daemon to sleep the device now\n"
		"  activity  tell it somebody is using the device, which restarts\n"
		"            both idle timers. For a program whose work does not\n"
		"            reach an input device.\n"
		"  reload    tell it to reread power.conf, which is what a settings\n"
		"            page does after it writes one\n"
		"\n"
		"  -c FILE   power.conf to read (default %s)\n"
		"  -i DEV    an input device to watch; repeat for more\n"
		"  -l FILE   the power log to append to\n"
		"  -I FILE   the nosuspend hook file\n"
		"  -U FILE   the marker libra2-usb leaves while the card is a drive\n"
		"            on a computer; while it exists neither timer fires\n"
		"  -k FILE   the lock pm holds for the whole of a sleep; a sleep is\n"
		"            never started while another one holds it\n"
		"  -r DIR    prefix every sysfs and proc path with DIR (testing)\n"
		"  -P DIR    the power supply class directory\n"
		"  -b NAME   the battery supply name, used only when no node's type is Battery\n"
		"  -a NAME   the mains supply name\n"
		"  -u NAME   the usb supply name\n"
		"  -m CMD    the pm command suspend is asked of\n"
		"  -O CMD    the poweroff command a flat battery is stopped with\n"
		"  -w FILE   where a low battery publishes its percentage\n"
		"  -L NAME   the launcher process signalled with SIGUSR2 about it\n"
		"  -G FILE   where the kernel's learned charge_full is copied to on\n"
		"            the card, one line, rewritten only when it changes\n"
		"  -p FILE   write the pid here\n"
		"  -K        foreground session owns power-button actions\n"
		"            button events still count as activity\n"
		"  -B        fork into the background\n"
		"  -n        decide and log, but never suspend, draw or power off\n"
		"  -v        say what it is thinking on every poll\n"
		"  -V        print the version and exit\n"
		"  -h        this\n"
		"\n"
		"  --dump-config [FILE]   print the effective settings and exit\n"
		"\n"
		"SIGHUP rereads the config file and SIGUSR1 sleeps the device, which\n"
		"is what the reload and sleep verbs send. SIGCONT is the activity\n"
		"notice. SIGTERM and SIGINT stop cleanly.\n",
		LIBRA2_POWERD_VERSION, "/mnt/onboard/libra2-linux/power.conf");
}

static void add_input(struct pd_opts *opts, const char *path)
{
	char **grown = realloc(opts->inputs, (opts->input_count + 1) * sizeof(char *));

	if (grown == NULL) {
		fprintf(stderr, "powerd: out of memory adding %s\n", path);
		exit(1);
	}
	opts->inputs = grown;
	opts->inputs[opts->input_count] = (char *)path;
	opts->input_count++;
}

/* Where S45libra2-power puts the pidfile, and therefore where the sleep verb
 * looks when it was not told. The daemon itself still writes one only when it
 * is given -p. */
#define PD_DEFAULT_PIDFILE "/run/libra2-powerd.pid"

/* Open the power log for appending, if there is one to open. Shared by the
 * daemon and by the sleep verb: a sleep somebody asked for belongs in the same
 * log as the sleep that follows it, in order.
 *
 * "ae" AND NOT "a", AND THAT ONE LETTER IS WHY THE CARD COULD NEVER BE HANDED
 * OVER (round 68b).
 *
 * power.log lives on the card. This daemon opens it once and holds it for
 * life, and on suspend and on resume it forks pm, which restarts wifi. So
 * wpa_supplicant is a grandchild of this process, and without O_CLOEXEC it
 * inherits this stream. On the bench, 7 September 2026, wpa_supplicant was
 * holding /mnt/onboard/libra2-linux/log/power.log.1 write-only on fd 3: a file
 * it has no business with at all, kept open across an exec it never asked for.
 * The card is then pinned by the power manager's log through a process
 * libra2-usb has no way to stand down, and Connect to computer refuses.
 *
 * Nothing this daemon forks - pm, poweroff, the wifi init behind pm - has any
 * reason to hold the power log, so closing it on exec is the whole of the fix.
 * musl and glibc both honour the `e` mode flag. tests/48-powerd-daemon.sh
 * looks from inside the forked child and asserts it cannot see the log. */
static void open_log(const struct pd_opts *opts)
{
	struct stat st;

	if (opts->log_path == NULL || opts->log_path[0] == '\0')
		return;
	log_path = opts->log_path;
	log_stream = fopen(opts->log_path, "ae");
	if (log_stream == NULL) {
		if (log_to_stderr)
			fprintf(stderr,
				"powerd: cannot append to %s: %s - logging to stderr only\n",
				opts->log_path, strerror(errno));
		return;
	}
	/* What is already there counts towards the bound, or a daemon that
	 * restarts would start the fortnight again from whatever it inherited.
	 * The one stat this file does: at the open, never per line. */
	log_bytes = 0;
	if (stat(opts->log_path, &st) == 0 && S_ISREG(st.st_mode))
		log_bytes = (long long)st.st_size;
	if (log_bytes >= PD_LOG_MAX_BYTES)
		rotate_log();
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

int main(int argc, char **argv)
{
	struct pd_opts opts;
	struct pd_paths paths;
	struct pd_config cfg;
	struct pd_core core;
	struct pd_input *inputs = NULL;
	struct pollfd *pfds = NULL;
	struct pd_battery_report battery_report;
	int battery_start_said = 0;
	struct pd_supply_cache supply_cache = {0};
	struct pd_supply_report mains_report;
	struct pd_supply_report usb_report;
	size_t i;
	int opt;
	int dump_config = 0;
	const struct pd_verb *verb = NULL;
	long long implausible_reported = 0;
	long long notices_reported = 0;
	long long settle_dropped_reported = 0;
	int boottime_warned = 0;
	/*
	 * The alarm the last sleep was armed with, in seconds, or 0 for a sleep
	 * that had none. Held here rather than in the core because it is a fact
	 * about the last call to pm and not a decision: the power-off line reads
	 * it to say whether the device woke itself or waited to be woken.
	 */
	int armed_seconds = 0;
	int stuck_polls = 0;
	int last_gauge_saved = PD_UNKNOWN;
	int gauge_deferred_said = 0;

	memset(&opts, 0, sizeof(opts));
	memset(&battery_report, 0, sizeof(battery_report));
	memset(&mains_report, 0, sizeof(mains_report));
	memset(&usb_report, 0, sizeof(usb_report));
	opts.config_path = "/mnt/onboard/libra2-linux/power.conf";
	opts.log_path = "/mnt/onboard/libra2-linux/log/power.log";
	opts.pm_command = "/usr/sbin/pm";
	opts.poweroff_command = "/sbin/poweroff";
	opts.low_battery_file = "/run/libra2-low-battery";
	opts.launcher_name = "libra2-launcher2";
	opts.gauge_state_path = "/mnt/onboard/libra2-linux/gauge.state";
	pd_paths_defaults(&paths);

	/* --dump-config is the only long option, and it is here so the tests
	 * can ask the C parser what it made of a file and compare that with
	 * what pm's shell parser made of the same file. */
	for (i = 1; i < (size_t)argc; i++) {
		if (strcmp(argv[i], "--dump-config") != 0)
			continue;
		dump_config = 1;
		if (i + 1 < (size_t)argc && argv[i + 1][0] != '-')
			opts.config_path = argv[i + 1];
		break;
	}

	if (dump_config) {
		char buf[1024];

		/* Complaints about the file go to stderr, where log_line puts
		 * them; stdout carries nothing but the dump, so a caller can
		 * compare it byte for byte with pm's own view of the file. */
		load_config(opts.config_path, &cfg, 0);
		if (pd_config_dump(&cfg, buf, sizeof(buf)) < 0) {
			fprintf(stderr, "powerd: the config does not fit in the dump buffer\n");
			return 1;
		}
		fputs(buf, stdout);
		return 0;
	}

	/*
	 * The verb, taken off the front before getopt sees the line.
	 *
	 * Removed rather than skipped because getopt is not required to
	 * permute: glibc reorders argv so that options after a non-option are
	 * still found, and musl - which is what this binary is built against
	 * for the device - stops at the first non-option instead. So
	 * "libra2-powerd sleep -p FILE" would silently ignore -p on the target
	 * and honour it on the build host, which is the worst of both.
	 */
	if (argc > 1 && argv[1][0] != '-') {
		verb = find_verb(argv[1]);
		if (verb == NULL) {
			fprintf(stderr, "powerd: there is no verb called %s\n",
				argv[1]);
			usage(stderr);
			return 2;
		}
		argv[1] = argv[0];
		argv++;
		argc--;
	}

	while ((opt = getopt(argc, argv, "c:i:l:I:U:k:r:P:b:a:u:m:O:w:L:p:G:KBnvVh")) != -1) {
		switch (opt) {
		case 'c': opts.config_path = optarg; break;
		case 'i': add_input(&opts, optarg); break;
		case 'l': opts.log_path = optarg; break;
		case 'I': paths.inhibit_file = optarg; break;
		case 'U': paths.usb_share_marker = optarg; break;
		case 'k': paths.pm_lock_file = optarg; break;
		case 'r': paths.root = optarg; break;
		case 'P': paths.power_supply_dir = optarg; break;
		case 'b': paths.battery = optarg; break;
		case 'a': paths.ac = optarg; break;
		case 'u': paths.usb = optarg; break;
		case 'm': opts.pm_command = optarg; break;
		case 'O': opts.poweroff_command = optarg; break;
		case 'w': opts.low_battery_file = optarg; break;
		case 'L': opts.launcher_name = optarg; break;
		case 'p': opts.pidfile = optarg; break;
		case 'G': opts.gauge_state_path = optarg; break;
		case 'K': opts.external_power_key = 1; break;
		case 'B': opts.background = 1; break;
		case 'n': opts.dry_run = 1; break;
		case 'v': opts.verbose = 1; break;
		case 'V':
			printf("libra2-powerd %s\n", LIBRA2_POWERD_VERSION);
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
		fprintf(stderr, "powerd: unexpected argument: %s\n", argv[optind]);
		usage(stderr);
		return 2;
	}

	if (verb != NULL) {
		int rc;

		if (opts.pidfile == NULL)
			opts.pidfile = PD_DEFAULT_PIDFILE;
		open_log(&opts);
		rc = cmd_verb(&opts, &paths, verb);
		/* The close is the flush: see log_write. */
		if (log_stream != NULL)
			fclose(log_stream);
		free(opts.inputs);
		return rc;
	}

	if (opts.input_count == 0)
		for (i = 0; i < sizeof(default_inputs) / sizeof(default_inputs[0]); i++)
			add_input(&opts, default_inputs[i]);

	if (opts.background) {
		pid_t pid = fork();

		if (pid < 0) {
			fprintf(stderr, "powerd: fork failed: %s\n", strerror(errno));
			return 1;
		}
		if (pid > 0)
			return 0;
		if (setsid() < 0)
			fprintf(stderr, "powerd: setsid failed: %s\n", strerror(errno));
		/* stdout and stderr go nowhere once we are detached; the power
		 * log is the record from here on. */
		log_to_stderr = 0;
		if (freopen("/dev/null", "r", stdin) == NULL ||
		    freopen("/dev/null", "w", stdout) == NULL ||
		    freopen("/dev/null", "w", stderr) == NULL) {
			/* Nowhere left to complain to, which is the point of
			 * the log file opened immediately after this. */
		}
	}

	open_log(&opts);

	if (opts.pidfile != NULL)
		write_pidfile(opts.pidfile);

	say("libra2-powerd %s starting%s", LIBRA2_POWERD_VERSION,
	    opts.dry_run ? " in dry-run mode: it will decide but never act" : "");

	load_config(opts.config_path, &cfg, 1);
	log_settings(&cfg);
	say("a low battery is published to %s and signalled to %s with SIGUSR2",
	    opts.low_battery_file, opts.launcher_name);
	if (paths.usb_share_marker != NULL && paths.usb_share_marker[0] != '\0')
		say("Neither timer runs while the card is a drive on a computer. (%s is what libra2-usb leaves behind while it is)",
		    paths.usb_share_marker);
	last_gauge_saved = seed_gauge_state(&opts);

	inputs = calloc(opts.input_count, sizeof(*inputs));
	/* One more than the inputs, for the autosleep alarm. */
	pfds = calloc(opts.input_count + 1, sizeof(*pfds));
	if (inputs == NULL || pfds == NULL) {
		say("out of memory setting up %lu input device(s)",
		    (unsigned long)opts.input_count);
		return 1;
	}
	for (i = 0; i < opts.input_count; i++) {
		inputs[i].path = opts.inputs[i];
		inputs[i].fd = -1;
	}

	if (open_inputs(inputs, opts.input_count) == 0) {
		/*
		 * Loud, and fatal. Without an input device there is no power
		 * key and no idle clock, so what is left is a battery monitor
		 * pretending to be a power manager. S45libra2-power logs this
		 * and carries on booting; it does not hold the boot up.
		 */
		say("not one of the %lu input device(s) could be opened - there is no power key and no idle clock, so there is nothing to do",
		    (unsigned long)opts.input_count);
		return 1;
	}

	signal(SIGTERM, on_stop);
	signal(SIGINT, on_stop);
	signal(SIGHUP, on_reload);
	signal(SIGUSR1, on_sleep_request);
	signal(SIGCONT, on_activity_notice);
	signal(SIGPIPE, SIG_IGN);

	struct pd_idle_state idle_state;
	struct autosleep_alarm alarm = { -1, -1, 0 };
	long long alarm_left_ms = -1;
	int autosleep = 0;
	nfds_t alarm_slot = 0;
	int alarm_polled = 0;
	int clocks_read;

	pd_core_init(&core, &cfg, now_ms());
	core.external_power_key = opts.external_power_key;

	/* Round 91. idle_state carries the wake-failure backoff between
	 * passes. Nothing here remembers that the radio was put down, because
	 * nothing here ever puts it back: see the note at the call site. */
	memset(&idle_state, 0, sizeof(idle_state));

	while (!want_stop) {
		struct pd_env env;
		struct pd_decision decision;
		nfds_t nfds = 0;
		long long t;
		long long bt;
		long long button_ms;
		int button_pending;
		int rc;

		if (want_reload) {
			want_reload = 0;
			say("SIGHUP: rereading %s", opts.config_path);
			load_config(opts.config_path, &cfg, 1);
			core.cfg = cfg;
			log_settings(&cfg);
		}


		for (i = 0; i < opts.input_count; i++) {
			if (inputs[i].fd < 0)
				continue;
			pfds[nfds].fd = inputs[i].fd;
			pfds[nfds].events = POLLIN;
			pfds[nfds].revents = 0;
			nfds++;
		}

		/* The autosleep alarm rides at the end of the set, after the
		 * inputs, so the input loop below never reaches it. */
		autosleep = autosleep_on(&paths);
		core.plug_in_is_use = autosleep;
		alarm_polled = 0;
		if (autosleep && autosleep_alarm_open(&alarm) == 0) {
			autosleep_alarm_arm(&alarm, alarm_left_ms);
			alarm_slot = nfds;
			pfds[nfds].fd = alarm.epfd;
			pfds[nfds].events = POLLIN;
			pfds[nfds].revents = 0;
			nfds++;
			alarm_polled = 1;
		}

		{
			int timeout = cfg.poll_seconds * 1000;
			/* Flush one dropped-input summary when the settle window
			 * ends, even if there is no subsequent touch or key. */
			if (core.settle_dropped_events > settle_dropped_reported) {
				long long left = core.ignore_input_until_ms - now_ms();
				if (left < 1) left = 1;
				if (left < timeout) timeout = (int)left;
			}
			rc = poll(pfds, nfds, timeout);
		}
		if (rc < 0 && errno != EINTR) {
			say("poll failed: %s", strerror(errno));
			break;
		}
		if (rc > 0 && alarm_polled && pfds[alarm_slot].revents != 0)
			autosleep_alarm_fired(&paths, &alarm);

		/*
		 * DID THE DEVICE SLEEP WHILE WE WERE IN THAT POLL?
		 *
		 * Asked before a single byte of input is fed in, because the
		 * answer decides what those bytes mean. A resume opens the
		 * settle window, and the first event to arrive after one is the
		 * press that ended the sleep. The events read further down this
		 * pass therefore fall INSIDE the window this line may open,
		 * which is the whole of what "before" is here to buy.
		 *
		 * It is asked at all because this daemon is not the only thing
		 * that sleeps this device: the launcher runs "pm suspend"
		 * itself for a sleep that came from a book, and that resume
		 * used to be invisible here. See pd_core_notice_clocks for the
		 * bench readings, both round 14l's and round 14q's, and the
		 * sleep verb's own comment for the failure it describes.
		 *
		 * Small sampling gaps are ignored by the core. The pm lock
		 * separately protects the wake press after a very short sleep.
		 */
		clocks_read = read_clocks(&bt, &t);
		if (clocks_read && autosleep) {
			/* Stock's autosleep, between uses: credited, and the idle
			 * clock left running (the note at struct autosleep_alarm). */
			(void)pd_core_notice_transparent_resume(&core, bt - t);
		} else if (clocks_read) {
			long long foreign = pd_core_notice_clocks(&core, bt - t, t);

			if (foreign > 0)
				say("The device has just come back from a sleep this daemon did not run, so the power key is ignored for %d ms and a sleep asked for inside that window is dropped. (%lld ms of boot clock with the monotonic clock stopped, which is a suspend; the launcher runs \"pm suspend\" itself for a sleep that came from a book)",
				    core.cfg.resume_settle_ms, foreign);
		} else if (errno != EAGAIN && !boottime_warned) {
			say("This kernel has no boot clock, so a sleep some other program runs cannot be seen here and the press that ends one may sleep the device again. (clock_gettime(CLOCK_BOOTTIME) failed: %s)",
			    strerror(errno));
			boottime_warned = 1;
		}

		/*
		 * AND HAS SOMEBODY ELSE'S SLEEP JUST FINISHED? (round 14q)
		 *
		 * Read here, beside the clock gap and in front of the same
		 * events, because it answers the same question about the same
		 * instant: is this key in this daemon's hands at all? The gap
		 * above covers the sleep; this covers the seconds AFTER it in
		 * which the other pm is still restoring and the app in front
		 * has not taken the key back. On the bench of 6 September 2026
		 * the reader retook the inhibitor hook 185 ms after the resume
		 * and the release of the wake press arrived 63 ms after it.
		 *
		 * WHAT IT COSTS is one read of a file of about forty bytes on a
		 * tmpfs, once a pass, with no fork and no signal. A pass is an
		 * input event or the end of a poll_seconds interval, so on a
		 * device nobody is touching that is one read every five
		 * seconds; the alternative was a program telling us, and no
		 * program can, because pm is a shell script and the launcher is
		 * another process.
		 *
		 * IT CAN MISS AN EDGE, and that is said rather than hidden: a
		 * pm that takes and drops the lock entirely between two passes
		 * was never seen held, so there is no edge to take. The clock
		 * gap above covers that case, because such a pm either slept
		 * the device (a gap) or did not sleep it at all.
		 */
		if (pd_core_notice_pm_lock(&core, pd_pm_lock_holder(&paths), t))
			say_at(t, "a sleep another program was running has finished and let go of %s, so the power key is ignored for %d ms exactly as it is after a sleep this daemon ran itself. (the press that ended that sleep reaches this daemon too, and the app in front does not take the key back until it retakes the hook file)",
			       paths.pm_lock_file, core.cfg.resume_settle_ms);

		if (rc > 0) {
			nfds_t p = 0;

			for (i = 0; i < opts.input_count; i++) {
				unsigned char buf[sizeof(struct pd_input_event) * 64];
				ssize_t n;

				if (inputs[i].fd < 0)
					continue;
				if ((pfds[p].revents & (POLLIN | POLLERR | POLLHUP)) == 0) {
					p++;
					continue;
				}
				p++;

				for (;;) {
					n = read(inputs[i].fd, buf, sizeof(buf));
					if (n < 0) {
						if (errno == EINTR)
							continue;
						if (errno == EAGAIN || errno == EWOULDBLOCK)
							break;
						say("%s went away (%s) - closing it",
						    inputs[i].path, strerror(errno));
						close(inputs[i].fd);
						inputs[i].fd = -1;
						break;
					}
					if (n == 0) {
						/* An evdev node never reaches
						 * end of file. Whatever this
						 * is, it is not one, and
						 * reopening it every poll
						 * would spin at full speed. */
						say("%s reached end of file, which an input device cannot do - giving up on it",
						    inputs[i].path);
						close(inputs[i].fd);
						inputs[i].fd = -1;
						inputs[i].at_eof = 1;
						break;
					}
					if (pd_feed_native(&core, buf, (size_t)n, t))
						say("refused an incomplete native input event");
					if ((size_t)n < sizeof(buf))
						break;
				}
			}
		}

		/*
		 * A read that lands mid-event is legal and normal, and the core
		 * carries the tail to the next read, so a length that is not a
		 * multiple of PD_EVENT_WIRE_SIZE proves nothing on its own. A
		 * tail that is STILL unfinished a whole poll interval later
		 * does: the rest of a real event arrives in microseconds. That
		 * is the shape of a kernel whose input_event is not this wide.
		 */
		if (core.partial_len != 0) {
			stuck_polls++;
			if (stuck_polls == 2)
				say("%lu byte(s) of a %d-byte event have been sitting unfinished across two polls - the input_event layout on this kernel may not be the 16 bytes this build assumes",
				    (unsigned long)core.partial_len,
				    PD_EVENT_WIRE_SIZE);
		} else {
			stuck_polls = 0;
		}

		/*
		 * THE OTHER HALF OF ROUND 14P'S RULE, said out loud.
		 *
		 * do_suspend reports what it dropped while its own pm ran; this
		 * reports what the settle window dropped after any resume,
		 * ours or somebody else's, which until this round happened in
		 * silence and left a reader of this log wondering why a press
		 * did nothing. One line a pass however many events it was, so
		 * a key held down across a wake cannot write a paragraph.
		 */
		if (t >= core.ignore_input_until_ms &&
		    core.settle_dropped_events > settle_dropped_reported) {
			say_at(t, "%lld input event(s) inside the %d ms after a resume were dropped: the press that ended the sleep reaches this daemon as well as the app in front, and reading it as a new one would sleep the device again",
			       core.settle_dropped_events - settle_dropped_reported,
			       core.cfg.resume_settle_ms);
			settle_dropped_reported = core.settle_dropped_events;
		}

		if (core.implausible_events > implausible_reported) {
			say("%lld input event(s) had a type outside the kernel's range - if this keeps climbing, the 16-byte input_event assumption is wrong for this kernel",
			    core.implausible_events);
			implausible_reported = core.implausible_events;
		}

		/*
		 * The sleep verb arrived.
		 *
		 * Read HERE and not at the top of the loop, and that placement
		 * is the difference between a verb that answers now and one
		 * that answers in up to poll_seconds. SIGUSR1 interrupts the
		 * poll() above with EINTR - poll is one of the calls SA_RESTART
		 * never restarts (signal(7)) - so the pass the signal lands in
		 * comes straight here. Checking at the top would set the flag
		 * on the NEXT pass and then wait out another whole poll before
		 * deciding anything.
		 *
		 * It is fed into the core rather than acted on directly, so a
		 * request goes through the same hook file and the same
		 * bookkeeping a press does.
		 */
		if (want_sleep) {
			want_sleep = 0;
			if (pd_core_request_sleep(&core, t))
				say("SIGUSR1: a sleep was asked for");
			else
				say("SIGUSR1: a sleep was asked for inside the %d ms after a resume, so it was dropped. (the window swallows the press that ended the last sleep, and the app in front owns that key too while it holds the hook file, so a request this early is that one press arriving twice; ask again once the window has passed)",
				    core.cfg.resume_settle_ms);
		}

		/*
		 * The activity notice, read here for the same reason: SIGCONT
		 * breaks the poll, and this pass is the one that should act on
		 * it.
		 *
		 * Said in full the first time and counted after that. These
		 * lines go to a log on a card that a device writes to for
		 * weeks, and a program that pokes this once a minute would fill
		 * it with one sentence; but a notice that was never mentioned
		 * would leave a reader wondering why the device never sleeps.
		 * -v says every one of them.
		 */
		if (want_activity) {
			want_activity = 0;
			pd_core_notice_activity(&core, t);
			if (notices_reported == 0)
				say("Something told the device somebody is using it, so both idle timers start again. (SIGCONT, which is what \"libra2-powerd activity\" sends; later ones are counted rather than written out)");
			else if (opts.verbose)
				say("activity notice %lld", core.activity_notices);
			notices_reported = core.activity_notices;
		}

		/*
		 * THE PRESS, TAKEN OFF THE CORE BEFORE THE DECISION SPENDS IT.
		 *
		 * pd_decide consumes pending_button_suspend on this pass, so
		 * this is the only place that can still tell whether the
		 * decision below was a finger's. The stamp is when the release
		 * was read and not a fresh reading: they are a few microseconds
		 * apart and only one of them is the press.
		 */
		button_pending = core.pending_button_suspend;
		button_ms = core.pending_button_ms;

		pd_read_env_cached(&paths, &cfg, &env, &supply_cache, t);
		report_battery(&battery_report, &env);
		if (!battery_start_said) {
			say_battery(&paths, &env, "at start");
			battery_start_said = 1;
		}
		report_supplies(&mains_report, &usb_report, &env);
		publish_deadline(&paths, &core, &env, bt, t);
		pd_decide(&core, &env, t, &decision);
		if (decision.cable_moved)
			say("the cable went in, which on this board counts as somebody using the device, as on stock: the sleep and power-off timers start again from here");

		/*
		 * The next deadline for the autosleep alarm, armed on the next
		 * pass: the sleep, unless something holds it (the cable, an ssh
		 * session, a hook), and the power off, whose own function
		 * already answers "nothing to arm" when it is held or off. A
		 * deadline at or behind now is not armed: pd_decide fires it on
		 * this pass or the next one, and an alarm for the past would
		 * only wake the device to find nothing new.
		 */
		alarm_left_ms = -1;
		if (autosleep) {
			int off_s = pd_core_poweroff_in_seconds(&core, &env, t);

			if (cfg.idle_minutes > 0 && decision.inhibited_by == NULL &&
			    decision.suspend == PD_SUSPEND_NONE) {
				long long left = (long long)cfg.idle_minutes * 60000LL -
						 (long long)decision.idle_seconds * 1000LL;
				if (left > 0)
					alarm_left_ms = left;
			}
			if (off_s != PD_UNKNOWN && off_s > 0 &&
			    (alarm_left_ms < 0 || (long long)off_s * 1000LL < alarm_left_ms))
				alarm_left_ms = (long long)off_s * 1000LL;
		}

		/* Round 85: the kernel's learned figure, copied to the card
		 * when it changes. Nothing here is derived from it. */
		if (env.battery_charge_full != PD_UNKNOWN &&
		    env.battery_charge_full != last_gauge_saved)
			save_gauge_state(&opts, env.battery_charge_full,
					 &last_gauge_saved, &gauge_deferred_said,
					 env.card_shared);

		/*
		 * A PRESS THE DAEMON STOOD DOWN FROM, in one line (round 14q).
		 *
		 * The hook file is the only thing that holds a deliberate press
		 * off (pd_decide), and a book holds it for as long as the
		 * reader is in front: the press is the reader's own sleep, run
		 * through the launcher's pm. This daemon starts nothing, and
		 * what it used to write instead was "a sleep starts here",
		 * which on the bench of 6 September 2026 stood in the log at
		 * 195.659 over a sleep somebody else ran.
		 *
		 * One line per press rather than one per stretch of the hook
		 * being held: a press is a person, and a person who pressed the
		 * key is owed a sentence saying what became of it.
		 */
		if (button_pending && decision.suspend == PD_SUSPEND_NONE &&
		    decision.inhibited_by != NULL)
			say_at(button_ms,
			       "the power key came back up inside %d ms, so this is a short press, and this daemon stood down: %s is held, so the app in front owns this key and runs its own sleep. (nothing was started here)",
			       cfg.long_press_ms, decision.inhibited_by);

		if (opts.verbose)
			say("idle %ds, away %ds, card shared %d, battery %s %d%% %s, ssh %d, mains %s %s, usb %s %s, on power %s, hook %d, charge_full %d",
			    decision.idle_seconds, decision.away_seconds,
			    env.card_shared,
			    env.battery_node[0] != '\0' ? env.battery_node : "-",
			    env.battery_capacity,
			    pd_batt_status_name(env.battery_status),
			    env.ssh_sessions,
			    env.ac_node[0] != '\0' ? env.ac_node : "-",
			    online_word(env.ac_online),
			    env.usb_node[0] != '\0' ? env.usb_node : "-",
			    online_word(env.usb_online),
			    pd_on_external_power(&env) ? "yes" : "no",
			    env.inhibit_file_present,
			    env.battery_charge_full);

		if (decision.log_battery)
			do_log_battery(&core, &env, t);

		if (decision.warn_battery)
			do_low_battery(&opts, &paths, env.battery_capacity);

		if (decision.clear_warn_battery)
			do_clear_low_battery(&opts, &paths, env.battery_capacity);

		if (decision.complain_gauge)
			say("battery: capacity says %d%% but voltage_now is %d uV, which is not a flat pack, so the gauge is wrong and this daemon is not powering off on it",
			    env.battery_capacity, env.battery_voltage_now);

		if (decision.poweroff) {
			say_battery(&paths, &env, "before the power off");
			if (decision.poweroff_reason == PD_POWEROFF_TIMER)
				do_poweroff_timer(&opts, cfg.power_off_minutes,
						  decision.away_seconds,
						  decision.away_seconds >
							  decision.idle_seconds,
						  armed_seconds);
			else
				do_poweroff_battery(&opts, env.battery_capacity);
			if (!opts.dry_run)
				break;
		}

		if (decision.inhibit_changed && decision.inhibited_by != NULL)
			say("%s is due but held off by %s",
			    decision.inhibited_poweroff ? "a power off" : "suspend",
			    decision.inhibited_by);

		if (decision.suspend != PD_SUSPEND_NONE)
			do_suspend(&core, &opts, &paths, &env, decision.suspend,
				   button_ms, &boottime_warned, &armed_seconds,
				   inputs, opts.input_count);

		/*
		 * TRANSPARENT IDLE, last in the pass and only when nothing
		 * else in it did anything.
		 *
		 * Last, because everything above may start a sleep, a power
		 * off or a warning of its own, and a device that suspended
		 * behind the screen in the same pass would be doing two things
		 * at once. Only when the pass was quiet, because this is what
		 * stock does with the time in which nothing happens: it
		 * suspends with the current screen still up and comes back on
		 * the first tap. Measured 22 September 2026, stock idles at
		 * 12.8 mA and falls to 1.96 where this daemon, which never did
		 * it, left the device at about 65.
		 *
		 * It deliberately does NOT reset the idle clock: a sleep
		 * somebody set for ten minutes still falls due ten minutes
		 * after they last touched it, whatever the device did behind
		 * the screen in between.
		 */
		if (cfg.transparent_idle && decision.suspend == PD_SUSPEND_NONE &&
		    !decision.poweroff)
			try_transparent_idle(&core, &cfg, &opts, &paths, &env,
					     &decision, &idle_state, inputs,
					     opts.input_count, t);

		/*
		 * AND THIS DAEMON NEVER PUTS THE RADIO BACK.
		 *
		 * An earlier draft raised it on the first input after an idle.
		 * That is not what stock does and it would have undone the
		 * whole feature: a reader turning a page would have paid for
		 * an association every time. On stock the icon sits enabled
		 * and crossed out through all ordinary reading, and the radio
		 * comes back when somebody taps it and opens the drop-down.
		 * So the bring-up belongs to that tap, in the launcher.
		 */

		/* Devices that were missing at startup, or that went away, are
		 * retried every poll. A USB-C controller node can come and go. */
		open_inputs(inputs, opts.input_count);
	}

	say("stopping after %lld event(s), %lld activity notice(s), %lld button suspend(s), %lld cover suspend(s), %lld requested suspend(s), %lld idle suspend(s), %lld alarm resuspend(s), %lld timer poweroff(s)",
	    core.events_seen, core.activity_notices, core.button_suspends,
	    core.cover_suspends, core.request_suspends, core.idle_suspends,
	    core.alarm_resuspends, core.timer_poweroffs);

	for (i = 0; i < opts.input_count; i++)
		if (inputs[i].fd >= 0)
			close(inputs[i].fd);
	free(inputs);
	free(pfds);
	free(opts.inputs);
	if (opts.pidfile != NULL)
		unlink(opts.pidfile);
	/* The orderly end, and the close is what puts the buffered battery
	 * diary on the card: see log_write. */
	if (log_stream != NULL)
		fclose(log_stream);
	return 0;
}
