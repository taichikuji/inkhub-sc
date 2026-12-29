/*
 * Unit tests for the libra2-powerd core, built and run on the BUILD HOST.
 *
 * No device, no battery, no power button and no /sys/power: the core is fed
 * synthetic 16-byte input_event streams and hand-built sysfs and proc trees in
 * a temporary directory, and its decisions are asserted. That is the whole
 * point of powerd_core.c having no I/O in it.
 *
 * Output is one "ok NAME" or "not ok NAME" line per assertion, which
 * tests/46-powerd-core.sh turns into the suite's own pass and fail lines so a
 * failure names itself.
 *
 *   test_core                    run the tests
 *   test_core --dump-config F    parse F and print the settings, which is how
 *                                tests/47-power.sh checks that pm's shell
 *                                parser and this C parser read the same file
 *                                the same way
 */

#include <errno.h>
#include <limits.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#include "powerd_core.h"
#include "powerd_sysfs.h"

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

static void check_int(long long got, long long want, const char *fmt, ...)
#if defined(__GNUC__)
	__attribute__((format(printf, 3, 4)))
#endif
	;

static void check_int(long long got, long long want, const char *fmt, ...)
{
	char name[256];
	char full[400];
	va_list ap;

	va_start(ap, fmt);
	vsnprintf(name, sizeof(name), fmt, ap);
	va_end(ap);

	if (got == want)
		snprintf(full, sizeof(full), "%s", name);
	else
		snprintf(full, sizeof(full), "%s (expected %lld, got %lld)", name,
			 want, got);
	check(got == want, "%s", full);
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

/* ------------------------------------------------------------------------ */
/* Building synthetic input_event streams                                   */
/* ------------------------------------------------------------------------ */

/* Write one 16-byte little-endian input_event, the layout MEASURED on the
 * device's 32-bit ARM kernel. */
static void put_event(unsigned char *p, uint32_t sec, uint32_t usec,
		      uint16_t type, uint16_t code, int32_t value)
{
	uint32_t v = (uint32_t)value;

	p[0] = (unsigned char)(sec & 0xff);
	p[1] = (unsigned char)((sec >> 8) & 0xff);
	p[2] = (unsigned char)((sec >> 16) & 0xff);
	p[3] = (unsigned char)((sec >> 24) & 0xff);
	p[4] = (unsigned char)(usec & 0xff);
	p[5] = (unsigned char)((usec >> 8) & 0xff);
	p[6] = (unsigned char)((usec >> 16) & 0xff);
	p[7] = (unsigned char)((usec >> 24) & 0xff);
	p[8] = (unsigned char)(type & 0xff);
	p[9] = (unsigned char)((type >> 8) & 0xff);
	p[10] = (unsigned char)(code & 0xff);
	p[11] = (unsigned char)((code >> 8) & 0xff);
	p[12] = (unsigned char)(v & 0xff);
	p[13] = (unsigned char)((v >> 8) & 0xff);
	p[14] = (unsigned char)((v >> 16) & 0xff);
	p[15] = (unsigned char)((v >> 24) & 0xff);
}

/* Feed one event through the core at monotonic time now_ms. */
static void feed1(struct pd_core *c, uint16_t type, uint16_t code, int32_t value,
		  long long now)
{
	unsigned char wire[PD_EVENT_WIRE_SIZE];

	put_event(wire, (uint32_t)(now / 1000), (uint32_t)((now % 1000) * 1000),
		  type, code, value);
	pd_core_feed(c, wire, sizeof(wire), now);
}

static void press(struct pd_core *c, long long now)
{
	feed1(c, PD_EV_KEY, PD_KEY_POWER, 1, now);
}

static void release(struct pd_core *c, long long now)
{
	feed1(c, PD_EV_KEY, PD_KEY_POWER, 0, now);
}

/*
 * The PMIC's mid push, which mainline patch 0031 reports as KEY_POWER2 on the
 * same node as KEY_POWER. It is an IRQ-only gpio-keys button, so the kernel
 * sends the press and the release in the same instant; both halves are fed
 * here because that is what the device does.
 */
static void midpush(struct pd_core *c, long long now)
{
	feed1(c, PD_EV_KEY, PD_KEY_POWER2, 1, now);
	feed1(c, PD_EV_KEY, PD_KEY_POWER2, 0, now);
}

/* The sleep cover, which reports a state rather than a press: SW_LID 1 while
 * it is shut, 0 while it is open. */
static void cover_shut(struct pd_core *c, long long now)
{
	feed1(c, PD_EV_SW, PD_SW_LID, 1, now);
}

static void cover_open(struct pd_core *c, long long now)
{
	feed1(c, PD_EV_SW, PD_SW_LID, 0, now);
}

/* ------------------------------------------------------------------------ */
/* Test groups                                                              */
/* ------------------------------------------------------------------------ */

static void test_decode(void)
{
	unsigned char wire[PD_EVENT_WIRE_SIZE];
	struct pd_event ev;

	put_event(wire, 0x11223344u, 0x55667788u, PD_EV_KEY, PD_KEY_POWER, -1);
	pd_decode_event(wire, &ev);
	check_int(ev.sec, 0x11223344, "decode: seconds are little-endian");
	check_int(ev.usec, 0x55667788, "decode: microseconds are little-endian");
	check_int(ev.type, PD_EV_KEY, "decode: type");
	check_int(ev.code, PD_KEY_POWER, "decode: KEY_POWER is 116");
	check_int(ev.value, -1, "decode: value is signed");

	put_event(wire, 0, 0, PD_EV_ABS, 0, 2147483647);
	pd_decode_event(wire, &ev);
	check_int(ev.value, 2147483647, "decode: the largest positive value");

	put_event(wire, 0, 0, PD_EV_ABS, 0, -2147483647 - 1);
	pd_decode_event(wire, &ev);
	check_int(ev.value, -2147483647 - 1, "decode: the smallest negative value");
}

static void test_stream(void)
{
	struct pd_config cfg;
	struct pd_core c;
	unsigned char buf[PD_EVENT_WIRE_SIZE * 3];
	size_t n;

	pd_config_defaults(&cfg);
	pd_core_init(&c, &cfg, 0);

	put_event(buf, 1, 0, PD_EV_KEY, PD_KEY_POWER, 1);
	put_event(buf + 16, 1, 0, PD_EV_SYN, 0, 0);
	put_event(buf + 32, 1, 0, PD_EV_KEY, PD_KEY_POWER, 0);

	n = pd_core_feed(&c, buf, sizeof(buf), 1000);
	check_int((long long)n, 3, "stream: three whole events in one read");
	check_int((long long)c.partial_len, 0, "stream: nothing left over");

	/* A read cut in the middle of an event. evdev gives whole events, but a
	 * short read is not forbidden and losing the tail would desynchronise
	 * the stream permanently. */
	pd_core_init(&c, &cfg, 0);
	n = pd_core_feed(&c, buf, 10, 1000);
	check_int((long long)n, 0, "stream: ten bytes decode to no event yet");
	check_int((long long)c.partial_len, 10, "stream: ten bytes held over");
	n = pd_core_feed(&c, buf + 10, 6, 1000);
	check_int((long long)n, 1, "stream: the next six complete it");
	check_int((long long)c.partial_len, 0, "stream: and nothing is left");

	pd_core_init(&c, &cfg, 0);
	n = pd_core_feed(&c, buf, 33, 1000);
	check_int((long long)n, 2, "stream: 33 bytes are two events");
	check_int((long long)c.partial_len, 1, "stream: with one byte held over");

	/*
	 * The one assumption hardware could contradict. A kernel whose
	 * input_event is 24 bytes would hand us 24 bytes for one event; this is
	 * what that looks like from in here, and it is why the daemon shouts
	 * when a read length is not a multiple of 16.
	 */
	pd_core_init(&c, &cfg, 0);
	n = pd_core_feed(&c, buf, 24, 1000);
	check_int((long long)n, 1, "stream: a 24-byte read decodes as one 16-byte event");
	check_int((long long)c.partial_len, 8,
		  "stream: and leaves 8 bytes over, which is the symptom of a wrong wire size");

	pd_core_init(&c, &cfg, 0);
	n = pd_core_feed(&c, buf, 0, 1000);
	check_int((long long)n, 0, "stream: an empty read is not an error");
}

static void test_external_power_key(void)
{
    struct pd_config cfg;
    struct pd_core c;
    struct pd_env env;
    struct pd_decision d;
    pd_config_defaults(&cfg);
    cfg.idle_minutes = 1;
    pd_env_init(&env);
    pd_core_init(&c, &cfg, 0);
    c.external_power_key = 1;
    press(&c, 59000);
    release(&c, 59200);
    pd_decide(&c, &env, 60000, &d);
    check_int(d.suspend, PD_SUSPEND_NONE, "session button: no duplicate sleep or expired idle timer");
    check_int(c.key_down, 0, "session button: no owned key gesture");
    pd_decide(&c, &env, 119200, &d);
    check_int(d.suspend, PD_SUSPEND_IDLE, "session button: automatic timer remains active");
    pd_core_request_sleep(&c, 120000);
    pd_decide(&c, &env, 120000, &d);
    check_int(d.suspend, PD_SUSPEND_REQUEST, "session button: explicit requests remain available");
}

static void test_button(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);

	/* Short press: suspend. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON, "button: a 200ms press suspends");
	pd_decide(&c, &env, 1201, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "button: and only once");

	/* Long press: the hardware poweroff gesture, not ours. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1000 + cfg.long_press_ms);
	pd_decide(&c, &env, 4000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "button: a press held for long_press_ms is left to the PMIC");

	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1000 + cfg.long_press_ms - 1);
	pd_decide(&c, &env, 4000, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "button: one millisecond under the threshold still suspends");

	/* Autorepeat while held changes nothing until the release. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	feed1(&c, PD_EV_KEY, PD_KEY_POWER, 2, 1100);
	feed1(&c, PD_EV_KEY, PD_KEY_POWER, 2, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "button: autorepeat alone decides nothing");
	release(&c, 1300);
	pd_decide(&c, &env, 1300, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON, "button: the release is what decides");

	/* A release with no press before it, which is what a resume can deliver. */
	pd_core_init(&c, &cfg, 0);
	release(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "button: a release we never saw the press for is ignored");

	/* Some other key is not the power key. */
	pd_core_init(&c, &cfg, 0);
	feed1(&c, PD_EV_KEY, 88 /* KEY_F23, a page button */, 1, 1000);
	feed1(&c, PD_EV_KEY, 88, 0, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "button: a page button does not suspend");
	check_int(d.idle_seconds, 0, "button: but it does count as activity");
}

/*
 * Round 14g: the mid push, which is the PMIC's answer to a held button.
 *
 * The whole of what this daemon does with KEY_POWER2 is count it as activity.
 * The power off is S46libra2-powerkey's, watching the same node. What is
 * asserted here is that nothing else happens: no sleep on the mid push itself,
 * and no sleep on a KEY_POWER that follows one inside the window.
 */
static void test_midpush(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);

	/* The gesture this round exists for: a short press still sleeps, and
	 * that is the half nothing was allowed to break. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "midpush: a short press still sleeps");

	/* A mid push on its own decides nothing. */
	pd_core_init(&c, &cfg, 0);
	midpush(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "midpush: a mid push does not sleep");
	pd_decide(&c, &env, 2000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "midpush: and does not sleep later either");

	/* It IS activity, though: a finger is on the button. */
	pd_core_init(&c, &cfg, 60000);
	pd_decide(&c, &env, 90000, &d);
	check_int(d.idle_seconds, 30, "midpush: thirty idle seconds before the push");
	midpush(&c, 90000);
	pd_decide(&c, &env, 90000, &d);
	check_int(d.idle_seconds, 0, "midpush: a mid push counts as activity");

	/*
	 * The drop. On this hardware the chip sends one push interrupt per
	 * press, so a KEY_POWER after a KEY_POWER2 is not expected at all; if
	 * one ever arrived it would be the tail of the same gesture and must
	 * not sleep a device that is powering off.
	 */
	pd_core_init(&c, &cfg, 0);
	midpush(&c, 1000);
	press(&c, 1100);
	release(&c, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "midpush: a release inside the window does not sleep");

	/*
	 * A press recorded BEFORE the mid push cannot be closed by a release
	 * after one. This is what clearing key_down in the drop is for: without
	 * it the release would find a press waiting, measure a short hold and
	 * sleep the device on its way down.
	 */
	pd_core_init(&c, &cfg, 0);
	press(&c, 900);
	midpush(&c, 1000);
	release(&c, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "midpush: a press from before the mid push is not closed after it");

	/* One millisecond inside the window is still inside it. */
	pd_core_init(&c, &cfg, 0);
	midpush(&c, 1000);
	press(&c, 1000 + PD_MIDPUSH_TAIL_MS - 2);
	release(&c, 1000 + PD_MIDPUSH_TAIL_MS - 1);
	pd_decide(&c, &env, 1000 + PD_MIDPUSH_TAIL_MS, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "midpush: a millisecond inside the window is still the tail");

	/*
	 * And past it, the button is the button again. A guard that never let
	 * go would be a device that stopped sleeping after one power off that
	 * did not happen.
	 */
	pd_core_init(&c, &cfg, 0);
	midpush(&c, 1000);
	press(&c, 1000 + PD_MIDPUSH_TAIL_MS);
	release(&c, 1000 + PD_MIDPUSH_TAIL_MS + 200);
	pd_decide(&c, &env, 1000 + PD_MIDPUSH_TAIL_MS + 200, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "midpush: past the window the short press sleeps again");

	/* Nothing carries over from a core that has never seen a mid push:
	 * the window is closed, not open, before the first one. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 100);
	release(&c, 200);
	pd_decide(&c, &env, 200, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "midpush: with no mid push ever seen, a press sleeps at once");
}

static void test_debounce(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);

	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON, "debounce: the first press counts");

	press(&c, 1150);
	release(&c, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "debounce: a second press inside debounce_ms is contact bounce");

	press(&c, 2000);
	release(&c, 2100);
	pd_decide(&c, &env, 2100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "debounce: a press after the window counts again");
}

static void test_resume_settle(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);

	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON, "resume: the press that put us to sleep");

	/* pm suspend returns; the device woke at 20 seconds. */
	pd_core_notice_resume(&c, 21000);

	/*
	 * The regression this window exists for: the button press that WOKE the
	 * device is delivered to userspace once we run again. Without the
	 * window its release reads as a new request and the device goes
	 * straight back to sleep, which on a real device looks like a button
	 * that does not work.
	 */
	press(&c, 21050);
	release(&c, 21150);
	pd_decide(&c, &env, 21150, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "resume: the wake press does not put the device straight back to sleep");

	press(&c, 21000 + cfg.resume_settle_ms + 100);
	release(&c, 21000 + cfg.resume_settle_ms + 200);
	pd_decide(&c, &env, 21000 + cfg.resume_settle_ms + 200, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "resume: a press after the settle window works normally");

	/* And input inside the window does not reset the idle clock either, or
	 * a device woken by a stray event would sit awake for another full
	 * idle_minutes with nobody there. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_resume(&c, 1000);
	feed1(&c, PD_EV_ABS, 0, 500, 1500);
	pd_decide(&c, &env, 1500, &d);
	check_int(d.idle_seconds, 0, "resume: the idle clock restarts at the resume");
	pd_decide(&c, &env, 1000 + 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "resume: idle is measured from the resume, not from the settled event");
}

/*
 * ROUND 14P: the sleep this daemon IS RUNNING.
 *
 * The window above starts when "pm suspend" returns. What it never covered is
 * the stretch before that, which is the one stretch the daemon is guaranteed
 * to be blocked for: it is inside waitpid from the fork to the reap, and the
 * kernel holds whatever the reader did in the evdev buffer until it reads
 * again.
 *
 * MEASURED, working reader, 5 September 2026. A press that landed while the
 * daemon's own pm was still running was read as a new short press at 887.051,
 * before pm's own "the launcher was told to repaint" at 887.153, and a second
 * sleep started while the launcher was still drawing the wake. pm then said
 * nothing had taken the sleep card within 1500 ms and drew the splash.
 *
 * So the two halves meet: pd_core_notice_suspend_start opens a window that
 * pd_core_notice_resume closes, and the settle window carries on from there.
 */
static void test_own_suspend_window(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);

	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "own suspend: the short press that starts the sleep");

	/* The daemon is about to fork pm. Everything read from here until the
	 * child has returned belongs to that sleep. */
	pd_core_notice_suspend_start(&c);

	press(&c, 5000);
	release(&c, 5100);
	pd_decide(&c, &env, 5100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "own suspend: the press that ends the sleep does not start another");
	check_int(c.suspend_dropped_events, 2,
		  "own suspend: both halves of it are counted as dropped");
	check_int(c.settle_dropped_events, 0,
		  "own suspend: and not charged to a settle window that has not opened");
	check_int(d.idle_seconds, 4,
		  "own suspend: a dropped event does not restart the idle clock either");

	/* pm returns. The window closes and the settle window opens behind it,
	 * so the two are continuous and nothing falls between them. */
	pd_core_notice_resume(&c, 5200);
	check_int(c.own_suspend_running, 0,
		  "own suspend: the resume closes the window the fork opened");

	press(&c, 5250);
	release(&c, 5300);
	pd_decide(&c, &env, 5300, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "own suspend: a press inside the settle after it is dropped as well");
	check_int(c.settle_dropped_events, 2,
		  "own suspend: charged to the settle window this time");
	check_int(c.suspend_dropped_events, 2,
		  "own suspend: and the suspend's own count stands where it was");

	press(&c, 5200 + cfg.resume_settle_ms + 100);
	release(&c, 5200 + cfg.resume_settle_ms + 200);
	pd_decide(&c, &env, 5200 + cfg.resume_settle_ms + 200, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "own suspend: and past the settle window the key is the key again");

	/*
	 * THE COVER IS THE EXCEPTION, and it is the same exception the settle
	 * window makes. Opening the cover is what woke the device, so that
	 * event arrives inside the window; adopting the state is what keeps
	 * the next close from reading as a repeat that decides nothing.
	 */
	pd_core_init(&c, &cfg, 0);
	cover_shut(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_COVER,
		  "own suspend: the cover shut, so the device sleeps");

	pd_core_notice_suspend_start(&c);
	cover_open(&c, 4000);
	pd_decide(&c, &env, 4000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "own suspend: the cover opening inside the window is not a request");
	check_int(pd_core_cover_state(&c), 0,
		  "own suspend: but where the cover is was adopted, not swallowed");

	pd_core_notice_resume(&c, 4100);
	cover_shut(&c, 4100 + cfg.resume_settle_ms + 100);
	pd_decide(&c, &env, 4100 + cfg.resume_settle_ms + 100, &d);
	check_int(d.suspend, PD_SUSPEND_COVER,
		  "own suspend: so shutting it again is a change, and sleeps the device");
}

/*
 * ROUND 14L: the sleep this daemon did not run.
 *
 * The launcher runs "pm suspend" itself for a sleep that came from a book, so
 * the daemon is blocked in poll() for the whole of a cycle it was never told
 * about. It finds out from its own two clocks: CLOCK_BOOTTIME counts time
 * spent suspended and CLOCK_MONOTONIC does not, so the gap between them is the
 * total this device has slept, and a gap that grew across one pass of the loop
 * is a suspend that happened inside it.
 *
 * MEASURED on the working reader, 5 September 2026: without this the wake
 * press reached a daemon that believed the device had been awake all along and
 * a second "pm suspend" started 157 ms after the wake.
 */
