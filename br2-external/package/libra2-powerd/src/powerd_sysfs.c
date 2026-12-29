#include "powerd_sysfs.h"

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

void pd_paths_defaults(struct pd_paths *p)
{
	memset(p, 0, sizeof(*p));
	p->root = "";
	/* MEASURED on the dev device on the STOCK 4.1.15 kernel:
	 * /sys/class/power_supply holds ac, battery and usb, and the battery
	 * node carries capacity, status, current_now and voltage_now (the
	 * bd71827-power driver's soc/vbat/curr telemetry). The mainline kernel
	 * names the same hardware differently, which is why the pack is found
	 * by type below rather than by any of these names. */
	p->power_supply_dir = "/sys/class/power_supply";
	/*
	 * FALLBACK names only. Each node is found by its type attribute
	 * (pd_find_supply), and these are what is used when nothing under
	 * power_supply_dir reports the type. They are the stock kernel's
	 * names; on mainline the same pack is "bd71828_bat" and the same mains
	 * supply is "bd71828_ac", and there is no USB node at all. MEASURED on
	 * the dev unit 2026-09-02, where the class holds bd71828_ac (type
	 * Mains) and bd71828_bat (type Battery) and nothing else.
	 */
	p->battery = "battery";
	p->ac = "ac";
	p->usb = "usb";
	p->proc_net_tcp = "/proc/net/tcp";
	p->proc_net_tcp6 = "/proc/net/tcp6";
	p->inhibit_file = "/run/libra2-nosuspend";
	/* USB_SHARE_RUN_DIR joined to USB_SHARE_SYSLOG_MARKER in layout.conf,
	 * which is where S45libra2-power gets the value it passes with -U.
	 * tests/46-powerd-core.sh checks this string against those two keys, so
	 * a rename in layout.conf fails here rather than leaving the daemon
	 * watching a file nothing writes any more. */
	p->usb_share_marker = "/run/libra2-usb/syslog-off-card";
	p->proc_dir = "/proc";
	/* POWER_PM_LOCK_NAME joined to /run in layout.conf, which is where
	 * S45libra2-power gets the value it passes with -k. pm joins the same
	 * name to /var/run on a rootfs that has no /run, and this default is
	 * only for a daemon run by hand. */
	p->pm_lock_file = "/run/libra2-pm.lock";
	/*
	 * Transparent idle (round 91). The touch node is the Elan controller on
	 * i2c bus 1 at 0x10, which is where this board puts it; a kernel that
	 * numbers it differently makes the idle policy report not capable and
	 * the daemon simply never idles, which is the safe way to be wrong.
	 * rtc1 because that is the clock pm arms.
	 */
	p->touch_wake = "/sys/bus/i2c/devices/1-0010/power/wakeup";
	/* The KX122 on i2c bus 0 at 0x1e, and the name patch 0061's driver
	 * gives its line. Round 97. */
	p->accel_wake = "/sys/bus/i2c/devices/0-001e/power/wakeup";
	p->wakeup_irq = "/sys/power/pm_wakeup_irq";
	p->interrupts = "/proc/interrupts";
	p->accel_irq_name = "0-001e-kx022a";
	p->rtc_alarm = "/sys/class/rtc/rtc1/wakealarm";
	p->rtc_seconds = "/sys/class/rtc/rtc1/since_epoch";
	p->wakeup_count = "/sys/power/wakeup_count";
	p->power_state = "/sys/power/state";
	p->idle_work_lock = "/run/libra2-idle.work";
	p->suspend_tier = "/sys/power/state-extended";
}

static int pd_join(char *out, size_t len, const char *root, const char *path)
{
	int n;

	if (root == NULL || root[0] == '\0')
		n = snprintf(out, len, "%s", path);
	else
		n = snprintf(out, len, "%s%s", root, path);
	if (n < 0 || (size_t)n >= len) {
		errno = ENAMETOOLONG;
		return -1;
	}
	return 0;
}

