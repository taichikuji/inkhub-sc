/*
 * libra2-powerd core: every decision the daemon makes, with no I/O in it.
 *
 * Nothing in powerd_core.c opens a file, reads a clock or spawns a process.
 * It is fed bytes, a monotonic timestamp and a snapshot of the world, and it
 * answers with a decision. That is what makes the interesting half of this
 * daemon testable on the build host, where there is no power button, no
 * battery and no /sys/power: tests/powerd/test_core.c feeds it synthetic
 * 16-byte input_event streams and hand-built environments and asserts the
 * decisions.
 *
 * The I/O half lives in powerd_sysfs.c (reads a real or fake sysfs tree) and
 * powerd.c (the poll loop and the actions).
 */
#ifndef LIBRA2_POWERD_CORE_H
#define LIBRA2_POWERD_CORE_H

#include <stddef.h>
#include <stdint.h>

/*
 * The wire size of struct input_event on this device.
 *
 * MEASURED, not assumed (docs/plans/round-2b.md, Ground truth): on this
 * 32-bit ARM kernel an input_event is 16 bytes - struct timeval as two 32-bit
 * words, then u16 type, u16 code, s32 value.
 *
 * The struct is decoded by hand rather than by including <linux/input.h>, for
 * two reasons. The host that runs the unit tests is 64-bit, where the kernel's
 * own struct is 24 bytes, so including the header would make the tests test
 * the wrong layout. And a hand decode states its endianness in one place
 * instead of assuming the host's everywhere. Both this device and every host
 * we build on are little-endian; pd_decode_event says so out loud.
 */
#define PD_EVENT_WIRE_SIZE 16

/* Event types, from the kernel uapi. Only the ones this daemon reasons about. */
#define PD_EV_SYN 0x00
#define PD_EV_KEY 0x01
#define PD_EV_ABS 0x03
#define PD_EV_SW 0x05
#define PD_EV_MAX 0x1f

/* MEASURED: event4 is bd71828-pwrkey and the power button reports KEY_POWER. */
#define PD_KEY_POWER 116

/*
 * The PMIC's own mid push, which mainline patch 0031 reports as a key.
 *
 * KEY_POWER2 is 0x164 in the kernel's linux/input-event-codes.h. The BD71828
 * measures the hold itself and classifies every press as a short, a mid or a
 * long push; until round 14g this driver unmasked only SHORTPUSH, so a press
 * held past the chip's mid threshold produced NO input event at all (measured
 * on the dev unit, build 294: a four-second hold left MIDPUSH 0x08 and PUSH
 * 0x20 latched in the DCIN2 status register 0xe2, with the mask register 0xd5
 * still 0x10, and delivered no KEY_POWER). Patch 0031 puts KEY_POWER2 on the
 * mid push, on the same node.
 *
 * IT IS A POWER OFF AND IT IS NOT THIS DAEMON'S. S46libra2-powerkey acts on
 * it. All it is to this core is somebody being here. See pd_handle_event.
 */
#define PD_KEY_POWER2 356

/*
 * How long after a mid push a KEY_POWER is still the tail of the same gesture.
 *
 * Three seconds, and it is a GUARD rather than a mechanism. On this hardware
 * nothing follows a mid push: the chip sends one push interrupt per press and
 * the bench capture shows a four-second hold delivering no KEY_POWER at all,
 * so this window should never once fire in the field. It exists because the
 * cost of being wrong is not symmetric. If some press, some charge level or
 * some temperature did produce a trailing short push, the device would queue a
 * sleep on its way to a power off, and a reader who held the button to switch
 * it off would watch it go to sleep instead. Dropping a press that a person
 * cannot have made in the three seconds while their device is shutting down
 * costs nothing.
 *
 * Three seconds rather than one: the chip's mid threshold is under four
 * seconds and unmeasured, a finger leaves the button well inside a second, and
 * the whole window is inside the time the poweroff takes anyway.
 */
#define PD_MIDPUSH_TAIL_MS 3000

/*
 * The sleep cover, which the kernel calls a lid.
 *
 * The Libra 2 has a hall sensor under the left bezel and the official
 * SleepCover carries a magnet over it. In evdev terms that is a switch, not a
 * key: EV_SW code SW_LID, value 1 while the cover is shut and 0 while it is
 * open. A switch reports a STATE, and this daemon treats it as one - see
 * pd_core's cover_closed and the cover half of pd_handle_event.
 *
 * NOT MEASURED HERE YET. No device tree in this tree publishes the sensor, so
 * nothing on the dev unit has ever sent this daemon an EV_SW event
 * (docs/power/sleep.md carries the node round 14b has to add and the bench run
 * that would confirm the code). The policy is built and unit tested now so
 * that the day the node lands, the only thing left to prove is the wiring.
 */
#define PD_SW_LID 0x00

/* Anything unknown, in any int-valued field. */
#define PD_UNKNOWN (-1)

/* A decoded input event. sec/usec are decoded for the record and for logging;
 * no timing decision is made from them. evdev stamps events with
 * CLOCK_REALTIME by default, which steps when the clock is set, so every
 * decision here is made against the caller's CLOCK_MONOTONIC milliseconds. */
struct pd_event {
	uint32_t sec;
	uint32_t usec;
	uint16_t type;
	uint16_t code;
	int32_t value;
};

/* Decode one 16-byte little-endian input_event. */
void pd_decode_event(const unsigned char *wire, struct pd_event *ev);

