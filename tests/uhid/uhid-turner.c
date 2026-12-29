/*
 * uhid-turner - a Bluetooth page turner that is not there.
 *
 * ROUND 34a, AND IT IS A TEST INSTRUMENT RATHER THAN PART OF THE PRODUCT. The
 * round's page-turner support had no hardware to prove itself against: there
 * is no clip-on remote on the bench, and the addendum that added the item said
 * so and asked for this instead. uhid is the kernel's userspace HID transport,
 * the same one bluetoothd's hog plugin writes to for a BLE remote, so a
 * program that opens /dev/uhid can create a HID keyboard that the kernel
 * cannot tell from a real one: hid-generic binds it, an event node appears
 * under /dev/input, and the launcher's own hotplug watch opens it and reads
 * its keys. Everything between the kernel and the glass is the shipped path.
 *
 * IT IS NOT IN THE IMAGE. It is built by tests/uhid/build.sh and copied to the
 * device for the run; nothing in the product depends on it and nothing starts
 * it. A tool that can invent key presses is not something to leave lying about
 * on a reader's device.
 *
 * WHAT IT SENDS. A boot-protocol keyboard report descriptor, and one press and
 * release per key named on the command line. The names are evdev's, because
 * that is what libra2-ui/src/input.rs reads and what a failure has to be
 * matched against; the table below is what turns each of them into the HID
 * usage the descriptor speaks.
 *
 *   uhid-turner [--name NAME] [--hold-ms N] [--gap-ms N] [--settle-ms N]
 *               [--linger-ms N] KEY[,KEY...]
 *
 * usage: exit 2. Anything the kernel refuses: exit 1 and a reason on stderr.
 */

#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#include <linux/input.h>
#include <linux/uhid.h>

/*
 * A boot keyboard: eight modifier bits, one reserved byte, and six key slots.
 * Byte for byte the descriptor every HID keyboard has carried since the boot
 * protocol was written down, so the kernel's own hid-generic parses it with no
 * quirk and no special case.
 */
static const unsigned char report_descriptor[] = {
	0x05, 0x01, /* Usage Page (Generic Desktop) */
	0x09, 0x06, /* Usage (Keyboard) */
	0xa1, 0x01, /* Collection (Application) */
	0x05, 0x07, /*   Usage Page (Keyboard/Keypad) */
	0x19, 0xe0, /*   Usage Minimum (Left Control) */
	0x29, 0xe7, /*   Usage Maximum (Right GUI) */
	0x15, 0x00, /*   Logical Minimum (0) */
	0x25, 0x01, /*   Logical Maximum (1) */
	0x75, 0x01, /*   Report Size (1) */
	0x95, 0x08, /*   Report Count (8) */
	0x81, 0x02, /*   Input (Data, Variable, Absolute) */
	0x95, 0x01, /*   Report Count (1) */
	0x75, 0x08, /*   Report Size (8) */
	0x81, 0x03, /*   Input (Constant) - the reserved byte */
	0x95, 0x06, /*   Report Count (6) */
	0x75, 0x08, /*   Report Size (8) */
	0x15, 0x00, /*   Logical Minimum (0) */
	0x26, 0xff, 0x00, /* Logical Maximum (255) */
	0x05, 0x07, /*   Usage Page (Keyboard/Keypad) */
	0x19, 0x00, /*   Usage Minimum (0) */
	0x2a, 0xff, 0x00, /* Usage Maximum (255) */
	0x81, 0x00, /*   Input (Data, Array) */
	0xc0        /* End Collection */
};

/*
 * evdev name to HID usage, on usage page 0x07.
 *
 * THE MAPPING IS THE KERNEL'S AND NOT OURS. drivers/hid/hid-input.c turns each
 * of these usages into exactly the evdev code named beside it, which is what
 * makes this table the right one to write a test against: the test asks for
 * KEY_PAGEDOWN and the kernel is what delivers KEY_PAGEDOWN.
 *
 * KEY_ESC is here and is not a page turner. It is what proves the other half
 * of the mapping: a key input.rs does not read has to be ignored and logged
 * once, rather than guessed at.
 */
struct key_name {
	const char *name;
	unsigned char usage;
};

