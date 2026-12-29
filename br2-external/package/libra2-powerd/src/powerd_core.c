/*
 * libra2-powerd core. No I/O, no clock, no processes: see powerd_core.h.
 */

#include "powerd_core.h"

#include <errno.h>
#include <limits.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* ------------------------------------------------------------------------ */
/* Event decoding                                                           */
/* ------------------------------------------------------------------------ */

static uint32_t le32(const unsigned char *p)
{
	return (uint32_t)p[0] | ((uint32_t)p[1] << 8) | ((uint32_t)p[2] << 16) |
	       ((uint32_t)p[3] << 24);
}

static uint16_t le16(const unsigned char *p)
{
	return (uint16_t)((uint16_t)p[0] | ((uint16_t)p[1] << 8));
}

void pd_decode_event(const unsigned char *wire, struct pd_event *ev)
{
	uint32_t raw;

	ev->sec = le32(wire);
	ev->usec = le32(wire + 4);
	ev->type = le16(wire + 8);
	ev->code = le16(wire + 10);

	/* value is signed. Converting through uint32_t and then casting keeps
	 * this defined on a two's complement machine without relying on the
	 * implementation-defined result of an out-of-range signed conversion for
	 * anything the tests would notice. */
	raw = le32(wire + 12);
	if (raw <= (uint32_t)INT32_MAX)
		ev->value = (int32_t)raw;
	else
		ev->value = -(int32_t)(UINT32_MAX - raw) - 1;
}

/* ------------------------------------------------------------------------ */
/* Small parsers                                                            */
/* ------------------------------------------------------------------------ */

static int pd_isspace(int c)
{
	return c == ' ' || c == '\t' || c == '\r' || c == '\n' || c == '\v' ||
	       c == '\f';
}

const char *pd_batt_status_name(enum pd_batt_status s)
{
	switch (s) {
	case PD_BATT_CHARGING:
		return "Charging";
	case PD_BATT_DISCHARGING:
		return "Discharging";
	case PD_BATT_FULL:
		return "Full";
	case PD_BATT_NOT_CHARGING:
		return "Not charging";
	case PD_BATT_UNKNOWN:
	default:
		return "Unknown";
	}
}

const char *pd_supply_source_name(enum pd_supply_source s)
{
	switch (s) {
	case PD_SUPPLY_SRC_TYPE:
		return "type";
	case PD_SUPPLY_SRC_NAME:
		return "name";
	case PD_SUPPLY_SRC_NONE:
	default:
		return "nothing";
	}
}

enum pd_batt_status pd_parse_batt_status(const char *text)
{
	const char *p = text;
	size_t n;

	if (p == NULL)
		return PD_BATT_UNKNOWN;
	while (*p != '\0' && pd_isspace((unsigned char)*p))
		p++;

	n = strlen(p);
	while (n > 0 && pd_isspace((unsigned char)p[n - 1]))
		n--;

	/* The five strings the kernel's power_supply class defines. */
	if (n == 8 && strncmp(p, "Charging", n) == 0)
		return PD_BATT_CHARGING;
	if (n == 11 && strncmp(p, "Discharging", n) == 0)
		return PD_BATT_DISCHARGING;
	if (n == 4 && strncmp(p, "Full", n) == 0)
		return PD_BATT_FULL;
	if (n == 12 && strncmp(p, "Not charging", n) == 0)
		return PD_BATT_NOT_CHARGING;
	return PD_BATT_UNKNOWN;
}

int pd_parse_int(const char *text, int *out)
{
	const char *p = text;
	char *end = NULL;
	long v;

	if (p == NULL || out == NULL)
		return -1;
	while (*p != '\0' && pd_isspace((unsigned char)*p))
		p++;
	if (*p == '\0')
		return -1;

	errno = 0;
	v = strtol(p, &end, 10);
	if (end == p)
		return -1;
	if (errno == ERANGE)
		return -1;
	while (*end != '\0' && pd_isspace((unsigned char)*end))
		end++;
	if (*end != '\0')
		return -1;
	if (v > INT_MAX || v < INT_MIN)
		return -1;

	*out = (int)v;
	return 0;
}

/*
 * The first field of pm's lock file, as a pid. The header carries the format
 * and what each refusal means.
 *
 * Written out rather than handed to strtol so that the rule about what may
 * follow the number is in one visible place: a pid ends at a space, a tab, a
 * newline or the end of the text, and nothing else. "12x" is not a pid and
 * neither is "-1", and both are somebody else's file rather than pm's.
 */
int pd_pm_lock_pid(const char *text)
{
	const char *p = text;
	long v = 0;
	int digits = 0;

	if (p == NULL)
		return -1;
	while (*p == ' ' || *p == '\t')
		p++;
	while (*p >= '0' && *p <= '9') {
		/* long is only 32 bits on the Kobo: check before multiplying. */
		if (v > (INT_MAX - (*p - '0')) / 10)
			return -1;
		v = v * 10 + (*p - '0');
		digits++;
		p++;
	}
	if (digits == 0)
		return -1;
	if (*p != '\0' && *p != ' ' && *p != '\t' && *p != '\n' && *p != '\r')
		return -1;
	if (v <= 0)
		return -1;
	return (int)v;
}

/*
 * /proc/net/tcp and /proc/net/tcp6 both look like
 *
 *   sl  local_address rem_address   st tx_queue:rx_queue ...
 *    0: 00000000:0016 00000000:0000 0A 00000000:00000000 ...
 *
 * so the fields wanted are index 1 (local_address) and index 3 (state). The
 * address half of field 1 is 8 hex digits for IPv4 and 32 for IPv6; only the
 * part after the colon is read here, so one parser covers both files.
 */
int pd_established_line(const char *line, size_t len, int port)
{
	const char *p = line;
	const char *end = line + len;
	int field = 0;
	long local_port = -1;
	long state = -1;

	while (p < end) {
		const char *tok;
		while (p < end && pd_isspace((unsigned char)*p))
			p++;
		if (p >= end)
			break;
		tok = p;
		while (p < end && !pd_isspace((unsigned char)*p))
			p++;

		if (field == 1) {
			const char *colon = memchr(tok, ':', (size_t)(p - tok));
			if (colon != NULL)
				local_port = strtol(colon + 1, NULL, 16);
		} else if (field == 3) {
			state = strtol(tok, NULL, 16);
		}
		field++;
		if (field > 3)
			break;
	}

	/* 0x01 is TCP_ESTABLISHED. 0x0A is TCP_LISTEN, which is what the ssh
	 * daemon's own listening socket looks like: counting that would inhibit
	 * idle suspend forever. */
	return (local_port == (long)port && state == 0x01) ? 1 : 0;
}

int pd_count_established(const char *proc_net_tcp, int port)
{
	const char *line = proc_net_tcp;
	int count = 0;
	int first_line = 1;

	if (line == NULL)
		return 0;

	while (*line != '\0') {
		const char *eol = strchr(line, '\n');
		size_t len = (eol != NULL) ? (size_t)(eol - line) : strlen(line);

		if (first_line)
			first_line = 0; /* the header line, which names the columns */
		else
			count += pd_established_line(line, len, port);

		if (eol == NULL)
			break;
		line = eol + 1;
	}

	return count;
}

/* ------------------------------------------------------------------------ */
/* Config                                                                   */
/* ------------------------------------------------------------------------ */