static void test_foreign_sleep(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);

	/* The first reading has nothing to be compared with, so it says
	 * nothing. A daemon started on a device that has already slept today
	 * has a gap of minutes and no sleep to report. */
	check_int((int)pd_core_notice_clocks(&c, 900000, 0), 0,
		  "foreign: the first clock reading decides nothing");

	/* Awake. The two clocks advance together, so the gap does not move. */
	check_int((int)pd_core_notice_clocks(&c, 900000, 5000), 0,
		  "foreign: a gap that did not grow is not a sleep");

	/*
	 * And now the sleep. Six seconds of boot clock with the monotonic clock
	 * stopped: the loop came back around 20 ms after it went into poll and
	 * the gap is six seconds wider than it was.
	 */
	check_int((int)pd_core_notice_clocks(&c, 906000, 5020), 6000,
		  "foreign: six seconds of boot clock with the monotonic clock stopped is a sleep");

	/* The window is open, so the press that ended that sleep is swallowed
	 * exactly as it is on a sleep this core ran itself. This is the whole
	 * point: without it the device sleeps again in the reader's hand. */
	press(&c, 5100);
	release(&c, 5200);
	pd_decide(&c, &env, 5200, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "foreign: the wake press does not sleep the device again");

	/* And a request through the verb is dropped in the same window. */
	check_int(pd_core_request_sleep(&c, 5300), 0,
		  "foreign: a sleep asked for inside that window is dropped");

	/* The sleep counts towards the power-off timer, because it is time the
	 * reader was away, whoever ran it. */
	pd_decide(&c, &env, 5300, &d);
	check_int(d.idle_seconds, 0, "foreign: the idle clock restarts at the resume");
	check_int(d.away_seconds, 11,
		  "foreign: and the away clock carries the sleep and the idle before it");

	/* Past the window, the button is the reader's again. */
	press(&c, 5020 + cfg.resume_settle_ms + 100);
	release(&c, 5020 + cfg.resume_settle_ms + 200);
	pd_decide(&c, &env, 5020 + cfg.resume_settle_ms + 200, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "foreign: a press after the window sleeps the device");

	/*
	 * A sleep the caller ran ITSELF is rebased rather than noticed, or the
	 * pass after it would find the same seconds in the gap and count them
	 * twice.
	 */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_clocks(&c, 0, 0);
	pd_core_baseline_clocks(&c, 4000);
	check_int((int)pd_core_notice_clocks(&c, 4000, 100), 0,
		  "foreign: a sleep the daemon ran itself is not counted a second time");
	press(&c, 200);
	release(&c, 300);
	pd_decide(&c, &env, 300, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "foreign: and it did not open a settle window of its own");

	/*
	 * ANY GAP AT ALL, BECAUSE A SUSPEND IS A SUSPEND (round 14q).
	 *
	 * Until this round the gap had to reach PD_FOREIGN_SLEEP_MS, half a
	 * second, and on the bench of 6 September 2026 a book's sleep ended at
	 * 198.728 with the release of the press that had ended it arriving here
	 * at 198.791 and starting a second sleep. The three cases below are the
	 * round's own: a gap of 300 ms, a gap of 1 ms, and no gap, each with a
	 * release in the same pass as the reading.
	 *
	 * The release is fed at the same instant the gap is handed in, which is
	 * what the daemon's loop does: the notice runs before the events of the
	 * pass, so those events fall inside any window it opened.
	 */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_clocks(&c, 0, 0);
	press(&c, 50);
	check_int((int)pd_core_notice_clocks(&c, 300, 100), 300,
		  "foreign: 300 ms of boot clock with the monotonic clock stopped is a sleep");
	release(&c, 100);
	pd_decide(&c, &env, 100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "foreign: a release in the same pass as a 300 ms gap does not sleep the device");
	check_int(c.settle_dropped_events, 1,
		  "foreign: and it was the settle window that dropped it");

	/* Millisecond sampling jitter must not consume a real power press. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_clocks(&c, 0, 0);
	press(&c, 50);
	check_int((int)pd_core_notice_clocks(&c, 1, 100), 0,
		  "foreign: one millisecond is sampling noise");
	release(&c, 100);
	pd_decide(&c, &env, 100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "foreign: sampling noise preserves the real power press");
	check_int(c.settle_dropped_events, 0,
		  "foreign: sampling noise opens no settle window");

	/* And the control that keeps the two above honest: no gap, same press,
	 * and the device sleeps. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_clocks(&c, 0, 0);
	press(&c, 50);
	check_int((int)pd_core_notice_clocks(&c, 0, 100), 0,
		  "foreign: a gap that did not move at all is not a sleep");
	release(&c, 100);
	pd_decide(&c, &env, 100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "foreign: so the very same release sleeps the device");
	check_int(c.settle_dropped_events, 0,
		  "foreign: with nothing dropped by any window");

	/*
	 * A gap that SHRANK is the caller's two clock reads landing a moment
	 * apart, and read_clocks takes the boot clock first so that is the
	 * direction an error goes in. It decides nothing and cannot lower the
	 * high-water baseline.
	 */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_clocks(&c, 0, 0);
	check_int((int)pd_core_notice_clocks(&c, -5, 100), 0,
		  "foreign: a gap that shrank is not a sleep");
	check_int((int)pd_core_notice_clocks(&c, -4, 200), 0,
		  "foreign: recovering from a delayed sample is not a sleep");
	check_int((int)pd_core_notice_clocks(&c, 0, 300), 0,
		  "foreign: full recovery still opens no window");
	check_int((int)c.carried_idle_ms, 0,
		  "foreign: jitter does not inflate the shutdown idle time");
	check_int((int)pd_core_notice_clocks(&c, 300, 400), 300,
		  "foreign: real short sleep after jitter is counted once");
	check_int((int)pd_core_notice_clocks(&c, 301, 500), 0,
		  "foreign: rounding after sleep is not a second resume");

}

/*
 * ROUND 14Q: THE END OF SOMEBODY ELSE'S SLEEP IS A RESUME THIS DAEMON CAN SEE.
 *
 * pm holds /run/libra2-pm.lock for the whole of a sleep, whoever asked for it,
 * and round 14q's first half made this daemon drop a press while it is held.
 * The instant it is dropped, though, the other pm has finished and the app in
 * front has not necessarily taken the key back: on the bench of 6 September
 * 2026 the reader retook the inhibitor hook 185 ms after the resume and the
 * release of the press that woke the device arrived 63 ms after it. So the
 * lock going away opens the settle window, exactly as the return of this
 * daemon's own pm child does.
 */
static void test_pm_lock_window(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);

	/* A lock that was never seen held cannot have been let go. */
	pd_core_init(&c, &cfg, 0);
	check_int(pd_core_notice_pm_lock(&c, 0, 100), 0,
		  "pmwin: a lock nobody holds decides nothing");
	press(&c, 100);
	release(&c, 150);
	pd_decide(&c, &env, 150, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "pmwin: and the press is the reader's, as it always was");

	/* HELD ON ONE PASS AND GONE ON THE NEXT, with the release on that next
	 * pass: the round's own case. */
	pd_core_init(&c, &cfg, 0);
	check_int(pd_core_notice_pm_lock(&c, 1181, 100), 0,
		  "pmwin: a lock that is held opens no window on its own");
	press(&c, 100);
	check_int(pd_core_notice_pm_lock(&c, 1181, 200), 0,
		  "pmwin: nor does the same lock a pass later");
	check_int(pd_core_notice_pm_lock(&c, 0, 300), 1,
		  "pmwin: the lock going away is a resume this daemon can see");
	release(&c, 300);
	pd_decide(&c, &env, 300, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "pmwin: so a release on that pass does not sleep the device");
	check_int(c.settle_dropped_events, 1,
		  "pmwin: dropped by the settle window the edge opened");

	/* The edge fires once: a lock that is still free is not a second
	 * resume. */
	check_int(pd_core_notice_pm_lock(&c, 0, 400), 0,
		  "pmwin: a lock that is still free opens nothing");

	/* A window and not a refusal. */
	press(&c, 300 + cfg.resume_settle_ms + 100);
	release(&c, 300 + cfg.resume_settle_ms + 200);
	pd_decide(&c, &env, 300 + cfg.resume_settle_ms + 200, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "pmwin: past the window the button is the reader's again");

	/* The verb lands in the same window, for the same reason a press
	 * does. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_pm_lock(&c, 1181, 100);
	pd_core_notice_pm_lock(&c, 0, 200);
	check_int(pd_core_request_sleep(&c, 200), 0,
		  "pmwin: and a sleep asked for inside it is dropped");

	/* A pid that is not alive reads as a free lock at the caller, so this
	 * core is only ever handed 0 for one: an edge from a stale lock the
	 * caller had already seen held is still an edge, because the pm that
	 * wrote it is gone either way. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_pm_lock(&c, 1181, 100);
	check_int(pd_core_notice_pm_lock(&c, 0, 200), 1,
		  "pmwin: a holder that stopped being alive ends the sleep too");
}

/*
 * The sleep cover.
 *
 * The device tree already carries the sensor: key-cover on gpio4 23, SW_LID on
 * EV_SW, wakeup-source, a child of the same gpio-keys node as the page buttons
 * (mainline/dts/imx6sll-kobo-libra2.dts). So these events arrive on a node
 * powerd already watches, and none of this has been seen on hardware yet. What
 * is asserted here is the policy, which is the half that can be got wrong
 * without a device.
 */
static void test_cover(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);

	/* Nothing has said where the cover is, and that is not "open". */
	pd_core_init(&c, &cfg, 0);
	check_int(pd_core_cover_state(&c), PD_UNKNOWN,
		  "cover: unknown until something says otherwise");

	/* Shut: sleep, once. */
	cover_shut(&c, 1000);
	check_int(pd_core_cover_state(&c), 1, "cover: shut is remembered");
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_COVER, "cover: shutting it sleeps the device");
	pd_decide(&c, &env, 1001, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "cover: and only once");

	/*
	 * A repeat of the state we already hold decides nothing. The kernel may
	 * re-report a switch at any time, and a device that slept on every
	 * repeat would be unusable with the cover folded back.
	 */
	pd_core_notice_resume(&c, 20000);
	cover_shut(&c, 30000);
	pd_decide(&c, &env, 30000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "cover: a repeat of shut is not a second request");
	check_int(pd_core_cover_state(&c), 1,
		  "cover: and a resume does not forget where the cover is");

	/* Opened: that is a person, so it is activity, and it sleeps nothing. */
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 400000, &d);
	check_int(d.idle_seconds, 400, "cover: the idle clock was running");
	cover_open(&c, 400000);
	pd_decide(&c, &env, 400000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "cover: opening it sleeps nothing");
	check_int(d.idle_seconds, 0, "cover: opening it is activity");
	check_int(pd_core_cover_state(&c), 0, "cover: open is remembered");

	/* Shut and opened again inside one poll is somebody who changed their
	 * mind, not a sleep. */
	pd_core_init(&c, &cfg, 0);
	cover_shut(&c, 1000);
	cover_open(&c, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "cover: shut then opened before the poll withdraws the sleep");

	/*
	 * The settle window. The event that says the cover was opened IS the
	 * event that woke the device, so it lands inside the window: the state
	 * has to be adopted anyway, or the next close would look like a repeat
	 * and sleep nothing at all.
	 */
	pd_core_init(&c, &cfg, 0);
	cover_shut(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_COVER, "cover: shut, and asleep");
	pd_core_notice_resume(&c, 60000);
	cover_open(&c, 60100);
	check_int(pd_core_cover_state(&c), 0,
		  "cover: the open that woke us is adopted inside the settle window");
	pd_decide(&c, &env, 60100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "cover: and decides nothing while the window is open");
	cover_shut(&c, 60000 + cfg.resume_settle_ms + 100);
	pd_decide(&c, &env, 60000 + cfg.resume_settle_ms + 100, &d);
	check_int(d.suspend, PD_SUSPEND_COVER,
		  "cover: so the next real close is seen as a close");

	/* A close inside the settle window adopts the state and decides
	 * nothing: that is the cover coming back to us after a wake, not a new
	 * request. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_resume(&c, 1000);
	cover_shut(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "cover: a close inside the settle window is not a request");
	check_int(pd_core_cover_state(&c), 1,
		  "cover: but the state is still adopted");

	/* Chatter: the same debounce window the button uses. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON, "cover: a press, to start the debounce clock");
	cover_open(&c, 1150);
	cover_shut(&c, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "cover: a close inside debounce_ms is chatter");

	/* Off by configuration: the state is still tracked, and shutting the
	 * cover counts as somebody being there. */
	pd_config_defaults(&cfg);
	cfg.cover_sleeps = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 400000, &d);
	check_int(d.idle_seconds, 400, "cover off: the idle clock was running");
	cover_shut(&c, 400000);
	pd_decide(&c, &env, 400000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "cover off: shutting it sleeps nothing");
	check_int(d.idle_seconds, 0, "cover off: but a hand moved it, so it is activity");
	check_int(pd_core_cover_state(&c), 1, "cover off: and the state is still tracked");
	cover_open(&c, 401000);
	cfg.cover_sleeps = 1;
	c.cfg = cfg;
	cover_shut(&c, 402000);
	pd_decide(&c, &env, 402000, &d);
	check_int(d.suspend, PD_SUSPEND_COVER,
		  "cover off then on: the next close is seen, because the open was tracked");

	/* On the cable, which holds IDLE suspend off and must not hold this
	 * off: shutting the cover is a person deciding. */
	pd_config_defaults(&cfg);
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	cover_shut(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_COVER,
		  "cover: a device on the cable still sleeps when the cover is shut");

	/* The hook file wins over the cover, as it wins over the button. */
	pd_env_init(&env);
	env.inhibit_file_present = 1;
	pd_core_init(&c, &cfg, 0);
	cover_shut(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "cover: the hook file stops a cover close");
	check_str(d.inhibited_by, "the nosuspend hook file", "cover: and says which one");
}

/*
 * The sleep verb: "libra2-powerd sleep" signals the daemon, and this is where
 * that signal lands.
 */
static void test_sleep_request(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);

	pd_core_init(&c, &cfg, 0);
	check_int(pd_core_request_sleep(&c, 1000), 1, "verb: a request is taken");
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_REQUEST, "verb: a request sleeps the device");
	pd_decide(&c, &env, 1001, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "verb: and only once");

	/*
	 * ROUND 14L: DROPPED inside the settle window, where it used to be
	 * honoured.
	 *
	 * The window swallows the press that ended the last sleep, and the app
	 * in front owns that key too while it holds the hook file, so a request
	 * this early is one press arriving twice. The daemon says so in one
	 * line rather than sleeping the device the reader has just woken.
	 */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_resume(&c, 1000);
	check_int(pd_core_request_sleep(&c, 1100), 0,
		  "verb: a request inside the settle window is dropped");
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "verb: and the device does not go straight back to sleep");

	/* And it works again the moment the window has passed, which is what
	 * makes this a window rather than a refusal. */
	check_int(pd_core_request_sleep(&c, 1000 + cfg.resume_settle_ms + 1), 1,
		  "verb: a request after the window is taken");
	pd_decide(&c, &env, 1000 + cfg.resume_settle_ms + 1, &d);
	check_int(d.suspend, PD_SUSPEND_REQUEST,
		  "verb: and sleeps the device as it always did");

	/* But a request made BEFORE a resume is cleared by that resume: it has
	 * had its answer. */
	pd_core_init(&c, &cfg, 0);
	pd_core_request_sleep(&c, 1000);
	pd_core_notice_resume(&c, 2000);
	pd_decide(&c, &env, 2100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "verb: a request the device already slept for is not repeated");

	/* The hook file stops it, the same way it stops the button. */
	pd_env_init(&env);
	env.inhibit_file_present = 1;
	pd_core_init(&c, &cfg, 0);
	pd_core_request_sleep(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "verb: the hook file stops a request");
	check_str(d.inhibited_by, "the nosuspend hook file", "verb: and says which one");

	/*
	 * All three deliberate sleeps arriving in one poll are ONE sleep. A
	 * flag left set here would sleep the device again the instant it woke.
	 */
	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1100);
	cover_shut(&c, 1150);
	pd_core_request_sleep(&c, 1200);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_REQUEST,
		  "verb: a request outranks the cover and the button");
	pd_decide(&c, &env, 1300, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "verb: and the other two were consumed with it, not left pending");

	/* The cover outranks the button, for the same reason and in the same
	 * way. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1100);
	cover_shut(&c, 1150);
	pd_decide(&c, &env, 1200, &d);
	check_int(d.suspend, PD_SUSPEND_COVER, "verb: the cover outranks the button");

	/*
	 * A flat battery beats all of them, and clears them, so the machine
	 * cannot come back from a poweroff into a sleep nobody asked for.
	 */
	pd_env_init(&env);
	env.battery_capacity = 1;
	env.battery_status = PD_BATT_DISCHARGING;
	pd_core_init(&c, &cfg, 0);
	pd_core_request_sleep(&c, 1000);
	cover_shut(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 1, "verb: a flat battery powers off rather than sleeping");
	check_int(d.suspend, PD_SUSPEND_NONE, "verb: and does not suspend as well");
	pd_env_init(&env);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "verb: and the pending request did not survive the poweroff");
}

static void test_idle(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);

	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 599000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "idle: nine minutes fifty-nine is not ten");
	check_int(d.idle_seconds, 599, "idle: the idle clock is reported in seconds");
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "idle: ten minutes suspends");

	/* A touch halfway through restarts the clock. */
	pd_core_init(&c, &cfg, 0);
	feed1(&c, PD_EV_ABS, 0, 1234, 300000);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "idle: a touch restarts the clock");
	pd_decide(&c, &env, 900000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "idle: ten minutes after the touch");

	/* EV_SYN is a frame separator, not a person. */
	pd_core_init(&c, &cfg, 0);
	feed1(&c, PD_EV_SYN, 0, 0, 300000);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "idle: EV_SYN frames are not activity");

	/* An event with an impossible type is not activity either, and it is
	 * counted so the daemon can say the wire size looks wrong. */
	pd_core_init(&c, &cfg, 0);
	feed1(&c, 0x99, 0, 1, 300000);
	check_int(c.implausible_events, 1, "idle: an out-of-range event type is counted");
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "idle: and it does not count as somebody using the device");

	/* Off. The power-off timer is turned off with it, so this stays a test
	 * about the sleep timer alone; test_idle_timers has the other one. */
	cfg.idle_minutes = 0;
	cfg.power_off_minutes = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "idle: idle_minutes = 0 turns it off");
	check_int(d.poweroff, 0, "idle: and power_off_minutes = 0 turns that one off too");
	press(&c, 3600000);
	release(&c, 3600100);
	pd_decide(&c, &env, 3600100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "idle: with idle off, the power button still works");
}

/*
 * 23 September 2026, stock by hand on all three tablets: a cable pulled and
 * put back is not use on the rM1 or the rM2, but on the Paper Pure (kernel
 * autosleep on) the cable going back in wakes it and its timers start again.
 */