static const struct key_name keys[] = {
	{ "KEY_ENTER", 0x28 },
	{ "KEY_ESC", 0x29 },
	{ "KEY_SPACE", 0x2c },
	{ "KEY_RIGHT", 0x4f },
	{ "KEY_LEFT", 0x50 },
	{ "KEY_DOWN", 0x51 },
	{ "KEY_UP", 0x52 },
	{ "KEY_PAGEUP", 0x4b },
	{ "KEY_PAGEDOWN", 0x4e },
	{ "KEY_VOLUMEUP", 0x80 },
	{ "KEY_VOLUMEDOWN", 0x81 },
};

static void usage(void)
{
	fprintf(stderr,
		"usage: uhid-turner [--name NAME] [--hold-ms N] [--gap-ms N]\n"
		"                   [--settle-ms N] [--linger-ms N] KEY[,KEY...]\n"
		"\n"
		"Creates a HID keyboard over /dev/uhid and presses each key once.\n"
		"Keys, by their evdev names:\n");
	for (size_t i = 0; i < sizeof(keys) / sizeof(keys[0]); i++)
		fprintf(stderr, "  %s\n", keys[i].name);
}

static int usage_of(const char *name, unsigned char *out)
{
	for (size_t i = 0; i < sizeof(keys) / sizeof(keys[0]); i++) {
		if (strcmp(name, keys[i].name) == 0) {
			*out = keys[i].usage;
			return 0;
		}
	}
	return -1;
}

/* One event, whole. A short write to /dev/uhid is a protocol error and not
 * something to retry: the kernel reads one struct or none. */
static int send_event(int fd, const struct uhid_event *ev)
{
	ssize_t n = write(fd, ev, sizeof(*ev));

	if (n < 0) {
		fprintf(stderr, "uhid-turner: write to /dev/uhid: %s\n", strerror(errno));
		return -1;
	}
	if ((size_t)n != sizeof(*ev)) {
		fprintf(stderr, "uhid-turner: wrote %zd of %zu bytes to /dev/uhid\n",
			n, sizeof(*ev));
		return -1;
	}
	return 0;
}

static void nap(long ms)
{
	struct timespec ts;

	if (ms <= 0)
		return;
	ts.tv_sec = ms / 1000;
	ts.tv_nsec = (ms % 1000) * 1000000L;
	while (nanosleep(&ts, &ts) == -1 && errno == EINTR)
		;
}

/* One boot-keyboard report: no modifiers, one key in the first slot. */
static int press(int fd, unsigned char hid_usage)
{
	struct uhid_event ev;

	memset(&ev, 0, sizeof(ev));
	ev.type = UHID_INPUT2;
	ev.u.input2.size = 8;
	ev.u.input2.data[2] = hid_usage;
	return send_event(fd, &ev);
}

static int release(int fd)
{
	struct uhid_event ev;

	memset(&ev, 0, sizeof(ev));
	ev.type = UHID_INPUT2;
	ev.u.input2.size = 8;
	return send_event(fd, &ev);
}

static long ms_arg(const char *what, const char *value)
{
	char *end = NULL;
	long v = strtol(value, &end, 10);

	if (end == value || *end != '\0' || v < 0 || v > 600000) {
		fprintf(stderr, "uhid-turner: %s wants milliseconds, not \"%s\"\n", what, value);
		exit(2);
	}
	return v;
}