long pd_read_file(const char *root, const char *path, char *buf, size_t len)
{
	char full[1024];
	int fd;
	size_t got = 0;

	if (len == 0) {
		errno = EINVAL;
		return -1;
	}
	if (pd_join(full, sizeof(full), root, path) != 0)
		return -1;

	fd = open(full, O_RDONLY);
	if (fd < 0)
		return -1;

	for (;;) {
		ssize_t n = read(fd, buf + got, len - 1 - got);
		if (n < 0) {
			if (errno == EINTR)
				continue;
			close(fd);
			return -1;
		}
		if (n == 0)
			break;
		got += (size_t)n;
		if (got >= len - 1) {
			/* There is more to read than the caller expected to
			 * exist. Say so rather than handing back a truncated
			 * value that would parse. */
			close(fd);
			errno = EFBIG;
			return -1;
		}
	}

	close(fd);
	buf[got] = '\0';
	return (long)got;
}

int pd_read_int_file(const char *root, const char *path)
{
	char buf[64];
	int v;

	if (pd_read_file(root, path, buf, sizeof(buf)) < 0)
		return PD_UNKNOWN;
	if (pd_parse_int(buf, &v) != 0)
		return PD_UNKNOWN;
	return v;
}

/* The nosuspend hook is held while the file is there and, when the file
 * names its holder's pid (the platform SDK's inhibitor writes one), while
 * that process still runs. A file left by a process that died is not a
 * hold: the app in front took it and could not give it back, and a device
 * that will not sleep until somebody reboots it is the wrong answer to a
 * crash. A file with no pid in it is somebody's by convention (the
 * installer, KOReader's wrapper) and is held for as long as it is there. */
int pd_hook_held(const char *root, const char *path)
{
	return pd_hook_read(root, path, NULL);
}

/* The one word a holder may put after its pid, round 97. */
static const char pd_hook_transparent_word[] = "transparent-idle";

int pd_hook_read(const char *root, const char *path, int *transparent)
{
	char full[1024], proc[64], line[64];
	long pid = 0;
	char *end = NULL, *word;
	size_t n;
	int marked = 0, held;
	struct stat st;
	FILE *f;

	if (transparent != NULL)
		*transparent = 0;
	if (pd_join(full, sizeof(full), root, path) != 0)
		return 0;
	if (stat(full, &st) != 0)
		return 0;
	f = fopen(full, "r");
	if (f == NULL)
		return 1;
	if (fgets(line, sizeof(line), f) != NULL) {
		errno = 0;
		pid = strtol(line, &end, 10);
		if (end == line || errno != 0 || pid <= 0) {
			pid = 0;
		} else {
			/* The rest of the line, spaces before it and the
			 * line end after it let go, must be the word and
			 * nothing else. */
			word = end;
			while (*word == ' ' || *word == '\t')
				word++;
			n = strlen(word);
			while (n > 0 && (word[n - 1] == '\n' || word[n - 1] == '\r'))
				word[--n] = '\0';
			marked = word != end &&
				 strcmp(word, pd_hook_transparent_word) == 0;
		}
	}
	fclose(f);
	if (pid == 0)
		return 1;
	if (snprintf(proc, sizeof(proc), "/proc/%ld", pid) >= (int)sizeof(proc))
		return 1;
	held = stat(proc, &st) == 0;
	if (transparent != NULL)
		*transparent = held && marked;
	return held;
}

int pd_wake_irq_named(const char *root, const char *wakeup_irq,
		      const char *interrupts, const char *name)
{
	char text[64], full[1024], line[1024];
	char *end, *p, *tok, *save = NULL;
	long irq, n;
	FILE *f;

	if (wakeup_irq == NULL || wakeup_irq[0] == '\0' || interrupts == NULL ||
	    interrupts[0] == '\0' || name == NULL || name[0] == '\0')
		return -1;
	if (pd_read_file(root, wakeup_irq, text, sizeof(text)) < 0)
		return -1;
	errno = 0;
	irq = strtol(text, &end, 10);
	if (end == text || errno != 0 || irq <= 0)
		return -1;
	while (*end == ' ' || *end == '\t' || *end == '\n')
		end++;
	if (*end != '\0')
		return -1;
	if (pd_join(full, sizeof(full), root, interrupts) != 0)
		return -1;
	f = fopen(full, "r");
	if (f == NULL)
		return -1;
	while (fgets(line, sizeof(line), f) != NULL) {
		p = line;
		while (*p == ' ' || *p == '\t')
			p++;
		errno = 0;
		n = strtol(p, &end, 10);
		if (end == p || errno != 0 || *end != ':' || n != irq)
			continue;
		fclose(f);
		for (tok = strtok_r(end + 1, " \t\r\n,", &save); tok != NULL;
		     tok = strtok_r(NULL, " \t\r\n,", &save))
			if (strcmp(tok, name) == 0)
				return 1;
		return 0;
	}
	fclose(f);
	return -1;
}