enum pd_batt_status {
	PD_BATT_UNKNOWN = 0,
	PD_BATT_CHARGING,
	PD_BATT_DISCHARGING,
	PD_BATT_FULL,
	PD_BATT_NOT_CHARGING
};

const char *pd_batt_status_name(enum pd_batt_status s);
enum pd_batt_status pd_parse_batt_status(const char *text);

/*
 * Room for one power supply node's directory name, terminator included.
 *
 * NAME_MAX is 255 on every Linux filesystem this image can be on, so a name
 * that came out of a directory always fits here. This is a fact about the
 * kernel rather than a ceiling chosen for convenience.
 */
#define PD_SUPPLY_NAME_MAX 256

/*
 * How a power supply node was found, which is recorded rather than inferred
 * because the answer says which kernel is underneath.
 *
 * The stock 4.1.15 tree calls the pack "battery" and its mains node "ac"; the
 * mainline tree calls them "bd71828_bat" and "bd71828_ac" and has no USB node
 * at all. This daemon looked only for the stock names until round 8f, so on
 * mainline every poll read nothing and reported PD_UNKNOWN with nothing saying
 * why (DEVIATIONS 296, 301). Every supply is found by its type attribute now,
 * and the daemon says which node it settled on and how, once.
 *
 * One enum for all three supplies on purpose. The pack, the mains node and the
 * USB node are looked for the same way and can fail the same three ways, and
 * two copies of one answer is how the stale copy gets read by mistake.
 */
enum pd_supply_source {
	PD_SUPPLY_SRC_NONE = 0, /* no typed node, and no name to fall back to */
	PD_SUPPLY_SRC_TYPE,     /* a node whose type attribute reads the type wanted */
	PD_SUPPLY_SRC_NAME,     /* nothing reports that type, so the configured name */
	PD_SUPPLY_SRC_CONTROLLER /* device-specific USB controller state */
};

const char *pd_supply_source_name(enum pd_supply_source s);

/* Parse a whole sysfs attribute into an int. Leading and trailing whitespace
 * is allowed; anything else is a failure, reported rather than defaulted.
 * Returns 0 on success, -1 on failure (and leaves *out alone). */
int pd_parse_int(const char *text, int *out);

/*
 * The pid out of the text of pm's lock file, or -1 (round 14q).
 *
 * The file is one line, "PID DEPTH STAMP": the process running the sleep, the
 * depth it asked the kernel for, and the monotonic instant it started at. Only
 * the first field is read here, and only the first line: the rest is for a
 * person reading power.log or "pm status", and a daemon that parsed it would
 * be a second definition of a format pm owns.
 *
 * A pid has to be followed by a space, a newline or the end of the text.
 * "1234x" is not a pid and neither is an empty file, and both answer -1, which
 * the caller treats as nobody holding the lock: pm takes over a lock it cannot
 * read the pid of, so a daemon that refused to sleep over one would be waiting
 * for a file nothing will ever tidy up.
 *
 * Pure text, so tests/46 can hold every shape of it without a file anywhere.
 */
int pd_pm_lock_pid(const char *text);

/*
 * Count established TCP sessions to a local port, given the text of
 * /proc/net/tcp or /proc/net/tcp6.
 *
 * The format is the same for both files apart from the width of the address
 * field, so one parser covers them. Field 1 is local_address as HEX:HEXPORT,
 * field 3 is the connection state; 01 is TCP_ESTABLISHED and 0A is
 * TCP_LISTEN. A listening dropbear must not count as a session, or the device
 * would never idle-suspend at all.
 */
int pd_count_established(const char *proc_net_tcp, int port);

/* One data line of the same file, header excluded. 1 if it is an established
 * session on port, 0 otherwise. Split out so a caller can count the file a
 * line at a time rather than having to hold all of it in memory, which is what
 * a fixed read buffer would quietly impose. */
int pd_established_line(const char *line, size_t len, int port);

/* ------------------------------------------------------------------------ */
/* Configuration                                                            */
/* ------------------------------------------------------------------------ */

enum pd_wifi_policy {
	PD_WIFI_DOWN = 0, /* full teardown before suspend, the default */
	PD_WIFI_KEEP = 1  /* leave the radio loaded; unproven, see README */
};