int main(int argc, char **argv)
{
	const char *name = "libra2 uhid page turner";
	/* Long enough that the launcher's inotify watch has opened the node
	 * before the first press, and short enough that a bench run is not a
	 * wait. Both are overridable, because a device under load is a device
	 * where every number like this is optimistic. */
	long settle_ms = 1500;
	long hold_ms = 40;
	long gap_ms = 250;
	/* How long the device stays after the last key. It exists only while
	 * this process holds /dev/uhid open, so the removal a test asserts is
	 * this program exiting. */
	long linger_ms = 500;
	const char *list = NULL;
	int i;

	for (i = 1; i < argc; i++) {
		if (strcmp(argv[i], "--name") == 0 && i + 1 < argc) {
			name = argv[++i];
		} else if (strcmp(argv[i], "--settle-ms") == 0 && i + 1 < argc) {
			settle_ms = ms_arg("--settle-ms", argv[++i]);
		} else if (strcmp(argv[i], "--hold-ms") == 0 && i + 1 < argc) {
			hold_ms = ms_arg("--hold-ms", argv[++i]);
		} else if (strcmp(argv[i], "--gap-ms") == 0 && i + 1 < argc) {
			gap_ms = ms_arg("--gap-ms", argv[++i]);
		} else if (strcmp(argv[i], "--linger-ms") == 0 && i + 1 < argc) {
			linger_ms = ms_arg("--linger-ms", argv[++i]);
		} else if (strcmp(argv[i], "-h") == 0 || strcmp(argv[i], "--help") == 0) {
			usage();
			return 0;
		} else if (argv[i][0] == '-') {
			fprintf(stderr, "uhid-turner: no such option: %s\n", argv[i]);
			usage();
			return 2;
		} else if (list == NULL) {
			list = argv[i];
		} else {
			fprintf(stderr, "uhid-turner: one key list, not two\n");
			return 2;
		}
	}
	if (list == NULL) {
		usage();
		return 2;
	}

	/* THE KEY LIST IS CHECKED BEFORE THE DEVICE IS CREATED. A run that
	 * created a HID keyboard and then died on a typo would leave the log
	 * with a device appearing and going away and no presses in between,
	 * which reads exactly like the bug this test is for. */
	{
		char *copy = strdup(list);
		char *save = NULL;
		char *tok;
		int bad = 0;

		if (copy == NULL) {
			fprintf(stderr, "uhid-turner: out of memory\n");
			return 1;
		}
		for (tok = strtok_r(copy, ",", &save); tok != NULL;
		     tok = strtok_r(NULL, ",", &save)) {
			unsigned char u;

			if (usage_of(tok, &u) != 0) {
				fprintf(stderr, "uhid-turner: no such key: %s\n", tok);
				bad = 1;
			}
		}
		free(copy);
		if (bad) {
			usage();
			return 2;
		}
	}

	int fd = open("/dev/uhid", O_RDWR | O_CLOEXEC);

	if (fd < 0) {
		fprintf(stderr, "uhid-turner: /dev/uhid: %s\n", strerror(errno));
		fprintf(stderr, "  The uhid module is loaded on the Bluetooth path, so turn\n"
				"  Bluetooth on first, or modprobe uhid by hand.\n");
		return 1;
	}

	{
		struct uhid_event ev;

		memset(&ev, 0, sizeof(ev));
		ev.type = UHID_CREATE2;
		snprintf((char *)ev.u.create2.name, sizeof(ev.u.create2.name), "%s", name);
		snprintf((char *)ev.u.create2.phys, sizeof(ev.u.create2.phys), "%s", "uhid-turner");
		snprintf((char *)ev.u.create2.uniq, sizeof(ev.u.create2.uniq), "%s",
			 "00:00:00:00:00:00");
		memcpy(ev.u.create2.rd_data, report_descriptor, sizeof(report_descriptor));
		ev.u.create2.rd_size = (unsigned short)sizeof(report_descriptor);
		/* BUS_BLUETOOTH, because that is what a page turner is and what
		 * anybody reading the log will expect to see beside its name. */
		ev.u.create2.bus = BUS_BLUETOOTH;
		ev.u.create2.vendor = 0x0001;
		ev.u.create2.product = 0x0001;
		ev.u.create2.version = 1;
		ev.u.create2.country = 0;
		if (send_event(fd, &ev) != 0) {
			close(fd);
			return 1;
		}
	}

	printf("created \"%s\" over /dev/uhid\n", name);
	fflush(stdout);
	nap(settle_ms);

	{
		char *copy = strdup(list);
		char *save = NULL;
		char *tok;
		int failed = 0;

		if (copy == NULL) {
			fprintf(stderr, "uhid-turner: out of memory\n");
			close(fd);
			return 1;
		}
		for (tok = strtok_r(copy, ",", &save); tok != NULL;
		     tok = strtok_r(NULL, ",", &save)) {
			unsigned char u = 0;

			(void)usage_of(tok, &u);
			printf("pressing %s (HID usage 0x%02x)\n", tok, u);
			fflush(stdout);
			if (press(fd, u) != 0 || release(fd) != 0) {
				failed = 1;
				break;
			}
			nap(hold_ms + gap_ms);
		}
		free(copy);
		if (failed) {
			close(fd);
			return 1;
		}
	}

	nap(linger_ms);

	{
		struct uhid_event ev;

		memset(&ev, 0, sizeof(ev));
		ev.type = UHID_DESTROY;
		(void)send_event(fd, &ev);
	}
	close(fd);
	printf("destroyed \"%s\"\n", name);
	return 0;
}
