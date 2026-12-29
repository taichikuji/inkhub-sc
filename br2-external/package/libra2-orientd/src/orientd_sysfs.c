#include "orientd_sysfs.h"

#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

void od_paths_defaults(struct od_paths *p)
{
	memset(p, 0, sizeof(*p));
	p->root = "";
	p->iio_dir = "/sys/bus/iio/devices";
	p->proc_dir = "/proc";
}

static int od_join(char *out, size_t len, const char *root, const char *path)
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

long od_read_file(const char *root, const char *path, char *buf, size_t len)
{
	char full[1024];
	int fd;
	size_t got = 0;

	if (len == 0) {
		errno = EINVAL;
		return -1;
	}
	if (od_join(full, sizeof(full), root, path) != 0)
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
			/* More to read than the caller expected to exist. Say
			 * so rather than handing back a truncated value that
			 * would parse. */
			close(fd);
			errno = EFBIG;
			return -1;
		}
	}
	close(fd);
	buf[got] = '\0';
	return (long)got;
}

/* Trailing newline and spaces off a sysfs value, in place. */
static void od_trim(char *s)
{
	size_t n = strlen(s);

	while (n > 0 && (s[n - 1] == '\n' || s[n - 1] == '\r' || s[n - 1] == ' ' ||
			 s[n - 1] == '\t'))
		s[--n] = '\0';
}

const char *const od_iio_names[] = { "kx122-accel", "kx022-accel", "lis2dw12_accel" };

size_t od_iio_name_count(void)
{
	return sizeof(od_iio_names) / sizeof(od_iio_names[0]);
}

int od_find_device(const struct od_paths *paths, char *dir_out, size_t dir_len,
		   char *name_out, size_t name_len)
{
	char dirpath[1024];
	DIR *d;
	struct dirent *ent;
	int found = -1;

	if (paths->iio_dir == NULL || paths->iio_dir[0] == '\0') {
		errno = EINVAL;
		return -1;
	}
	if (od_join(dirpath, sizeof(dirpath), paths->root, paths->iio_dir) != 0)
		return -1;

	d = opendir(dirpath);
	if (d == NULL)
		return -1;

	while ((ent = readdir(d)) != NULL) {
		char rel[1024];
		char name[128];
		size_t i;

		if (ent->d_name[0] == '.')
			continue;
		/*
		 * Every entry under /sys/bus/iio/devices is asked for its name,
		 * including the triggers. A trigger has one too
		 * ("kx122-acceldata-rdy-dev0"), and it is not an exact match
		 * for either device name, so the comparison below rejects it
		 * without this needing to know that triggers exist.
		 */
		if (snprintf(rel, sizeof(rel), "%s/%s/name", paths->iio_dir,
			     ent->d_name) >= (int)sizeof(rel))
			continue;
		if (od_read_file(paths->root, rel, name, sizeof(name)) < 0)
			continue;
		od_trim(name);

		for (i = 0; i < od_iio_name_count(); i++) {
			if (strcmp(name, od_iio_names[i]) != 0)
				continue;
			if (snprintf(dir_out, dir_len, "%s/%s", paths->iio_dir,
				     ent->d_name) >= (int)dir_len) {
				errno = ENAMETOOLONG;
				closedir(d);
				return -1;
			}
			if (snprintf(name_out, name_len, "%s", name) >= (int)name_len) {
				errno = ENAMETOOLONG;
				closedir(d);
				return -1;
			}
			found = 0;
			break;
		}
		if (found == 0)
			break;
	}

	closedir(d);
	if (found != 0)
		errno = ENODEV;
	return found;
}

int od_find_named(const struct od_paths *paths, const char *want, char *dir_out,
		  size_t dir_len)
{
	char dirpath[1024];
	DIR *d;
	struct dirent *ent;
	int found = -1;

	if (od_join(dirpath, sizeof(dirpath), paths->root, paths->iio_dir) != 0)
		return -1;
	d = opendir(dirpath);
	if (d == NULL)
		return -1;
	while ((ent = readdir(d)) != NULL) {
		char rel[1024];
		char name[128];

		if (ent->d_name[0] == '.')
			continue;
		if (snprintf(rel, sizeof(rel), "%s/%s/name", paths->iio_dir,
			     ent->d_name) >= (int)sizeof(rel))
			continue;
		if (od_read_file(paths->root, rel, name, sizeof(name)) < 0)
			continue;
		od_trim(name);
		if (strcmp(name, want) != 0)
			continue;
		if (snprintf(dir_out, dir_len, "%s/%s", paths->iio_dir,
			     ent->d_name) >= (int)dir_len) {
			errno = ENAMETOOLONG;
			break;
		}
		found = 0;
		break;
	}
	closedir(d);
	if (found != 0 && errno != ENAMETOOLONG)
		errno = ENODEV;
	return found;
}