struct pd_config {
	/*
	 * The two idle timers, both measured from the last thing a person did.
	 *
	 * idle_minutes is "Sleep after" on the launcher's page: minutes with
	 * nothing happening before the device sleeps. power_off_minutes is
	 * "Power off after": minutes of the same nothing, awake or asleep,
	 * before the device stops altogether. 0 turns either off, and the word
	 * "never" in power.conf is the same value written the way the row on
	 * the page reads (pd_config_parse).
	 *
	 * THE TWO CLOCKS ARE NOT THE SAME CLOCK, and pd_decide says why at the
	 * decision itself: the sleep timer measures a device that is awake with
	 * nobody there, so a resume restarts it and the reader gets their full
	 * ten minutes back. The power-off timer measures how long the reader
	 * has been away, so it carries the idle time across the sleep and adds
	 * the sleep to it.
	 */
	int idle_minutes;            /* 0 disables the sleep timer */
	int power_off_minutes;       /* 0 disables the power-off timer */
	int suspend_on_power;        /* 1 = idle-suspend even while on AC/USB */
	int ssh_inhibits;            /* 1 = an established ssh session blocks idle */
	int ssh_port;
	int low_battery_warn_percent;
	int low_battery_off_percent;
	/*
	 * Round 85: the power off at low_battery_off_percent is refused while
	 * voltage_now is above this, because a percentage is a gauge's opinion
	 * and a flat pack is a voltage. 3.75 V is well above the pack's 2
	 * percent (3.633 V open circuit) and well below anything a pack with
	 * charge in it sits at under a reading load. 0 disables the gate.
	 */
	int low_battery_off_max_voltage_uv;
	int battery_log_minutes;     /* 0 disables the battery log */
	int long_press_ms;           /* at or over this, the press is not ours */
	int debounce_ms;
	/*
	 * How long after a resume input is ignored, and from round 14l a sleep
	 * asked for through the verb is dropped as well.
	 *
	 * ONE SECOND, down from three. The window opens at the resume rather
	 * than at some point after it (pd_core_notice_clocks, and the caller's
	 * own suspend), so it no longer has to cover the seconds pm used to
	 * spend on the radios before it came back; and three seconds of a
	 * button that does nothing is three seconds a reader spends pressing it
	 * again. A second is a wide margin over the wake press, which is
	 * delivered as soon as userspace runs.
	 */
	int resume_settle_ms;
	int poll_seconds;
	/*
	 * screen_row lived here until round 7f. It was the fbink -y row the
	 * low-battery warning was drawn on, and nothing on this image draws
	 * through fbink any more: the warning is a state file and a signal now
	 * (docs/apps.md 7, DEVIATIONS 255), and the launcher decides where a
	 * dialog goes. The key is gone from both parsers rather than left
	 * behind as a knob that turns nothing.
	 */
	enum pd_wifi_policy wifi_on_suspend;
	/*
	 * Whether shutting the sleep cover sleeps the device. On by default,
	 * because that is what the cover is for.
	 *
	 * It exists to be turned OFF, and the case is a real one: a hall sensor
	 * that reads closed with no cover on it, or a magnet in a case that was
	 * never meant to be one, is a device that will not stay awake, and the
	 * only other way out of that is "pm inhibit", which stops every sleep
	 * rather than this one. A reader with a stuck sensor sets
	 * cover_sleeps=no in power.conf and has their device back.
	 */
	int cover_sleeps;
	/* The Kobo NTX gSleep_Mode_Suspend flag. Off by default, which diverges
	 * from KOReader and from Nickel on purpose: on this device setting it
	 * makes the kernel refuse the following suspend write, while a bare one
	 * succeeds. Field-measured, see DEVIATIONS.md item 50. Read by pm, not
	 * by the daemon; it is parsed here so that --dump-config covers every
	 * setting and the two parsers can be checked against each other. */
	int use_state_extended;
	/*
	 * TRANSPARENT IDLE (round 91), the behaviour stock has at EVERY sleep
	 * setting including Never.
	 *
	 * On stock, "Sleep after" governs when the sleep COVER appears. It does
	 * not govern whether the device suspends: stock suspends through every
	 * reading pause with the current screen still showing, and the first
	 * tap wakes it and acts on that tap. Measured 22 September 2026: stock
	 * idles at 12.8 mA and falls to 1.96 where InkHub, which never did
	 * this, sits at about 65 mA. That gap is larger than every other power
	 * difference between the two put together.
	 *
	 * transparent_idle turns it on. transparent_idle_seconds is the quiet
	 * period: how long after the last thing a person did before the device
	 * may suspend behind the screen. Short enough to be worth having, long
	 * enough that a reader turning pages never meets it.
	 */
	int transparent_idle;
	int transparent_idle_seconds;
};

void pd_config_defaults(struct pd_config *cfg);

/* Called once per problem found while parsing. The daemon logs each one; a
 * bad line never silently becomes a different setting. */
typedef void (*pd_warn_fn)(void *ctx, const char *message);

struct pd_config_report {
	int lines;
	int keys_set;
	int errors;
};

/*
 * Parse the text of power.conf over an already-defaulted config.
 *
 * Every problem - unknown key, unparseable value, value out of range, a line
 * too long to be a setting - is reported through warn and leaves that one
 * setting at its default. The file lives on a FAT partition that people edit
 * from a Windows or a Mac text editor, so CRLF line endings and a UTF-8 BOM
 * are accepted rather than treated as garbage.
 *
 * Returns the number of errors, also recorded in *report when report is not
 * NULL.
 */
int pd_config_parse(struct pd_config *cfg, const char *text,
		    pd_warn_fn warn, void *warn_ctx,
		    struct pd_config_report *report);

/* Print the config as key=value lines, one per line, into buf. Used by
 * --dump-config, which is how the tests check that pm's shell parser and this
 * C parser read the same file the same way. Returns the length written, or -1
 * if it would not fit. */
int pd_config_dump(const struct pd_config *cfg, char *buf, size_t len);

/*
 * Round 85: the one line of gauge.state, the card's copy of the kernel's
 * learned charge_full:
 *
 *   libra2-gauge 1 <charge_full_uah> <YYYY-MM-DDTHH:MM:SS> <check>
 *
 * check is 9999999 - charge_full_uah, a seven-digit complement a torn vfat
 * rename cannot produce by accident, checked here and in S45libra2-power's
 * shell with $(( )). pd_gauge_parse returns 0 with *uah set, or -1 with
 * *reason pointing at a static sentence. CRLF is accepted.
 */