void pd_config_defaults(struct pd_config *cfg)
{
	memset(cfg, 0, sizeof(*cfg));
	/*
	 * The two timers, and the numbers are layout.conf's:
	 * POWER_SLEEP_AFTER_MINUTES and POWER_POWEROFF_AFTER_MINUTES. The two
	 * files are checked against each other by tests/46-powerd-core.sh, so a
	 * default that moves in one and not the other fails rather than
	 * disagreeing quietly.
	 *
	 * Ten minutes is what this daemon has slept after since round 2b.
	 * Sixty is the shortest whole hour, six times the sleep timer so the
	 * two cannot collide, and long enough that a reader who put the device
	 * down to make lunch comes back to their book rather than to a boot.
	 * Stock's own Energy saving page is NOT the authority here and this
	 * says so: it is named on the Settings root in the reference shots
	 * (kobostockui IMG_2543) and the page itself was never photographed, so
	 * the values on it are not written down anywhere in this repository.
	 */
	cfg->idle_minutes = 10;
	/*
	 * On by default, because stock does it and stock is the reference
	 * authority for this board. Fifteen seconds of quiet is stock's own
	 * order of magnitude: its idle cycle surfaces every 79 s, so a quiet
	 * period far longer than that would idle less often than the device it
	 * is copying.
	 */
	cfg->transparent_idle = 1;
	cfg->transparent_idle_seconds = 15;
	cfg->power_off_minutes = 60;
	/*
	 * ON THE CABLE, THE DEVICE STILL SLEEPS, and that changed in round 14d.
	 *
	 * It was off until then, so a plugged-in device stayed awake for ever.
	 * Stock does not behave that way: a charger stops nothing, and a reader
	 * who leaves a Kobo charging overnight finds it asleep in the morning
	 * rather than awake with the panel lit. The reason to keep the key is
	 * the field session: "suspend_on_power = no" is how somebody working
	 * over the USB cable stops the device sleeping under them, and
	 * ssh_inhibits already covers the case where they are actually typing.
	 *
	 * The power-off timer is the other way round and has no key: it does
	 * not fire on external power at all. See pd_timer_hold.
	 */
	cfg->suspend_on_power = 1;
	cfg->ssh_inhibits = 1;
	cfg->ssh_port = 22;
	cfg->low_battery_warn_percent = 5;
	cfg->low_battery_off_percent = 2;
	cfg->low_battery_off_max_voltage_uv = 3750000;
	cfg->battery_log_minutes = 5;
	/* KOReader treats a press held past two seconds as the hardware poweroff
	 * gesture rather than a sleep request, and so does the stock firmware.
	 * The spec says the same: long press is not ours. */
	cfg->long_press_ms = 2000;
	cfg->debounce_ms = 400;
	/* One second. The window opens at the resume now rather than after it,
	 * so it no longer has to cover pm's way back up. See the field in the
	 * header. */
	cfg->resume_settle_ms = 1000;
	cfg->poll_seconds = 5;
	cfg->wifi_on_suspend = PD_WIFI_DOWN;
	cfg->cover_sleeps = 1;
	cfg->use_state_extended = 0;
}

#if defined(__GNUC__)
__attribute__((format(printf, 3, 4)))
#endif
static void pd_warn(pd_warn_fn warn, void *ctx, const char *fmt, ...)
{
	char msg[320];
	va_list ap;

	if (warn == NULL)
		return;
	va_start(ap, fmt);
	vsnprintf(msg, sizeof(msg), fmt, ap);
	va_end(ap);
	warn(ctx, msg);
}

static int pd_parse_bool(const char *v, int *out)
{
	if (strcmp(v, "yes") == 0 || strcmp(v, "true") == 0 ||
	    strcmp(v, "on") == 0 || strcmp(v, "1") == 0) {
		*out = 1;
		return 0;
	}
	if (strcmp(v, "no") == 0 || strcmp(v, "false") == 0 ||
	    strcmp(v, "off") == 0 || strcmp(v, "0") == 0) {
		*out = 0;
		return 0;
	}
	return -1;
}

struct pd_int_key {
	const char *name;
	size_t offset;
	int min;
	int max;
	const char *unit;
	/*
	 * Whether the word "never" is a value for this key, meaning 0.
	 *
	 * Only the two timers take it, and they take it because it is the word
	 * on the launcher's own rows. A reader who sets "Sleep after" to Never
	 * and then opens power.conf on a computer should find the same word
	 * they chose, not a zero they have to look up. 0 keeps working, and
	 * that is not a fallback either: it is what the file has meant since
	 * round 2b and there are power.conf files with it in.
	 */
	int allow_never;
};

