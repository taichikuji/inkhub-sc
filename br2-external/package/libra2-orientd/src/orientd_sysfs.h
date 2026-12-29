/*
 * The thin I/O layer between orientd_core.c, which knows nothing about files,
 * and the kernel.
 *
 * Every function takes a root prefix. On the device that is "" and the paths
 * are the real ones; in the tests it is a temporary directory holding a
 * hand-built /sys/bus/iio and /proc tree, which is how the reading half gets
 * covered on a build host with no accelerometer in it.
 *
 * The /proc scan at the bottom is transcribed from libra2-powerd's
 * powerd_sysfs.c rather than written fresh, because the trap it documents -
 * comm is fifteen usable characters and the launcher appears there under a
 * name that is not its own - is a measured fact this daemon has to get right
 * too, and a second independent implementation is a second chance to get it
 * wrong. If a third daemon ever needs it, the two copies become a package.
 */
#ifndef LIBRA2_ORIENTD_SYSFS_H
#define LIBRA2_ORIENTD_SYSFS_H

#include <stddef.h>

#include "orientd_core.h"

struct od_paths {
	const char *root;     /* prefix for every path below, "" on the device */
	const char *iio_dir;  /* /sys/bus/iio/devices */
	const char *proc_dir; /* /proc, for finding the launcher */
};

void od_paths_defaults(struct od_paths *p);

/*
 * Read a whole file into buf as a NUL-terminated string.
 *
 * Returns the number of bytes read, or -1 with errno set. A file that does not
 * fit sets errno to EFBIG rather than being silently truncated: a sysfs
 * attribute that needs more room than the caller gave it is a sign the path is
 * not the attribute we think it is.
 */
long od_read_file(const char *root, const char *path, char *buf, size_t len);

/*
 * The names an IIO device may have for this to be our accelerometer.
 *
 * TWO of them, and that is the point. With mainline/patches/0021 in the
 * series the driver reports "kx122-accel"; without it the same chip binds
 * through the node's fallback compatible and reports "kx022-accel". The
 * daemon must work either way, so that the patch stays an improvement to the
 * kernel's own honesty rather than a thing the userland depends on.
 */
extern const char *const od_iio_names[];
size_t od_iio_name_count(void);

/*
 * Find the accelerometer, and say what was found where.
 *
 * dir_out receives the directory ("/sys/bus/iio/devices/iio:device0"),
 * name_out the contents of its name file. Returns 0 on success, -1 when no
 * device under iio_dir carries one of od_iio_names.
 */
int od_find_device(const struct od_paths *paths, char *dir_out, size_t dir_len,
		   char *name_out, size_t name_len);

/*
 * The first device under iio_dir whose name file reads exactly `want`, into
 * dir_out. Returns 0, or -1 with errno ENODEV when there is none.
 */
int od_find_named(const struct od_paths *paths, const char *want, char *dir_out,
		  size_t dir_len);

/*
 * The orientation event's enable switch under dir: the first file in
 * dir/events whose name ends in "_en", into rel_out. Returns 0 or -1.
 */
int od_find_event_switch(const struct od_paths *paths, const char *dir, char *rel_out,
			 size_t rel_len);

/* Write `value` to root+rel. Returns 0 or -1 with errno. */
int od_write_file(const char *root, const char *rel, const char *value);

/*
 * The mount matrix from in_accel_mount_matrix under dir.
 *
 * Returns 0 and fills mx, or -1. A device with no such attribute is -1 with
 * errno ENOENT, which the caller reports and treats as the identity, saying
 * so: an unrotated matrix on a device whose glass IS rotated is wrong, and it
 * has to be wrong out loud rather than quietly.
 */
int od_read_mount_matrix(const struct od_paths *paths, const char *dir,
			 struct od_matrix *mx);

/*
 * in_accel_scale, the shared multiplier that turns the three raw channels
 * into metres per second squared. -1 on failure; the caller carries on with
 * 1.0, which changes no decision because the classifier normalises, and says
 * so because it changes what --probe prints.
 */
int od_read_scale(const struct od_paths *paths, const char *dir, double *scale);

/*
 * One sample: in_accel_x_raw, _y_raw, _z_raw, multiplied by scale.
 *
 * Returns 0, or -1 with errno set if any of the three could not be read. All
 * three or none: two axes and a stale third is a vector pointing somewhere
 * the device is not.
 */
int od_read_sample(const struct od_paths *paths, const char *dir, double scale,
		   double out[3]);

/*
 * The pid of a running process whose argv[0] basename is exactly name, or -1.
 *
 * argv[0] out of /proc/PID/cmdline, and NOT /proc/PID/comm. comm is
 * TASK_COMM_LEN, sixteen bytes including the terminator, so on the dev unit
 * /proc/185/comm reads "libra2-launcher" for a process whose cmdline is
 * "/usr/bin/libra2-launcher2" (MEASURED, 2026-09-01). Matching on comm would
 * match the launcher under a name that is not its own. cmdline is not
 * truncated.
 */
int od_find_process(const struct od_paths *paths, const char *name);

#endif /* LIBRA2_ORIENTD_SYSFS_H */