int pd_gauge_check(int uah);
int pd_gauge_parse(const char *text, int *uah, const char **reason);
#define PD_GAUGE_MIN_UAH 750000
#define PD_GAUGE_MAX_UAH 1950000

/* ------------------------------------------------------------------------ */
/* The world, as the daemon last saw it                                     */
/* ------------------------------------------------------------------------ */

struct pd_env {
	int inhibit_file_present;
	/*
	 * The hook's holder says it runs its own sleep but lets this daemon
	 * suspend behind the screen (round 97). Its first line reads
	 * "<pid> transparent-idle" and the pid is running. The hook is held all
	 * the same: the idle timers and the power key stand down for it
	 * exactly as for any other hook. Only a transparent idle goes ahead,
	 * and only when every participant in the work lock is quiet, which is
	 * the reader in a book, parked between page turns. 0 for every other
	 * hook: an empty file, a plain pid, the sleep-drain probe's, an
	 * installer's, KOReader's.
	 */
	int inhibit_file_transparent;
	/*
	 * The card is a drive on somebody's computer right now.
	 *
	 * libra2-usb leaves a marker in /run for the whole time the books
	 * partition belongs to a host (DEVIATIONS 359), and while it is there
	 * neither idle timer may fire: a suspend drops the device off the USB
	 * bus and takes the drive with it, and a power off in the middle of a
	 * copy is a half-written file on a filesystem the computer still thinks
	 * it has. A person at the device can still sleep it with the button,
	 * the cover or the verb, and the daemon warns in the log when they do.
	 */
	int card_shared;
	int ssh_sessions;
	/*
	 * The two cable readings: 1 on, 0 off, PD_UNKNOWN when there is no node
	 * to ask.
	 *
	 * Unknown is a third answer and not a quiet zero. The mainline kernel
	 * publishes no USB supply at all, so "off USB" would be a claim this
	 * daemon cannot make there, and a daemon that states what it cannot see
	 * is the failure DEVIATIONS 296 was. Use pd_on_external_power() for the
	 * on-cable question rather than testing these directly: PD_UNKNOWN is
	 * -1, which is true in C and would inhibit suspend for ever.
	 */
	int ac_online;
	int usb_online;
	/* Port requires a known cable reading before either automatic timer. */
	int power_status_unknown;
	enum pd_supply_source ac_source;
	enum pd_supply_source usb_source;
	char ac_node[PD_SUPPLY_NAME_MAX];
	char usb_node[PD_SUPPLY_NAME_MAX];
	int battery_capacity;          /* percent, or PD_UNKNOWN */
	/*
	 * Whether the node has a capacity file at all, which is a different
	 * question from whether a percentage was parsed out of it. A driver
	 * that exposes no percentage (bd71828-power before mainline patch
	 * 0023) and an attribute holding something unparseable both leave
	 * battery_capacity at PD_UNKNOWN, and only the first is a fact about
	 * the kernel worth saying out loud.
	 */
	int battery_capacity_present;
	enum pd_batt_status battery_status;
	int battery_current_now;       /* raw sysfs value, or PD_UNKNOWN */
	int battery_voltage_now;       /* raw sysfs value, or PD_UNKNOWN */
	/*
	 * uAh, or PD_UNKNOWN. The kernel's learned full capacity (mainline
	 * patch 0045), copied to the card by the daemon so a PMIC reset can
	 * have it back; never used for a decision here.
	 */
	int battery_charge_full;
	/* Which node the readings above came from, and how it was found. The
	 * name is empty when there was nothing to read. */
	enum pd_supply_source battery_source;
	char battery_node[PD_SUPPLY_NAME_MAX];
};

void pd_env_init(struct pd_env *env);

/*
 * Whether the device is on a cable.
 *
 * True when a supply says so, and only then. A reading of PD_UNKNOWN means
 * there was no node to ask, which is not the same as a node that answered no,
 * and it must not count as on the cable: on mainline the USB supply is absent
 * on every poll, and an unknown that counted would hold idle suspend off for
 * the life of the device. On mainline the mains node answers for the cable,
 * which is the whole point of finding it by type.
 */
int pd_on_external_power(const struct pd_env *env);

/* ------------------------------------------------------------------------ */
/* Decisions                                                                */
/* ------------------------------------------------------------------------ */

enum pd_suspend_reason {
	PD_SUSPEND_NONE = 0,
	PD_SUSPEND_BUTTON,
	PD_SUSPEND_IDLE,
	/* The sleep cover was shut. */
	PD_SUSPEND_COVER,
	/* Somebody outside this process asked, through the sleep verb. */
	PD_SUSPEND_REQUEST,
	/*
	 * The device woke itself at the power-off deadline and the power off
	 * did not happen after all, so there is nothing to be awake for.
	 *
	 * Round 14i. The daemon arms an RTC alarm at the deadline before every
	 * sleep it can arm one for, and the ordinary end of that is the power
	 * off firing on the first pass after the resume. The two ways it does
	 * not are a cable that arrived while the device slept, which holds the
	 * power off, and a config that changed under it. Either way the reader
	 * is still away, so the device goes straight back to sleep rather than
	 * standing there awake for a whole idle_minutes with a lit-nothing
	 * screen. See pd_core_notice_alarm_wake.
	 */
	PD_SUSPEND_ALARM
};

const char *pd_suspend_reason_name(enum pd_suspend_reason r);

