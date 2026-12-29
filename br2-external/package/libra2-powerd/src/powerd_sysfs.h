/*
 * The thin I/O layer between powerd_core.c, which knows nothing about files,
 * and the kernel.
 *
 * Every function takes a root prefix. On the device that is "" and the paths
 * are the real ones; in the unit tests it is a temporary directory holding a
 * hand-built sysfs and proc tree, which is how the reading half gets covered
 * on a build host that has no battery.
 */
#ifndef LIBRA2_POWERD_SYSFS_H
#define LIBRA2_POWERD_SYSFS_H

#include <stddef.h>

#include "powerd_core.h"

/* Where things live. Defaults match the device, measured; S45libra2-power
 * passes the values out of layout.conf so there is still one source of truth
 * for paths. */
struct pd_paths {
	const char *root;             /* prefix for every path below, "" on the device */
	const char *power_supply_dir; /* /sys/class/power_supply */
	/*
	 * Directory names, used ONLY when no node under power_supply_dir
	 * reports the matching type. They are fallbacks and not the first
	 * answer: see pd_find_supply. All three are the stock 4.1.15 kernel's
	 * names, and none of the three is what the mainline kernel calls the
	 * same hardware.
	 */
	const char *battery;          /* battery, type Battery */
	const char *ac;               /* ac, type Mains */
	const char *usb;              /* usb, type USB */
	const char *proc_net_tcp;     /* /proc/net/tcp */
	const char *proc_net_tcp6;    /* /proc/net/tcp6 */
	const char *inhibit_file;     /* /run/libra2-nosuspend */
	/*
	 * The marker libra2-usb leaves behind for as long as the books
	 * partition is a drive on somebody's computer.
	 *
	 * It is that helper's own file and this daemon only reads it:
	 * "libra2-usb share" creates it before it unmounts anything and
	 * "unshare" removes it after the card is back, so its presence brackets
	 * the whole time the card belongs to a host (DEVIATIONS 359, and the
	 * helper's log_off_card and log_on_card). Reading the helper's marker
	 * rather than keeping a second file of our own is deliberate: two files
	 * that mean the same thing is how the stale one gets believed.
	 *
	 * Empty or NULL turns the check off, which is what a daemon run by hand
	 * on a system with no such helper wants.
	 */
	const char *usb_share_marker;
	const char *proc_dir;         /* /proc, for finding the launcher */
	/*
	 * The lock pm holds for the whole of a sleep (round 14q,
	 * POWER_PM_LOCK_NAME in layout.conf). This daemon only ever READS it:
	 * the file is pm's, taken with O_EXCL before the first thing a sleep
	 * does and removed on every path out of one.
	 *
	 * Empty or NULL turns the check off, which is what a daemon run by
	 * hand against a pm that does not take one wants.
	 */
	const char *pm_lock_file;
	/*
	 * TRANSPARENT IDLE (round 91). The five attributes pd_idle_execute
	 * needs, none of which this struct carried before: the feature was
	 * written, unit-tested and never wired, so nothing had ever asked for
	 * them. Empty or NULL on any of them makes the idle policy report
	 * itself not capable, which is a refusal and never an implied idle.
	 *
	 * touch_wake is the touchscreen's own wakeup switch. It must read
	 * "disabled" when the daemon is not sleeping: patch 0049 exposes the
	 * capability but leaves the policy off at probe, so explicit sleep
	 * stays non-touch-wakeable, and a transparent idle turns it on for the
	 * duration and back off on resume. That is what makes the first tap
	 * bring the device back, which is stock's behaviour.
	 *
	 * rtc_alarm and rtc_seconds are rtc1, not rtc0: rtc1 is the one pm
	 * arms and disarms ("write '0' to /sys/class/rtc/rtc1/wakealarm" in
	 * every sleep record), and two programs arming different clocks is how
	 * a deadline gets missed.
	 */
	const char *touch_wake;       /* .../power/wakeup, "enabled"/"disabled" */
	/*
	 * ROUND 97: THE TURN OF THE DEVICE AS A WAKE, as stock has it. Patch
	 * 0061 gives the accelerometer a wakeup switch of its own, disabled at
	 * probe like touch's, and a transparent idle turns it on for the sleep
	 * and back off after, so an explicit sleep is never woken by a turn.
	 *
	 * Unlike touch_wake it is not a capability: a kernel without patch
	 * 0061, or a board with no such part, has no file here, and the idle
	 * goes ahead on touch alone. Empty or NULL turns it off.
	 *
	 * A turn is no input event, so after the resume the daemon asks the
	 * kernel which interrupt ended the sleep (wakeup_irq, CONFIG_PM_SLEEP_
	 * DEBUG's, the same file pm reads) and finds that interrupt's name in
	 * interrupts. accel_irq_name is the name the driver requests its line
	 * under, dev_name plus "-kx022a", which /proc/interrupts shows.
	 */
	const char *accel_wake;       /* /sys/bus/i2c/devices/0-001e/power/wakeup */
	const char *wakeup_irq;       /* /sys/power/pm_wakeup_irq */
	const char *interrupts;       /* /proc/interrupts */
	const char *accel_irq_name;   /* 0-001e-kx022a */
	const char *rtc_alarm;        /* /sys/class/rtc/rtc1/wakealarm */
	const char *rtc_seconds;      /* /sys/class/rtc/rtc1/since_epoch */
	const char *wakeup_count;     /* /sys/power/wakeup_count */
	const char *power_state;      /* /sys/power/state */
	/*
	 * The cooperative work lock, shared with the apps. This is the
	 * participant side of transparent idle and it already exists on both
	 * sides that matter: libra2-ui's idlework::Work, constructed by the
	 * launcher and by the reader, takes a SHARED flock on this file for as
	 * long as it is rendering or doing background work and drops it only at
	 * an explicitly quiet wait. This daemon takes the EXCLUSIVE lock, so a
	 * suspend cannot begin in the middle of a page being drawn.
	 *
	 * The apps find it through INKHUB_IDLE_WORK_LOCK in their environment,
	 * and until something exports that they hold nothing at all, which is
	 * the module's own "the supervisor enables this only for a complete set
	 * of participating apps". So the FILE EXISTING is the readiness signal:
	 * the first participant creates it. A daemon that finds no file has no
	 * participants and does not idle.
	 */
	const char *idle_work_lock;   /* /run/libra2-idle.work */
	/*
	 * The suspend tier (patch 0052), stock's gSleep_Mode_Suspend under
	 * stock's own name. 0 is the shallow tier a transparent idle uses and
	 * 1 is the deep tier pm asks for. This daemon only ever writes 0, and
	 * only before an idle: a deep sleep that ended badly could leave the
	 * flag at 1, and a shallow suspend with the flag high would park every
	 * sleep pad state on a device whose peripherals are still powered,
	 * which is the six milliamps round 90 measured.
	 */
	const char *suspend_tier;     /* /sys/power/state-extended */
};