int od_find_event_switch(const struct od_paths *paths, const char *dir, char *rel_out,
			 size_t rel_len)
{
	char rel[1024], full[1024];
	DIR *d;
	struct dirent *ent;
	int found = -1;

	if (snprintf(rel, sizeof(rel), "%s/events", dir) >= (int)sizeof(rel)) {
		errno = ENAMETOOLONG;
		return -1;
	}
	if (od_join(full, sizeof(full), paths->root, rel) != 0)
		return -1;
	d = opendir(full);
	if (d == NULL)
		return -1;
	while ((ent = readdir(d)) != NULL) {
		size_t n = strlen(ent->d_name);

		if (n < 3 || strcmp(ent->d_name + n - 3, "_en") != 0)
			continue;
		if (snprintf(rel_out, rel_len, "%s/%s", rel, ent->d_name) >= (int)rel_len) {
			errno = ENAMETOOLONG;
			break;
		}
		found = 0;
		break;
	}
	closedir(d);
	if (found != 0 && errno != ENAMETOOLONG)
		errno = ENOENT;
	return found;
}

int od_write_file(const char *root, const char *rel, const char *value)
{
	char full[1024];
	size_t len = strlen(value);
	ssize_t n;
	int fd;

	if (od_join(full, sizeof(full), root, rel) != 0)
		return -1;
	fd = open(full, O_WRONLY | O_TRUNC);
	if (fd < 0)
		return -1;
	do {
		n = write(fd, value, len);
	} while (n < 0 && errno == EINTR);
	if (n != (ssize_t)len) {
		int saved = n < 0 ? errno : EIO;

		close(fd);
		errno = saved;
		return -1;
	}
	return close(fd);
}

int od_read_mount_matrix(const struct od_paths *paths, const char *dir,
			 struct od_matrix *mx)
{
	char rel[1024];
	char text[256];

	if (snprintf(rel, sizeof(rel), "%s/in_accel_mount_matrix", dir) >=
	    (int)sizeof(rel)) {
		errno = ENAMETOOLONG;
		return -1;
	}
	if (od_read_file(paths->root, rel, text, sizeof(text)) < 0)
		return -1;
	if (od_matrix_parse(text, mx) != 0) {
		errno = EINVAL;
		return -1;
	}
	return 0;
}

int od_read_scale(const struct od_paths *paths, const char *dir, double *scale)
{
	char rel[1024];
	char text[64];
	char *end = NULL;
	double v;

	if (snprintf(rel, sizeof(rel), "%s/in_accel_scale", dir) >= (int)sizeof(rel)) {
		errno = ENAMETOOLONG;
		return -1;
	}
	if (od_read_file(paths->root, rel, text, sizeof(text)) < 0) {
		/* LIS2DW12 exposes the common scale on each axis instead. */
		if (snprintf(rel, sizeof(rel), "%s/in_accel_x_scale", dir) >= (int)sizeof(rel))
			return -1;
		if (od_read_file(paths->root, rel, text, sizeof(text)) < 0)
			return -1;
	}
	od_trim(text);
	v = strtod(text, &end);
	if (end == text || !(v > 0.0)) {
		errno = EINVAL;
		return -1;
	}
	*scale = v;
	return 0;
}

int od_read_sample(const struct od_paths *paths, const char *dir, double scale,
		   double out[3])
{
	static const char axis[3] = { 'x', 'y', 'z' };
	int i;

	for (i = 0; i < 3; i++) {
		char rel[1024];
		char text[64];
		char *end = NULL;
		double v;

		if (snprintf(rel, sizeof(rel), "%s/in_accel_%c_raw", dir, axis[i]) >=
		    (int)sizeof(rel)) {
			errno = ENAMETOOLONG;
			return -1;
		}
		if (od_read_file(paths->root, rel, text, sizeof(text)) < 0)
			return -1;
		od_trim(text);
		v = strtod(text, &end);
		if (end == text) {
			errno = EINVAL;
			return -1;
		}
		out[i] = v * scale;
	}
	return 0;
}

/* True when every character of name is a digit and there is at least one. */
static int od_all_digits(const char *name)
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
static int od_cmdline_name(const char *proc_dir, const char *root, const char *pid,
			   char *buf, size_t len)
{
	char rel[512];
	char raw[512];
	long n;
	const char *slash;

	if (snprintf(rel, sizeof(rel), "%s/%s/cmdline", proc_dir, pid) >= (int)sizeof(rel))
		return -1;

	n = od_read_file(root, rel, raw, sizeof(raw));
	if (n <= 0)
		return -1;
	/* od_read_file NUL terminates, and argv[0] is already NUL terminated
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

int od_find_process(const struct od_paths *paths, const char *name)
{
	char dirpath[1024];
	DIR *d;
	struct dirent *ent;
	int found = -1;

	if (name == NULL || name[0] == '\0')
		return -1;
	if (paths->proc_dir == NULL || paths->proc_dir[0] == '\0')
		return -1;
	if (od_join(dirpath, sizeof(dirpath), paths->root, paths->proc_dir) != 0)
		return -1;

	d = opendir(dirpath);
	if (d == NULL)
		return -1;

	while ((ent = readdir(d)) != NULL) {
		char base[256];
		long pid;

		if (!od_all_digits(ent->d_name))
			continue;
		if (od_cmdline_name(paths->proc_dir, paths->root, ent->d_name, base,
				    sizeof(base)) != 0)
			continue;
		if (strcmp(base, name) != 0)
			continue;
		pid = strtol(ent->d_name, NULL, 10);
		if (pid > 0) {
			found = (int)pid;
			break;
		}
	}

	closedir(d);
	return found;
}