/*
 * Why the device is being stopped, which is two different events wearing one
 * word.
 *
 * A flat battery is an emergency: the daemon powers off while there is still
 * charge to close the filesystem with. The timer is a setting: the reader
 * asked for a device that stops when it has been left alone long enough. They
 * take the same action and they must not take the same log line, because the
 * first one is a fault to look into and the second one is the device doing as
 * it was told.
 */
enum pd_poweroff_reason {
	PD_POWEROFF_NONE = 0,
	PD_POWEROFF_BATTERY,
	PD_POWEROFF_TIMER
};

const char *pd_poweroff_reason_name(enum pd_poweroff_reason r);

struct pd_decision {
	enum pd_suspend_reason suspend;
	/* Why a suspend that was otherwise due did not happen. A static string,
	 * never allocated, NULL when nothing is holding suspend off. */
	const char *inhibited_by;
	/* 1 the first time a given inhibit reason applies, so the daemon can log
	 * the reason once rather than once per poll. */
	int inhibit_changed;
	/* Which of the two timers was held off, so the line the daemon writes
	 * says what would have happened rather than only what stopped it. 1
	 * when the power-off timer was the one due. */
	int inhibited_poweroff;
	int poweroff;
	enum pd_poweroff_reason poweroff_reason;
	/* The cable went in on this pass on a board where that counts as
	 * somebody using the device: both timers start again from here. */
	int cable_moved;
	/*
	 * The low-battery edges, and they are edges rather than levels on
	 * purpose: the state file under /run is written once on the way down
	 * and removed once on the way back up, so the launcher gets one signal
	 * per change instead of one per poll.
	 *
	 * warn_battery fires on the first poll at or below
	 * low_battery_warn_percent, and again for each lower percentage.
	 * clear_warn_battery fires on the poll where the battery has climbed
	 * back above the threshold, and only if a warning was outstanding.
	 */
	int warn_battery;
	int clear_warn_battery;
	/*
	 * Round 85: the percentage said power off and the voltage said the
	 * pack is not flat, so nothing was done. An edge, once per warning
	 * latch, so the log carries one line per descent and not one per poll.
	 */
	int complain_gauge;
	int log_battery;
	/* Seconds since the last activity on the monotonic clock, which is what
	 * the sleep timer is measured against. */
	int idle_seconds;
	/*
	 * Seconds since the last activity INCLUDING time the device spent
	 * asleep, which is what the power-off timer is measured against.
	 *
	 * The two differ the moment a sleep has happened, because
	 * CLOCK_MONOTONIC stops while the device is suspended and the daemon is
	 * blocked inside "pm suspend" for the whole of it. The sleep has to be
	 * handed in (pd_core_notice_slept) rather than inferred, because
	 * nothing in this core reads a clock.
	 */
	int away_seconds;
};

struct pd_core {
	struct pd_config cfg;

	/* All times are CLOCK_MONOTONIC milliseconds as handed in by the caller.
	 * CLOCK_MONOTONIC does not advance across suspend-to-RAM on this kernel,
	 * which is what we want: time asleep is not idle time, and the activity
	 * clock is reset on resume anyway. */
	long long last_activity_ms;
	/*
	 * Whether the cable was in on the last pass that could tell, so a pass
	 * can see it move. power_seen is 0 until the first such pass.
	 */
	int power_seen;
	int power_was_on;
	/*
	 * Set by the daemon on a board whose kernel autosleep is on (the Paper
	 * Pure): there, as on stock, a cable going in counts as use.
	 */
	int plug_in_is_use;
	/*
	 * Idle time from before the current stretch of being awake: the idle
	 * that had already run up when the device went to sleep, plus the sleep
	 * itself. Added to by pd_core_notice_slept and by pd_core_notice_resume,
	 * cleared only by something a person did.
	 *
	 * This is what makes "power off after an hour" mean an hour of the
	 * reader being away rather than an hour of the device being awake. It
	 * has to be carried rather than measured because CLOCK_MONOTONIC does
	 * not advance across a suspend on this kernel, and because this core
	 * reads no clock at all.
	 */
	long long carried_idle_ms;
	long long last_battery_log_ms;
	long long ignore_input_until_ms;
	long long last_suspend_action_ms;

	/* A foreground session may own button actions while we track activity. */
	int external_power_key;

	/* Power key state machine. */
	int key_down;
	long long key_down_ms;
	int pending_button_suspend;
	long long pending_button_ms;

	/*
	 * When the last KEY_POWER2 arrived, or LLONG_MIN when none ever has.
	 *
	 * LLONG_MIN rather than 0, because 0 is a legal monotonic reading and
	 * the tests use it. Every read of this compares against LLONG_MIN
	 * first: now_ms - LLONG_MIN would overflow.
	 */
	long long last_midpush_ms;

	/*
	 * The sleep cover, held as a state rather than as an event.
	 *
	 * cover_known is separate from cover_closed because "we have never been
	 * told" and "we were told it is open" are different, and only the first
	 * makes the next event a transition whatever its value. Neither is
	 * cleared by a resume: the cover does not move because the device woke,
	 * so a repeat of SW_LID=1 delivered on the way back up is the state we
	 * already hold and must not sleep the device again.
	 */
	int cover_known;
	int cover_closed;
	int pending_cover_suspend;

	/* Set by pd_core_request_sleep, cleared by the decision that acts on it. */
	int pending_request_suspend;