void pd_paths_defaults(struct pd_paths *p);

/*
 * Read a whole file into buf as a NUL-terminated string.
 *
 * Returns the number of bytes read, or -1 with errno set. A file that does not
 * fit sets errno to EFBIG rather than being silently truncated: a sysfs
 * attribute that needs more than the caller's buffer is a sign that the path
 * is not the attribute we think it is.
 */
long pd_read_file(const char *root, const char *path, char *buf, size_t len);

/* -1 when the file is missing or unparseable, which is how a battery that has
 * not registered yet is told apart from one reading zero. */
int pd_read_int_file(const char *root, const char *path);

/*
 * Every battery reading the node offers, as the kernel wrote it, on one line:
 * status, capacity, capacity_hires, charge_now, charge_counter, charge_full,
 * voltage_now, voltage_ocv, current_now, each only when present. Logged at
 * start, before each sleep, after each wake and before a power off, so a
 * drain across any of them can be measured from the log alone, at the finest
 * resolution the board's gauge gives. Nothing is derived.
 */
void pd_battery_detail(const struct pd_paths *paths, const char *node,
		       char *out, size_t len);

int pd_file_exists(const char *root, const char *path);
/* The nosuspend hook, honoured only while its holder (the pid it names, if
 * any) is still running. */
int pd_hook_held(const char *root, const char *path);

/*
 * The same answer, and whether the hook allows a transparent idle (round 97).
 *
 * *transparent is set to 1 only for a held hook whose first line is
 * "<pid> transparent-idle" with that pid running: the reader in a book, which
 * owns its sleep and the power key and takes part in the work lock. Anything
 * else sets it to 0, including the same words in a file with no pid in it,
 * because a hold nobody owns is nobody's to relax. transparent may be NULL.
 */
int pd_hook_read(const char *root, const char *path, int *transparent);

/*
 * Did the interrupt named `name` end the last suspend (round 97)?
 *
 * Reads the number from wakeup_irq and looks that line up in interrupts,
 * comparing each name the line carries (shared lines list them with commas).
 * 1 when it did, 0 when another interrupt did, -1 when the kernel gave no
 * answer: no number, a file missing, or a number the table does not list.
 * Unknown is never a yes.
 */
int pd_wake_irq_named(const char *root, const char *wakeup_irq,
		      const char *interrupts, const char *name);

/*
 * A power supply node under power_supply_dir, found by what it IS and not by
 * what it is called.
 *
 * A node matches when its `type` attribute reads exactly the wanted type:
 * "Battery" for the pack, "Mains" for the wall or cable supply, "USB" for the
 * USB one. That is the rule the rest of this image already follows -
 * libra2-launcher2's sysfs::find_battery and the fastfetch Battery command
 * both do exactly this - and it is the rule because a hardcoded node name is a
 * gauge that stops reporting the moment a kernel renames it, silently. It did,
 * twice: the stock 4.1.15 tree calls the pack "battery" and the mains node
 * "ac", and the mainline tree calls them "bd71828_bat" and "bd71828_ac" and
 * publishes no USB node at all, so this daemon read nothing on mainline for as
 * long as it looked for the names (DEVIATIONS 296, 301).
 *
 * When more than one node reports the type the lowest name in strcmp order
 * wins, so two runs on one device pick the same node rather than whatever
 * readdir happened to hand back first. When no node reports the type at all,
 * fallback is used as the name, which is what keeps a kernel whose
 * power_supply class has no `type` attribute working exactly as before, and
 * what keeps the hand-built trees in tests/48 from being a special case in the
 * daemon.
 *
 * A fallback name is a name and not a promise: PD_SUPPLY_SRC_NAME is returned
 * whether or not a directory of that name exists, and the absence shows up as
 * an unreadable attribute, which is how the caller learns that there is
 * nothing there to ask.
 *
 * name is filled in every case except PD_SUPPLY_SRC_NONE, where it is set
 * empty. len should be PD_SUPPLY_NAME_MAX.
 */