static void test_cable_moves_restart_the_timers(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	cfg.idle_minutes = 5;
	cfg.power_off_minutes = 15;
	cfg.suspend_on_power = 1;
	pd_env_init(&env);

	/* rM1, rM2, Kobo: no autosleep, so the cable moves nothing. */
	pd_core_init(&c, &cfg, 0);
	env.usb_online = 1;
	pd_decide(&c, &env, 60000, &d);
	env.usb_online = 0;
	pd_decide(&c, &env, 120000, &d);
	check_int(d.cable_moved, 0, "cable moves: a pull is not use without autosleep");
	env.usb_online = 1;
	pd_decide(&c, &env, 130000, &d);
	check_int(d.cable_moved, 0, "cable moves: nor is putting it back");
	check_int(d.idle_seconds, 130, "cable moves: the clock ran on from the start, as on stock");
	pd_decide(&c, &env, 300000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "cable moves: and the sleep comes five minutes from the start");

	/* Paper Pure: autosleep on, so a cable going in is use and one coming out is not. */
	pd_core_init(&c, &cfg, 0);
	c.plug_in_is_use = 1;
	env.usb_online = 1;
	pd_decide(&c, &env, 60000, &d);
	env.usb_online = 0;
	pd_decide(&c, &env, 120000, &d);
	check_int(d.cable_moved, 0, "cable moves: on the Pure a pull is not use");
	check_int(d.idle_seconds, 120, "cable moves: the clock runs on through the pull");
	env.usb_online = 1;
	pd_decide(&c, &env, 130000, &d);
	check_int(d.cable_moved, 1, "cable moves: on the Pure the cable going in is use");
	check_int(d.idle_seconds, 0, "cable moves: and it restarts the clock");
	pd_decide(&c, &env, 130000 + 299000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "cable moves: four minutes fifty-nine after the plug is not five");
	pd_decide(&c, &env, 130000 + 300000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "cable moves: five minutes after the plug sleeps");

	/* A state nobody can read is neither in nor out. */
	pd_core_init(&c, &cfg, 0);
	c.plug_in_is_use = 1;
	env.usb_online = 0;
	env.power_status_unknown = 0;
	pd_decide(&c, &env, 100000, &d);
	env.usb_online = PD_UNKNOWN;
	env.power_status_unknown = 1;
	pd_decide(&c, &env, 200000, &d);
	check_int(d.cable_moved, 0, "cable moves: an unreadable cable is not a move");
	env.usb_online = 0;
	env.power_status_unknown = 0;
	pd_decide(&c, &env, 290000, &d);
	check_int(d.cable_moved, 0, "cable moves: nor is reading the same state again afterwards");
	check_int(d.idle_seconds, 290, "cable moves: so the clock ran on from the start");
}

/*
 * The two idle timers, round 14d: "Sleep after" and "Power off after".
 *
 * The whole of the interesting behaviour is here rather than in the daemon,
 * because none of it needs a clock: the core is told what time it is and told
 * how long the device was asleep, and everything else is arithmetic.
 */
static void test_idle_timers(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;
	long long slept;

	pd_config_defaults(&cfg);
	pd_env_init(&env);

	/* ---- the defaults, which are layout.conf's ---- */
	check_int(cfg.idle_minutes, 10, "timers: sleep after ten minutes");
	check_int(cfg.power_off_minutes, 60, "timers: power off after sixty");

	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "timers: ten minutes sleeps");
	check_int(d.poweroff, 0, "timers: and does not power off");

	/* An hour of the device sitting there awake, which is what happens when
	 * the sleep timer is off or held, powers it off. */
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 3599000, &d);
	check_int(d.poweroff, 0, "timers: fifty-nine minutes fifty-nine is not an hour");
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.poweroff, 1, "timers: an hour with nobody there powers it off");
	check_int(d.poweroff_reason, PD_POWEROFF_TIMER,
		  "timers: and the reason is the timer, not a flat battery");
	check_int(d.away_seconds, 3600, "timers: the away clock is reported in seconds");
	check_str(pd_poweroff_reason_name(d.poweroff_reason), "timer",
		  "timers: which has a name for the log");
	check_int(c.timer_poweroffs, 1, "timers: and it is counted");

	/*
	 * THE WHOLE CYCLE, which is the case the hour is really about: ten
	 * minutes idle, a sleep, fifty minutes asleep, and the device comes
	 * back to a power off that was due while nobody could act on it.
	 */
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "cycle: ten idle minutes sleep it");
	slept = 50LL * 60000LL;
	pd_core_notice_slept(&c, slept);
	pd_core_notice_resume(&c, 601000);
	pd_decide(&c, &env, 601000, &d);
	check_int(d.idle_seconds, 0, "cycle: the sleep clock restarts at the resume");
	check_int(d.away_seconds, 3601,
		  "cycle: and the away clock has the ten minutes and the fifty in it");
	check_int(d.poweroff, 1, "cycle: so the hour is up and the device switches off");

	/* A shorter sleep is not an hour, and the sleep timer gets its whole
	 * ten minutes back rather than firing again at once. */
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	pd_core_notice_slept(&c, 20LL * 60000LL);
	pd_core_notice_resume(&c, 601000);
	pd_decide(&c, &env, 601000, &d);
	check_int(d.poweroff, 0, "cycle: half an hour away is not an hour");
	check_int(d.suspend, PD_SUSPEND_NONE, "cycle: and it does not sleep again at once");
	pd_decide(&c, &env, 601000 + 599000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "cycle: nine minutes and fifty-nine seconds later, still not");
	pd_decide(&c, &env, 601000 + 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "cycle: ten minutes after the resume, it sleeps");

	/* And the sleep the device just had counts towards the hour, so the
	 * second sleep is what takes it over. */
	pd_core_notice_slept(&c, 40LL * 60000LL);
	pd_core_notice_resume(&c, 1202000);
	pd_decide(&c, &env, 1202000, &d);
	check_int(d.poweroff, 1, "cycle: the second sleep takes it past the hour");

	/* ---- what restarts both clocks ---- */
	pd_config_defaults(&cfg);
	pd_env_init(&env);

	/* A touch. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_slept(&c, 55LL * 60000LL);
	pd_core_notice_resume(&c, 1000);
	feed1(&c, PD_EV_ABS, 0, 1234, 5000);
	pd_decide(&c, &env, 5000, &d);
	check_int(d.away_seconds, 0, "reset: a touch clears the time spent asleep");
	check_int(d.poweroff, 0, "reset: so an hour of being away is over");

	/* A page key. KEY_F23 is 193 on this device (MEASURED, event3). */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_slept(&c, 55LL * 60000LL);
	pd_core_notice_resume(&c, 1000);
	feed1(&c, PD_EV_KEY, 193, 1, 5000);
	pd_decide(&c, &env, 5000, &d);
	check_int(d.away_seconds, 0, "reset: so does a page key");

	/* The power key. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_slept(&c, 55LL * 60000LL);
	pd_core_notice_resume(&c, 1000);
	press(&c, 5000);
	pd_decide(&c, &env, 5000, &d);
	check_int(d.away_seconds, 0, "reset: and the power key");

	/* The cover being opened, which is a hand on the device. */
	pd_core_init(&c, &cfg, 0);
	cover_shut(&c, 500);
	pd_core_notice_slept(&c, 55LL * 60000LL);
	pd_core_notice_resume(&c, 1000);
	cover_open(&c, 5000);
	pd_decide(&c, &env, 5000, &d);
	check_int(d.away_seconds, 0, "reset: and the cover being opened");

	/* The explicit notice, which is the whole point of the verb. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_slept(&c, 55LL * 60000LL);
	pd_core_notice_resume(&c, 1000);
	pd_core_notice_activity(&c, 5000);
	pd_decide(&c, &env, 5000, &d);
	check_int(d.away_seconds, 0, "reset: and an activity notice from a program");
	check_int(c.activity_notices, 1, "reset: which is counted, so the log can say how many");

	/*
	 * A notice counts INSIDE the resume settle window, where an input event
	 * deliberately does not. The window is there to swallow the press that
	 * woke us; a notice is a program saying somebody is here.
	 */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_slept(&c, 55LL * 60000LL);
	pd_core_notice_resume(&c, 1000);
	feed1(&c, PD_EV_ABS, 0, 1, 1500);
	pd_decide(&c, &env, 1500, &d);
	check_int(d.away_seconds, 3301,
		  "settle: an event inside the settle window does not clear the sleep");
	pd_core_notice_activity(&c, 1600);
	pd_decide(&c, &env, 1600, &d);
	check_int(d.away_seconds, 0,
		  "settle: but a notice inside it does, because it is a statement");

	/* And nothing the device does to itself is activity. */
	pd_core_init(&c, &cfg, 0);
	feed1(&c, PD_EV_SYN, 0, 0, 300000);
	pd_env_init(&env);
	env.ac_online = 1;
	env.battery_capacity = 90;
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.away_seconds, 3600,
		  "reset: a frame separator, a charger and a battery reading are not people");

	/* ---- never ---- */
	pd_env_init(&env);
	pd_config_defaults(&cfg);
	cfg.power_off_minutes = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 24LL * 3600000LL, &d);
	check_int(d.poweroff, 0, "never: power_off_minutes = never never powers off");
	check_int(d.suspend, PD_SUSPEND_IDLE, "never: and the sleep timer still works");

	pd_config_defaults(&cfg);
	cfg.idle_minutes = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "never: idle_minutes = never never sleeps");
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.poweroff, 1, "never: and the power-off timer still works");

	pd_config_defaults(&cfg);
	cfg.idle_minutes = 0;
	cfg.power_off_minutes = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 24LL * 3600000LL, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "never: both never leaves a device that does neither");
	check_int(d.poweroff, 0, "never: on its own, that is");
	press(&c, 24LL * 3600000LL);
	release(&c, 24LL * 3600000LL + 100);
	pd_decide(&c, &env, 24LL * 3600000LL + 100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON, "never: the power key still sleeps it");

	/*
	 * A power off due before the sleep. Not an error: it is a device that
	 * stops rather than sleeps, and somebody can mean that. The order in
	 * pd_decide is what makes it behave the way it reads.
	 */
	pd_config_defaults(&cfg);
	cfg.idle_minutes = 10;
	cfg.power_off_minutes = 5;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 300000, &d);
	check_int(d.poweroff, 1, "order: a shorter power off fires before the sleep");
	check_int(d.suspend, PD_SUSPEND_NONE, "order: and the device does not sleep as well");

	/* ---- the card is somebody else's ---- */
	pd_config_defaults(&cfg);
	pd_env_init(&env);
	env.card_shared = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "shared: the sleep timer does not fire while a computer has the card");
	check_str(d.inhibited_by, "the card being a drive on a computer",
		  "shared: and the log says so in those words");
	check_int(d.inhibit_changed, 1, "shared: once, on the change");

	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.poweroff, 0, "shared: nor does the power-off timer");
	check_int(d.inhibited_poweroff, 1, "shared: and the line says which timer it was");

	/* A person can still sleep it by hand, because a person can see what
	 * they are doing. The daemon warns in the log; that half is powerd.c. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "shared: but the power key still sleeps it, because a person decided");

	/* The card coming back lets the timers run again. */
	env.card_shared = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "shared: and when it comes back, so does the timer");

	/* ---- the hook file and ssh hold the power off as well ---- */
	pd_env_init(&env);
	env.inhibit_file_present = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.poweroff, 0, "hold: the hook file stops the power off");
	check_str(d.inhibited_by, "the nosuspend hook file", "hold: and says which one");

	pd_env_init(&env);
	env.ssh_sessions = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.poweroff, 0, "hold: an ssh session stops it too");
	check_str(d.inhibited_by, "an ssh session", "hold: and says which one");

	/* ---- the charger rule, in one place ---- */
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "charger: a plugged-in device still sleeps");
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.poweroff, 0, "charger: and never switches itself off while charging");
	check_str(d.inhibited_by, "external power", "charger: which is the reason given");

	/* A flat battery is the exception, and it is not this timer: it powers
	 * off on the cable as well, because it is an emergency rather than a
	 * setting. */
	pd_env_init(&env);
	env.ac_online = 1;
	env.battery_capacity = 1;
	env.battery_status = PD_BATT_DISCHARGING;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 1, "charger: a flat battery still powers off on the cable");
	check_int(d.poweroff_reason, PD_POWEROFF_BATTERY,
		  "charger: and that one is the battery, not the timer");
}

static void test_inhibits(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	/* The hook file. */
	pd_config_defaults(&cfg);
	pd_env_init(&env);
	env.inhibit_file_present = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "inhibit: the hook file stops idle suspend");
	check_str(d.inhibited_by, "the nosuspend hook file", "inhibit: and says so");
	check_int(d.inhibit_changed, 1, "inhibit: the first report is flagged for logging");
	pd_decide(&c, &env, 601000, &d);
	check_int(d.inhibit_changed, 0, "inhibit: the second is not, so the log stays readable");

	/* The hook file stops the BUTTON too. This is the documented deviation:
	 * the spec lists the inhibitors under idle autosuspend, but the file is
	 * what a tool holds while it must not be interrupted, and a stray press
	 * during an installer run is a brick. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "inhibit: the hook file stops the power button too");
	check_str(d.inhibited_by, "the nosuspend hook file", "inhibit: and says which one");

	/* ssh. */
	pd_env_init(&env);
	env.ssh_sessions = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE, "inhibit: an ssh session stops idle suspend");
	check_str(d.inhibited_by, "an ssh session", "inhibit: and says so");

	/* An ssh session does NOT stop a deliberate press. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "inhibit: an ssh session does not stop the power button");

	cfg.ssh_inhibits = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "inhibit: ssh_inhibits = no turns that off");
	pd_config_defaults(&cfg);

	/*
	 * Mains and USB, which stopped holding the SLEEP off in round 14d.
	 *
	 * Stock's rule: a charger does not stop a Kobo going to sleep. So the
	 * default is now suspend_on_power = yes and a plugged-in device sleeps;
	 * setting it back to no is how a field session keeps the device awake
	 * under it, and that half still works.
	 */
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "inhibit: mains power does not stop the sleep timer any more");
	check_str(d.inhibited_by, NULL, "inhibit: so nothing is holding it off");

	pd_env_init(&env);
	env.usb_online = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "inhibit: nor does USB power");

	cfg.suspend_on_power = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "inhibit: suspend_on_power = no puts that hold back");
	check_str(d.inhibited_by, "external power", "inhibit: and says which one");

	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_str(d.inhibited_by, "external power",
		  "inhibit: mains too, with suspend_on_power = no");
	pd_config_defaults(&cfg);

	/* Being on power does not stop a deliberate press either. */
	pd_env_init(&env);
	env.ac_online = 1;
	env.ssh_sessions = 4;
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "inhibit: neither power nor ssh stops the power button");

	/*
	 * Unknown is not "on the cable".
	 *
	 * PD_UNKNOWN is -1, which is true in C, so the obvious test would read
	 * every unreadable supply as external power. On mainline there is no
	 * USB node at all and the answer is unknown on every poll, so that
	 * device would never idle suspend again. This is the assertion that
	 * keeps the on-cable question going through pd_on_external_power.
	 */
	pd_env_init(&env);
	check_int(env.ac_online, PD_UNKNOWN,
		  "inhibit: a fresh environment knows nothing about the mains");
	check_int(env.usb_online, PD_UNKNOWN, "inhibit: or about USB");
	check_int(pd_on_external_power(&env), 0,
		  "inhibit: and unknown is not on the cable");
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "inhibit: so a supply nobody can read does not hold idle suspend off");

	/* Priority order, so the log names the most specific reason. */
	pd_env_init(&env);
	env.inhibit_file_present = 1;
	env.card_shared = 1;
	env.ssh_sessions = 2;
	env.ac_online = 1;
	cfg.suspend_on_power = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_str(d.inhibited_by, "the nosuspend hook file",
		  "inhibit: the hook file is reported ahead of the others");

	env.inhibit_file_present = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_str(d.inhibited_by, "the card being a drive on a computer",
		  "inhibit: then the card, because a computer is mid-copy");

	env.card_shared = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_str(d.inhibited_by, "an ssh session",
		  "inhibit: then the session, because somebody is typing");

	env.ssh_sessions = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_str(d.inhibited_by, "external power",
		  "inhibit: and the cable last, because it is only a cable");
	pd_config_defaults(&cfg);
}

static void test_battery(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);
	env.battery_status = PD_BATT_DISCHARGING;
	pd_core_init(&c, &cfg, 0);

	env.battery_capacity = 6;
	pd_decide(&c, &env, 1000, &d);
	check_int(d.warn_battery, 0, "battery: 6%% is above the warning line");
	check_int(d.clear_warn_battery, 0,
		  "battery: and a battery that was never low clears nothing");

	env.battery_capacity = 5;
	pd_decide(&c, &env, 2000, &d);
	check_int(d.warn_battery, 1, "battery: 5%% warns");
	pd_decide(&c, &env, 3000, &d);
	check_int(d.warn_battery, 0, "battery: and does not warn again at the same percent");

	env.battery_capacity = 4;
	pd_decide(&c, &env, 4000, &d);
	check_int(d.warn_battery, 1, "battery: 4%% warns again, one line per point down");

	/*
	 * Round 7f: the other edge. The warning is a file under /run now, so
	 * coming back up is an event in its own right - somebody has to be told
	 * to take the thing down again - and it has to fire exactly once, not
	 * on every poll of a healthy battery.
	 */
	env.battery_capacity = 40;
	pd_decide(&c, &env, 5000, &d);
	check_int(d.warn_battery, 0, "battery: charged back up, nothing to warn about");
	check_int(d.clear_warn_battery, 1,
		  "battery: and the outstanding warning is withdrawn");
	pd_decide(&c, &env, 5500, &d);
	check_int(d.clear_warn_battery, 0,
		  "battery: withdrawn once, not on every poll after it");

	env.battery_capacity = 5;
	pd_decide(&c, &env, 6000, &d);
	check_int(d.warn_battery, 1, "battery: and the warning rearms on the way back down");
	check_int(d.clear_warn_battery, 0,
		  "battery: a fresh warning is not also a withdrawal");

	/* Poweroff. */
	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);
	env.battery_status = PD_BATT_DISCHARGING;
	env.battery_capacity = 3;
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 0, "battery: 3%% discharging is not yet a poweroff");
	env.battery_capacity = 2;
	pd_decide(&c, &env, 2000, &d);
	check_int(d.poweroff, 1, "battery: 2%% discharging powers off cleanly");

	pd_core_init(&c, &cfg, 0);
	env.battery_status = PD_BATT_CHARGING;
	env.battery_capacity = 1;
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 0, "battery: 1%% while charging does not power off");

	pd_core_init(&c, &cfg, 0);
	env.battery_status = PD_BATT_UNKNOWN;
	env.battery_capacity = PD_UNKNOWN;
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 0, "battery: an unreadable battery does not power the device off");
	check_int(d.warn_battery, 0, "battery: nor does it warn about a reading it does not have");
	check_int(d.clear_warn_battery, 0,
		  "battery: and an unreadable battery withdraws nothing either");

	/* A poweroff beats everything else. */
	pd_core_init(&c, &cfg, 0);
	env.battery_status = PD_BATT_DISCHARGING;
	env.battery_capacity = 1;
	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.poweroff, 1, "battery: a flat battery powers off");
	check_int(d.suspend, PD_SUSPEND_NONE, "battery: and does not suspend on the way");
}

static void test_battery_log(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);

	pd_decide(&c, &env, 0, &d);
	check_int(d.log_battery, 1, "log: a reading is written as soon as powerd starts");
	pd_core_notice_battery_logged(&c, 0);

	pd_decide(&c, &env, 1000, &d);
	check_int(d.log_battery, 0, "log: and not again a second later");

	pd_decide(&c, &env, 5 * 60000 - 1, &d);
	check_int(d.log_battery, 0, "log: nor one millisecond early");

	pd_decide(&c, &env, 5 * 60000, &d);
	check_int(d.log_battery, 1, "log: five minutes later, another reading");

	cfg.battery_log_minutes = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 0, &d);
	check_int(d.log_battery, 0, "log: battery_log_minutes = 0 turns the readings off");
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.log_battery, 0, "log: still off an hour later");
}

/* ------------------------------------------------------------------------ */
/* Parsers                                                                  */
/* ------------------------------------------------------------------------ */