int pd_file_exists(const char *root, const char *path)
{
	char full[1024];
	struct stat st;

	if (pd_join(full, sizeof(full), root, path) != 0)
		return 0;
	return stat(full, &st) == 0;
}

/* One attribute of one supply node, as an int, or PD_UNKNOWN. */
static int pd_supply_int(const struct pd_paths *paths, const char *node,
			 const char *attr)
{
	char rel[512];

	if (node == NULL || node[0] == '\0')
		return PD_UNKNOWN;
	if (snprintf(rel, sizeof(rel), "%s/%s/%s", paths->power_supply_dir,
		     node, attr) >= (int)sizeof(rel))
		return PD_UNKNOWN;
	return pd_read_int_file(paths->root, rel);
}

void pd_battery_detail(const struct pd_paths *paths, const char *node,
		       char *out, size_t len)
{
	static const char *const attrs[] = {
		"status", "capacity", "capacity_hires", "charge_now",
		"charge_counter", "charge_full", "voltage_now", "voltage_ocv",
		"current_now",
	};
	size_t used = 0;
	size_t a;
	int found = 0;

	if (len == 0)
		return;
	out[0] = '\0';
	if (node == NULL || node[0] == '\0') {
		snprintf(out, len, "no battery node");
		return;
	}
	for (a = 0; a < sizeof(attrs) / sizeof(attrs[0]); a++) {
		char rel[512];
		char buf[64];
		size_t n, i;
		int w;

		if (snprintf(rel, sizeof(rel), "%s/%s/%s", paths->power_supply_dir,
			     node, attrs[a]) >= (int)sizeof(rel))
			continue;
		if (pd_read_file(paths->root, rel, buf, sizeof(buf)) < 0)
			continue;
		n = strlen(buf);
		while (n > 0 && (buf[n - 1] == '\n' || buf[n - 1] == '\r' ||
				 buf[n - 1] == ' ' || buf[n - 1] == '\t'))
			buf[--n] = '\0';
		if (n == 0)
			continue;
		found = 1;
		/* "Not charging" keeps the line one token per reading. */
		for (i = 0; i < n; i++)
			if (buf[i] == ' ')
				buf[i] = '_';
		w = snprintf(out + used, len - used, "%s%s=%s",
			     used ? " " : "", attrs[a], buf);
		if (w < 0 || (size_t)w >= len - used) {
			/* Whole tokens or none: drop what did not fit. */
			out[used] = '\0';
			break;
		}
		used += (size_t)w;
	}
	if (!found)
		snprintf(out, len, "%s offers no readings", node);
}

/* Whether one attribute of one supply node exists at all. */
static int pd_supply_has(const struct pd_paths *paths, const char *node,
			 const char *attr)
{
	char rel[512];

	if (node == NULL || node[0] == '\0')
		return 0;
	if (snprintf(rel, sizeof(rel), "%s/%s/%s", paths->power_supply_dir,
		     node, attr) >= (int)sizeof(rel))
		return 0;
	return pd_file_exists(paths->root, rel);
}

int pd_supply_online(const struct pd_paths *paths, const char *node)
{
	int v = pd_supply_int(paths, node, "online");

	/* Unknown stays unknown. Every other value is a yes or a no, because
	 * sysfs writes 0 or 1 and a driver that wrote something else is still
	 * saying "there is power" when it is not saying zero. */
	return v == PD_UNKNOWN ? PD_UNKNOWN : (v != 0);
}

/* True when node's type attribute reads exactly the wanted type, trailing
 * newline and spaces aside. The whole value or nothing: "Battery pack" is not
 * "Battery", and Mains, USB and Battery are all supplies under one class. */
static int pd_supply_type_is(const struct pd_paths *paths, const char *node,
			     const char *type)
{
	char rel[512];
	char buf[64];
	size_t n;

	if (snprintf(rel, sizeof(rel), "%s/%s/type", paths->power_supply_dir,
		     node) >= (int)sizeof(rel))
		return 0;
	if (pd_read_file(paths->root, rel, buf, sizeof(buf)) < 0)
		return 0;

	n = strlen(buf);
	while (n > 0 && (buf[n - 1] == '\n' || buf[n - 1] == '\r' ||
			 buf[n - 1] == ' ' || buf[n - 1] == '\t'))
		buf[--n] = '\0';
	return strcmp(buf, type) == 0;
}