enum pd_supply_source pd_find_supply(const struct pd_paths *paths,
				     const char *type, const char *fallback,
				     char *name, size_t len);

/* The pack: pd_find_supply for type Battery, falling back to paths->battery. */
enum pd_supply_source pd_find_battery(const struct pd_paths *paths, char *name,
				       size_t len);

/*
 * One supply node's `online`: 1 on, 0 off, PD_UNKNOWN when there is no such
 * node or no such attribute.
 *
 * Unknown rather than 0, because a device the daemon cannot ask about is not a
 * device that answered no. The mainline kernel has no USB supply, so this
 * returns PD_UNKNOWN for USB on every poll there, and pd_on_external_power()
 * answers the on-cable question from the mains node instead.
 */
int pd_supply_online(const struct pd_paths *paths, const char *node);

/*
 * Established sessions on cfg->ssh_port across /proc/net/tcp and
 * /proc/net/tcp6, counted a line at a time so the number of connections the
 * machine may have is not capped by a read buffer. When malformed is not NULL
 * it is incremented once per line too long to be a row of either file.
 */
int pd_count_ssh_sessions(const struct pd_paths *paths, const struct pd_config *cfg,
			  int *malformed);

/*
 * Fill env from the tree under paths->root. Missing files leave their fields
 * unknown rather than defaulting to a value that would look like a reading.
 */
/* Cache identities, never readings. A periodic rescan admits late drivers;
 * a vanished typed supply invalidates the cache immediately. Zero-init once. */
struct pd_supply_cache {
    int initialized;
    long long scanned_ms;
    unsigned long scans;
    char nodes[3][PD_SUPPLY_NAME_MAX]; /* Battery, Mains, USB */
    enum pd_supply_source sources[3];
};
void pd_read_env_cached(const struct pd_paths *paths, const struct pd_config *cfg,
                       struct pd_env *env, struct pd_supply_cache *cache,
                       long long now_ms);

void pd_read_env(const struct pd_paths *paths, const struct pd_config *cfg,
		 struct pd_env *env);

/*
 * The pid of a running process whose argv[0] basename is exactly name, or -1
 * if there is not one. Used to find the launcher so a low battery can be
 * signalled to it (docs/apps.md 7).
 *
 * argv[0] out of /proc/PID/cmdline, and NOT /proc/PID/comm, and that is a
 * measured decision rather than a preference. comm is TASK_COMM_LEN, which is
 * sixteen bytes including the terminator, so a fifteen-character limit: on the
 * dev unit /proc/185/comm reads "libra2-launcher" for a process whose cmdline
 * is "/usr/bin/libra2-launcher2". Matching on comm would therefore match the
 * launcher under a name that is not its own, and would have matched the v1
 * shell launcher too. cmdline is not truncated.
 *
 * The first match wins and the scan stops there. There is only ever one
 * launcher: init respawns exactly one, and a second would be a bug worth
 * finding rather than a case to average over.
 */
int pd_find_process(const struct pd_paths *paths, const char *name);

/*
 * The same scan, skipping one pid.
 *
 * The sleep verb needs it: "libra2-powerd sleep" is the same binary under the
 * same argv[0] as the daemon it is looking for, so a plain scan can find the
 * process doing the looking and signal it. except_pid <= 0 skips nothing,
 * which is what pd_find_process passes.
 */
int pd_find_process_except(const struct pd_paths *paths, const char *name,
			   int except_pid);

/*
 * The pid of the pm holding the sleep lock, or 0 when nothing does (round
 * 14q).
 *
 * NO FORK AND NO SIGNAL. The file is read with pd_read_file and the holder is
 * alive when paths->proc_dir has a directory for it, which is the same
 * question S45libra2-power's pid_alive and pm's own find_launcher ask, and the
 * same one the fake /proc in the tests answers.
 *
 * Answers 0 for every kind of nothing: no path configured, no file, a file
 * that will not read, a first field that is not a pid, and a pid with no
 * process behind it. All five mean the same thing to the caller - the next
 * sleep is this daemon's to run - and the stale one is pm's to take over and
 * to say so, which is where that sentence belongs.
 */
int pd_pm_lock_holder(const struct pd_paths *paths);

#endif /* LIBRA2_POWERD_SYSFS_H */