static void test_parse_int(void)
{
	int v = 999;

	check_int(pd_parse_int("42\n", &v), 0, "parse_int: a sysfs line parses");
	check_int(v, 42, "parse_int: and gives the value");
	check_int(pd_parse_int("  -7  \n", &v), 0, "parse_int: whitespace and a sign");
	check_int(v, -7, "parse_int: negative values survive");
	check_int(pd_parse_int("", &v), -1, "parse_int: an empty file is not a zero");
	check_int(pd_parse_int("   \n", &v), -1, "parse_int: nor is whitespace");
	check_int(pd_parse_int("abc", &v), -1, "parse_int: nor is a word");
	check_int(pd_parse_int("42x", &v), -1, "parse_int: nor is a number with a tail");
	check_int(pd_parse_int("99999999999999999999", &v), -1,
		  "parse_int: a number too big for an int is rejected, not wrapped");
	check_int(v, -7, "parse_int: a rejected value leaves the destination alone");
}

static void test_parse_status(void)
{
	check_int(pd_parse_batt_status("Charging\n"), PD_BATT_CHARGING, "status: Charging");
	check_int(pd_parse_batt_status("Discharging\n"), PD_BATT_DISCHARGING,
		  "status: Discharging");
	check_int(pd_parse_batt_status("Full\n"), PD_BATT_FULL, "status: Full");
	check_int(pd_parse_batt_status("Not charging\n"), PD_BATT_NOT_CHARGING,
		  "status: Not charging, which has a space in it");
	check_int(pd_parse_batt_status("Unknown\n"), PD_BATT_UNKNOWN, "status: Unknown");
	check_int(pd_parse_batt_status("Chargingx"), PD_BATT_UNKNOWN,
		  "status: a longer word is not a prefix match");
	check_int(pd_parse_batt_status(NULL), PD_BATT_UNKNOWN, "status: a missing file");
}

static void test_proc_net_tcp(void)
{
	/* Real shape, from a device with dropbear listening on 22 and one
	 * session established to it, plus an outbound connection to somewhere
	 * else so a port match alone is not enough. */
	static const char tcp4[] =
		"  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n"
		"   0: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 1234 1 00000000 100 0 0 10 0\n"
		"   1: 0202A8C0:0016 0102A8C0:B3C2 01 00000000:00000000 02:00000000 00000000     0        0 2345 1 00000000 20 4 30 10 -1\n"
		"   2: 0202A8C0:B3C3 0102A8C0:0050 01 00000000:00000000 02:00000000 00000000     0        0 3456 1 00000000 20 4 30 10 -1\n";

	static const char tcp6[] =
		"  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode\n"
		"   0: 00000000000000000000000000000000:0016 00000000000000000000000000000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 1111 1 00000000 100 0 0 10 0\n"
		"   1: 00000000000000000000000001000000:0016 00000000000000000000000001000000:C0DE 01 00000000:00000000 02:00000000 00000000     0        0 2222 1 00000000 20 4 30 10 -1\n";

	check_int(pd_count_established(tcp4, 22), 1,
		  "tcp: one established session on 22");
	check_int(pd_count_established(tcp4, 80), 0,
		  "tcp: an outbound connection to port 80 is not a local session on 80");
	check_int(pd_count_established(tcp6, 22), 1, "tcp: the tcp6 layout parses too");
	check_int(pd_count_established("", 22), 0, "tcp: an empty file");
	check_int(pd_count_established(NULL, 22), 0, "tcp: a missing file");

	/* The one that matters: a listening socket must never count, or the
	 * device with dropbear running would never idle-suspend at all. */
	check_int(pd_count_established(
			  "  sl  local_address rem_address   st\n"
			  "   0: 00000000:0016 00000000:0000 0A 0\n",
			  22),
		  0, "tcp: a LISTEN socket on 22 is not a session");
}

/* ------------------------------------------------------------------------ */
/* Config                                                                   */
/* ------------------------------------------------------------------------ */

struct warn_log {
	int count;
	char last[320];
};

static void warn_collect(void *ctx, const char *message)
{
	struct warn_log *w = ctx;

	w->count++;
	snprintf(w->last, sizeof(w->last), "%s", message);
}

static void test_config(void)
{
	struct pd_config cfg;
	struct warn_log w;
	struct pd_config_report rep;

	/* Nothing at all. */
	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "", warn_collect, &w, &rep), 0,
		  "config: an empty file is not an error");
	check_int(cfg.idle_minutes, 10, "config: idle_minutes defaults to 10");
	check_int(cfg.power_off_minutes, 60,
		  "config: power_off_minutes defaults to 60");
	check_int(cfg.suspend_on_power, 1,
		  "config: suspend_on_power defaults to yes, so a charger does not stop the sleep");
	check_int(cfg.ssh_inhibits, 1, "config: ssh_inhibits defaults to yes");
	check_int(cfg.low_battery_warn_percent, 5, "config: the warning line is 5%%");
	check_int(cfg.low_battery_off_percent, 2, "config: the poweroff line is 2%%");
	check_int(cfg.battery_log_minutes, 5, "config: readings every 5 minutes");
	check_int(cfg.long_press_ms, 2000, "config: a long press is 2 seconds");
	check_int(cfg.wifi_on_suspend, PD_WIFI_DOWN,
		  "config: wifi is taken down before a suspend by default");
	check_int(cfg.cover_sleeps, 1,
		  "config: shutting the sleep cover sleeps the device by default");

	/* Everything, set. */
	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg,
				  "# a comment\n"
				  "\n"
				  "idle_minutes = 30\n"
				  "suspend_on_power=yes\n"
				  "  ssh_inhibits   =   no  \n"
				  "ssh_port = 2222\n"
				  "low_battery_warn_percent = 12\n"
				  "low_battery_off_percent = 3\n"
				  "battery_log_minutes = 1\n"
				  "long_press_ms = 1500\n"
				  "debounce_ms = 250\n"
				  "resume_settle_ms = 4000\n"
				  "poll_seconds = 10\n"
				  "wifi_on_suspend = keep\n"
				  "cover_sleeps = no\n",
				  warn_collect, &w, &rep),
		  0, "config: a full valid file has no errors");
	check_int(w.count, 0, "config: and warns about nothing");
	check_int(rep.keys_set, 13, "config: thirteen settings applied");
	check_int(cfg.idle_minutes, 30, "config: idle_minutes");
	check_int(cfg.suspend_on_power, 1, "config: suspend_on_power");
	check_int(cfg.ssh_inhibits, 0, "config: ssh_inhibits, with spaces all around it");
	check_int(cfg.ssh_port, 2222, "config: ssh_port");
	check_int(cfg.low_battery_warn_percent, 12, "config: low_battery_warn_percent");
	check_int(cfg.low_battery_off_percent, 3, "config: low_battery_off_percent");
	check_int(cfg.battery_log_minutes, 1, "config: battery_log_minutes");
	check_int(cfg.long_press_ms, 1500, "config: long_press_ms");
	check_int(cfg.debounce_ms, 250, "config: debounce_ms");
	check_int(cfg.resume_settle_ms, 4000, "config: resume_settle_ms");
	check_int(cfg.poll_seconds, 10, "config: poll_seconds");
	check_int(cfg.wifi_on_suspend, PD_WIFI_KEEP, "config: wifi_on_suspend = keep");
	check_int(cfg.cover_sleeps, 0, "config: cover_sleeps = no");

	/*
	 * CRLF and a BOM. The file lives on a FAT partition and the whole point
	 * of putting it there is that people edit it from a Windows or a Mac
	 * text editor, so this is the normal case, not the exotic one.
	 */
	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg,
				  "\xEF\xBB\xBF# saved by Notepad\r\n"
				  "idle_minutes = 45\r\n"
				  "suspend_on_power = yes\r\n",
				  warn_collect, &w, &rep),
		  0, "config: a file with a BOM and CRLF endings is not garbage");
	check_int(cfg.idle_minutes, 45, "config: and its values are read");
	check_int(cfg.suspend_on_power, 1, "config: all of them");

	/* A file with no trailing newline. */
	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	pd_config_parse(&cfg, "idle_minutes = 7", warn_collect, &w, &rep);
	check_int(cfg.idle_minutes, 7, "config: the last line needs no newline");

	/* Garbage: every kind, each reported, each leaving its default. */
	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "idle_minutes = soon\n", warn_collect, &w, &rep), 1,
		  "config: a word where a number belongs is an error");
	check_int(cfg.idle_minutes, 10, "config: and the default is kept");
	check_int(w.count, 1, "config: and it is reported, not swallowed");

	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "idle_minutes = -1\n", warn_collect, &w, &rep), 1,
		  "config: a negative idle_minutes is out of range");
	check_int(cfg.idle_minutes, 10, "config: default kept");

	/*
	 * "never", which is the word on the launcher's own rows and therefore
	 * the word the file it writes is allowed to use. The same setting as 0,
	 * and 0 still works, because that is what power.conf has meant since
	 * round 2b.
	 */
	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg,
				  "idle_minutes = never\n"
				  "power_off_minutes = never\n",
				  warn_collect, &w, &rep),
		  0, "never: the word is a value, not an error");
	check_int(cfg.idle_minutes, 0, "never: and it means the timer is off");
	check_int(cfg.power_off_minutes, 0, "never: for both of them");
	check_int(rep.keys_set, 2, "never: counted as settings that were applied");

	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "power_off_minutes = 90\n", warn_collect,
				  &w, &rep),
		  0, "config: power_off_minutes takes a number as well");
	check_int(cfg.power_off_minutes, 90, "config: and the number is read");

	/* Only the two timers take it. Nothing else has an off, so the word
	 * would be a value that means nothing. */
	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "poll_seconds = never\n", warn_collect, &w, &rep),
		  1, "never: no other setting takes the word");
	check_int(cfg.poll_seconds, 5, "never: and that one keeps its default");

	/* The dump writes the word back, because it is what "pm status" shows a
	 * person and what pm's own parser is compared against. */
	{
		char dumped[1024];

		pd_config_defaults(&cfg);
		cfg.idle_minutes = 0;
		cfg.power_off_minutes = 0;
		check_int(pd_config_dump(&cfg, dumped, sizeof(dumped)) > 0, 1,
			  "never: the dump fits");
		check_int(strstr(dumped, "idle_minutes=never\n") != NULL, 1,
			  "never: and writes the word back for the sleep timer");
		check_int(strstr(dumped, "power_off_minutes=never\n") != NULL, 1,
			  "never: and for the power-off timer");

		pd_config_defaults(&cfg);
		pd_config_dump(&cfg, dumped, sizeof(dumped));
		check_int(strstr(dumped, "idle_minutes=10\n") != NULL, 1,
			  "config: a live timer dumps its number");
		check_int(strstr(dumped, "power_off_minutes=60\n") != NULL, 1,
			  "config: both of them");
	}

	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "low_battery_warn_percent = 200\n",
				  warn_collect, &w, &rep),
		  1, "config: 200 percent is not a percentage");
	check_int(cfg.low_battery_warn_percent, 5, "config: default kept");

	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "suspend_on_power = maybe\n", warn_collect, &w, &rep),
		  1, "config: a boolean wants yes or no");
	check_int(cfg.suspend_on_power, 1, "config: default kept");

	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "wifi_on_suspend = sideways\n", warn_collect, &w, &rep),
		  1, "config: wifi_on_suspend wants down or keep");
	check_int(cfg.wifi_on_suspend, PD_WIFI_DOWN, "config: default kept");

	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "idle_minutes 30\n", warn_collect, &w, &rep), 1,
		  "config: a line with no equals sign is an error");

	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, "sleep_after = 30\n", warn_collect, &w, &rep), 1,
		  "config: an unknown setting is reported rather than ignored quietly");

	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg, " = 30\n", warn_collect, &w, &rep), 1,
		  "config: an empty key is an error");

	/* One bad line does not take the good ones with it. */
	pd_config_defaults(&cfg);
	memset(&w, 0, sizeof(w));
	check_int(pd_config_parse(&cfg,
				  "idle_minutes = 20\n"
				  "nonsense\n"
				  "poll_seconds = 16\n",
				  warn_collect, &w, &rep),
		  1, "config: one bad line among good ones is one error");
	check_int(cfg.idle_minutes, 20, "config: the line before it still applied");
	check_int(cfg.poll_seconds, 16, "config: and so did the line after it");

	/* An overlong line, which is the only thing that cannot be a setting. */
	{
		char big[900];

		memset(big, 'x', sizeof(big) - 1);
		big[sizeof(big) - 1] = '\0';
		pd_config_defaults(&cfg);
		memset(&w, 0, sizeof(w));
		check_int(pd_config_parse(&cfg, big, warn_collect, &w, &rep), 1,
			  "config: a line too long to be a setting is an error");
	}

	/* Boolean synonyms, because people write what they think of first. */
	{
		const char *const yeses[] = { "yes", "true", "on", "1" };
		const char *const noes[] = { "no", "false", "off", "0" };
		size_t i;

		for (i = 0; i < sizeof(yeses) / sizeof(yeses[0]); i++) {
			char text[64];

			snprintf(text, sizeof(text), "suspend_on_power = %s\n", yeses[i]);
			pd_config_defaults(&cfg);
			pd_config_parse(&cfg, text, NULL, NULL, &rep);
			check_int(cfg.suspend_on_power, 1, "config: \"%s\" means yes",
				  yeses[i]);
		}
		for (i = 0; i < sizeof(noes) / sizeof(noes[0]); i++) {
			char text[64];

			snprintf(text, sizeof(text), "ssh_inhibits = %s\n", noes[i]);
			pd_config_defaults(&cfg);
			pd_config_parse(&cfg, text, NULL, NULL, &rep);
			check_int(cfg.ssh_inhibits, 0, "config: \"%s\" means no", noes[i]);
		}
	}
}

/* ------------------------------------------------------------------------ */
/* The reading half, against a fake sysfs tree                              */
/* ------------------------------------------------------------------------ */

static char tmproot[256];

static void mkpath(const char *rel)
{
	char full[512];

	snprintf(full, sizeof(full), "%s%s", tmproot, rel);
	if (mkdir(full, 0755) != 0 && errno != EEXIST) {
		fprintf(stderr, "test_core: cannot create %s: %s\n", full,
			strerror(errno));
		exit(1);
	}
}

static void writef(const char *rel, const char *content)
{
	char full[512];
	FILE *f;

	snprintf(full, sizeof(full), "%s%s", tmproot, rel);
	f = fopen(full, "w");
	if (f == NULL) {
		fprintf(stderr, "test_core: cannot write %s: %s\n", full, strerror(errno));
		exit(1);
	}
	fputs(content, f);
	fclose(f);
}

static void rmf(const char *rel)
{
	char full[512];

	snprintf(full, sizeof(full), "%s%s", tmproot, rel);
	unlink(full);
}

static void new_tmproot(void)
{
	snprintf(tmproot, sizeof(tmproot), "/tmp/libra2-powerd-test-XXXXXX");
	if (mkdtemp(tmproot) == NULL) {
		fprintf(stderr, "test_core: mkdtemp failed: %s\n", strerror(errno));
		exit(1);
	}
}

/* The tree came from mkdtemp, so the path is ours and nobody else's. */
static void remove_tmproot(void)
{
	char cmd[512];

	snprintf(cmd, sizeof(cmd), "rm -rf '%s'", tmproot);
	if (system(cmd) != 0)
		fprintf(stderr, "test_core: could not clean up %s\n", tmproot);
}

/*
 * The STOCK 4.1.15 kernel's shape: ac, battery and usb, each with a type
 * attribute, and the pack carrying a capacity. Every power_supply driver
 * publishes type, so this is what the device this daemon was written against
 * actually looked like.
 */
static void build_fake_tree(void)
{
	new_tmproot();

	mkpath("/sys");
	mkpath("/sys/class");
	mkpath("/sys/class/power_supply");
	mkpath("/sys/class/power_supply/battery");
	mkpath("/sys/class/power_supply/ac");
	mkpath("/sys/class/power_supply/usb");
	mkpath("/proc");
	mkpath("/proc/net");
	mkpath("/run");

	writef("/sys/class/power_supply/battery/type", "Battery\n");
	writef("/sys/class/power_supply/battery/capacity", "87\n");
	writef("/sys/class/power_supply/battery/status", "Discharging\n");
	writef("/sys/class/power_supply/battery/current_now", "-215000\n");
	writef("/sys/class/power_supply/battery/voltage_now", "4121000\n");
	writef("/sys/class/power_supply/ac/type", "Mains\n");
	writef("/sys/class/power_supply/ac/online", "0\n");
	writef("/sys/class/power_supply/usb/type", "USB\n");
	writef("/sys/class/power_supply/usb/online", "1\n");
	writef("/proc/net/tcp",
	       "  sl  local_address rem_address   st\n"
	       "   0: 00000000:0016 00000000:0000 0A 0\n"
	       "   1: 0202A8C0:0016 0102A8C0:B3C2 01 0\n"
	       "   2: 0202A8C0:0016 0102A8C0:B3C9 01 0\n");
	writef("/proc/net/tcp6",
	       "  sl  local_address                         remote_address                        st\n");
}

/*
 * ROUND 14Q: the lock one sleep holds, read and never written.
 *
 * The parser first, because it is pure text and every shape of it can be held
 * here without a file anywhere; then the reading, against a tree with a /proc
 * of its own, which is how "is that pid still there" is asked without a fork
 * and without a signal.
 */
static void test_pm_lock(void)
{
	struct pd_paths paths;

	/* The line pm writes: the pid, the depth, and the monotonic instant
	 * the sleep started at. Only the first field is read here. */
	check_int(pd_pm_lock_pid("1234 deep [   281.091]\n"), 1234,
		  "lock: the pid is the first field of pm's own line");
	check_int(pd_pm_lock_pid("1234\n"), 1234, "lock: a pid and a newline is a pid");
	check_int(pd_pm_lock_pid("1234"), 1234, "lock: and so is a pid with nothing after it");
	check_int(pd_pm_lock_pid("  1234 deep"), 1234, "lock: leading spaces are skipped");
	check_int(pd_pm_lock_pid("1234\tstandby"), 1234, "lock: a tab ends a pid too");
	check_int(pd_pm_lock_pid("1234 standby [   100.000]\nrubbish\n"), 1234,
		  "lock: only the first line is read");

	/* Every one of these is somebody else's file rather than pm's, and
	 * they all answer the same way: nobody is holding a sleep. */
	check_int(pd_pm_lock_pid("1234x deep"), -1, "lock: a pid with a letter on it is not a pid");
	check_int(pd_pm_lock_pid(""), -1, "lock: an empty file holds no pid");
	check_int(pd_pm_lock_pid("\n"), -1, "lock: nor does a blank line");
	check_int(pd_pm_lock_pid("deep 1234"), -1, "lock: the fields are not searched for one");
	check_int(pd_pm_lock_pid("0 deep"), -1, "lock: pid 0 is not a process");
	check_int(pd_pm_lock_pid("-1 deep"), -1, "lock: and neither is a negative one");
	check_int(pd_pm_lock_pid("99999999999999 deep"), -1,
		  "lock: a number too big for a pid is refused rather than wrapped");
	check_int(pd_pm_lock_pid("2147483647 deep"), INT_MAX, "lock: maximum pid parses without overflow");
	check_int(pd_pm_lock_pid("2147483648 deep"), -1, "lock: first overflowing pid is refused");
	check_int(pd_pm_lock_pid(NULL), -1, "lock: no text at all is no pid");

	build_fake_tree();
	pd_paths_defaults(&paths);
	paths.root = tmproot;
	paths.pm_lock_file = "/run/libra2-pm.lock";

	check_int(pd_pm_lock_holder(&paths), 0,
		  "lock: no lock file means nobody is sleeping the device");

	/* A live holder: a pid with a directory in this tree's own /proc,
	 * which is the same question S45's pid_alive and pm's find_launcher
	 * ask of the real one. */
	mkpath("/proc/4242");
	writef("/run/libra2-pm.lock", "4242 deep [   281.091]\n");
	check_int(pd_pm_lock_holder(&paths), 4242,
		  "lock: a lock whose pid is running is held, and the pid is the answer");

	/* A pid with nothing behind it is a lock a killed pm left. pm takes
	 * such a lock over and says so; here it simply is not a sleep. */
	writef("/run/libra2-pm.lock", "4343 deep [   281.091]\n");
	check_int(pd_pm_lock_holder(&paths), 0,
		  "lock: a pid with no process behind it holds nothing");

	writef("/run/libra2-pm.lock", "banana\n");
	check_int(pd_pm_lock_holder(&paths), 0,
		  "lock: a file that is not pm's does not hold the device awake");

	writef("/run/libra2-pm.lock", "");
	check_int(pd_pm_lock_holder(&paths), 0, "lock: nor does an empty one");

	/* Off is a setting, for a daemon run by hand against a pm that takes
	 * no lock. */
	writef("/run/libra2-pm.lock", "4242 deep [   281.091]\n");
	paths.pm_lock_file = "";
	check_int(pd_pm_lock_holder(&paths), 0, "lock: an empty path turns the check off");
	paths.pm_lock_file = NULL;
	check_int(pd_pm_lock_holder(&paths), 0, "lock: and so does no path at all");
	paths.pm_lock_file = "/run/libra2-pm.lock";
	check_int(pd_pm_lock_holder(&paths), 4242,
		  "lock: and with the path back it is held again");

	/* No /proc to ask means no answer, and no answer is not a held lock:
	 * the daemon goes on sleeping the device the way it did before this
	 * round, which is the safe direction of the two. */
	paths.proc_dir = "";
	check_int(pd_pm_lock_holder(&paths), 0,
		  "lock: with no /proc to ask, nothing reads as held");
	paths.proc_dir = "/proc";

	remove_tmproot();
}