enum pd_supply_source pd_find_supply(const struct pd_paths *paths,
				     const char *type, const char *fallback,
				     char *name, size_t len)
{
	char dirpath[1024];
	char best[PD_SUPPLY_NAME_MAX];
	DIR *d;
	struct dirent *ent;
	int have_best = 0;

	if (len == 0)
		return PD_SUPPLY_SRC_NONE;
	name[0] = '\0';
	best[0] = '\0';

	if (paths->power_supply_dir != NULL && paths->power_supply_dir[0] != '\0' &&
	    pd_join(dirpath, sizeof(dirpath), paths->root,
		    paths->power_supply_dir) == 0 &&
	    (d = opendir(dirpath)) != NULL) {
		while ((ent = readdir(d)) != NULL) {
			if (strcmp(ent->d_name, ".") == 0 ||
			    strcmp(ent->d_name, "..") == 0)
				continue;
			/* A directory entry is at most NAME_MAX bytes and best
			 * is NAME_MAX + 1, so this cannot truncate on Linux;
			 * the check is here so that if it ever did, the name
			 * would be skipped rather than half-copied into a path
			 * that would then read the wrong node. */
			if (strlen(ent->d_name) >= sizeof(best))
				continue;
			if (!pd_supply_type_is(paths, ent->d_name, type))
				continue;
			/* readdir order is whatever the filesystem feels like,
			 * so the lowest name wins and two runs on one device
			 * agree. The launcher sorts for the same reason. */
			if (!have_best || strcmp(ent->d_name, best) < 0) {
				snprintf(best, sizeof(best), "%s", ent->d_name);
				have_best = 1;
			}
		}
		closedir(d);
	}

	if (have_best) {
		if (snprintf(name, len, "%s", best) >= (int)len) {
			name[0] = '\0';
			return PD_SUPPLY_SRC_NONE;
		}
		return PD_SUPPLY_SRC_TYPE;
	}

	if (fallback == NULL || fallback[0] == '\0')
		return PD_SUPPLY_SRC_NONE;
	if (snprintf(name, len, "%s", fallback) >= (int)len) {
		name[0] = '\0';
		return PD_SUPPLY_SRC_NONE;
	}
	return PD_SUPPLY_SRC_NAME;
}

enum pd_supply_source pd_find_battery(const struct pd_paths *paths, char *name,
				       size_t len)
{
	return pd_find_supply(paths, "Battery", paths->battery, name, len);
}

/*
 * Count established sessions on a port in a /proc/net/tcp style file, a line
 * at a time.
 *
 * Reading the whole file into a buffer would put a ceiling on how many
 * connections the machine may have before the ssh inhibit quietly stops
 * working, which is exactly the kind of cap that fails without saying so. A
 * line of either file is a fixed layout well under 512 bytes; a longer one
 * would mean the format is not what this parser is for, so it is skipped
 * loudly rather than half-parsed.
 */
static int pd_count_established_file(const char *root, const char *path, int port,
				     int *malformed)
{
	char full[1024];
	FILE *f;
	char line[512];
	int count = 0;
	int first = 1;

	if (path == NULL || path[0] == '\0')
		return 0;
	if (pd_join(full, sizeof(full), root, path) != 0)
		return 0;

	f = fopen(full, "r");
	if (f == NULL)
		return 0;

	while (fgets(line, sizeof(line), f) != NULL) {
		size_t len = strlen(line);

		if (len > 0 && line[len - 1] != '\n' && !feof(f)) {
			/* The line did not fit. Drain it and count it as a
			 * malformed line so the caller can say so. */
			int c;
			while ((c = fgetc(f)) != EOF && c != '\n')
				;
			if (malformed != NULL)
				(*malformed)++;
			first = 0;
			continue;
		}
		while (len > 0 && (line[len - 1] == '\n' || line[len - 1] == '\r'))
			line[--len] = '\0';

		if (first) {
			first = 0; /* the header */
			continue;
		}
		count += pd_established_line(line, len, port);
	}

	fclose(f);
	return count;
}

int pd_count_ssh_sessions(const struct pd_paths *paths, const struct pd_config *cfg,
			  int *malformed)
{
	int n = 0;

	n += pd_count_established_file(paths->root, paths->proc_net_tcp,
				       cfg->ssh_port, malformed);
	n += pd_count_established_file(paths->root, paths->proc_net_tcp6,
				       cfg->ssh_port, malformed);
	return n;
}