	/*
	 * A suspend THIS CALLER IS RUNNING, from the moment it starts the
	 * program that suspends the device to the moment that program has
	 * returned and pd_core_notice_resume has been called.
	 *
	 * Set by pd_core_notice_suspend_start, cleared by
	 * pd_core_notice_resume, and read exactly where the resume settle
	 * window is read: the two are the same rule over two stretches of
	 * time that meet. Round 14p, and the bench line it closes is in the
	 * header comment on pd_core_notice_suspend_start.
	 */
	int own_suspend_running;

	/*
	 * The gap between the caller's boot clock and its monotonic clock as it
	 * was last handed in, or LLONG_MIN before the first reading.
	 *
	 * It is a reading and not a clock: this core still reads nothing. What
	 * it is FOR is the sleep this daemon did not run - see
	 * pd_core_notice_clocks.
	 */
	long long sleep_offset_ms;
	/* Transparent sleep counts towards Sleep after as well as Power off.
	 * Explicit resume clears this, while carried_idle_ms retains away time. */
	long long transparent_idle_ms;

	/*
	 * Whether the last reading of pm's sleep lock said a live pid held it.
	 *
	 * The reading is the caller's (pd_pm_lock_holder, which is file I/O and
	 * therefore not in here); the rule over it is this core's. What it is
	 * for is the EDGE: a lock that was held on one pass and is gone on the
	 * next is somebody else's sleep that has just finished, which is a
	 * resume this daemon can see without waiting for a clock to move. See
	 * pd_core_notice_pm_lock.
	 */
	int pm_lock_held;

	/*
	 * Set by pd_core_notice_alarm_wake and consumed by the very next
	 * pd_decide, whatever that decision turns out to be.
	 *
	 * A one-shot rather than a state, because it answers a question about
	 * one resume: "the alarm I armed had time to fire, so is there still
	 * anything to be awake for?". Read and cleared at the top of pd_decide
	 * so a flag can never survive into a later pass and sleep a device
	 * somebody is holding.
	 */
	int alarm_wake_pending;

	/* Battery warning latch: warn once on the way down, again for each lower
	 * percentage, and rearm when the battery comes back up. */
	int warn_floor;
	/* Round 85: whether complain_gauge has fired since warn_floor rearmed. */
	int gauge_complained;

	/* The inhibit reason reported last time, so a change can be logged once. */
	const char *last_inhibit;

	/* Bytes of a partial event carried over from the previous read. evdev
	 * gives whole events, but a short read is not forbidden and losing the
	 * tail would desynchronise the stream for good. */
	unsigned char partial[PD_EVENT_WIRE_SIZE];
	size_t partial_len;

	/* Events whose type is outside the kernel's range. A steady stream of
	 * these means PD_EVENT_WIRE_SIZE is wrong for this kernel, which is the
	 * one assumption here that hardware could contradict. */
	long long implausible_events;

	/*
	 * Input events dropped rather than acted on, split by which half of
	 * the rule dropped them: while a suspend this caller ran was running,
	 * and inside the settle window after any resume. Kept apart because
	 * the two are different sentences in the log and a reader of that log
	 * is trying to tell one from the other.
	 */
	long long suspend_dropped_events;
	long long settle_dropped_events;

	/* Counters, for status output. */
	long long events_seen;
	long long button_suspends;
	long long idle_suspends;
	long long cover_suspends;
	long long request_suspends;
	long long alarm_resuspends;
	long long activity_notices;
	long long timer_poweroffs;
	/* Transparent idles ended by a turn of the device (round 97). */
	long long turn_wakes;
};

/* Initialise with cfg copied in and the clocks started at now_ms. */
void pd_core_init(struct pd_core *c, const struct pd_config *cfg, long long now_ms);

/*
 * Feed bytes read from an evdev node. Returns the number of whole events
 * decoded. Any partial tail is buffered for the next call.
 *
 * len does not have to be a multiple of PD_EVENT_WIRE_SIZE; the caller checks
 * that separately, because on a kernel whose input_event is not 16 bytes a
 * short remainder is the symptom that says so.
 */
size_t pd_core_feed(struct pd_core *c, const unsigned char *buf, size_t len,
		    long long now_ms);

/*
 * Mark user activity from something other than an input event. This is the
 * activity notice, and "libra2-powerd activity" is how a program sends one.
 *
 * WHAT COUNTS AS ACTIVITY, in one place. An event on any watched input device
 * that is not an EV_SYN frame separator and not an event with an impossible
 * type; the sleep cover being opened; and a notice through here. Nothing else:
 * not the battery moving, not a cable going in, not a program running, not the
 * network. A device on a charger with nobody near it is idle, and that is the
 * whole point of the timers.
 *
 * A notice counts INSIDE the resume settle window as well, unlike an input
 * event. The window exists to swallow the wake press coming back to us; a
 * notice is a program saying somebody is here, after the device is already
 * awake, and swallowing it would be reading a statement as an echo.
 *
 * Both clocks are restarted, so an app that pokes this is telling the daemon
 * that the reader is here now, not that they were here at some point.
 */
void pd_core_notice_activity(struct pd_core *c, long long now_ms);

/*
 * How long the device has just spent asleep, in milliseconds, handed in by the
 * caller because this core reads no clock.
 *
 * It goes to the power-off timer and to nothing else. The sleep is not idle
 * time for the sleep timer - a device that is asleep is already doing what
 * that timer asks for - but it is very much time the reader has been away,
 * which is what the power-off timer is counting.
 */
void pd_core_notice_slept(struct pd_core *c, long long slept_ms);