static void test_supply_cache(void)
{
    struct pd_paths paths;
    struct pd_config cfg;
    struct pd_env env;
    struct pd_supply_cache cache = {0};
    int i;

    build_fake_tree();
    pd_paths_defaults(&paths);
    paths.root = tmproot;
    pd_config_defaults(&cfg);
    pd_read_env_cached(&paths, &cfg, &env, &cache, 0);
    check_int(cache.scans, 1, "cache: one scan discovers all three supplies");
    writef("/sys/class/power_supply/battery/capacity", "86\n");
    writef("/sys/class/power_supply/usb/online", "0\n");
    for (i = 1; i < 60; i++)
        pd_read_env_cached(&paths, &cfg, &env, &cache, i * 1000);
    check_int(cache.scans, 1, "cache: idle reads do not enumerate supplies again");
    check_int(env.battery_capacity, 86, "cache: capacity is fresh, not cached");
    check_int(env.usb_online, 0, "cache: cable removal is visible immediately");

    mkpath("/sys/class/power_supply/aaa_pack");
    writef("/sys/class/power_supply/aaa_pack/type", "Battery\n");
    writef("/sys/class/power_supply/aaa_pack/capacity", "42\n");
    pd_read_env_cached(&paths, &cfg, &env, &cache, 60000);
    check_int(cache.scans, 2, "cache: periodic discovery admits late supplies");
    check_str(env.battery_node, "aaa_pack", "cache: the sorted typed node still wins");
    check_int(env.battery_capacity, 42, "cache: reads the newly discovered pack");
    writef("/sys/class/power_supply/aaa_pack/type", "gone\n");
    pd_read_env_cached(&paths, &cfg, &env, &cache, 61000);
    check_int(cache.scans, 3, "cache: a disappeared typed supply invalidates immediately");
    check_str(env.battery_node, "battery", "cache: returns to the remaining pack");
    pd_read_env_cached(&paths, &cfg, &env, &cache, 1000);
    check_int(cache.scans, 4, "cache: a backwards clock cannot freeze discovery");
    remove_tmproot();
}

static void test_read_env(void)
{
	struct pd_paths paths;
	struct pd_config cfg;
	struct pd_env env;

	build_fake_tree();
	pd_paths_defaults(&paths);
	paths.root = tmproot;
	pd_config_defaults(&cfg);

	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_capacity, 87, "sysfs: capacity is read");
	check_int(env.battery_capacity_present, 1, "sysfs: and the capacity file is there");
	/* The stock node happens to be called "battery", but it is found by
	 * its type all the same, which is what makes the same code read the
	 * mainline node below. */
	check_int(env.battery_source, PD_SUPPLY_SRC_TYPE,
		  "sysfs: the pack is found by type, not by name");
	check_str(env.battery_node, "battery", "sysfs: and the node it found is named");
	check_int(env.battery_status, PD_BATT_DISCHARGING, "sysfs: status is read");
	check_int(env.battery_current_now, -215000, "sysfs: current_now, sign and all");
	check_int(env.battery_voltage_now, 4121000, "sysfs: voltage_now");
	check_int(env.ac_online, 0, "sysfs: ac is not online");
	check_int(env.usb_online, 1, "sysfs: usb is");
	/* The stock nodes happen to be called ac and usb, and they are found by
	 * their types all the same, which is what makes the same code read the
	 * mainline mains node below. */
	check_int(env.ac_source, PD_SUPPLY_SRC_TYPE,
		  "sysfs: the mains node is found by type, not by name");
	check_str(env.ac_node, "ac", "sysfs: and it is named");
	check_int(env.usb_source, PD_SUPPLY_SRC_TYPE, "sysfs: the USB node too");
	check_str(env.usb_node, "usb", "sysfs: and it is named as well");
	check_int(pd_on_external_power(&env), 1,
		  "sysfs: a cable in the USB port is external power");
	check_int(env.ssh_sessions, 2, "sysfs: two established ssh sessions, the LISTEN skipped");
	check_int(env.inhibit_file_present, 0, "sysfs: no hook file");

	writef("/run/libra2-nosuspend", "");
	paths.inhibit_file = "/run/libra2-nosuspend";
	pd_read_env(&paths, &cfg, &env);
	check_int(env.inhibit_file_present, 1, "sysfs: the hook file is seen when it exists");
	rmf("/run/libra2-nosuspend");

	cfg.ssh_inhibits = 0;
	pd_read_env(&paths, &cfg, &env);
	check_int(env.ssh_sessions, 0,
		  "sysfs: with ssh_inhibits off, /proc/net/tcp is not even read");
	pd_config_defaults(&cfg);

	/* An attribute that is not there is unknown, not zero. A battery
	 * reading 0% and a battery that has not registered are very different
	 * things and only one of them should power the device off. */
	rmf("/sys/class/power_supply/battery/capacity");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_capacity, PD_UNKNOWN,
		  "sysfs: a missing capacity is unknown, not 0%%");
	check_int(env.battery_capacity_present, 0,
		  "sysfs: and the daemon knows the file itself is absent");
	writef("/sys/class/power_supply/battery/capacity", "87\n");

	/* Garbage in an attribute is unknown too. A file that is there and
	 * does not parse is a different fault from a file that is not there,
	 * and the daemon says so in different words. */
	writef("/sys/class/power_supply/battery/capacity", "banana\n");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_capacity, PD_UNKNOWN, "sysfs: an unparseable capacity is unknown");
	check_int(env.battery_capacity_present, 1,
		  "sysfs: but the file was there, which is not the same fault");
	writef("/sys/class/power_supply/battery/capacity", "87\n");

	/* A whole power supply directory missing, which is what a kernel
	 * without the driver looks like. */
	paths.power_supply_dir = "/sys/class/nothing_here";
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_capacity, PD_UNKNOWN, "sysfs: no power supply class at all");
	check_int(env.ac_online, PD_UNKNOWN,
		  "sysfs: and nothing reads as online - unknown, not off the cable");
	check_int(env.usb_online, PD_UNKNOWN, "sysfs: the USB side too");
	check_int(pd_on_external_power(&env), 0,
		  "sysfs: so the device is not held awake by a supply nobody can see");
	check_int(env.battery_source, PD_SUPPLY_SRC_NAME,
		  "sysfs: with no class directory there is no type to find, so the name is all there is");
	paths.power_supply_dir = "/sys/class/power_supply";

	/* A file bigger than the caller expected is an error, not a truncated
	 * value that would parse into something plausible. */
	{
		char buf[8];
		long n;

		writef("/sys/class/power_supply/battery/uevent",
		       "POWER_SUPPLY_NAME=battery\nPOWER_SUPPLY_CAPACITY=87\n");
		errno = 0;
		n = pd_read_file(tmproot, "/sys/class/power_supply/battery/uevent",
				 buf, sizeof(buf));
		check_int(n, -1, "sysfs: a file too big for the buffer is refused");
		check_int(errno, EFBIG, "sysfs: with EFBIG, so the caller knows why");
	}

	{
		char buf[64];

		check_int(pd_read_file(tmproot, "/sys/class/power_supply/nope", buf,
				       sizeof(buf)),
			  -1, "sysfs: a missing file is an error, not an empty string");
	}

	remove_tmproot();
}


/*
 * ROUND 97: the reader's hook, marked, lets a transparent idle go ahead.
 *
 * Justin, 23 September 2026: transparent sleep in books. The reader holds the
 * nosuspend hook for its whole time in front, to own its sleep and the power
 * key, and until this round every hook held the idle off too, so a device on
 * a book page never slept behind the screen at all. A hook whose first line is
 * "<pid> transparent-idle" with the pid running still holds the timers and the
 * key; only the transparent idle stops counting it. Every other hook, from
 * anybody, still holds everything.
 */
static void test_transparent_hook(void)
{
	struct pd_paths paths;
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;
	char text[64];
	int marked = -1;

	new_tmproot();
	mkpath("/run");
	pd_paths_defaults(&paths);
	paths.root = tmproot;

	/* The file, as the reader writes it: this process stands in for it,
	 * because pd_hook_read asks the real /proc whether the pid runs. */
	snprintf(text, sizeof(text), "%ld transparent-idle\n", (long)getpid());
	writef("/run/libra2-nosuspend", text);
	check_int(pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked), 1,
		  "transparent hook: a live reader's marked hook is held");
	check_int(marked, 1, "transparent hook: and marked");
	check_int(pd_hook_held(tmproot, "/run/libra2-nosuspend"), 1,
		  "transparent hook: pd_hook_held answers exactly as before");
	pd_config_defaults(&cfg);
	pd_read_env(&paths, &cfg, &env);
	check_int(env.inhibit_file_present, 1,
		  "transparent hook: the environment still has the hook held");
	check_int(env.inhibit_file_transparent, 1,
		  "transparent hook: and knows it allows a transparent idle");

	/* A carriage return and doubled spaces are still the word. */
	snprintf(text, sizeof(text), "%ld  transparent-idle\r\n", (long)getpid());
	writef("/run/libra2-nosuspend", text);
	pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked);
	check_int(marked, 1, "transparent hook: a CRLF and two spaces are the same mark");

	/* Everything else is an ordinary hold. */
	snprintf(text, sizeof(text), "%ld\n", (long)getpid());
	writef("/run/libra2-nosuspend", text);
	check_int(pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked), 1,
		  "transparent hook: a plain pid is held");
	check_int(marked, 0, "transparent hook: and is not marked");
	writef("/run/libra2-nosuspend", "transparent-idle\n");
	check_int(pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked), 1,
		  "transparent hook: the word with no pid is held, by convention");
	check_int(marked, 0, "transparent hook: and nobody owns it, so it is not marked");
	writef("/run/libra2-nosuspend", "");
	check_int(pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked), 1,
		  "transparent hook: an empty file, pm inhibit's and the installer's, is held");
	check_int(marked, 0, "transparent hook: and is not marked");
	snprintf(text, sizeof(text), "%ld transparent-idle please\n", (long)getpid());
	writef("/run/libra2-nosuspend", text);
	pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked);
	check_int(marked, 0, "transparent hook: the word and more is not the word");
	snprintf(text, sizeof(text), "%ldtransparent-idle\n", (long)getpid());
	writef("/run/libra2-nosuspend", text);
	pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked);
	check_int(marked, 0, "transparent hook: the word run into the pid is not the mark");
	writef("/run/libra2-nosuspend", "4194305 transparent-idle\n");
	check_int(pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked), 0,
		  "transparent hook: a dead holder's marked file is no hold at all");
	check_int(marked, 0, "transparent hook: and no mark either");
	rmf("/run/libra2-nosuspend");
	check_int(pd_hook_read(tmproot, "/run/libra2-nosuspend", &marked), 0,
		  "transparent hook: no file, no hold");
	check_int(marked, 0, "transparent hook: and no mark");
	check_int(pd_hook_read(tmproot, "/run/libra2-nosuspend", NULL), 0,
		  "transparent hook: the mark is optional to ask for");
	remove_tmproot();

	/* ---- what holds a transparent idle off ---- */
	pd_config_defaults(&cfg);
	pd_env_init(&env);
	env.ac_online = 0;
	env.usb_online = 0;
	env.inhibit_file_present = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 1000, &d);
	check_str(pd_core_transparent_hold(&c, &env, &d), "the nosuspend hook file",
		  "transparent hold: an unmarked hook holds the idle off");
	env.inhibit_file_transparent = 1;
	check_int(pd_core_transparent_hold(&c, &env, &d) == NULL, 1,
		  "transparent hold: a marked one does not; the work lock decides");

	/* A sleep timer that falls due is still held by the marked hook,
	 * because the reader runs its own sleep; and the idle still goes. */
	pd_decide(&c, &env, (long long)cfg.idle_minutes * 60000 + 1000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "transparent hold: the marked hook still holds the sleep timer");
	check_str(d.inhibited_by, "the nosuspend hook file",
		  "transparent hold: and says which hold it is");
	check_int(pd_core_transparent_hold(&c, &env, &d) == NULL, 1,
		  "transparent hold: a timer held by the marked hook alone does not hold the idle");

	/* The power key too: the reader owns it while it holds the hook. */
	pd_core_init(&c, &cfg, 0);
	press(&c, 1000);
	release(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "transparent hold: the marked hook still holds the power key off");
	check_str(d.inhibited_by, "the nosuspend hook file",
		  "transparent hold: for the reader to act on");

	/* But whatever else would have held that timer still holds the idle. */
	env.ssh_sessions = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, (long long)cfg.idle_minutes * 60000 + 1000, &d);
	check_str(d.inhibited_by, "the nosuspend hook file",
		  "transparent hold: with ssh too, the hook is still named first");
	check_str(pd_core_transparent_hold(&c, &env, &d), "an ssh session",
		  "transparent hold: and the ssh session under it holds the idle");
	env.ssh_sessions = 0;
	env.card_shared = 1;
	pd_decide(&c, &env, (long long)cfg.idle_minutes * 60000 + 2000, &d);
	check_str(pd_core_transparent_hold(&c, &env, &d),
		  "the card being a drive on a computer",
		  "transparent hold: so does a card lent to a computer");

	/* With no hook, the hold is whatever the decision said, as before. */
	pd_env_init(&env);
	env.ac_online = 0;
	env.usb_online = 0;
	env.ssh_sessions = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, (long long)cfg.idle_minutes * 60000 + 1000, &d);
	check_str(pd_core_transparent_hold(&c, &env, &d), "an ssh session",
		  "transparent hold: without a hook the decision's hold stands");
	env.ssh_sessions = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 1000, &d);
	check_int(pd_core_transparent_hold(&c, &env, &d) == NULL, 1,
		  "transparent hold: nothing held is nothing held");
}

/*
 * ROUND 97: a turn of the device ends a transparent idle, and the kernel is
 * asked which interrupt did it, by name. The table is the shape the dev unit's
 * /proc/interrupts has: the PMIC's line, the touch line and the KX122's.
 */
static void test_turn_wake(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	new_tmproot();
	mkpath("/sys");
	mkpath("/sys/power");
	mkpath("/proc");
	writef("/proc/interrupts",
	       "           CPU0       \n"
	       " 24:      41732       GPC  24 Level     mxs-dma\n"
	       "122:          3  gpio-mxc  27 Level     0-001e-kx022a\n"
	       "148:          9  gpio-mxc  19 Level     bd71828_irq\n"
	       "152:        210  gpio-mxc  24 Level     1-0010\n"
	       "160:          1  gpio-mxc   4 Edge      shared-a, 0-001e-kx022a\n"
	       "IPI0:          0  CPU wakeup interrupts\n"
	       "Err:          0\n");
	writef("/sys/power/pm_wakeup_irq", "122\n");
	check_int(pd_wake_irq_named(tmproot, "/sys/power/pm_wakeup_irq",
				    "/proc/interrupts", "0-001e-kx022a"), 1,
		  "turn wake: the KX122's line ended the sleep");
	writef("/sys/power/pm_wakeup_irq", "152\n");
	check_int(pd_wake_irq_named(tmproot, "/sys/power/pm_wakeup_irq",
				    "/proc/interrupts", "0-001e-kx022a"), 0,
		  "turn wake: a tap did not");
	writef("/sys/power/pm_wakeup_irq", "148\n");
	check_int(pd_wake_irq_named(tmproot, "/sys/power/pm_wakeup_irq",
				    "/proc/interrupts", "0-001e-kx022a"), 0,
		  "turn wake: nor did the PMIC's line");
	writef("/sys/power/pm_wakeup_irq", "160\n");
	check_int(pd_wake_irq_named(tmproot, "/sys/power/pm_wakeup_irq",
				    "/proc/interrupts", "0-001e-kx022a"), 1,
		  "turn wake: a shared line names each of its actions");
	writef("/sys/power/pm_wakeup_irq", "12\n");
	check_int(pd_wake_irq_named(tmproot, "/sys/power/pm_wakeup_irq",
				    "/proc/interrupts", "0-001e-kx022a"), -1,
		  "turn wake: a number the table does not list is no answer");
	writef("/sys/power/pm_wakeup_irq", "122 or so\n");
	check_int(pd_wake_irq_named(tmproot, "/sys/power/pm_wakeup_irq",
				    "/proc/interrupts", "0-001e-kx022a"), -1,
		  "turn wake: nor is anything that is not a number");
	rmf("/sys/power/pm_wakeup_irq");
	check_int(pd_wake_irq_named(tmproot, "/sys/power/pm_wakeup_irq",
				    "/proc/interrupts", "0-001e-kx022a"), -1,
		  "turn wake: no file is no answer, never a yes");
	check_int(pd_wake_irq_named(tmproot, "", "/proc/interrupts",
				    "0-001e-kx022a"), -1,
		  "turn wake: nor is a path nobody configured");
	remove_tmproot();

	/* The turn restarts the idle clock, as a tap does. */
	pd_config_defaults(&cfg);
	pd_env_init(&env);
	env.ac_online = 0;
	env.usb_online = 0;
	pd_core_init(&c, &cfg, 1000);
	pd_core_baseline_clocks(&c, 0);
	check_int(pd_core_notice_transparent_resume(&c, 60000), 60000,
		  "turn wake: the sleep is measured");
	pd_decide(&c, &env, 1100, &d);
	check_int(d.idle_seconds, 60, "turn wake: and it is idle time until the turn is noticed");
	pd_core_notice_turned(&c, 1100);
	pd_decide(&c, &env, 1100, &d);
	check_int(d.idle_seconds, 0, "turn wake: the turn starts the idle clock again");
	check_int(c.turn_wakes, 1, "turn wake: and is counted");
	check_int(c.activity_notices, 0,
		  "turn wake: without passing for a program's activity notice");
}

/*
 * The MAINLINE kernel's shape, MEASURED on the dev unit 2026-09-02:
 * /sys/class/power_supply holds bd71828_ac (type Mains) and bd71828_bat
 * (type Battery) and nothing else. There is no node called "battery", no
 * node called "ac" and no node called "usb", and the pack has no capacity
 * file until mainline patch 0023 adds one.
 *
 * This is the tree that read as PD_UNKNOWN on every poll before round 8f,
 * with nothing anywhere saying why (DEVIATIONS 296).
 */