#define PD_INT_KEY(field, min, max, unit) \
	{ #field, offsetof(struct pd_config, field), (min), (max), (unit), 0 }

#define PD_TIMER_KEY(field, max) \
	{ #field, offsetof(struct pd_config, field), 0, (max), \
	  "minutes, or the word never", 1 }

/* The one spelling of "off" the two timers accept in words. One spelling and
 * not a family of them: the launcher writes this file, the row says Never, and
 * a set of synonyms is a set of ways for the file and the page to disagree. */
#define PD_NEVER_WORD "never"

/*
 * Ranges here are limits of meaning, not arbitrary caps: a percentage cannot
 * exceed 100, a poll interval below a second would spin, and a debounce
 * window of a whole minute would swallow real presses. The upper ends are
 * generous on purpose so nobody has to patch C to try something.
 */
static const struct pd_int_key pd_int_keys[] = {
	PD_TIMER_KEY(idle_minutes, 100000),
	PD_TIMER_KEY(power_off_minutes, 100000),
	PD_INT_KEY(ssh_port, 1, 65535, "TCP port"),
	PD_INT_KEY(low_battery_warn_percent, 0, 100, "percent"),
	PD_INT_KEY(low_battery_off_percent, 0, 100, "percent"),
	PD_INT_KEY(low_battery_off_max_voltage_uv, 0, 5000000, "microvolts, 0 disables"),
	PD_INT_KEY(battery_log_minutes, 0, 100000, "minutes, 0 disables"),
	PD_INT_KEY(long_press_ms, 100, 60000, "milliseconds"),
	PD_INT_KEY(debounce_ms, 0, 10000, "milliseconds"),
	PD_INT_KEY(resume_settle_ms, 0, 60000, "milliseconds"),
	PD_INT_KEY(poll_seconds, 1, 3600, "seconds"),
	PD_INT_KEY(transparent_idle_seconds, 2, 3600, "seconds")
	/* screen_row was the last entry here until round 7f. See powerd_core.h. */
};

static const char *const pd_bool_names[] = { "suspend_on_power", "ssh_inhibits",
					     "cover_sleeps", "use_state_extended",
					     "transparent_idle" };

static int *pd_bool_field(struct pd_config *cfg, const char *name)
{
	if (strcmp(name, "suspend_on_power") == 0)
		return &cfg->suspend_on_power;
	if (strcmp(name, "ssh_inhibits") == 0)
		return &cfg->ssh_inhibits;
	if (strcmp(name, "cover_sleeps") == 0)
		return &cfg->cover_sleeps;
	if (strcmp(name, "use_state_extended") == 0)
		return &cfg->use_state_extended;
	if (strcmp(name, "transparent_idle") == 0)
		return &cfg->transparent_idle;
	return NULL;
}

int pd_config_parse(struct pd_config *cfg, const char *text,
		    pd_warn_fn warn, void *warn_ctx,
		    struct pd_config_report *report)
{
	struct pd_config_report local;
	const char *line = text;
	int lineno = 0;

	memset(&local, 0, sizeof(local));
	if (text == NULL) {
		if (report != NULL)
			*report = local;
		return 0;
	}

	/* A UTF-8 BOM, which is what Windows Notepad puts at the front of a file
	 * it saved as UTF-8. The config lives on a FAT partition that is edited
	 * from other people's computers; a BOM is not an error. */
	if ((unsigned char)line[0] == 0xEF && (unsigned char)line[1] == 0xBB &&
	    (unsigned char)line[2] == 0xBF)
		line += 3;

	while (*line != '\0') {
		const char *eol = strchr(line, '\n');
		size_t len = (eol != NULL) ? (size_t)(eol - line) : strlen(line);
		char buf[512];
		char *key, *value, *eq, *p;
		size_t i;
		int handled = 0;

		lineno++;
		local.lines++;

		if (len >= sizeof(buf)) {
			local.errors++;
			pd_warn(warn, warn_ctx,
				"power.conf line %d is %lu bytes long, which is longer than any setting: ignored",
				lineno, (unsigned long)len);
			goto next;
		}
		memcpy(buf, line, len);
		buf[len] = '\0';

		/* CRLF from a Windows or a DOS editor. Trailing whitespace too. */
		while (len > 0 && pd_isspace((unsigned char)buf[len - 1]))
			buf[--len] = '\0';

		key = buf;
		while (*key != '\0' && pd_isspace((unsigned char)*key))
			key++;
		if (*key == '\0' || *key == '#')
			goto next;

		eq = strchr(key, '=');
		if (eq == NULL) {
			local.errors++;
			pd_warn(warn, warn_ctx,
				"power.conf line %d has no '=' and is not a comment: \"%s\"",
				lineno, key);
			goto next;
		}
		*eq = '\0';
		value = eq + 1;

		p = key + strlen(key);
		while (p > key && pd_isspace((unsigned char)p[-1]))
			*--p = '\0';
		while (*value != '\0' && pd_isspace((unsigned char)*value))
			value++;
		p = value + strlen(value);
		while (p > value && pd_isspace((unsigned char)p[-1]))
			*--p = '\0';

		if (*key == '\0') {
			local.errors++;
			pd_warn(warn, warn_ctx,
				"power.conf line %d has an empty key", lineno);
			goto next;
		}

		for (i = 0; i < sizeof(pd_int_keys) / sizeof(pd_int_keys[0]); i++) {
			const struct pd_int_key *k = &pd_int_keys[i];
			int v;

			if (strcmp(key, k->name) != 0)
				continue;
			handled = 1;
			if (k->allow_never && strcmp(value, PD_NEVER_WORD) == 0) {
				*(int *)((char *)cfg + k->offset) = 0;
				local.keys_set++;
				break;
			}
			if (pd_parse_int(value, &v) != 0) {
				local.errors++;
				pd_warn(warn, warn_ctx,
					"power.conf line %d: %s wants a whole number (%s), got \"%s\" - keeping the default",
					lineno, k->name, k->unit, value);
				break;
			}
			if (v < k->min || v > k->max) {
				local.errors++;
				pd_warn(warn, warn_ctx,
					"power.conf line %d: %s = %d is outside %d..%d (%s) - keeping the default",
					lineno, k->name, v, k->min, k->max, k->unit);
				break;
			}
			*(int *)((char *)cfg + k->offset) = v;
			local.keys_set++;
			break;
		}
		if (handled)
			goto next;

		for (i = 0; i < sizeof(pd_bool_names) / sizeof(pd_bool_names[0]); i++) {
			int *field;

			if (strcmp(key, pd_bool_names[i]) != 0)
				continue;
			handled = 1;
			field = pd_bool_field(cfg, key);
			if (field == NULL || pd_parse_bool(value, field) != 0) {
				local.errors++;
				pd_warn(warn, warn_ctx,
					"power.conf line %d: %s wants yes or no, got \"%s\" - keeping the default",
					lineno, key, value);
				break;
			}
			local.keys_set++;
			break;
		}
		if (handled)
			goto next;

		if (strcmp(key, "wifi_on_suspend") == 0) {
			if (strcmp(value, "down") == 0) {
				cfg->wifi_on_suspend = PD_WIFI_DOWN;
				local.keys_set++;
			} else if (strcmp(value, "keep") == 0) {
				cfg->wifi_on_suspend = PD_WIFI_KEEP;
				local.keys_set++;
			} else {
				local.errors++;
				pd_warn(warn, warn_ctx,
					"power.conf line %d: wifi_on_suspend wants down or keep, got \"%s\" - keeping the default",
					lineno, value);
			}
			goto next;
		}

		local.errors++;
		pd_warn(warn, warn_ctx,
			"power.conf line %d: no setting called \"%s\" - ignored",
			lineno, key);

	next:
		if (eol == NULL)
			break;
		line = eol + 1;
	}

	if (report != NULL)
		*report = local;
	return local.errors;
}

/*
 * A timer as it is written down: the number of minutes, or the word.
 *
 * The dump is what pm's shell parser is compared against key for key
 * (tests/47-power.sh), and it is what a person reads out of "pm status", so a
 * timer that is off prints the word the file accepts rather than a zero the
 * reader has to interpret.
 */
static const char *pd_minutes_word(int minutes, char *buf, size_t len)
{
	if (minutes <= 0)
		return PD_NEVER_WORD;
	snprintf(buf, len, "%d", minutes);
	return buf;
}

int pd_config_dump(const struct pd_config *cfg, char *buf, size_t len)
{
	char sleep_after[16];
	char power_off_after[16];
	int n = snprintf(buf, len,
			 "idle_minutes=%s\n"
			 "power_off_minutes=%s\n"
			 "suspend_on_power=%s\n"
			 "ssh_inhibits=%s\n"
			 "ssh_port=%d\n"
			 "low_battery_warn_percent=%d\n"
			 "low_battery_off_percent=%d\n"
			 "low_battery_off_max_voltage_uv=%d\n"
			 "battery_log_minutes=%d\n"
			 "long_press_ms=%d\n"
			 "debounce_ms=%d\n"
			 "resume_settle_ms=%d\n"
			 "poll_seconds=%d\n"
			 "wifi_on_suspend=%s\n"
			 "cover_sleeps=%s\n"
			 "use_state_extended=%s\n"
			 "transparent_idle=%s\n"
			 "transparent_idle_seconds=%d\n",
			 pd_minutes_word(cfg->idle_minutes, sleep_after,
					 sizeof(sleep_after)),
			 pd_minutes_word(cfg->power_off_minutes, power_off_after,
					 sizeof(power_off_after)),
			 cfg->suspend_on_power ? "yes" : "no",
			 cfg->ssh_inhibits ? "yes" : "no",
			 cfg->ssh_port,
			 cfg->low_battery_warn_percent,
			 cfg->low_battery_off_percent,
			 cfg->low_battery_off_max_voltage_uv,
			 cfg->battery_log_minutes,
			 cfg->long_press_ms,
			 cfg->debounce_ms,
			 cfg->resume_settle_ms,
			 cfg->poll_seconds,
			 cfg->wifi_on_suspend == PD_WIFI_KEEP ? "keep" : "down",
			 cfg->cover_sleeps ? "yes" : "no",
			 cfg->use_state_extended ? "yes" : "no",
			 cfg->transparent_idle ? "yes" : "no",
			 cfg->transparent_idle_seconds);
	if (n < 0 || (size_t)n >= len)
		return -1;
	return n;
}

/* ------------------------------------------------------------------------ */
/* Round 85: gauge.state                                                    */
/* ------------------------------------------------------------------------ */

int pd_gauge_check(int uah)
{
	return 9999999 - uah;
}

int pd_gauge_parse(const char *text, int *uah, const char **reason)
{
	char line[128];
	char *fields[8];
	char *p;
	int n = 0;
	int value, check;
	size_t len;

	*uah = PD_UNKNOWN;
	if (text == NULL || text[0] == '\0') {
		*reason = "empty";
		return -1;
	}
	len = strcspn(text, "\n");
	if (len >= sizeof(line)) {
		*reason = "line too long";
		return -1;
	}
	memcpy(line, text, len);
	line[len] = '\0';
	/* CRLF: the file is read on other people's computers. */
	while (len > 0 && (line[len - 1] == '\r' || line[len - 1] == ' ' ||
			   line[len - 1] == '\t'))
		line[--len] = '\0';

	p = line;
	while (*p != '\0') {
		while (*p == ' ' || *p == '\t')
			p++;
		if (*p == '\0')
			break;
		if (n >= 8) {
			*reason = "more than five fields";
			return -1;
		}
		fields[n++] = p;
		while (*p != '\0' && *p != ' ' && *p != '\t')
			p++;
		if (*p != '\0')
			*p++ = '\0';
	}
	if (n != 5) {
		*reason = n < 5 ? "fewer than five fields, probably a torn write" :
				  "more than five fields";
		return -1;
	}
	if (strcmp(fields[0], "libra2-gauge") != 0) {
		*reason = "not a libra2-gauge line";
		return -1;
	}
	if (strcmp(fields[1], "1") != 0) {
		*reason = "not version 1";
		return -1;
	}
	if (pd_parse_int(fields[2], &value) != 0 || value < PD_GAUGE_MIN_UAH ||
	    value > PD_GAUGE_MAX_UAH) {
		*reason = "charge_full is not a whole number of uAh between 750000 and 1950000";
		return -1;
	}
	if (pd_parse_int(fields[4], &check) != 0 ||
	    check != pd_gauge_check(value)) {
		*reason = "the check field does not match charge_full";
		return -1;
	}
	*uah = value;
	*reason = NULL;
	return 0;
}

/* ------------------------------------------------------------------------ */
/* Environment                                                              */
/* ------------------------------------------------------------------------ */

void pd_env_init(struct pd_env *env)
{
	memset(env, 0, sizeof(*env));
	/* Unknown, not off the cable. A zero here would be this daemon saying
	 * the device is unplugged on a kernel it has not even looked at yet. */
	env->ac_online = PD_UNKNOWN;
	env->usb_online = PD_UNKNOWN;
	env->ac_source = PD_SUPPLY_SRC_NONE;
	env->usb_source = PD_SUPPLY_SRC_NONE;
	env->ac_node[0] = '\0';
	env->usb_node[0] = '\0';
	env->battery_capacity = PD_UNKNOWN;
	env->battery_capacity_present = 0;
	env->battery_status = PD_BATT_UNKNOWN;
	env->battery_current_now = PD_UNKNOWN;
	env->battery_voltage_now = PD_UNKNOWN;
	env->battery_charge_full = PD_UNKNOWN;
	env->battery_source = PD_SUPPLY_SRC_NONE;
	env->battery_node[0] = '\0';
}

int pd_on_external_power(const struct pd_env *env)
{
	/* Compared against 1 rather than tested for truth, because PD_UNKNOWN
	 * is -1 and -1 is true in C. That one line is the difference between a
	 * mainline device that idle-suspends and one that never does. */
	return env->ac_online == 1 || env->usb_online == 1;
}

/* ------------------------------------------------------------------------ */
/* The state machine                                                        */
/* ------------------------------------------------------------------------ */

const char *pd_poweroff_reason_name(enum pd_poweroff_reason r)
{
	switch (r) {
	case PD_POWEROFF_BATTERY:
		return "battery";
	case PD_POWEROFF_TIMER:
		return "timer";
	case PD_POWEROFF_NONE:
	default:
		return "none";
	}
}

const char *pd_suspend_reason_name(enum pd_suspend_reason r)
{
	switch (r) {
	case PD_SUSPEND_BUTTON:
		return "button";
	case PD_SUSPEND_IDLE:
		return "idle";
	case PD_SUSPEND_COVER:
		return "cover";
	case PD_SUSPEND_REQUEST:
		return "request";
	case PD_SUSPEND_ALARM:
		return "alarm";
	case PD_SUSPEND_NONE:
	default:
		return "none";
	}
}

void pd_core_init(struct pd_core *c, const struct pd_config *cfg, long long now_ms)
{
	memset(c, 0, sizeof(*c));
	c->cfg = *cfg;
	c->last_activity_ms = now_ms;
	/* Deliberately not now_ms: the first decide() should write one battery
	 * line, so there is a reading in the log from the moment powerd started
	 * rather than one battery_log_minutes later. */
	c->last_battery_log_ms = LLONG_MIN;
	/* No mid push has ever arrived, which is not the same as one having
	 * arrived at time zero. See last_midpush_ms in the header. */
	c->last_midpush_ms = LLONG_MIN;
	/* No clock gap has been handed in, which is not the same as a gap of
	 * zero: a daemon started on a device that has already slept today has a
	 * gap of minutes and nothing to compare it with. */
	c->sleep_offset_ms = LLONG_MIN;
	c->warn_floor = 101;
	c->last_inhibit = NULL;
	/* Nothing has told us where the cover is, and that is not the same as
	 * an open one. See cover_known in the header. */
	c->cover_known = 0;
	c->cover_closed = 0;
}

/*
 * Somebody is here, now: both clocks start again.
 *
 * One function, called from every place that decides a person did something,
 * so there is exactly one definition of what an activity does to the state.
 * Clearing carried_idle_ms is the half that matters: without it the power-off
 * timer would go on counting a sleep the reader has already ended.
 */
static void pd_activity(struct pd_core *c, long long now_ms)
{
	c->last_activity_ms = now_ms;
	c->carried_idle_ms = 0;
	c->transparent_idle_ms = 0;
	/*
	 * And whatever the alarm was going to do, it is not doing it now.
	 *
	 * pd_decide consumes this flag on its own anyway, but an event can
	 * arrive between the resume that set it and the pass that would read
	 * it, and a device that went back to sleep in the hand of somebody who
	 * had just touched it would be the worst thing this round could ship.
	 */
	c->alarm_wake_pending = 0;
}

void pd_core_notice_activity(struct pd_core *c, long long now_ms)
{
	c->activity_notices++;
	pd_activity(c, now_ms);
}

void pd_core_notice_turned(struct pd_core *c, long long now_ms)
{
	c->turn_wakes++;
	pd_activity(c, now_ms);
}

void pd_core_notice_slept(struct pd_core *c, long long slept_ms)
{
	if (slept_ms <= 0)
		return;
	c->carried_idle_ms += slept_ms;
}

int pd_core_request_sleep(struct pd_core *c, long long now_ms)
{
	/*
	 * Inside the resume settle window, and dropped. The header carries the
	 * argument; the short of it is that the press which ended the last
	 * sleep reaches the app in front as well as this daemon, and a request
	 * in the first second of being awake is that press coming back.
	 */
	if (now_ms < c->ignore_input_until_ms)
		return 0;

	c->pending_request_suspend = 1;
	return 1;
}

void pd_core_notice_alarm_wake(struct pd_core *c)
{
	c->alarm_wake_pending = 1;
}

int pd_core_cover_state(const struct pd_core *c)
{
	if (!c->cover_known)
		return PD_UNKNOWN;
	return c->cover_closed ? 1 : 0;
}

void pd_core_notice_suspend_start(struct pd_core *c)
{
	c->own_suspend_running = 1;
}

void pd_core_notice_resume(struct pd_core *c, long long now_ms)
{
	long long already_idle = now_ms - c->last_activity_ms;

	/*
	 * The suspend this caller was running has returned, so the half of the
	 * rule that covers it closes here and the settle window below opens.
	 * Set unconditionally: a resume noticed without a suspend start is the
	 * foreign sleep of pd_core_notice_clocks, which never opened one.
	 */
	c->own_suspend_running = 0;

	/*
	 * The idle that had already run up is carried, not dropped.
	 *
	 * The sleep timer starts again from here, because the reader is
	 * entitled to their whole ten minutes on a device that has just woken.
	 * The power-off timer is counting how long they have been away, and
	 * they have been away since before the sleep, so the ten minutes that
	 * caused the sleep are part of the hour.
	 */
	if (already_idle > 0)
		c->carried_idle_ms += already_idle;

	c->last_activity_ms = now_ms;
	c->ignore_input_until_ms = now_ms + c->cfg.resume_settle_ms;
	c->transparent_idle_ms = 0;
	c->key_down = 0;
	c->key_down_ms = 0;
	c->pending_button_suspend = 0;
	c->pending_button_ms = 0;
	/*
	 * Both of the other ways in are cleared as well, and for the same
	 * reason the button is: whatever asked for the sleep we have just come
	 * back from has had its answer, and a flag still set here would put the
	 * device straight back to sleep.
	 *
	 * cover_known and cover_closed are deliberately NOT cleared. They are
	 * where the cover is, and the cover did not move because the device
	 * woke up.
	 */
	c->pending_cover_suspend = 0;
	c->pending_request_suspend = 0;
	/*
	 * Cleared here and set again afterwards by the caller, when the caller
	 * has the numbers to say the alarm ran. The order is deliberate: a
	 * resume is what makes the question current, so an answer left over
	 * from an earlier one must not survive it.
	 */
	c->alarm_wake_pending = 0;
	c->last_inhibit = NULL;
}

void pd_core_baseline_clocks(struct pd_core *c, long long offset_ms)
{
	c->sleep_offset_ms = offset_ms;
}

long long pd_core_notice_transparent_resume(struct pd_core *c, long long offset_ms)
{
	long long slept;
	if (c->sleep_offset_ms == LLONG_MIN) {
		c->sleep_offset_ms = offset_ms;
		return 0;
	}
	if (offset_ms <= c->sleep_offset_ms ||
	    offset_ms - c->sleep_offset_ms <= 10)
		return 0;
	slept = offset_ms - c->sleep_offset_ms;
	c->sleep_offset_ms = offset_ms;
	pd_core_notice_slept(c, slept);
	c->transparent_idle_ms += slept;
	return slept;
}

long long pd_core_notice_clocks(struct pd_core *c, long long offset_ms,
				long long now_ms)
{
	long long slept;

	if (c->sleep_offset_ms == LLONG_MIN) {
		c->sleep_offset_ms = offset_ms;
		return 0;
	}

	slept = offset_ms - c->sleep_offset_ms;
	/* Clock reads are not simultaneous. Keep the high-water mark: a
	 * delayed monotonic read must not lower the baseline and manufacture
	 * a sleep when the next sample recovers. Millisecond rounding also
	 * contributes one millisecond of noise. The pm lock covers immediate
	 * wake presses even for sleeps below this tolerance. */
	if (slept <= 10)
		return 0;
	c->sleep_offset_ms = offset_ms;

	/*
	 * The same two notices a sleep this core ran itself gets, in the same
	 * order and for the same reasons: the sleep is time the reader was
	 * away, and the resume restarts the idle clock, clears every pending
	 * request and opens the settle window that the wake press is about to
	 * arrive in.
	 */
	pd_core_notice_slept(c, slept);
	pd_core_notice_resume(c, now_ms);
	return slept;
}

int pd_core_notice_pm_lock(struct pd_core *c, int holder_pid, long long now_ms)
{
	if (holder_pid > 0) {
		c->pm_lock_held = 1;
		return 0;
	}

	if (!c->pm_lock_held)
		return 0;

	c->pm_lock_held = 0;

	/*
	 * The same notice this core gives a sleep the caller ran itself, at the
	 * moment its child returned, and for the same reason: the press that
	 * ended that sleep is delivered to this daemon as well as to the app in
	 * front, and the app in front may not have taken the key back yet.
	 *
	 * pd_core_notice_slept is deliberately NOT called. The clock gap has
	 * already counted those seconds towards the power-off timer, and this
	 * core has no way to know how many they were.
	 */
	pd_core_notice_resume(c, now_ms);
	return 1;
}

void pd_core_notice_battery_logged(struct pd_core *c, long long now_ms)
{
	c->last_battery_log_ms = now_ms;
}

/*
 * The sleep cover, which is a switch and therefore a state.
 *
 * Three things make this different from the power key, and all three are the
 * reason it is handled before the settle window rather than inside it.
 *
 *   - A switch reports where it IS, not what somebody did. The kernel can
 *     repeat the current state at any time, and a repeat must decide nothing.
 *     So only a CHANGE is a request, and the state is carried in the core.
 *   - The event that says the cover was opened is the very event the settle
 *     window is there to swallow, because opening the cover is what woke the
 *     device. Swallowing it would leave this core believing the cover is still
 *     shut, and the next real close would then look like a repeat and sleep
 *     nothing. So the state is ADOPTED inside the window and only the decision
 *     is suppressed.
 *   - Chatter. A magnet passing the sensor can make several transitions in a
 *     few milliseconds, and debounce_ms already exists for exactly that on the
 *     button, measured against the same clock.
 */
static void pd_handle_cover(struct pd_core *c, const struct pd_event *ev,
			    long long now_ms)
{
	int closed = ev->value != 0;
	int changed = !c->cover_known || closed != c->cover_closed;
	/* The suspend this daemon is running counts as settling too, and for
	 * the same reason: what arrives inside it is the gesture that is about
	 * to end the sleep. Round 14p. */
	int settling = c->own_suspend_running ||
		       now_ms < c->ignore_input_until_ms;

	c->cover_known = 1;
	c->cover_closed = closed;

	if (!changed)
		return;
	if (settling)
		return;

	if (!closed) {
		/* Opened. A person did that, so the idle clock restarts, and
		 * any close still waiting to be acted on is withdrawn: shut and
		 * opened again inside one poll is a reader who changed their
		 * mind, not a sleep. */
		c->pending_cover_suspend = 0;
		pd_activity(c, now_ms);
		return;
	}

	if (!c->cfg.cover_sleeps) {
		/* The state is still tracked above, so the next OPEN is still
		 * seen as the change it is. What a close does here is count as
		 * activity, because a hand moved the cover, and a device whose
		 * cover was just shut should not idle-suspend a second later
		 * as though nobody were there. */
		pd_activity(c, now_ms);
		return;
	}

	if (c->cfg.debounce_ms > 0 && c->last_suspend_action_ms > 0 &&
	    now_ms - c->last_suspend_action_ms < c->cfg.debounce_ms)
		return;

	c->pending_cover_suspend = 1;
}

static void pd_handle_event(struct pd_core *c, const struct pd_event *ev,
			    long long now_ms)
{
	c->events_seen++;

	if (ev->type > PD_EV_MAX) {
		c->implausible_events++;
		return;
	}

	/* EV_SYN is a frame separator, not a thing anyone did. Counting it as
	 * activity would be harmless, but it would also mean a device that emits
	 * SYN frames on its own never goes idle. */
	if (ev->type == PD_EV_SYN)
		return;

	/* Before the settle window, on purpose. See pd_handle_cover. */
	if (ev->type == PD_EV_SW && ev->code == PD_SW_LID) {
		pd_handle_cover(c, ev, now_ms);
		return;
	}

	/*
	 * Inside a sleep this caller is running. It is blocked in the program
	 * that suspends the device for the whole of this, so an event read
	 * here was sitting in a kernel buffer while that ran, which makes it
	 * the press that ended the sleep and not a new one. Round 14p, and
	 * pd_core_notice_suspend_start carries the bench line.
	 */
	if (c->own_suspend_running) {
		c->suspend_dropped_events++;
		return;
	}

	if (now_ms < c->ignore_input_until_ms) {
		/* Inside the resume settle window. The event still exists and is
		 * still counted, but it neither resets the idle clock nor drives
		 * the button state machine: this is the wake press coming back to
		 * us, and treating it as a request would suspend us again. */
		c->settle_dropped_events++;
		return;
	}

	pd_activity(c, now_ms);

	if (ev->type != PD_EV_KEY || c->external_power_key)
		return;

	/*
	 * The PMIC's mid push (round 14g, mainline patch 0031).
	 *
	 * It is a POWER OFF and it is S46libra2-powerkey's, which is watching
	 * the same node and does not need this daemon's help. What it is to
	 * this core is activity, and pd_activity above has already recorded
	 * that: somebody's finger is on the button. Nothing else happens here,
	 * and in particular no sleep is queued, because the device is on its
	 * way down.
	 *
	 * The time is kept for one reason only, and it is the drop below.
	 */
	if (ev->code == PD_KEY_POWER2) {
		if (ev->value == 1)
			c->last_midpush_ms = now_ms;
		return;
	}

	if (ev->code != PD_KEY_POWER)
		return;

	/*
	 * A KEY_POWER inside PD_MIDPUSH_TAIL_MS of a KEY_POWER2 is the tail of
	 * that same gesture, and it is dropped whole - the press as well as the
	 * release, so the state machine below never sees either half.
	 *
	 * On this hardware it should never fire: the chip classifies each press
	 * as exactly one of its three pushes, and the bench capture on build 294
	 * shows a four-second hold delivering no KEY_POWER at all. It is here
	 * because the failure it prevents is the one a reader would actually
	 * see - holding the button to switch the device off and watching it go
	 * to sleep instead - and because a press nobody can have made while the
	 * device is shutting down is worth nothing.
	 *
	 * key_down is cleared as well, so a press recorded before the mid push
	 * cannot be closed by a release after it.
	 */
	if (c->last_midpush_ms != LLONG_MIN &&
	    now_ms - c->last_midpush_ms < PD_MIDPUSH_TAIL_MS) {
		c->key_down = 0;
		return;
	}

	if (ev->value == 1) {
		c->key_down = 1;
		c->key_down_ms = now_ms;
		return;
	}
	if (ev->value == 2) {
		/* Autorepeat while held. Nothing to decide until the release. */
		return;
	}
	if (ev->value == 0) {
		long long held;

		if (!c->key_down)
			return; /* a release we never saw the press for */
		held = now_ms - c->key_down_ms;
		c->key_down = 0;

		if (held >= c->cfg.long_press_ms)
			return; /* the hardware poweroff gesture, not ours */

		if (c->cfg.debounce_ms > 0 && c->last_suspend_action_ms > 0 &&
		    now_ms - c->last_suspend_action_ms < c->cfg.debounce_ms)
			return; /* contact bounce, or a double tap */

		c->pending_button_suspend = 1;
		c->pending_button_ms = now_ms;
	}
}

size_t pd_core_feed(struct pd_core *c, const unsigned char *buf, size_t len,
		    long long now_ms)
{
	size_t decoded = 0;
	size_t i = 0;

	while (i < len) {
		unsigned char wire[PD_EVENT_WIRE_SIZE];
		struct pd_event ev;
		size_t need, take;

		if (c->partial_len > 0) {
			need = PD_EVENT_WIRE_SIZE - c->partial_len;
			take = (len - i < need) ? (len - i) : need;
			memcpy(c->partial + c->partial_len, buf + i, take);
			c->partial_len += take;
			i += take;
			if (c->partial_len < PD_EVENT_WIRE_SIZE)
				break;
			memcpy(wire, c->partial, PD_EVENT_WIRE_SIZE);
			c->partial_len = 0;
		} else if (len - i >= PD_EVENT_WIRE_SIZE) {
			memcpy(wire, buf + i, PD_EVENT_WIRE_SIZE);
			i += PD_EVENT_WIRE_SIZE;
		} else {
			memcpy(c->partial, buf + i, len - i);
			c->partial_len = len - i;
			break;
		}

		pd_decode_event(wire, &ev);
		pd_handle_event(c, &ev, now_ms);
		decoded++;
	}

	return decoded;
}

/*
 * What is holding one of the two idle timers off, or NULL when nothing is.
 *
 * The order is the order the reasons are worth naming in: the hook file is a
 * tool saying it must not be interrupted, the shared card is a computer in the
 * middle of a copy, an ssh session is a person typing, and the cable is only a
 * cable. None of these stops a person who pressed the button, shut the cover
 * or typed the verb, except the hook file, which stops everything.
 *
 * THE CABLE IS THE ONE PLACE THE TWO TIMERS DISAGREE, and it is deliberate.
 * A charger does not stop a Kobo going to sleep, so it does not stop this one
 * either (suspend_on_power, which defaults to yes and exists to be turned off
 * for a field session). It DOES stop the power off, with no key to turn that
 * back on: a device on a cable is a device somebody is charging on purpose,
 * and coming back to one that has switched itself off while plugged in is not
 * a saving, it is a device that did not do the one thing it was left there to
 * do.
 */
/*
 * The cable's own reason, named rather than written as a literal, because
 * round 14i-2 needs to tell it apart from the other three.
 *
 * pd_timer_hold hands back a pointer to this exact object, so "is the power
 * off held by the cable and by nothing else" is an identity test on the answer
 * already given rather than a second walk through the same four conditions.
 * Two walks would be two chances to disagree about what a cable means, which
 * is the mistake pd_timer_hold exists to make impossible. The other three
 * reasons stay literals: nothing compares them, and tests/46 reads them where
 * they are written.
 */
static const char pd_hold_external_power[] = "external power";
/* The hook's reason, one string for the same reason: pd_core_transparent_hold
 * asks whether the hold it is given is the hook's by identity. */
static const char pd_hold_hook_file[] = "the nosuspend hook file";

static const char *pd_timer_hold(const struct pd_core *c,
				 const struct pd_env *env, int for_power_off)
{
	if (env->inhibit_file_present)
		return pd_hold_hook_file;
	if (env->card_shared)
		return "the card being a drive on a computer";
	if (c->cfg.ssh_inhibits && env->ssh_sessions > 0)
		return "an ssh session";
	if (env->power_status_unknown)
		return "unknown external power";
	if (pd_on_external_power(env) &&
	    (for_power_off || !c->cfg.suspend_on_power))
		return pd_hold_external_power;
	return NULL;
}

const char *pd_core_transparent_hold(const struct pd_core *c,
				     const struct pd_env *env,
				     const struct pd_decision *d)
{
	struct pd_env without;

	if (env->inhibit_file_present && !env->inhibit_file_transparent)
		return pd_hold_hook_file;
	if (d->inhibited_by == NULL)
		return NULL;
	if (d->inhibited_by != pd_hold_hook_file)
		return d->inhibited_by;
	/* The marked hook held a timer that fell due, or a press. What would
	 * have held it with the hook gone is what holds the idle. */
	without = *env;
	without.inhibit_file_present = 0;
	without.inhibit_file_transparent = 0;
	return pd_timer_hold(c, &without, d->inhibited_poweroff);
}

/*
 * The away clock, which is the one the power-off timer reads.
 *
 * One expression, in one place, because round 14i gave it a second reader: the
 * alarm the daemon arms before a sleep is the same deadline this measures, and
 * two copies of it would be a device that woke a minute before or after the
 * moment it meant to switch off.
 */
static long long pd_away_ms(const struct pd_core *c, long long now_ms)
{
	long long idle_ms = now_ms - c->last_activity_ms;

	if (idle_ms < 0)
		idle_ms = 0;
	return idle_ms + c->carried_idle_ms;
}

int pd_core_poweroff_in_seconds(const struct pd_core *c,
				const struct pd_env *env, long long now_ms)
{
	long long left_ms;

	if (c->cfg.power_off_minutes <= 0)
		return PD_UNKNOWN;
	/*
	 * Anything that would hold the power off is a reason not to arm the
	 * alarm at all, and the cable is the one that matters: pd_timer_hold
	 * with for_power_off says a device on external power never switches
	 * itself off, so waking it at a deadline it could not act on would be
	 * spending battery on a decision already made.
	 */
	if (pd_timer_hold(c, env, 1) != NULL)
		return PD_UNKNOWN;

	left_ms = (long long)c->cfg.power_off_minutes * 60000LL -
		  pd_away_ms(c, now_ms);
	if (left_ms <= 0)
		return 0;
	/* Up, never down: an alarm rounded down lands before its own deadline
	 * and wakes the device to find the timer has not expired yet. */
	return (int)((left_ms + 999LL) / 1000LL);
}

void pd_decide(struct pd_core *c, const struct pd_env *env, long long now_ms,
	       struct pd_decision *out)
{
	const char *inhibit = NULL;
	long long idle_ms;
	long long away_ms;
	int alarm_wake;

	memset(out, 0, sizeof(*out));

	/*
	 * Read and cleared in the same breath. It is an answer about the resume
	 * that has just happened, so this pass is the only one entitled to it.
	 */
	alarm_wake = c->alarm_wake_pending;
	c->alarm_wake_pending = 0;

	/*
	 * A CABLE GOING IN IS SOMEBODY USING THE DEVICE, ON THE PAPER PURE ONLY
	 * (stock, measured by hand on all three tablets, 23 September 2026).
	 * On the rM1 and the rM2 a cable pulled and put back two minutes into a
	 * five minute "Sleep after" moved nothing: both went to the sleep screen
	 * exactly on time. On the Paper Pure the pull lets stock's kernel
	 * autosleep take the tablet down within a second, the cable going back
	 * in wakes it ("Woke up with reason=Charger"), and its sleep screen came
	 * four minutes after that wake rather than after the start, twice. So a
	 * cable that goes in restarts both timers where the kernel's autosleep
	 * runs (plug_in_is_use, set by the daemon from /sys/power/autosleep),
	 * and nowhere else; a cable coming out is not use anywhere. Only a pass
	 * that can read the cable takes part: an unknown state is neither.
	 *
	 * AND ONLY ON A DEVICE THAT WAS AWAKE. A cable inside the resume settle
	 * window is the move that ended a sleep, and the wake itself already
	 * restarted the clock.
	 */
	if (!env->power_status_unknown) {
		int on = pd_on_external_power(env);

		if (c->plug_in_is_use && c->power_seen && on && !c->power_was_on &&
		    now_ms >= c->ignore_input_until_ms) {
			pd_activity(c, now_ms);
			out->cable_moved = 1;
		}
		c->power_seen = 1;
		c->power_was_on = on;
	}

	idle_ms = now_ms - c->last_activity_ms;
	if (idle_ms < 0)
		idle_ms = 0;
	idle_ms += c->transparent_idle_ms;
	/*
	 * The two clocks the two timers are measured against.
	 *
	 * idle_ms is this stretch of being awake with nobody there, and it is
	 * what the sleep timer reads. away_ms adds the idle carried across
	 * every sleep since the last thing a person did, and it is what the
	 * power-off timer reads. A resume restarts the first and not the
	 * second, which is the whole difference between "sleep again in ten
	 * minutes" and "the reader has now been away for an hour".
	 */
	away_ms = pd_away_ms(c, now_ms);
	out->idle_seconds = (int)(idle_ms / 1000);
	out->away_seconds = (int)(away_ms / 1000);

	/* ---- battery log ---------------------------------------------------- */
	if (c->cfg.battery_log_minutes > 0) {
		long long every = (long long)c->cfg.battery_log_minutes * 60000LL;
		if (c->last_battery_log_ms == LLONG_MIN ||
		    now_ms - c->last_battery_log_ms >= every)
			out->log_battery = 1;
	}

	/* ---- low battery ---------------------------------------------------- */
	if (env->battery_capacity != PD_UNKNOWN) {
		if (env->battery_capacity > c->cfg.low_battery_warn_percent) {
			/* Back above the line. Say so exactly once, and only if
			 * a warning was actually outstanding: the launcher has a
			 * state file to take down, and a clear on every poll of
			 * a healthy battery would be noise. 101 is the rearmed
			 * value, so a floor below it means we had warned. */
			if (c->warn_floor != 101)
				out->clear_warn_battery = 1;
			c->warn_floor = 101;
			c->gauge_complained = 0;
		} else if (env->battery_capacity < c->warn_floor) {
			out->warn_battery = 1;
			c->warn_floor = env->battery_capacity;
		}

		if (env->battery_capacity <= c->cfg.low_battery_off_percent &&
		    env->battery_status == PD_BATT_DISCHARGING) {
			/*
			 * Round 85: the percentage is the kernel's gauge, which
			 * counts coulombs against a learned capacity and can be
			 * wrong; the voltage is the pack. A power off at 2
			 * percent with the terminal voltage above the gate is
			 * refused and said, once per descent, because a device
			 * switched off with charge in it is the one fault this
			 * daemon must never commit.
			 */
			int gate = c->cfg.low_battery_off_max_voltage_uv;

			if (gate == 0 || env->battery_voltage_now == PD_UNKNOWN ||
			    env->battery_voltage_now <= gate) {
				out->poweroff = 1;
				out->poweroff_reason = PD_POWEROFF_BATTERY;
			} else if (!c->gauge_complained) {
				c->gauge_complained = 1;
				out->complain_gauge = 1;
			}
		}
	}

	if (out->poweroff) {
		/* Nothing else matters. Consume every pending request so a
		 * resume later cannot act on one. */
		c->pending_button_suspend = 0;
		c->pending_cover_suspend = 0;
		c->pending_request_suspend = 0;
		out->inhibited_by = NULL;
		c->last_inhibit = NULL;
		return;
	}

	/* ---- suspend -------------------------------------------------------- */
	if (c->pending_request_suspend || c->pending_cover_suspend ||
	    c->pending_button_suspend) {
		enum pd_suspend_reason want;

		/*
		 * The three deliberate sleeps, in the order they outrank each
		 * other: a request came from a person or a program that said
		 * the word, the cover is a gesture with a hand behind it, and
		 * the button is the same gesture with a finger behind it.
		 *
		 * ALL THREE ARE CONSUMED HERE, not just the one that wins. A
		 * press and a cover close inside one poll interval are one
		 * request to sleep and not two, and a flag left set would sleep
		 * the device again the instant it came back.
		 */
		if (c->pending_request_suspend)
			want = PD_SUSPEND_REQUEST;
		else if (c->pending_cover_suspend)
			want = PD_SUSPEND_COVER;
		else
			want = PD_SUSPEND_BUTTON;

		c->pending_request_suspend = 0;
		c->pending_cover_suspend = 0;
		c->pending_button_suspend = 0;

		/*
		 * The one inhibitor that also stops a deliberate sleep.
		 *
		 * The spec lists the inhibitors under idle autosuspend, so an
		 * explicit press overriding the ssh and on-power ones is the
		 * spec's own reading: they exist to stop the device sleeping
		 * behind your back, not to stop you sleeping it. The file hook is
		 * different in kind. It is what a tool holds while it must not be
		 * interrupted - the installer overwriting the rootfs is the case
		 * it exists for - and a stray press during that is a brick, so
		 * the file wins over the button as well. Recorded in
		 * DEVIATIONS.md, and pm suspend still ignores it, because running
		 * pm by hand is as explicit as it gets.
		 *
		 * The cover and the sleep verb are held off by the same file for
		 * the same reason, and a cover shut over an installer is exactly
		 * the accident it was written for.
		 */
		if (env->inhibit_file_present) {
			inhibit = pd_hold_hook_file;
		} else {
			out->suspend = want;
			c->last_suspend_action_ms = now_ms;
			if (want == PD_SUSPEND_REQUEST)
				c->request_suspends++;
			else if (want == PD_SUSPEND_COVER)
				c->cover_suspends++;
			else
				c->button_suspends++;
		}
	} else {
		/*
		 * THE TWO TIMERS, in the order they read.
		 *
		 * They are one block and not two branches of an if/else chain,
		 * because of the one case where the first has an answer and it
		 * is not an answer that ends the pass: a power off held off by
		 * the cable, and by nothing else. See below.
		 */
		int try_sleep_timer = 1;

		if (c->cfg.power_off_minutes > 0 &&
		    away_ms >= (long long)c->cfg.power_off_minutes * 60000LL) {
			/*
			 * THE POWER-OFF TIMER IS TRIED BEFORE THE SLEEP
			 * TIMER, because a device that has been away long
			 * enough to be switched off is not helped by being put
			 * to sleep for the fourth time. It also makes a
			 * configuration where power_off_minutes is the smaller
			 * of the two behave the way it reads: the device powers
			 * off instead of sleeping, rather than sleeping and
			 * then powering off at the next thing that wakes it.
			 *
			 * WHEN THIS FIRES AFTER A SLEEP, IT FIRES AT THE
			 * RESUME, and from round 14i the resume is one the
			 * device asked for. The daemon is blocked inside
			 * "pm suspend" for the whole sleep, so it still gets no
			 * pass of its own while the device is down; what
			 * changed is that it now arms an RTC alarm at this
			 * deadline before it sleeps, so the pass it gets is the
			 * one at the deadline rather than the one at the next
			 * press. Both RTCs were measured ending a mem suspend
			 * on this kernel on 2026-09-03
			 * (docs/power/sleep.md 15). The daemon says which clock
			 * woke it in the log when it does this.
			 */
			inhibit = pd_timer_hold(c, env, 1);
			if (inhibit != NULL) {
				out->inhibited_poweroff = 1;
				/*
				 * A POWER OFF HELD BY THE CABLE IS NOT THE END
				 * OF THE PASS, and round 14i-2 is that
				 * sentence.
				 *
				 * On build 317 a device left on the charger
				 * past power_off_minutes decided "power off,
				 * held off by external power" on every poll
				 * from then on and never reached the sleep
				 * timer underneath it, so it stood awake on the
				 * cable for as long as it was left there and
				 * switched off the moment the cable came out.
				 * Stock does the opposite: on a charger it
				 * sleeps on its idle timer and never powers
				 * off, and power.conf.example promises the
				 * same in the reader's own words.
				 *
				 * So the cable, alone of the four, carries on
				 * into the sleep timer as if the deadline had
				 * not been reached. The other three hold BOTH
				 * timers and must keep holding both: the hook
				 * file is a tool saying it must not be
				 * interrupted, the shared card is a computer
				 * mid-copy, and an ssh session is a person
				 * typing. Sleeping under any of those is the
				 * thing they exist to prevent.
				 *
				 * The identity test is on the answer
				 * pd_timer_hold has already given, so there is
				 * still exactly one place that decides what a
				 * cable means.
				 *
				 * The held line still goes in the log, once
				 * per hold, and the sleep's own line follows
				 * it: they are two true things about the same
				 * pass and the reader is owed both.
				 */
				if (inhibit != pd_hold_external_power)
					try_sleep_timer = 0;
			} else {
				out->poweroff = 1;
				out->poweroff_reason = PD_POWEROFF_TIMER;
				c->timer_poweroffs++;
				c->pending_button_suspend = 0;
				c->pending_cover_suspend = 0;
				c->pending_request_suspend = 0;
				try_sleep_timer = 0;
			}
		}

		if (try_sleep_timer && c->cfg.idle_minutes > 0 &&
		    idle_ms >= (long long)c->cfg.idle_minutes * 60000LL) {
			const char *idle_hold = pd_timer_hold(c, env, 0);

			if (idle_hold == NULL) {
				out->suspend = PD_SUSPEND_IDLE;
				c->last_suspend_action_ms = now_ms;
				c->idle_suspends++;
			} else if (inhibit == NULL) {
				/*
				 * Only when nothing has been named yet. On the
				 * fall-through above, the power off's own
				 * reason is already in inhibit and it is the
				 * more specific of the two: "a power off is due
				 * but held off by external power" says which
				 * timer was held, and the sleep hold here can
				 * only be the same cable saying it again.
				 */
				inhibit = idle_hold;
			}
		}
	}

	/*
	 * THE ALARM WOKE IT AND THERE WAS NOTHING TO DO.
	 *
	 * The device asked to be woken at the power-off deadline, the deadline
	 * came, and nothing above it took the pass: either something is holding
	 * the power off now that was not holding it when the device went to
	 * sleep - a cable that arrived mid-sleep is the case this exists for -
	 * or the deadline moved, because power.conf was reloaded under it.
	 *
	 * Either way the reader is still away, so the device goes back down at
	 * once rather than standing awake for a whole idle_minutes to discover
	 * it. That would spend exactly the battery this timer exists to save.
	 *
	 * OUTSIDE THE CHAIN ABOVE, and not another branch of it, because the
	 * case this exists for is one where the power-off branch DID run and
	 * was held. The two are not alternatives: the log gets the line saying
	 * the power off was held, and the device gets the sleep.
	 *
	 * STILL ITS OWN CASE AFTER ROUND 14i-2, which sent the same hold on
	 * into the sleep timer. The resume restarts the idle clock, so on the
	 * pass an alarm wake lands on, the sleep timer has almost never
	 * expired and there is nothing above this to take the pass. When it
	 * has - a reader who set idle_minutes shorter than the sleep they just
	 * had - the sleep is already asked for as PD_SUSPEND_IDLE and this
	 * block correctly does nothing, because out->suspend is set.
	 *
	 * Held off by the same things that hold off any idle sleep, and by the
	 * SLEEP hold rather than the power-off one: a reader who set
	 * suspend_on_power = no for a session over the cable meant it for this
	 * sleep as much as for the timer's.
	 */
	if (alarm_wake && !out->poweroff && out->suspend == PD_SUSPEND_NONE) {
		const char *sleep_hold = pd_timer_hold(c, env, 0);

		if (sleep_hold == NULL) {
			out->suspend = PD_SUSPEND_ALARM;
			c->last_suspend_action_ms = now_ms;
			c->alarm_resuspends++;
		} else if (inhibit == NULL) {
			inhibit = sleep_hold;
		}
	}

	out->inhibited_by = inhibit;
	if (inhibit != c->last_inhibit) {
		out->inhibit_changed = 1;
		c->last_inhibit = inhibit;
	}
}