static void pd_cache_supplies(const struct pd_paths *paths,
                              struct pd_supply_cache *cache, long long now_ms)
{
    static const char *types[] = { "Battery", "Mains", "USB" };
    const char *fallback[] = { paths->battery, paths->ac, paths->usb };
    char dirpath[1024], rel[1024], type[64];
    DIR *d;
    struct dirent *ent;
    size_t i, n;
    long long retry = cache->sources[0] == PD_SUPPLY_SRC_TYPE ? 60000 : 5000;
    int valid = cache->initialized && now_ms >= cache->scanned_ms &&
                now_ms - cache->scanned_ms < retry;

    for (i = 0; valid && i < 3; i++)
        if (cache->sources[i] == PD_SUPPLY_SRC_TYPE &&
            !pd_supply_type_is(paths, cache->nodes[i], types[i]))
            valid = 0;
    if (valid)
        return;

    memset(cache->nodes, 0, sizeof(cache->nodes));
    memset(cache->sources, 0, sizeof(cache->sources));
    cache->initialized = 1;
    cache->scanned_ms = now_ms;
    cache->scans++;
    if (paths->power_supply_dir != NULL && paths->power_supply_dir[0] != '\0' &&
        pd_join(dirpath, sizeof(dirpath), paths->root, paths->power_supply_dir) == 0 &&
        (d = opendir(dirpath)) != NULL) {
        while ((ent = readdir(d)) != NULL) {
            if (ent->d_name[0] == '.' || strlen(ent->d_name) >= PD_SUPPLY_NAME_MAX)
                continue;
            if (snprintf(rel, sizeof(rel), "%s/%s/type", paths->power_supply_dir,
                         ent->d_name) >= (int)sizeof(rel) ||
                pd_read_file(paths->root, rel, type, sizeof(type)) < 0)
                continue;
            n = strlen(type);
            while (n > 0 && (type[n-1] == '\n' || type[n-1] == '\r' ||
                            type[n-1] == ' ' || type[n-1] == '\t'))
                type[--n] = '\0';
            for (i = 0; i < 3; i++) {
                if (strcmp(type, types[i]) != 0)
                    continue;
                if (cache->nodes[i][0] == '\0' || strcmp(ent->d_name, cache->nodes[i]) < 0) {
                    snprintf(cache->nodes[i], sizeof(cache->nodes[i]), "%s", ent->d_name);
                    cache->sources[i] = PD_SUPPLY_SRC_TYPE;
                }
            }
        }
        closedir(d);
    }
    for (i = 0; i < 3; i++) {
        if (cache->sources[i] == PD_SUPPLY_SRC_TYPE || fallback[i] == NULL ||
            fallback[i][0] == '\0' || strlen(fallback[i]) >= PD_SUPPLY_NAME_MAX)
            continue;
        snprintf(cache->nodes[i], sizeof(cache->nodes[i]), "%s", fallback[i]);
        cache->sources[i] = PD_SUPPLY_SRC_NAME;
    }
}

void pd_read_env(const struct pd_paths *paths, const struct pd_config *cfg,
                 struct pd_env *env)
{
    struct pd_supply_cache cache = {0};
    pd_read_env_cached(paths, cfg, env, &cache, 0);
}

static int pd_text_is(const struct pd_paths *paths, const char *path,
                      const char *expected)
{
    char text[128];
    long n = pd_read_file(paths->root, path, text, sizeof(text));
    if (n < 0) return 0;
    while (n > 0 && (text[n-1] == '\n' || text[n-1] == '\0')) text[--n] = '\0';
    return (size_t)n == strlen(expected) && memcmp(text, expected, (size_t)n) == 0;
}

/* reMarkable 1's stock kernel has a fuel gauge but no charger supply.
 * Physical computer, wall-charger and unplugged samples establish these
 * states. Full persists after unplugging. Never infer cable state from it,
 * and never wake the USB controller just to read debug registers. */