static void build_mainline_tree(void)
{
	new_tmproot();

	mkpath("/sys");
	mkpath("/sys/class");
	mkpath("/sys/class/power_supply");
	mkpath("/sys/class/power_supply/bd71828_ac");
	mkpath("/sys/class/power_supply/bd71828_bat");
	mkpath("/proc");
	mkpath("/proc/net");
	mkpath("/run");

	writef("/sys/class/power_supply/bd71828_ac/type", "Mains\n");
	writef("/sys/class/power_supply/bd71828_ac/online", "1\n");
	writef("/sys/class/power_supply/bd71828_ac/voltage_now", "5000000\n");
	writef("/sys/class/power_supply/bd71828_bat/type", "Battery\n");
	writef("/sys/class/power_supply/bd71828_bat/status", "Full\n");
	writef("/sys/class/power_supply/bd71828_bat/present", "1\n");
	writef("/sys/class/power_supply/bd71828_bat/current_now", "333\n");
	writef("/sys/class/power_supply/bd71828_bat/voltage_now", "4188000\n");
	writef("/sys/class/power_supply/bd71828_bat/temp", "323\n");
}

static void test_find_battery_mainline(void)
{
	struct pd_paths paths;
	struct pd_config cfg;
	struct pd_env env;
	char node[PD_SUPPLY_NAME_MAX];

	build_mainline_tree();
	pd_paths_defaults(&paths);
	paths.root = tmproot;
	pd_config_defaults(&cfg);

	check_int(pd_find_battery(&paths, node, sizeof(node)), PD_SUPPLY_SRC_TYPE,
		  "mainline: the pack is found by its type");
	check_str(node, "bd71828_bat", "mainline: and it is the node the kernel really has");

	pd_read_env(&paths, &cfg, &env);
	check_str(env.battery_node, "bd71828_bat", "mainline: the readings come from that node");
	check_int(env.battery_status, PD_BATT_FULL, "mainline: status is read");
	check_int(env.battery_voltage_now, 4188000, "mainline: voltage_now is read");
	check_int(env.battery_current_now, 333, "mainline: current_now is read");

	/* No capacity file, which is this kernel before mainline patch 0023.
	 * Nothing is derived from the voltage here: a third copy of the OCV
	 * table on one device is how the dead one gets read by mistake. */
	check_int(env.battery_capacity_present, 0,
		  "mainline: there is no capacity file before patch 0023");
	check_int(env.battery_capacity, PD_UNKNOWN,
		  "mainline: so the percentage is unknown, and nothing is derived");

	/* And with patch 0023 in, the same code reads the driver's number. */
	writef("/sys/class/power_supply/bd71828_bat/capacity", "63\n");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_capacity_present, 1, "mainline: patch 0023 adds the file");
	check_int(env.battery_capacity, 63, "mainline: and the percentage is read from it");

	/* Round 85: the learned capacity patch 0045 publishes, copied and not
	 * used. Absent before the patch, a number after it, unknown when the
	 * attribute holds nonsense. */
	check_int(env.battery_charge_full, PD_UNKNOWN,
		  "mainline: no charge_full before patch 0045 reads as unknown");
	writef("/sys/class/power_supply/bd71828_bat/charge_full", "1500000\n");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_charge_full, 1500000,
		  "mainline: patch 0045's charge_full is read in uAh");
	writef("/sys/class/power_supply/bd71828_bat/charge_full", "abc\n");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_charge_full, PD_UNKNOWN,
		  "mainline: and an unparseable charge_full is unknown, not zero");

	/*
	 * And the mains node is found the same way, which is the half
	 * DEVIATIONS 301 left open. On this kernel it is called bd71828_ac,
	 * so for as long as it was looked up by the name "ac" a device on the
	 * cable read as off it.
	 */
	check_int(env.ac_source, PD_SUPPLY_SRC_TYPE,
		  "mainline: the mains node is found by its type too");
	check_str(env.ac_node, "bd71828_ac", "mainline: and it is the node the kernel has");
	check_int(env.ac_online, 1, "mainline: so a device on the cable reads as on it");
	check_int(pd_on_external_power(&env), 1, "mainline: which is external power");

	remove_tmproot();
}

/* Round 85: the one line of gauge.state, both ways. */
static void test_gauge_state(void)
{
	const char *reason = NULL;
	int uah = 0;

	check_int(pd_gauge_check(1612000), 8387999, "gauge: the check is the seven-digit complement");
	check_int(pd_gauge_check(750000), 9249999, "gauge: at the bottom of the range too");

	check_int(pd_gauge_parse("libra2-gauge 1 1612000 2026-09-15T10:00:00 8387999\n", &uah, &reason), 0,
		  "gauge: a good line parses");
	check_int(uah, 1612000, "gauge: and yields its uAh");
	check_int(pd_gauge_parse("libra2-gauge 1 1612000 2026-09-15T10:00:00 8387999\r\n", &uah, &reason), 0,
		  "gauge: a CRLF line parses too, the file is edited elsewhere");
	check_int(uah, 1612000, "gauge: with the same uAh");
	check_int(pd_gauge_parse("libra2-gauge 1 1612000 2026-09-15T10:00:00 8387999", &uah, &reason), 0,
		  "gauge: and one with no newline at all");

	check_int(pd_gauge_parse("libra2-gauge 1 1612000 2026-09-15T10:00:00 8387990\n", &uah, &reason), -1,
		  "gauge: a wrong check is refused");
	check_int(uah, PD_UNKNOWN, "gauge: and yields unknown");
	check_str(reason, "the check field does not match charge_full", "gauge: with the reason");
	check_int(pd_gauge_parse("libra2-gauge 1 1612000 2026-09-15T10:00:00\n", &uah, &reason), -1,
		  "gauge: four fields are refused");
	check_str(reason, "fewer than five fields, probably a torn write", "gauge: as a torn write");
	check_int(pd_gauge_parse("libra2-gauge 1 700000 2026-09-15T10:00:00 9299999\n", &uah, &reason), -1,
		  "gauge: 700000 is under the pack's range");
	check_int(pd_gauge_parse("libra2-gauge 1 1900001 2026-09-15T10:00:00 8099998\n", &uah, &reason), 0,
		  "gauge: 1900001 is inside the range");
	check_int(pd_gauge_parse("libra2-gauge 1 1950001 2026-09-15T10:00:00 8049998\n", &uah, &reason), -1,
		  "gauge: and 1950001 is over it");
	check_int(pd_gauge_parse("libra2-gauge 1 16", &uah, &reason), -1,
		  "gauge: a line torn mid-number is refused");
	check_int(pd_gauge_parse("", &uah, &reason), -1, "gauge: an empty string is refused");
	check_str(reason, "empty", "gauge: as empty");
	check_int(pd_gauge_parse("libra2-gauge 2 1612000 2026-09-15T10:00:00 8387999\n", &uah, &reason), -1,
		  "gauge: a version this daemon does not know is refused");
	check_int(pd_gauge_parse("something-else 1 1612000 2026-09-15T10:00:00 8387999\n", &uah, &reason), -1,
		  "gauge: and so is another program's line");
	check_int(pd_gauge_parse("libra2-gauge 1 1612000 2026-09-15T10:00:00 8387999 extra\n", &uah, &reason), -1,
		  "gauge: six fields are refused");
}

/*
 * Round 85: the power off at 2 percent is gated on the voltage. The
 * percentage is a coulomb counter's opinion; a pack at 3.9 V is not flat,
 * whatever the counter says, and switching it off would be the one fault
 * this daemon must never commit.
 */
static void test_low_battery_voltage_gate(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;
	int complaints = 0;
	int i;

	pd_config_defaults(&cfg);
	check_int(cfg.low_battery_off_max_voltage_uv, 3750000,
		  "gate: the default gate is 3.75 V");

	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);
	env.battery_status = PD_BATT_DISCHARGING;
	env.battery_capacity = 1;
	env.battery_voltage_now = 3900000;
	for (i = 0; i < 3; i++) {
		pd_decide(&c, &env, 1000 * (i + 1), &d);
		check_int(d.poweroff, 0, "gate: 1%% at 3.9 V does not power off (poll %d)", i + 1);
		complaints += d.complain_gauge;
	}
	check_int(complaints, 1, "gate: and complains exactly once across three polls");

	env.battery_capacity = 40;
	pd_decide(&c, &env, 5000, &d);
	env.battery_capacity = 1;
	pd_decide(&c, &env, 6000, &d);
	check_int(d.complain_gauge, 1, "gate: the complaint rearms with the warning, on the next descent");

	pd_core_init(&c, &cfg, 0);
	env.battery_voltage_now = 3600000;
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 1, "gate: 1%% at 3.6 V powers off");
	check_int(d.complain_gauge, 0, "gate: with nothing to complain about");

	pd_core_init(&c, &cfg, 0);
	env.battery_voltage_now = PD_UNKNOWN;
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 1, "gate: an unreadable voltage does not hold the power off");

	cfg.low_battery_off_max_voltage_uv = 0;
	pd_core_init(&c, &cfg, 0);
	env.battery_voltage_now = 3900000;
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 1, "gate: 0 disables the gate and 3.9 V powers off");
}

static void test_find_battery_fallbacks(void)
{
	struct pd_paths paths;
	struct pd_config cfg;
	struct pd_env env;
	char node[PD_SUPPLY_NAME_MAX];

	/*
	 * A class with no type attribute anywhere. Every real power_supply
	 * driver publishes one, so this is not a kernel; it is the shape of
	 * the hand-built trees the daemon test drives, and the fallback keeps
	 * them working rather than making a test tree a special case in the
	 * daemon.
	 */
	new_tmproot();
	mkpath("/sys");
	mkpath("/sys/class");
	mkpath("/sys/class/power_supply");
	mkpath("/sys/class/power_supply/battery");
	writef("/sys/class/power_supply/battery/capacity", "41\n");
	writef("/sys/class/power_supply/battery/status", "Charging\n");

	pd_paths_defaults(&paths);
	paths.root = tmproot;
	pd_config_defaults(&cfg);

	check_int(pd_find_battery(&paths, node, sizeof(node)), PD_SUPPLY_SRC_NAME,
		  "fallback: with no type anywhere, the configured name is used");
	check_str(node, "battery", "fallback: and it is the configured name");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_capacity, 41, "fallback: the reading still comes through");
	check_int(env.battery_status, PD_BATT_CHARGING, "fallback: status too");

	/* A supply that is not a battery is not the battery, whatever else is
	 * in the directory. */
	mkpath("/sys/class/power_supply/usb");
	writef("/sys/class/power_supply/usb/type", "USB\n");
	writef("/sys/class/power_supply/usb/capacity", "99\n");
	check_int(pd_find_battery(&paths, node, sizeof(node)), PD_SUPPLY_SRC_NAME,
		  "fallback: a USB supply is not a pack, so nothing was found by type");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_capacity, 41, "fallback: and its capacity is not read as the pack's");

	/* Nothing to look for and no name to fall back to. Unknown, and the
	 * daemon says so rather than reading path "/". */
	paths.battery = "";
	check_int(pd_find_battery(&paths, node, sizeof(node)), PD_SUPPLY_SRC_NONE,
		  "fallback: no type and no name is nothing at all");
	check_str(node, "", "fallback: and the node name is left empty");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.battery_source, PD_SUPPLY_SRC_NONE, "fallback: the environment says so too");
	check_int(env.battery_capacity, PD_UNKNOWN, "fallback: with no percentage");
	check_int(env.battery_status, PD_BATT_UNKNOWN, "fallback: and no status");
	remove_tmproot();

	/*
	 * Two packs. Nothing on this device has two, but readdir order is
	 * whatever the filesystem feels like and a gauge that picks a
	 * different pack on alternate boots would be worse than one that
	 * picks the wrong one every time.
	 */
	new_tmproot();
	mkpath("/sys");
	mkpath("/sys/class");
	mkpath("/sys/class/power_supply");
	mkpath("/sys/class/power_supply/bd71828_bat");
	mkpath("/sys/class/power_supply/aux_bat");
	writef("/sys/class/power_supply/bd71828_bat/type", "Battery\n");
	writef("/sys/class/power_supply/bd71828_bat/capacity", "63\n");
	writef("/sys/class/power_supply/aux_bat/type", "Battery\n");
	writef("/sys/class/power_supply/aux_bat/capacity", "12\n");

	pd_paths_defaults(&paths);
	paths.root = tmproot;
	check_int(pd_find_battery(&paths, node, sizeof(node)), PD_SUPPLY_SRC_TYPE,
		  "two packs: one of them is found by type");
	check_str(node, "aux_bat", "two packs: and it is the lowest name, the same one every time");
	remove_tmproot();

	/*
	 * A type attribute with the trailing newline sysfs really writes, and
	 * a value that merely starts with the right word. "Battery" is the
	 * whole value or it is not the pack.
	 */
	new_tmproot();
	mkpath("/sys");
	mkpath("/sys/class");
	mkpath("/sys/class/power_supply");
	mkpath("/sys/class/power_supply/odd");
	writef("/sys/class/power_supply/odd/type", "Battery pack\n");
	pd_paths_defaults(&paths);
	paths.root = tmproot;
	check_int(pd_find_battery(&paths, node, sizeof(node)), PD_SUPPLY_SRC_NAME,
		  "type: \"Battery pack\" is not \"Battery\"");
	writef("/sys/class/power_supply/odd/type", "Battery  \n");
	check_int(pd_find_battery(&paths, node, sizeof(node)), PD_SUPPLY_SRC_TYPE,
		  "type: trailing whitespace and a newline are not part of the value");
	check_str(node, "odd", "type: and that node is the one chosen");
	remove_tmproot();
}

/*
 * The cable, on all three shapes of tree.
 *
 * DEVIATIONS 301 fixed the pack and left the mains and USB nodes looked up by
 * the stock kernel's names, so on mainline - where the mains node is
 * bd71828_ac and there is no USB node at all - a charging device read as off
 * the cable and idle-suspended while it charged. These are the assertions that
 * keep the on-cable answer coming from what the kernel has rather than from
 * what an older kernel called it.
 */
static void test_on_cable(void)
{
	struct pd_paths paths;
	struct pd_config cfg;
	struct pd_env env;
	struct pd_core c;
	struct pd_decision d;
	char node[PD_SUPPLY_NAME_MAX];

	/* ---- the mainline shape ---- */
	build_mainline_tree();
	pd_paths_defaults(&paths);
	paths.root = tmproot;
	pd_config_defaults(&cfg);

	check_int(pd_find_supply(&paths, "Mains", paths.ac, node, sizeof(node)),
		  PD_SUPPLY_SRC_TYPE, "cable: the mains node is found by type Mains");
	check_str(node, "bd71828_ac", "cable: and it is the node this kernel really has");
	check_int(pd_supply_online(&paths, node), 1, "cable: which reads online");

	check_int(pd_find_supply(&paths, "USB", paths.usb, node, sizeof(node)),
		  PD_SUPPLY_SRC_NAME,
		  "cable: no node reports type USB, so the configured name is all there is");
	check_str(node, "usb", "cable: and that name is the stock kernel's");
	check_int(pd_supply_online(&paths, node), PD_UNKNOWN,
		  "cable: which is not there, so USB is unknown and not disconnected");

	pd_read_env(&paths, &cfg, &env);
	check_int(env.ac_online, 1, "cable: the environment says mains is on");
	check_int(env.usb_online, PD_UNKNOWN, "cable: and that USB is unknown");
	check_int(env.usb_source, PD_SUPPLY_SRC_NAME,
		  "cable: by way of the fallback name, which is recorded");
	check_int(pd_on_external_power(&env), 1,
		  "cable: on mainline the mains node alone decides, and it says yes");

	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "cable: a charging mainline device sleeps on the timer, as stock does");
	check_str(d.inhibited_by, NULL, "cable: with nothing holding it off");

	/* And the other half of the charger rule: it does not switch off. */
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 3600000, &d);
	check_int(d.poweroff, 0,
		  "cable: but a charging device never reaches the power off");
	check_str(d.inhibited_by, "external power", "cable: and the log says why");
	check_int(d.inhibited_poweroff, 1,
		  "cable: and says it was the power off that was held, not a sleep");

	/* suspend_on_power is the sleep half only, so turning it off leaves the
	 * cable holding both. */
	cfg.suspend_on_power = 0;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "cable: with suspend_on_power = no it does not sleep either");
	pd_config_defaults(&cfg);

	/* Off the cable, on the same tree: the answer has to move. A reading
	 * that says "on power" whatever the kernel reports would pass every
	 * assertion above and still be broken. */
	writef("/sys/class/power_supply/bd71828_ac/online", "0\n");
	pd_read_env(&paths, &cfg, &env);
	check_int(env.ac_online, 0, "cable: unplugged, mains reads off");
	check_int(pd_on_external_power(&env), 0, "cable: and that is not external power");
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "cable: so the idle suspend goes ahead");
	remove_tmproot();

	/* ---- the stock shape ---- */
	build_fake_tree();
	pd_paths_defaults(&paths);
	paths.root = tmproot;
	pd_config_defaults(&cfg);
	/* That tree's /proc/net/tcp carries two established ssh sessions, and
	 * ssh is reported ahead of power, so the cable would never get to be
	 * the reason. The ssh inhibit has its own tests in test_inhibits. */
	cfg.ssh_inhibits = 0;

	pd_read_env(&paths, &cfg, &env);
	check_int(env.ac_online, 0, "stock: the mains node reads off");
	check_int(env.usb_online, 1, "stock: and the USB node reads on");
	check_int(pd_on_external_power(&env), 1, "stock: which is external power");
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "stock: a device on the USB cable still sleeps on the timer");
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 3600000, &d);
	check_str(d.inhibited_by, "external power",
		  "stock: and the USB cable holds the power off, the same as mains");

	/* Both off, which is the case the stock kernel spends its life in. */
	writef("/sys/class/power_supply/usb/online", "0\n");
	pd_read_env(&paths, &cfg, &env);
	check_int(pd_on_external_power(&env), 0, "stock: both off is off the cable");
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "stock: and the idle suspend goes ahead");

	/* Mains on, USB off: the stock kernel's charging state. */
	writef("/sys/class/power_supply/ac/online", "1\n");
	pd_read_env(&paths, &cfg, &env);
	check_int(pd_on_external_power(&env), 1, "stock: mains alone is external power too");
	remove_tmproot();

	/* ---- a tree with neither ---- */
	new_tmproot();
	mkpath("/sys");
	mkpath("/sys/class");
	mkpath("/sys/class/power_supply");
	mkpath("/sys/class/power_supply/bd71828_bat");
	mkpath("/proc");
	mkpath("/proc/net");
	mkpath("/run");
	writef("/sys/class/power_supply/bd71828_bat/type", "Battery\n");
	writef("/sys/class/power_supply/bd71828_bat/capacity", "63\n");

	pd_paths_defaults(&paths);
	paths.root = tmproot;
	pd_config_defaults(&cfg);

	pd_read_env(&paths, &cfg, &env);
	check_str(env.battery_node, "bd71828_bat", "neither: the pack is still found");
	check_int(env.ac_source, PD_SUPPLY_SRC_NAME,
		  "neither: no Mains node, so the mains falls back to the name");
	check_str(env.ac_node, "ac", "neither: which is the stock kernel's");
	check_int(env.ac_online, PD_UNKNOWN,
		  "neither: and there is no such directory, so mains is unknown");
	check_int(env.usb_online, PD_UNKNOWN, "neither: USB is unknown as well");
	check_int(pd_on_external_power(&env), 0,
		  "neither: two unknowns are not a cable, whatever -1 does in an if");
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 600000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "neither: so the device still idle suspends rather than staying awake for ever");

	/* And with no name to fall back to either, which is a daemon started
	 * with -a "" -u "". Nothing to read, and it says so rather than
	 * reading the class directory itself. */
	paths.ac = "";
	paths.usb = "";
	pd_read_env(&paths, &cfg, &env);
	check_int(env.ac_source, PD_SUPPLY_SRC_NONE, "neither: no type and no name is nothing");
	check_str(env.ac_node, "", "neither: with an empty node name");
	check_int(env.ac_online, PD_UNKNOWN, "neither: and an unknown reading");
	remove_tmproot();

	/* ---- the rules the pack already had, now shared with the cable ---- */

	/* A whole value or nothing, the same rule "Battery pack" fails. */
	new_tmproot();
	mkpath("/sys");
	mkpath("/sys/class");
	mkpath("/sys/class/power_supply");
	mkpath("/sys/class/power_supply/nearly");
	writef("/sys/class/power_supply/nearly/type", "Mains adapter\n");
	pd_paths_defaults(&paths);
	paths.root = tmproot;
	check_int(pd_find_supply(&paths, "Mains", paths.ac, node, sizeof(node)),
		  PD_SUPPLY_SRC_NAME, "mains: \"Mains adapter\" is not \"Mains\"");
	writef("/sys/class/power_supply/nearly/type", "Mains \n");
	check_int(pd_find_supply(&paths, "Mains", paths.ac, node, sizeof(node)),
		  PD_SUPPLY_SRC_TYPE,
		  "mains: trailing whitespace and a newline are not part of the value");
	check_str(node, "nearly", "mains: and that node is the one chosen");
	remove_tmproot();

	/* Two mains nodes, and the lowest name wins, so two runs on one device
	 * agree rather than taking whatever readdir handed back first. */
	new_tmproot();
	mkpath("/sys");
	mkpath("/sys/class");
	mkpath("/sys/class/power_supply");
	mkpath("/sys/class/power_supply/bd71828_ac");
	mkpath("/sys/class/power_supply/aux_ac");
	writef("/sys/class/power_supply/bd71828_ac/type", "Mains\n");
	writef("/sys/class/power_supply/bd71828_ac/online", "1\n");
	writef("/sys/class/power_supply/aux_ac/type", "Mains\n");
	writef("/sys/class/power_supply/aux_ac/online", "0\n");
	pd_paths_defaults(&paths);
	paths.root = tmproot;
	check_int(pd_find_supply(&paths, "Mains", paths.ac, node, sizeof(node)),
		  PD_SUPPLY_SRC_TYPE, "two mains: one of them is found by type");
	check_str(node, "aux_ac",
		  "two mains: and it is the lowest name, the same one every time");
	check_int(pd_supply_online(&paths, node), 0,
		  "two mains: the reading comes from that node and not the other");
	remove_tmproot();
}