/*
 * Ask for a sleep from outside the event stream. This is the sleep verb.
 *
 * The request outranks the cover and the button in the next decision. Only the
 * hook file stops one that is taken, for the reason spelled out in pd_decide.
 *
 * Returns 1 when the request was taken and 0 when it was DROPPED, which
 * happens for one reason: it landed inside the resume settle window.
 *
 * Round 14l reversed that. The window used to honour a request, on the reading
 * that it swallows the wake press and a request is somebody saying the word
 * after the device is already awake. What the bench showed is that a request
 * can BE the wake press wearing another coat: the reader owns the power key
 * while it holds the hook file (docs/apps.md 4), so the press that ends a
 * sleep reaches this daemon and the app that is in front, and either of them
 * asking for a sleep in the first second of being awake is the same press
 * arriving twice. A verb typed by hand a second later still works, and one
 * that lands inside the window is answered in the log rather than silently.
 */
int pd_core_request_sleep(struct pd_core *c, long long now_ms);

/* Whether the sleep cover is shut, as far as this core has been told: 1 shut,
 * 0 open, PD_UNKNOWN when no EV_SW event has ever arrived. Read for logging;
 * nothing decides from it outside the core. */
int pd_core_cover_state(const struct pd_core *c);

/*
 * Called before the caller starts the program that suspends the device, and
 * closed by pd_core_notice_resume when that program has returned.
 *
 * WHAT IT IS FOR, from the working reader's power.log, 5 September 2026. A
 * press that landed while the daemon's own "pm suspend" was still running was
 * read as a new short press at 887.051, before pm's own "the launcher was told
 * to repaint" at 887.153, and a second sleep started while the launcher was
 * still drawing the wake: pm then reported that nothing took the sleep card
 * within 1500 ms and drew the splash instead. The daemon already had a window
 * for a sleep it did NOT run (pd_core_notice_clocks) and one for the
 * milliseconds after a resume; it had none for the sleep it was running
 * itself, which is the one stretch of time it is guaranteed to be blocked for.
 *
 * So an input event that arrives inside it is dropped exactly as one inside
 * the settle window is: counted in suspend_dropped_events, no idle clock
 * reset, no button state machine, no request. The sleep cover is the one
 * exception and it is the same exception the settle window makes: its STATE is
 * adopted and only the decision is suppressed, because the event that says the
 * cover was opened is the event that woke the device, and forgetting it would
 * leave the next close looking like a repeat.
 *
 * Nothing is cleared here. The pending flags belong to the decision that led
 * to this suspend, and pd_core_notice_resume clears them on the way out.
 */
void pd_core_notice_suspend_start(struct pd_core *c);

/*
 * Called after a suspend attempt returns, whether or not it slept.
 *
 * Closes the window pd_core_notice_suspend_start opened, resets the idle clock
 * and starts the resume settle window. The window
 * matters: the power button press that wakes the device is delivered to us
 * once userspace runs again, and without the window its release would be read
 * as a fresh request to suspend, putting the device straight back to sleep.
 *
 * The idle that had run up before the suspend is CARRIED rather than thrown
 * away, into carried_idle_ms, so the power-off timer goes on counting the time
 * the reader has been away. Only something a person did clears that.
 */
void pd_core_notice_resume(struct pd_core *c, long long now_ms);

/*
 * Hand in the gap between the caller's boot clock and its monotonic clock,
 * every pass, BEFORE any input read in that pass is fed in.
 *
 * Returns the milliseconds of sleep the caller was not part of, or 0 when
 * there was none. When there was, this has already noticed the sleep and the
 * resume: the away clock has the time added to it and the settle window is
 * open, so the wake press fed in a moment later is swallowed exactly as it is
 * on a sleep the caller ran itself.
 *
 * WHY THE CALLER CANNOT SIMPLY BE TOLD. This daemon is not the only thing that
 * sleeps this device. The launcher runs "pm suspend" for a sleep that came
 * from a book, and pm is a shell script that cannot reach into this process:
 * anything it wrote or signalled would arrive after the wake press did, and on
 * the bench the second sleep started 157 ms after the wake. A reading the
 * daemon takes for itself, on the first instant it runs again, cannot be late.
 *
 * The first call only records the gap, because a first reading has nothing to
 * be compared with; use pd_core_baseline_clocks to record one deliberately.
 *
 * Keep a high-water baseline and ignore increases of up to 10 ms. Separate
 * clock reads can straddle a millisecond or be delayed by scheduling; a
 * smaller sample must never lower the baseline and turn its recovery into
 * a false sleep. read_clocks rejects samples spanning more than 1 ms.
 * Real 100-300 ms sleeps still open the settle window, unlike the old
 * half-second threshold. The pm lock edge independently covers the end of
 * the complete sleep/restore cycle, including very short sleeps.
 */
long long pd_core_notice_clocks(struct pd_core *c, long long offset_ms,
				long long now_ms);