static void pd_remarkable_power(const struct pd_paths *paths, struct pd_env *env)
{
    const char *state = "/sys/class/udc/ci_hdrc.0/state";
    const char *runtime = "/sys/bus/platform/devices/ci_hdrc.0/power/runtime_status";
    const char *attached[] = { "powered", "default", "addressed", "configured", "suspended" };
    size_t i;
    if (!pd_text_is(paths, "/proc/device-tree/model", "reMarkable 1.0") ||
        env->ac_online != PD_UNKNOWN || env->usb_online != PD_UNKNOWN) return;
    for (i = 0; i < sizeof(attached)/sizeof(attached[0]); i++) {
        if (pd_text_is(paths, state, attached[i])) {
            env->usb_online = 1;
            break;
        }
    }
    if (env->usb_online == PD_UNKNOWN && pd_text_is(paths, state, "not attached") &&
        pd_text_is(paths, runtime, "suspended") && pd_text_is(paths, state, "not attached"))
        env->usb_online = 0;
    snprintf(env->usb_node, sizeof(env->usb_node), "%s", "ci_hdrc.0");
    env->usb_source = PD_SUPPLY_SRC_CONTROLLER;
    env->power_status_unknown = env->usb_online == PD_UNKNOWN;
}

void pd_read_env_cached(const struct pd_paths *paths, const struct pd_config *cfg,
                        struct pd_env *env, struct pd_supply_cache *cache,
                        long long now_ms)
{
	char rel[512];
	char buf[512];
	char node[PD_SUPPLY_NAME_MAX];

	pd_env_init(env);
	pd_cache_supplies(paths, cache, now_ms);

	env->inhibit_file_present = pd_hook_read(paths->root, paths->inhibit_file,
						 &env->inhibit_file_transparent);

	/* The card is somebody else's for as long as this marker is there. */
	env->card_shared = (paths->usb_share_marker != NULL &&
			    paths->usb_share_marker[0] != '\0' &&
			    pd_file_exists(paths->root, paths->usb_share_marker));

	/*
	 * The cable, found by type for the same reason the pack is.
	 *
	 * The stock kernel calls these nodes ac and usb; the mainline kernel
	 * calls the mains one bd71828_ac and has no USB node at all, so for as
	 * long as they were looked up by name a mainline device on the cable
	 * read as off it and idle-suspended while charging (DEVIATIONS 301).
	 * Mains answers on both kernels, which is what makes it the one to
	 * find.
	 *
	 * A node that cannot be read leaves its reading PD_UNKNOWN, which is
	 * not the same as off: the absence of a USB supply on mainline is this
	 * daemon not being able to see the USB cable, not the cable being out.
	 * pd_on_external_power() decides from what can be read.
	 */
	env->ac_source = cache->sources[1];
	snprintf(node, sizeof(node), "%s", cache->nodes[1]);
	snprintf(env->ac_node, sizeof(env->ac_node), "%s", node);
	env->ac_online = pd_supply_online(paths, node);

	env->usb_source = cache->sources[2];
	snprintf(node, sizeof(node), "%s", cache->nodes[2]);
	snprintf(env->usb_node, sizeof(env->usb_node), "%s", node);
	env->usb_online = pd_supply_online(paths, node);

	/* Only the identity is cached; all readings below are fresh each pass. */
	env->battery_source = cache->sources[0];
	snprintf(node, sizeof(node), "%s", cache->nodes[0]);
	snprintf(env->battery_node, sizeof(env->battery_node), "%s", node);

	/*
	 * capacity is read when it is there and NOTHING is derived when it is
	 * not. Deriving a percentage from voltage here would put a third copy
	 * of the device tree's OCV table on the device, next to the kernel's
	 * (mainline patch 0023) and the launcher's, and two mappings of one
	 * table is how the dead one gets read by mistake. An absent capacity
	 * is reported as unknown and said out loud by the daemon instead.
	 * Since round 85 the kernel coulomb-counts (mainline patch 0045) and
	 * publishes a learned charge_full beside it; this daemon still copies
	 * the kernel's numbers and derives nothing from them.
	 */
	env->battery_capacity_present = pd_supply_has(paths, node, "capacity");
	env->battery_capacity = pd_supply_int(paths, node, "capacity");
	env->battery_current_now = pd_supply_int(paths, node, "current_now");
	env->battery_voltage_now = pd_supply_int(paths, node, "voltage_now");
	env->battery_charge_full = pd_supply_int(paths, node, "charge_full");

	if (node[0] != '\0' &&
	    snprintf(rel, sizeof(rel), "%s/%s/status", paths->power_supply_dir,
		     node) < (int)sizeof(rel) &&
	    pd_read_file(paths->root, rel, buf, sizeof(buf)) >= 0)
		env->battery_status = pd_parse_batt_status(buf);

	pd_remarkable_power(paths, env);
	env->ssh_sessions = 0;
	if (cfg->ssh_inhibits)
		env->ssh_sessions = pd_count_ssh_sessions(paths, cfg, NULL);
}