/* ------------------------------------------------------------------------ */

static int dump_config_file(const char *path)
{
	struct pd_config cfg;
	char *text = NULL;
	long size = 0;
	FILE *f;
	char buf[1024];

	pd_config_defaults(&cfg);

	f = fopen(path, "r");
	if (f != NULL) {
		if (fseek(f, 0, SEEK_END) == 0 && (size = ftell(f)) >= 0 &&
		    fseek(f, 0, SEEK_SET) == 0) {
			text = malloc((size_t)size + 1);
			if (text != NULL) {
				size_t got = fread(text, 1, (size_t)size, f);
				text[got] = '\0';
			}
		}
		fclose(f);
	}

	if (text != NULL) {
		struct pd_config_report rep;

		pd_config_parse(&cfg, text, NULL, NULL, &rep);
		free(text);
	}

	if (pd_config_dump(&cfg, buf, sizeof(buf)) < 0) {
		fprintf(stderr, "test_core: the config does not fit in the dump buffer\n");
		return 1;
	}
	fputs(buf, stdout);
	return 0;
}

/*
 * Round 14i: the alarm the daemon arms before a sleep, and what it does with
 * the wake it gets back.
 *
 * The whole of the decision half lives here, which is the point of the core
 * having no I/O in it: a scheduled power off cannot be staged on a build host
 * any more than a resume can, and every number in it is arithmetic.
 */
static void test_scheduled_poweroff(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	pd_config_defaults(&cfg);
	pd_env_init(&env);

	/* ---- the arithmetic, in seconds ---- */

	/* Nothing has happened yet, so the whole hour is left. */
	pd_core_init(&c, &cfg, 0);
	check_int(pd_core_poweroff_in_seconds(&c, &env, 0), 3600,
		  "alarm: a fresh core is a whole hour from the deadline");

	/* Ten idle minutes in, which is where the sleep timer fires, fifty are
	 * left. That is the number the acceptance run turns on. */
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), 3000,
		  "alarm: ten minutes in, fifty minutes are left");

	/* The sleep the device has already had counts, because the away clock
	 * is what the deadline is measured on. */
	pd_core_notice_slept(&c, 20LL * 60000LL);
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), 1800,
		  "alarm: twenty minutes asleep takes twenty off it");

	/* Rounded UP, so the alarm never lands before its own deadline. */
	pd_core_init(&c, &cfg, 0);
	check_int(pd_core_poweroff_in_seconds(&c, &env, 1), 3600,
		  "alarm: a millisecond in still rounds to the whole hour");
	check_int(pd_core_poweroff_in_seconds(&c, &env, 3599001), 1,
		  "alarm: and the last fraction of a second rounds up to one");

	/* Past the deadline is 0, which is not the same answer as no deadline:
	 * the caller arms nothing either way, and the power off is due. */
	check_int(pd_core_poweroff_in_seconds(&c, &env, 3600000), 0,
		  "alarm: the deadline itself is zero seconds away");
	check_int(pd_core_poweroff_in_seconds(&c, &env, 7200000), 0,
		  "alarm: and an hour past it is still zero, never negative");

	/* The timer off means there is no deadline at all. */
	cfg.power_off_minutes = 0;
	pd_core_init(&c, &cfg, 0);
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), PD_UNKNOWN,
		  "alarm: power_off_minutes = never arms nothing");
	pd_config_defaults(&cfg);

	/* ---- the cable, which is the rule the round is built on ---- */

	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), PD_UNKNOWN,
		  "alarm: nothing is armed on external power");
	check_int(c.cfg.suspend_on_power, 1,
		  "alarm: even though the device still sleeps on a cable");
	env.ac_online = 0;
	env.usb_online = 1;
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), PD_UNKNOWN,
		  "alarm: the USB supply says the same thing");

	/* An unknown supply is not a cable, for PD_UNKNOWN's usual reason: it
	 * is -1, and a device with no USB node at all must still arm. */
	pd_env_init(&env);
	check_int(env.usb_online, PD_UNKNOWN, "alarm: an unread supply is unknown");
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), 3000,
		  "alarm: and a supply nobody could read does not hold the alarm off");

	/* The other three holds answer the same way, because a deadline
	 * something is holding is a deadline nothing can act on. */
	pd_env_init(&env);
	env.card_shared = 1;
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), PD_UNKNOWN,
		  "alarm: nor while a computer has the card");
	pd_env_init(&env);
	env.ssh_sessions = 1;
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), PD_UNKNOWN,
		  "alarm: nor while an ssh session is open");
	pd_env_init(&env);
	env.inhibit_file_present = 1;
	check_int(pd_core_poweroff_in_seconds(&c, &env, 600000), PD_UNKNOWN,
		  "alarm: nor while the hook file is there");

	/* ---- the whole cycle the acceptance run walks ---- */

	/*
	 * idle_minutes = 1, power_off_minutes = 2, no cable. The device sleeps
	 * at a minute with an alarm sixty seconds out, wakes at it, and the
	 * power off fires on that pass rather than at somebody's next press.
	 */
	pd_config_defaults(&cfg);
	cfg.idle_minutes = 1;
	cfg.power_off_minutes = 2;
	pd_env_init(&env);
	pd_core_init(&c, &cfg, 0);

	pd_decide(&c, &env, 60000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "cycle: a minute of nothing sleeps it");
	check_int(pd_core_poweroff_in_seconds(&c, &env, 60000), 60,
		  "cycle: and the alarm is armed for the other minute");

	/* The sleep, measured and handed in the way powerd hands it in. */
	pd_core_notice_slept(&c, 60000);
	pd_core_notice_resume(&c, 61000);
	pd_core_notice_alarm_wake(&c);
	pd_decide(&c, &env, 61000, &d);
	check_int(d.poweroff, 1, "cycle: the device wakes at the deadline and switches off");
	check_int(d.poweroff_reason, PD_POWEROFF_TIMER,
		  "cycle: and the reason is the timer");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "cycle: it does not sleep again on the way out");

	/* ---- the alarm wake with nothing to do ---- */

	/*
	 * The same cycle with a cable that arrived while it slept. The power
	 * off is held now, so the pass the device woke itself for has nothing
	 * in it, and standing awake for a whole idle_minutes to discover that
	 * is the battery this timer exists to save.
	 */
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 60000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "resuspend: it sleeps at a minute");
	pd_core_notice_slept(&c, 60000);
	pd_core_notice_resume(&c, 61000);
	pd_core_notice_alarm_wake(&c);
	env.ac_online = 1;
	pd_decide(&c, &env, 61000, &d);
	check_int(d.poweroff, 0, "resuspend: the cable holds the power off");
	check_int(d.inhibited_poweroff, 1, "resuspend: and the log says which timer was held");
	check_int(d.suspend, PD_SUSPEND_ALARM,
		  "resuspend: so the device goes straight back to sleep");
	check_str(pd_suspend_reason_name(d.suspend), "alarm",
		  "resuspend: under a name of its own in the log");
	check_int(c.alarm_resuspends, 1, "resuspend: and it is counted");

	/* IT IS A ONE-SHOT. The next pass has no flag left, so a device that
	 * has been woken cannot be put back to sleep over and over. */
	pd_decide(&c, &env, 62000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "resuspend: the flag is consumed, so the next pass does nothing");
	check_int(c.alarm_resuspends, 1, "resuspend: and nothing is counted twice");

	/* A power off that DID fire consumes it too, so a decision cannot come
	 * out of pd_decide asking for both. */
	pd_core_init(&c, &cfg, 0);
	pd_env_init(&env);
	pd_core_notice_slept(&c, 120000);
	pd_core_notice_resume(&c, 1000);
	pd_core_notice_alarm_wake(&c);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.poweroff, 1, "resuspend: a power off that fires wins");
	check_int(d.suspend, PD_SUSPEND_NONE, "resuspend: and asks for no sleep with it");

	/*
	 * SOMEBODY IS HERE beats the flag, and this is the case that would be
	 * worst to get wrong: a press that lands between the resume and the
	 * pass that reads the flag must not be answered with a sleep.
	 */
	pd_config_defaults(&cfg);
	cfg.resume_settle_ms = 0;
	cfg.power_off_minutes = 2;
	pd_core_init(&c, &cfg, 0);
	pd_env_init(&env);
	pd_core_notice_slept(&c, 60000);
	pd_core_notice_resume(&c, 61000);
	pd_core_notice_alarm_wake(&c);
	feed1(&c, PD_EV_ABS, 0, 1234, 61500);
	pd_decide(&c, &env, 62000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "resuspend: a touch after the resume cancels the flag");
	check_int(d.away_seconds, 0, "resuspend: because somebody is here now");

	/* A resume clears a flag set before it, so an answer about one sleep
	 * cannot be read as an answer about the next. */
	pd_core_init(&c, &cfg, 0);
	pd_core_notice_alarm_wake(&c);
	pd_core_notice_resume(&c, 1000);
	pd_decide(&c, &env, 1000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "resuspend: a resume clears a flag set before it");

	/* And a hold on the SLEEP stops the re-suspend, because a reader who
	 * set suspend_on_power = no meant it for this sleep as well. */
	pd_config_defaults(&cfg);
	cfg.suspend_on_power = 0;
	cfg.power_off_minutes = 2;
	pd_core_init(&c, &cfg, 0);
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_notice_slept(&c, 60000);
	pd_core_notice_resume(&c, 61000);
	pd_core_notice_alarm_wake(&c);
	pd_decide(&c, &env, 61000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "resuspend: suspend_on_power = no stops it going back down");
	check_str(d.inhibited_by, "external power", "resuspend: and says what stopped it");

	/* A deliberate press outranks it, so the reason in the log is the
	 * reader's and not the alarm's. */
	pd_config_defaults(&cfg);
	cfg.resume_settle_ms = 0;
	cfg.power_off_minutes = 2;
	pd_core_init(&c, &cfg, 0);
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_notice_slept(&c, 60000);
	pd_core_notice_resume(&c, 61000);
	pd_core_notice_alarm_wake(&c);
	press(&c, 61500);
	release(&c, 61600);
	pd_decide(&c, &env, 61600, &d);
	check_int(d.suspend, PD_SUSPEND_BUTTON,
		  "resuspend: a press is a press, not an alarm resuspend");
	check_int(c.alarm_resuspends, 0, "resuspend: and nothing counts it as one");
}

/*
 * Round 14i-2: past the power-off deadline on a cable, the device still sleeps.
 *
 * The bug, from power.log on build 317 with idle_minutes = 1 and
 * power_off_minutes = 2:
 *
 *   12:01:24 a power off is due but held off by external power
 *   12:01:39 Nobody has used this device for 3 minutes, so it is switching off.
 *   stopping after ... 0 idle suspend(s) ... 1 timer poweroff(s)
 *
 * Once the away clock passed the deadline while the device was on the charger,
 * every pass decided "power off, held" and never reached the sleep timer
 * underneath it. The device stood awake on the cable and switched off the
 * moment the cable came out. Stock sleeps on its idle timer on a charger and
 * never powers off there, and power.conf.example promises the same.
 *
 * The cable is the only hold that falls through. The other three mean a tool,
 * a computer or a person, and sleeping under any of them is the thing they
 * exist to prevent.
 */
static void test_sleep_on_a_cable(void)
{
	struct pd_config cfg;
	struct pd_core c;
	struct pd_env env;
	struct pd_decision d;

	/* The bench's own two numbers, so the assertions read like the log. */
	pd_config_defaults(&cfg);
	cfg.idle_minutes = 1;
	cfg.power_off_minutes = 2;

	/* ---- the fall-through itself ---- */

	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_int(d.poweroff, 0,
		  "onwire: three minutes away on a charger does not switch it off");
	check_int(d.inhibited_poweroff, 1,
		  "onwire: the power off is held, and the line says which timer");
	check_str(d.inhibited_by, "external power",
		  "onwire: by the cable, in the words the log uses");
	check_int(d.inhibit_changed, 1, "onwire: said once, on the change");
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "onwire: and the sleep underneath the hold goes ahead anyway");
	check_str(pd_suspend_reason_name(d.suspend), "idle",
		  "onwire: as an ordinary idle sleep, not a reason of its own");
	check_int(c.idle_suspends, 1,
		  "onwire: counted as one, where build 317 counted none at all");
	check_int(c.timer_poweroffs, 0, "onwire: and nothing was switched off");

	/* No alarm goes with it. That rule is round 14i's and does not move:
	 * the power off still cannot fire on a cable, so there is no deadline
	 * worth waking the device at. */
	check_int(pd_core_poweroff_in_seconds(&c, &env, 180000), PD_UNKNOWN,
		  "onwire: and no alarm is armed for the sleep it fell through to");

	/* ---- and it keeps doing it, which is the whole point ---- */

	pd_core_notice_slept(&c, 60000);
	pd_core_notice_resume(&c, 181000);
	pd_decide(&c, &env, 181000, &d);
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "onwire: the resume gives the sleep timer its whole minute back");
	check_int(d.inhibited_poweroff, 1,
		  "onwire: the power off is still due and still held");

	pd_decide(&c, &env, 241000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "onwire: a minute after the resume it sleeps again");
	check_int(c.idle_suspends, 2,
		  "onwire: so a device left on a charger goes on sleeping");
	check_int(d.away_seconds, 301,
		  "onwire: with the away clock still running under it");

	/* ---- the held power off is named once per hold ---- */

	/*
	 * Measured across a stretch of being awake, which is what the line is
	 * about: a resume clears the record on purpose, and that is
	 * pd_core_notice_resume's rule and older than this round.
	 *
	 * The sleep timer is the longer of the two here, which is a device
	 * somebody meant to stop rather than sleep, so the first two passes
	 * have nothing to fall through to and the third one has.
	 */
	pd_config_defaults(&cfg);
	cfg.idle_minutes = 5;
	cfg.power_off_minutes = 2;
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);

	pd_decide(&c, &env, 180000, &d);
	check_int(d.inhibited_poweroff, 1, "once: the held power off is reported");
	check_int(d.inhibit_changed, 1, "once: on the change, which is this pass");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "once: with the sleep timer not due yet, so nothing falls through");

	pd_decide(&c, &env, 185000, &d);
	check_int(d.inhibited_poweroff, 1, "once: the next poll is holding it still");
	check_int(d.inhibit_changed, 0, "once: and does not say so a second time");

	pd_decide(&c, &env, 300000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE,
		  "once: at five minutes the sleep goes ahead under the same hold");
	check_int(d.inhibited_poweroff, 1, "once: which is still held, and still said so");
	check_int(d.inhibit_changed, 0,
		  "once: without a second line for it, so the suspend's own line follows");

	/* And a resume starts the record again, so the log does not go quiet
	 * about a device that has been held all night. */
	pd_core_notice_slept(&c, 60000);
	pd_core_notice_resume(&c, 301000);
	pd_decide(&c, &env, 301000, &d);
	check_int(d.inhibit_changed, 1,
		  "once: a resume clears the record, so the far side says it afresh");

	/* ---- the other three holds mean what they have always meant ---- */

	pd_config_defaults(&cfg);
	cfg.idle_minutes = 1;
	cfg.power_off_minutes = 2;

	pd_env_init(&env);
	env.inhibit_file_present = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_int(d.poweroff, 0, "hold: the hook file still stops the power off");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "hold: and nothing falls through it, because it stops everything");
	check_str(d.inhibited_by, "the nosuspend hook file",
		  "hold: which is the reason given");
	check_int(c.idle_suspends, 0, "hold: no sleep was counted");

	pd_env_init(&env);
	env.card_shared = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_int(d.poweroff, 0, "hold: nor does a computer holding the card");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "hold: and a device mid-copy is not slept underneath it");
	check_str(d.inhibited_by, "the card being a drive on a computer",
		  "hold: which is the reason given");
	check_int(c.idle_suspends, 0, "hold: no sleep there either");

	pd_env_init(&env);
	env.ssh_sessions = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_int(d.poweroff, 0, "hold: nor an established ssh session");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "hold: and the person typing is not slept on");
	check_str(d.inhibited_by, "an ssh session", "hold: which is the reason given");
	check_int(c.idle_suspends, 0, "hold: and none there");

	/* A cable AND one of the three. The more specific reason wins, and it
	 * is the one that decides, so the device stays awake. */
	pd_env_init(&env);
	env.ac_online = 1;
	env.card_shared = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_str(d.inhibited_by, "the card being a drive on a computer",
		  "hold: a cable behind the card is still reported as the card");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "hold: and it is the card that decides, so nothing falls through");

	/* ---- the cable comes out ---- */

	/*
	 * The re-decision is from scratch, as it always was: the deadline is
	 * past, nothing holds it now, and the existing "already past" branch
	 * switches the device off. This is the moment build 317 got right and
	 * the only one it got right.
	 */
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_int(d.suspend, PD_SUSPEND_IDLE, "cableout: it slept on the cable");
	pd_core_notice_slept(&c, 60000);
	pd_core_notice_resume(&c, 181000);
	env.ac_online = 0;
	pd_decide(&c, &env, 181000, &d);
	check_int(d.poweroff, 1,
		  "cableout: with the cable gone and the deadline past, it switches off");
	check_int(d.poweroff_reason, PD_POWEROFF_TIMER,
		  "cableout: on the timer, not on a flat battery");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "cableout: and asks for no sleep on the way out");
	check_int(c.timer_poweroffs, 1, "cableout: counted once");
	check_str(d.inhibited_by, NULL, "cableout: with nothing holding anything now");

	/* ---- suspend_on_power = no, which is the field session's key ---- */

	/*
	 * The reader who set it meant it, and the deadline going past does not
	 * unset it. The cable holds the power off and the key holds the sleep,
	 * so there is nothing to fall through TO.
	 */
	pd_config_defaults(&cfg);
	cfg.idle_minutes = 1;
	cfg.power_off_minutes = 2;
	cfg.suspend_on_power = 0;
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_int(d.poweroff, 0,
		  "session: suspend_on_power = no still does not switch it off");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "session: and does not sleep it out from under the session either");
	check_str(d.inhibited_by, "external power",
		  "session: the cable is the reason, said once for both");
	check_int(c.idle_suspends, 0, "session: nothing slept");

	/* ---- idle_minutes = never ---- */

	/* There is nothing underneath to fall through to, and a timer set to
	 * never must not start working because another one expired. */
	pd_config_defaults(&cfg);
	cfg.idle_minutes = 0;
	cfg.power_off_minutes = 2;
	pd_env_init(&env);
	env.ac_online = 1;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_int(d.poweroff, 0, "never: the cable holds the power off as ever");
	check_int(d.inhibited_poweroff, 1, "never: and the line says which timer");
	check_int(d.suspend, PD_SUSPEND_NONE,
		  "never: idle_minutes = never sleeps nothing, deadline or no deadline");
	check_int(c.idle_suspends, 0, "never: and counts none");

	/* ---- a flat battery still beats all of it ---- */

	/* It is decided above both timers and it is an emergency rather than a
	 * setting, so a cable does not hold it and the fall-through never runs
	 * at all. */
	pd_config_defaults(&cfg);
	cfg.idle_minutes = 1;
	cfg.power_off_minutes = 2;
	pd_env_init(&env);
	env.ac_online = 1;
	env.battery_capacity = 1;
	env.battery_status = PD_BATT_DISCHARGING;
	pd_core_init(&c, &cfg, 0);
	pd_decide(&c, &env, 180000, &d);
	check_int(d.poweroff, 1, "flat: a flat battery powers off on the cable");
	check_int(d.poweroff_reason, PD_POWEROFF_BATTERY, "flat: as the battery");
	check_int(d.suspend, PD_SUSPEND_NONE, "flat: and nothing sleeps under it");
	check_int(c.idle_suspends, 0, "flat: no idle suspend was counted");
}

