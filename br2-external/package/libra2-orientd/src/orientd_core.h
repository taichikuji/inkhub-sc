/*
 * The half of libra2-orientd that has no I/O in it: the mount matrix, the
 * classifier and the wire format of an input event.
 *
 * Everything here is arithmetic over a gravity vector, so all of it runs on
 * the build host against synthetic vectors (tests/61-orientd-core.sh). That
 * is the same split libra2-powerd uses and for the same reason: the decisions
 * are the part that can be subtly wrong, and a device is a bad place to find
 * out.
 */
#ifndef LIBRA2_ORIENTD_CORE_H
#define LIBRA2_ORIENTD_CORE_H

#include <stddef.h>

/*
 * MEASURED, and not taken from a header on purpose.
 *
 * struct input_event on this device's 32-bit armhf userspace is two longs of
 * timeval followed by u16 type, u16 code, s32 value: 16 bytes. The host that
 * runs the unit tests is 64-bit, where linux/input.h's own struct is 24, so
 * including the kernel header here would have the tests proving something
 * about a layout the device never sees. libra2-powerd's powerd_core.h states
 * the same number for the same reason, and it is the number the launcher's
 * src/input.rs reads with.
 */
#define OD_EVENT_WIRE_SIZE 16

/* From the kernel's uapi, stated rather than included, same rule as above. */
#define OD_EV_SYN 0x00
#define OD_EV_MSC 0x04
#define OD_SYN_REPORT 0x00
#define OD_MSC_RAW 0x03

/*
 * The NTX rotation codes, EV_MSC MSC_RAW values 0x17 to 0x1c.
 *
 * These are the vendor kernel's own numbers (vendor
 * include/uapi/linux/input.h:930-935, emitted by kx122.c:701-756 through
 * ntx_event0.c), and KOReader carries the same six in
 * frontend/device/kobo/device.lua:1136-1144 where gyroTranslation turns them
 * into DEVICE_ROTATED_*. Emitting anything else would mean patching KOReader
 * to understand a vocabulary we invented, which is the opposite of the point.
 */
#define OD_MSC_RAW_PORTRAIT_DOWN 0x17   /* portrait, page keys left */
#define OD_MSC_RAW_PORTRAIT_UP 0x18     /* portrait, page keys right (canonical) */
#define OD_MSC_RAW_LANDSCAPE_RIGHT 0x19 /* landscape, page keys at the bottom */
#define OD_MSC_RAW_LANDSCAPE_LEFT 0x1a  /* landscape, page keys at the top */
#define OD_MSC_RAW_BACK 0x1b            /* lying face down, glass to the table */
#define OD_MSC_RAW_FRONT 0x1c           /* lying face up */

/*
 * How the device is being held, in the launcher's own words.
 *
 * The names are the reader's, not the chip's: "page keys right" is a thing
 * somebody can check by looking at the device in their hand, and LE/RI/UP/DO
 * is not. The mapping from the chip's tilt bits to these, through the vendor's
 * bPCB=101 table and the mount matrix, is docs/orientation-survey.md 1.4.
 */
enum od_orientation {
	OD_ORIENT_NONE = 0,           /* nothing decided yet */
	OD_ORIENT_PORTRAIT_RIGHT,     /* device +y up */
	OD_ORIENT_PORTRAIT_LEFT,      /* device -y up */
	OD_ORIENT_LANDSCAPE_BUTTONS_DOWN, /* device -x up */
	OD_ORIENT_LANDSCAPE_BUTTONS_UP    /* device +x up */
};

/* Flat on a table, which is a state the four above cannot express. */
enum od_face {
	OD_FACE_NONE = 0,
	OD_FACE_UP,
	OD_FACE_DOWN
};

/* "portrait-right", and so on. NULL for OD_ORIENT_NONE: absence of a token is
 * how "the daemon has not decided yet" is said, and a word for it would invite
 * a reader to write that word into the file. */
const char *od_orientation_token(enum od_orientation o);

/* The token back again, OD_ORIENT_NONE for anything that is not one of the
 * four. Used by the tests and by --probe, not by the daemon's own loop. */
enum od_orientation od_orientation_from_token(const char *token);

/*
 * The orientation the reMarkable Paper Pure's own accelerometer driver
 * reports, from the direction field of its orientation event.
 *
 * reMarkable's st_lis2dw12 driver (st_lis2dw12_embfunc.c, 5.8 kernel drop)
 * runs the chip's 4D orientation engine, turns the result through the mount
 * matrix into the device frame, and "transports" it as the direction of an
 * IIO_ROT change event on the lis2dw12_orientation device: XH (device +x up)
 * as EITHER, XL (-x up) as RISING, YH (+y up) as FALLING and YL (-y up) as
 * NONE. Stock xochitl rotates on these. `dir` is the IIO direction number
 * (EITHER 0, RISING 1, FALLING 2, NONE 3); anything else is OD_ORIENT_NONE.
 */
enum od_orientation od_orientation_from_rm_event_dir(int dir);

/* The MSC_RAW code for an orientation, or 0 for OD_ORIENT_NONE. */
int od_orientation_code(enum od_orientation o);

/* The MSC_RAW code for a face, or 0 for OD_FACE_NONE. */
int od_face_code(enum od_face f);