/* ------------------------------------------------------------------------ */
/* Finding another process                                                  */
/* ------------------------------------------------------------------------ */

/* True when every character of name is a digit and there is at least one. */
static int pd_all_digits(const char *name)
{
	size_t i;

	if (name[0] == '\0')
		return 0;
	for (i = 0; name[i] != '\0'; i++)
		if (name[i] < '0' || name[i] > '9')
			return 0;
	return 1;
}

/*
 * argv[0] of PID as a basename, into buf.
 *
 * /proc/PID/cmdline is NUL separated, so the first string in it IS argv[0] and
 * a plain read plus strrchr does the whole job. A kernel thread has an empty
 * cmdline and is skipped by the length check. Returns 0 on success.
 */
static int pd_cmdline_name(const char *proc_dir, const char *root, const char *pid,
			   char *buf, size_t len)
{
	char rel[512];
	char raw[512];
	long n;
	const char *slash;

	if (snprintf(rel, sizeof(rel), "%s/%s/cmdline", proc_dir, pid) >= (int)sizeof(rel))
		return -1;

	n = pd_read_file(root, rel, raw, sizeof(raw));
	if (n <= 0)
		return -1;
	/* pd_read_file NUL terminates, and argv[0] is already NUL terminated
	 * inside the buffer, so raw is argv[0] as it stands. */
	if (raw[0] == '\0')
		return -1;

	slash = strrchr(raw, '/');
	if (slash != NULL)
		slash++;
	else
		slash = raw;

	if (snprintf(buf, len, "%s", slash) >= (int)len)
		return -1;
	return 0;
}

int pd_find_process(const struct pd_paths *paths, const char *name)
{
	return pd_find_process_except(paths, name, -1);
}

int pd_find_process_except(const struct pd_paths *paths, const char *name,
			   int except_pid)
{
	char dirpath[1024];
	DIR *d;
	struct dirent *ent;
	int found = -1;

	if (name == NULL || name[0] == '\0')
		return -1;
	if (paths->proc_dir == NULL || paths->proc_dir[0] == '\0')
		return -1;
	if (pd_join(dirpath, sizeof(dirpath), paths->root, paths->proc_dir) != 0)
		return -1;

	d = opendir(dirpath);
	if (d == NULL)
		return -1;

	while ((ent = readdir(d)) != NULL) {
		char base[256];
		long pid;

		if (!pd_all_digits(ent->d_name))
			continue;
		if (pd_cmdline_name(paths->proc_dir, paths->root, ent->d_name,
				    base, sizeof(base)) != 0)
			continue;
		if (strcmp(base, name) != 0)
			continue;
		pid = strtol(ent->d_name, NULL, 10);
		/* The sleep verb runs from the same binary as the daemon, so
		 * without this it would find itself and signal itself. */
		if (except_pid > 0 && pid == (long)except_pid)
			continue;
		if (pid > 0) {
			found = (int)pid;
			break;
		}
	}

	closedir(d);
	return found;
}

int pd_pm_lock_holder(const struct pd_paths *paths)
{
	/*
	 * One line of "PID DEPTH STAMP" is about forty bytes. The buffer is
	 * generous rather than tight because pd_read_file refuses a file that
	 * does not fit, and a lock refused for being long would read as a free
	 * lock, which is the one answer this must not give by accident.
	 */
	char buf[256];
	char proc[1024];
	int pid;
	int n;

	if (paths == NULL || paths->pm_lock_file == NULL ||
	    paths->pm_lock_file[0] == '\0')
		return 0;
	if (paths->proc_dir == NULL || paths->proc_dir[0] == '\0')
		return 0;
	if (pd_read_file(paths->root, paths->pm_lock_file, buf, sizeof(buf)) < 0)
		return 0;

	pid = pd_pm_lock_pid(buf);
	if (pid <= 0)
		return 0;

	n = snprintf(proc, sizeof(proc), "%s/%d", paths->proc_dir, pid);
	if (n < 0 || (size_t)n >= sizeof(proc))
		return 0;
	if (!pd_file_exists(paths->root, proc))
		return 0;

	return pid;
}