static void test_remarkable_power(void)
{
    struct pd_paths paths;
    struct pd_config cfg;
    struct pd_env env;
    struct pd_core core;
    struct pd_decision decision;
    const char *states[] = { "powered", "default", "addressed", "configured", "suspended" };
    size_t i;
    build_fake_tree();
    pd_paths_defaults(&paths); paths.root = tmproot;
    pd_config_defaults(&cfg); cfg.ssh_inhibits = 0;
    cfg.idle_minutes = 1; cfg.power_off_minutes = 2;
    rmf("/sys/class/power_supply/ac/online");
    rmf("/sys/class/power_supply/usb/online");
    mkpath("/proc/device-tree");
    writef("/proc/device-tree/model", "reMarkable 1.0");
    mkpath("/sys/class/udc"); mkpath("/sys/class/udc/ci_hdrc.0");
    mkpath("/sys/bus"); mkpath("/sys/bus/platform"); mkpath("/sys/bus/platform/devices");
    mkpath("/sys/bus/platform/devices/ci_hdrc.0");
    mkpath("/sys/bus/platform/devices/ci_hdrc.0/power");
    writef("/sys/class/power_supply/battery/status", "Full\n");
    for (i = 0; i < sizeof(states)/sizeof(states[0]); i++) {
        writef("/sys/class/udc/ci_hdrc.0/state", states[i]);
        pd_read_env(&paths, &cfg, &env);
        check_int(env.usb_online, 1, "reMarkable: enumerating, charger and bus-suspended states are powered");
        pd_core_init(&core, &cfg, 0); pd_decide(&core, &env, 180000, &decision);
        check_int(decision.poweroff, 0, "reMarkable: attached cable holds automatic power off");
    }
    writef("/sys/class/udc/ci_hdrc.0/state", "not attached\n");
    writef("/sys/bus/platform/devices/ci_hdrc.0/power/runtime_status", "suspended\n");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.usb_online, 0, "reMarkable: detached low-power controller means no cable despite Full battery");
    pd_core_init(&core, &cfg, 0); pd_decide(&core, &env, 180000, &decision);
    check_int(decision.poweroff, 1, "reMarkable: battery operation permits automatic power off");
    writef("/sys/bus/platform/devices/ci_hdrc.0/power/runtime_status", "active\n");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.power_status_unknown, 1, "reMarkable: enumeration transition remains unknown");
    pd_core_init(&core, &cfg, 0); pd_decide(&core, &env, 180000, &decision);
    check_int(decision.poweroff, 0, "reMarkable: unknown cable state holds power off");
    check_int(decision.suspend, PD_SUSPEND_NONE, "reMarkable: unknown cable state holds idle sleep");
    pd_core_init(&core, &cfg, 0);
    pd_core_request_sleep(&core, 180000);
    pd_decide(&core, &env, 180000, &decision);
    check_int(decision.suspend, PD_SUSPEND_REQUEST, "reMarkable: unknown cable state does not block requested sleep");
    env.battery_capacity = 1; env.battery_status = PD_BATT_DISCHARGING;
    /* Round 85: the fake tree's 4.121 V is not a flat pack on any Li-ion
     * cell, so the voltage gate refuses first; at 3.6 V the protection
     * fires whatever the cable state. */
    pd_core_init(&core, &cfg, 0); pd_decide(&core, &env, 180000, &decision);
    check_int(decision.poweroff, 0, "reMarkable: 1%% at 4.121 V is a gauge fault, not a flat pack");
    check_int(decision.complain_gauge, 1, "reMarkable: and is complained about");
    env.battery_voltage_now = 3600000;
    pd_core_init(&core, &cfg, 0); pd_decide(&core, &env, 180000, &decision);
    check_int(decision.poweroff, 1, "reMarkable: critical battery protection survives unknown cable state");
    rmf("/sys/class/udc/ci_hdrc.0/state");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.power_status_unknown, 1, "reMarkable: missing controller remains unknown");
    writef("/sys/class/udc/ci_hdrc.0/state", "configured junk");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.power_status_unknown, 1, "reMarkable: malformed state is not accepted");
    writef("/sys/class/power_supply/ac/online", "1\n");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.power_status_unknown, 0, "reMarkable: real supply readings take precedence");
    rmf("/sys/class/power_supply/ac/online");
    writef("/proc/device-tree/model", "Kobo Libra 2");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.power_status_unknown, 0, "Kobo: reMarkable unknown-state policy does not apply");
    check_int(env.usb_online, PD_UNKNOWN, "Kobo: reMarkable USB fallback does not apply");
    remove_tmproot();
}

/* THE reMARKABLE 2'S SUPPLIES, read on the unit on 17 September 2026 and
 * again by this lane, and they are a different shape from every other board
 * this daemon runs on.
 *
 * Two nodes and no Mains one: max77818_battery, type Battery, carrying
 * capacity, status, current_now, voltage_now and charge_full; and
 * max77818-charger, type USB, carrying online. So this board answers the
 * cable question with a real supply, which the reMarkable 1 cannot, and the
 * ci_hdrc fallback below pd_remarkable_power is never reached here: the model
 * gate refuses first and the charger has already answered anyway.
 *
 * The two vendor extensions, capacity_hires and status_ex, are read by
 * nobody. They are written into the fixture disagreeing with the plain
 * attributes beside them, so a daemon that ever started preferring one would
 * fail here rather than on the glass.
 *
 * WHY pd_remarkable_power KEEPS ITS 1.0 GATE, WRITTEN HERE RATHER THAN
 * BESIDE IT. The daemon's own source carries no word about this board,
 * deliberately: tests/47-power.sh fails a Kobo image whose libra2-powerd is
 * older than the newest file in the package's src directory, and it compares
 * mtimes, so a comment compiled into powerd_sysfs.c costs the next Kobo lane
 * a forced rebuild of the package for nothing (DEVIATIONS 555). The
 * explanation belongs with the test that drives the code, and this is it.
 *
 * The gate is the belt rather than the braces. This board publishes
 * max77818-charger, type USB, with a real online, so the supply scan has
 * already answered the cable question by the time pd_remarkable_power is
 * reached and its own guard (usb_online != PD_UNKNOWN) would refuse anyway.
 * It is kept because a controller reading that says "not attached" on a board
 * whose cable is plainly in is the one wrong answer that function could still
 * give. The last assertion below drives this same tree under reMarkable 1.0,
 * where the fallback IS taken, so the gate is proved to be a gate and not a
 * coincidence.
 */
static void test_battery_detail_edges(void)
{
    struct pd_paths paths;
    char detail[512];

    new_tmproot();
    mkpath("/sys"); mkpath("/sys/class"); mkpath("/sys/class/power_supply");
    mkpath("/sys/class/power_supply/bd71828_bat");
    mkpath("/sys/class/power_supply/empty");
    writef("/sys/class/power_supply/bd71828_bat/status", "Not charging\n");
    writef("/sys/class/power_supply/bd71828_bat/charge_counter", "-2915\n");
    pd_paths_defaults(&paths); paths.root = tmproot;

    pd_battery_detail(&paths, "bd71828_bat", detail, sizeof(detail));
    check_str(detail, "status=Not_charging charge_counter=-2915",
              "battery line: a space in a value becomes an underscore, absent readings are left out");
    pd_battery_detail(&paths, "empty", detail, sizeof(detail));
    check_str(detail, "empty offers no readings",
              "battery line: a node with nothing to read says so");
    pd_battery_detail(&paths, "", detail, sizeof(detail));
    check_str(detail, "no battery node", "battery line: no node at all says so");
    pd_battery_detail(&paths, "bd71828_bat", detail, 12);
    check_str(detail, "", "battery line: a buffer too small for one reading stays empty, never cut mid-token");
}

static void test_remarkable2_power(void)
{
    struct pd_paths paths;
    struct pd_config cfg;
    struct pd_env env;
    struct pd_core core;
    struct pd_decision decision;

    new_tmproot();
    mkpath("/sys"); mkpath("/sys/class"); mkpath("/sys/class/power_supply");
    mkpath("/sys/class/power_supply/max77818_battery");
    mkpath("/sys/class/power_supply/max77818-charger");
    mkpath("/proc"); mkpath("/proc/device-tree"); mkpath("/run");
    writef("/proc/device-tree/model", "reMarkable 2.0");

    writef("/sys/class/power_supply/max77818_battery/type", "Battery\n");
    writef("/sys/class/power_supply/max77818_battery/status", "Charging\n");
    writef("/sys/class/power_supply/max77818_battery/capacity", "100\n");
    writef("/sys/class/power_supply/max77818_battery/current_now", "26208\n");
    writef("/sys/class/power_supply/max77818_battery/voltage_now", "4399062\n");
    writef("/sys/class/power_supply/max77818_battery/charge_full", "3438000\n");
    writef("/sys/class/power_supply/max77818_battery/time_to_empty_now", "368634\n");
    /* The two vendor extensions, disagreeing on purpose. */
    writef("/sys/class/power_supply/max77818_battery/capacity_hires", "42.5\n");
    writef("/sys/class/power_supply/max77818_battery/status_ex", "Charger not connected\n");
    writef("/sys/class/power_supply/max77818-charger/type", "USB\n");
    writef("/sys/class/power_supply/max77818-charger/online", "1\n");
    writef("/sys/class/power_supply/max77818-charger/status", "Charging\n");
    writef("/sys/class/power_supply/max77818-charger/status_ex", "USB-C connected\n");

    pd_paths_defaults(&paths); paths.root = tmproot;
    pd_config_defaults(&cfg); cfg.ssh_inhibits = 0;
    cfg.idle_minutes = 1; cfg.power_off_minutes = 2;

    pd_read_env(&paths, &cfg, &env);
    check_int(env.battery_source, PD_SUPPLY_SRC_TYPE,
              "reMarkable 2: the pack is found by type, not by the name in the config");
    check_str(env.battery_node, "max77818_battery",
              "reMarkable 2: and the node it settled on is the max77818 gauge");
    check_int(env.battery_capacity_present, 1, "reMarkable 2: the pack has a capacity file");
    check_int(env.battery_capacity, 100, "reMarkable 2: and the percentage is the plain one");
    check_int(env.battery_status, PD_BATT_CHARGING,
              "reMarkable 2: status is the plain attribute and not status_ex, which disagrees");
    check_int(env.battery_current_now, 26208, "reMarkable 2: current_now comes from the pack");
    check_int(env.battery_voltage_now, 4399062, "reMarkable 2: and so does voltage_now");
    check_int(env.battery_charge_full, 3438000, "reMarkable 2: and charge_full");
    {
        char detail[512];

        pd_battery_detail(&paths, env.battery_node, detail, sizeof(detail));
        check_str(detail,
                  "status=Charging capacity=100 capacity_hires=42.5 charge_full=3438000 voltage_now=4399062 current_now=26208",
                  "reMarkable 2: the battery line carries every reading present, raw, in a fixed order");
    }

    check_int(env.usb_source, PD_SUPPLY_SRC_TYPE,
              "reMarkable 2: the cable is a supply found by type");
    check_str(env.usb_node, "max77818-charger",
              "reMarkable 2: and it is the charger node");
    check_int(env.usb_online, 1, "reMarkable 2: which reads online with the cable in");
    check_int(env.ac_source, PD_SUPPLY_SRC_NAME,
              "reMarkable 2: nothing here reports Mains, so only the fallback name is left");
    check_str(env.ac_node, "ac", "reMarkable 2: and that name is the stock kernel's");
    check_int(env.ac_online, PD_UNKNOWN,
              "reMarkable 2: with no such node, mains is unknown rather than off");
    check_int(pd_on_external_power(&env), 1,
              "reMarkable 2: and pd_on_external_power still says the cable is in");
    check_int(env.power_status_unknown, 0,
              "reMarkable 2: nothing about this board's cable is a guess");
    pd_core_init(&core, &cfg, 0); pd_decide(&core, &env, 180000, &decision);
    check_int(decision.poweroff, 0, "reMarkable 2: a cable in holds the automatic power off");

    /* THE ci_hdrc FALLBACK IS NOT TAKEN. The controller is put into the tree
     * saying exactly what it says on a reMarkable 1 with no cable, which is
     * the reading that would flip usb_online to 0 there. Here the model gate
     * refuses before it is looked at, and the supply has already answered. */
    mkpath("/sys/bus"); mkpath("/sys/bus/platform"); mkpath("/sys/bus/platform/devices");
    mkpath("/sys/bus/platform/devices/ci_hdrc.0");
    mkpath("/sys/bus/platform/devices/ci_hdrc.0/power");
    mkpath("/sys/class/udc"); mkpath("/sys/class/udc/ci_hdrc.0");
    writef("/sys/class/udc/ci_hdrc.0/state", "not attached\n");
    writef("/sys/bus/platform/devices/ci_hdrc.0/power/runtime_status", "suspended\n");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.usb_source, PD_SUPPLY_SRC_TYPE,
              "reMarkable 2: the controller fallback does not replace the supply");
    check_str(env.usb_node, "max77818-charger",
              "reMarkable 2: the usb node is still the charger and never ci_hdrc.0");
    check_int(env.usb_online, 1,
              "reMarkable 2: a detached controller does not unplug a cable the charger can see");

    /* UNPLUGGED. The charger drops to 0 and the pack starts discharging. */
    writef("/sys/class/power_supply/max77818-charger/online", "0\n");
    writef("/sys/class/power_supply/max77818-charger/status", "Discharging\n");
    writef("/sys/class/power_supply/max77818_battery/status", "Discharging\n");
    writef("/sys/class/power_supply/max77818_battery/capacity", "87\n");
    writef("/sys/class/power_supply/max77818_battery/current_now", "-215000\n");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.usb_online, 0, "reMarkable 2: off the cable, the charger says so");
    check_int(pd_on_external_power(&env), 0, "reMarkable 2: and that is the whole answer");
    check_int(env.battery_status, PD_BATT_DISCHARGING, "reMarkable 2: the pack agrees");
    check_int(env.battery_capacity, 87, "reMarkable 2: at 87 percent");
    pd_core_init(&core, &cfg, 0); pd_decide(&core, &env, 180000, &decision);
    check_int(decision.poweroff, 1,
              "reMarkable 2: battery operation permits the automatic power off");

    /* A CHARGER NODE THAT IS NOT THERE AT ALL is unknown and not off. The
     * type attribute goes, which is what makes the node invisible to a scan
     * that finds supplies by what they are. */
    rmf("/sys/class/power_supply/max77818-charger/type");
    rmf("/sys/class/power_supply/max77818-charger/online");
    pd_read_env(&paths, &cfg, &env);
    check_int(env.usb_source, PD_SUPPLY_SRC_NAME,
              "reMarkable 2: with no typed USB node only the fallback name is left");
    check_str(env.usb_node, "usb", "reMarkable 2: and that name is the stock kernel's");
    check_int(env.usb_online, PD_UNKNOWN,
              "reMarkable 2: a charger that cannot be asked is unknown, not off the cable");
    check_int(pd_on_external_power(&env), 0,
              "reMarkable 2: and pd_on_external_power decides from what it can read");

    /* AND THE MODEL IS WHAT KEEPS THE FALLBACK AWAY. The same tree under a
     * reMarkable 1.0 model string does take the controller reading, which is
     * the other half of the gate and the reason the gate is worth a test. */
    writef("/proc/device-tree/model", "reMarkable 1.0");
    pd_read_env(&paths, &cfg, &env);
    check_str(env.usb_node, "ci_hdrc.0",
              "reMarkable 1: the same tree does take the controller fallback");
    check_int(env.usb_online, 0,
              "reMarkable 1: whose detached, suspended controller means no cable");
    remove_tmproot();
}

int main(int argc, char **argv)
{
	if (argc >= 3 && strcmp(argv[1], "--dump-config") == 0)
		return dump_config_file(argv[2]);
	if (argc > 1) {
		fprintf(stderr, "usage: %s [--dump-config FILE]\n", argv[0]);
		return 2;
	}

	test_decode();
	test_stream();
	test_button();
	test_external_power_key();
	test_midpush();
	test_debounce();
	test_resume_settle();
	test_own_suspend_window();
	test_foreign_sleep();
	test_pm_lock_window();
	test_pm_lock();
	test_cover();
	test_sleep_request();
	test_idle();
	test_cable_moves_restart_the_timers();
	test_idle_timers();
	test_scheduled_poweroff();
	test_sleep_on_a_cable();
	test_inhibits();
	test_battery();
	test_battery_log();
	test_parse_int();
	test_parse_status();
	test_proc_net_tcp();
	test_config();
	test_read_env();
	test_transparent_hook();
	test_turn_wake();
	test_supply_cache();
	test_find_battery_mainline();
	test_find_battery_fallbacks();
	test_gauge_state();
	test_low_battery_voltage_gate();
	test_on_cable();
	test_remarkable_power();
	test_battery_detail_edges();
	test_remarkable2_power();

	printf("# %d assertions, %d failed\n", tests_run, tests_failed);
	return tests_failed == 0 ? 0 : 1;
}