/*
 * Hand in who holds pm's sleep lock, every pass, beside the clock gap above
 * and BEFORE the events of that pass are fed in.
 *
 * holder_pid is the live pid holding it, or 0 for a lock that is free, absent,
 * unreadable, or held by a pid with nothing behind it: everything that is not
 * a live pid is a lock nobody holds (pd_pm_lock_holder). Returns 1 when the
 * lock has just been let go, in which case the resume settle window is now
 * open exactly as it is when this daemon's own pm child returns, and 0
 * otherwise.
 *
 * WHY THE EDGE AND NOT THE STATE. While the lock is held a press is dropped
 * where the sleep would have started, which is round 14q's first half. The
 * instant it is dropped, though, somebody else's pm has finished its cycle and
 * the app in front has not necessarily taken the power key back yet: on the
 * bench of 6 September 2026 the reader retook the inhibitor hook 185 ms after
 * the resume and the release of the press that woke the device arrived 63 ms
 * after it, inside that gap and inside nobody's rule. So the end of somebody
 * else's sleep opens the same window the end of ours does, and between the two
 * there is no instant in which the key is nobody's.
 *
 * NOTHING IS ADDED TO THE AWAY CLOCK HERE. This core does not know how long
 * that sleep was, and the clock gap above has already counted it.
 *
 * The window opens on the way from held to free ONLY. A lock that is still
 * held decides nothing, and a lock that was never seen held cannot have been
 * let go: a daemon that starts while somebody's pm is running sees it held
 * first and takes the edge when that pm ends.
 */
int pd_core_notice_pm_lock(struct pd_core *c, int holder_pid, long long now_ms);

/*
 * Record the clock gap without deciding anything from it.
 *
 * Called after a suspend the caller ran ITSELF, which it has already told this
 * core about through pd_core_notice_slept and pd_core_notice_resume. Without
 * it the next pd_core_notice_clocks would find that same sleep in the gap and
 * count it a second time.
 */
void pd_core_baseline_clocks(struct pd_core *c, long long offset_ms);

/* Record this daemon's transparent sleep without consuming input or opening
 * the explicit-resume suppression window. Returns measured sleep time. */
long long pd_core_notice_transparent_resume(struct pd_core *c, long long offset_ms);

/*
 * A transparent idle that the accelerometer's tilt ended (round 97, patch
 * 0061). A turn is somebody handling the device, so it is activity and both
 * idle clocks start again, exactly as for a tap. That is not bookkeeping: a
 * turn arrives as no input event, so without this the next pass would find
 * the device as idle as before and suspend it again before libra2-orientd had
 * read the new position or the page had been drawn the new way up.
 */
void pd_core_notice_turned(struct pd_core *c, long long now_ms);

/*
 * What holds a transparent idle off, of the things this core decides on, or
 * NULL when nothing does (round 97).
 *
 * The same answer the idle policy always had (any hook, or whatever held a
 * timer that fell due), with one exception: a hook marked transparent-idle
 * (pd_env's inhibit_file_transparent) is not work. Its holder runs its own
 * sleep and takes part in the work lock, so the lock decides. A timer held by
 * that hook is asked again as though the hook were not there, so an ssh
 * session or a card lent to a computer still holds the idle off. Every other
 * hook still does, whoever wrote it. The returned string is static.
 */
const char *pd_core_transparent_hold(const struct pd_core *c,
				     const struct pd_env *env,
				     const struct pd_decision *d);

/*
 * Seconds from now until the power-off deadline, which is the alarm the daemon
 * arms before a sleep (round 14i).
 *
 * The deadline is the last thing a person did plus power_off_minutes, measured
 * on the away clock, which is the same arithmetic pd_decide expires the timer
 * on. Three answers, and they are three different things:
 *
 *   PD_UNKNOWN   there is no deadline to arm anything at. Either the timer is
 *                off, or something is holding the power off: the cable most of
 *                all, because a device somebody plugged in on purpose must not
 *                switch itself off while it charges, and waking it at a
 *                deadline that cannot fire would be spending battery to do
 *                nothing.
 *   0            the deadline has already passed. The caller does not arm an
 *                alarm for a moment that is behind it; the power off is due
 *                and pd_decide fires it on the next pass.
 *   N > 0        arm the alarm N seconds out.
 *
 * Rounded UP to the whole second, so an alarm never lands a fraction of a
 * second before the deadline it was computed from and finds nothing to do.
 *
 * Called between pd_decide and the suspend, with the same now_ms, and it reads
 * no clock of its own like everything else here.
 */
int pd_core_poweroff_in_seconds(const struct pd_core *c,
				const struct pd_env *env, long long now_ms);

/*
 * Tell the core that the sleep just ended ran to the alarm the daemon armed.
 *
 * IT IS NOT A CLAIM ABOUT WHAT WOKE THE DEVICE. pm reads that out of the
 * kernel and writes it in the log (docs/power/sleep.md 14.6); this is the
 * daemon answering a narrower question of its own, "did the alarm I asked for
 * have time to fire", from the seconds it asked for and the sleep it measured.
 * The two are separate on purpose: a wake word that came from arithmetic is
 * exactly what round 14h took out of the log.
 *
 * Consumed by the next pd_decide. If nothing else has anything for that pass
 * to do, the decision is PD_SUSPEND_ALARM and the device goes straight back to
 * sleep.
 */
void pd_core_notice_alarm_wake(struct pd_core *c);

/* Record that the battery line has been written, restarting the log interval. */
void pd_core_notice_battery_logged(struct pd_core *c, long long now_ms);

/*
 * Decide what to do now. Mutates the core: latches fire, pending presses are
 * consumed, and the battery warning floor moves. Calling it twice with the
 * same clock and environment gives the second call nothing to do, which is
 * exactly what the tests assert.
 */
void pd_decide(struct pd_core *c, const struct pd_env *env, long long now_ms,
	       struct pd_decision *out);

#endif /* LIBRA2_POWERD_CORE_H */