/*
 * The mount matrix, row major, exactly as the device tree writes it and the
 * kernel exports it.
 *
 * The kernel does NOT apply this to the raw channels: it reads the property
 * and re-emits it through in_accel_mount_matrix for userspace to apply
 * (kionix-kx022a.c:311-332, industrialio-core.c iio_show_mount_matrix). So
 * applying it is this daemon's job, and getting it wrong is a device that
 * rotates the wrong way rather than one that does not rotate.
 */
struct od_matrix {
	double m[9];
};

void od_matrix_identity(struct od_matrix *out);

/*
 * Parse the sysfs form: "0, -1, 0; -1, 0, 0; 0, 0, -1\n".
 *
 * The kernel's own printf is "%s, %s, %s; %s, %s, %s; %s, %s, %s\n", and the
 * strings come straight out of the device tree, so they can be "0", "-1",
 * "0.9848" or anything else strtod reads. Nine numbers, row major. Separators
 * are taken loosely - commas, semicolons and whitespace all just separate -
 * because the one thing that matters is the count and the order.
 *
 * Returns 0, or -1 when there are not exactly nine numbers. REFUSED rather
 * than half applied: eight numbers and a typo is not eight ninths of a
 * matrix, and an identity fallback would silently point the device the wrong
 * way in two of the four orientations.
 */
int od_matrix_parse(const char *text, struct od_matrix *out);

/* Chip frame in, device frame out. */
void od_matrix_apply(const struct od_matrix *mx, const double in[3], double out[3]);

/*
 * The thresholds, which are stock's own.
 *
 * dead_band_deg 32: the vendor writes TILT_ANGLE_LL = 0x11 into the KX122's
 * tilt engine (kx122.c:2773), which in the chip's 1/32 g units is asin(17/32),
 * 32 degrees, raised from the part's 22 degree default. Below that much tilt
 * from flat the chip asserts no position at all, which IS the "a reader lying
 * down does not flip the page" behaviour, and this reproduces it.
 *
 * hysteresis_deg 15: the chip's HYST_SET default. A new position has to lead
 * the current one by this much before it wins.
 *
 * hold_samples 3: ours, not stock's. At the 4 Hz poll rate that is 750 ms of
 * agreement before the screen turns. Stock leans on the chip's own TILT_TIMER
 * instead; polling sysfs cannot, so this is the equivalent, and it is cheap
 * insurance against a reader shifting in a chair.
 */
struct od_config {
	double dead_band_deg;
	double hysteresis_deg;
	int hold_samples;
};

void od_config_defaults(struct od_config *cfg);

/*
 * The classifier's state between samples.
 *
 * "candidate" and "held" are what make this more than a lookup: a sample is
 * not believed until the same answer has come back hold_samples times running.
 */
struct od_core {
	struct od_config cfg;
	enum od_orientation orientation;
	enum od_face face;
	enum od_orientation candidate;
	enum od_face face_candidate;
	int candidate_held;
	int face_candidate_held;
	/* Counted for the log, so a daemon that is deciding nothing can say
	 * whether it is seeing samples at all. */
	long long samples;
	long long implausible;
};

void od_core_init(struct od_core *core, const struct od_config *cfg);

/*
 * What one sample decided.
 *
 * Both changed flags are edges, not states: they are true on the sample that
 * moved the value and false on every sample after it. That is what makes "on
 * every change and never otherwise" a property of the core rather than a rule
 * the daemon has to remember to follow.
 */
struct od_decision {
	int orientation_changed;
	int face_changed;
	enum od_orientation orientation;
	enum od_face face;
	/* The normalised device-frame vector this sample worked from, so
	 * --probe and the verbose log can print what was decided FROM as well
	 * as what was decided. */
	double unit[3];
	/* Magnitude of the raw vector, in whatever units came in. Zero or
	 * absurd means the sample was ignored. */
	double magnitude;
	int ignored;
};

/*
 * Feed one sample, in the DEVICE frame (the mount matrix already applied).
 *
 * The units do not matter: the vector is normalised first, so m/s squared,
 * g and raw counts all classify the same. A vector of no length at all is
 * ignored rather than being treated as flat, because zero gravity is not a
 * reading this device can take and pretending otherwise would hold the last
 * orientation for a reason that is a bug.
 */
void od_core_feed(struct od_core *core, const double g[3], struct od_decision *out);

/*
 * One EV_MSC MSC_RAW event, then one EV_SYN SYN_REPORT, as the 32 bytes a
 * uinput device carries them.
 *
 * Packed here rather than in the daemon so the byte layout is testable
 * without /dev/uinput, which is exactly what the host has none of. The
 * timestamps are zeroed: uinput stamps its own on the way through, and
 * nothing downstream reads ours.
 *
 * buf must have room for 2 * OD_EVENT_WIRE_SIZE. Returns the number of bytes
 * written.
 */
size_t od_pack_msc_raw(unsigned char *buf, size_t len, int code);

/* Read one packed event back out. For the tests and for nothing else. */
int od_unpack_event(const unsigned char *buf, size_t len, unsigned *type,
		    unsigned *code, int *value);

#endif /* LIBRA2_ORIENTD_CORE_H */
