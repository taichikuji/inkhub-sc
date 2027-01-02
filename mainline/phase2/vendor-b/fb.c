// SPDX-License-Identifier: GPL-2.0
/* E70K10B portrait surface. Build with the Kobo 4.1 UAPI. No device discovery,
 * mode changes or activation here. Caller retains the authenticated framebuffer fd. */
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <poll.h>
#include <signal.h>
#include <sys/wait.h>
#include <sys/mman.h>
#include <unistd.h>
#include <stdint.h>
#include <string.h>
#include <sys/ioctl.h>
#include "mxcfb.h"

_Static_assert(sizeof(struct mxcfb_update_data) == 72, "EPDC v2 layout");
_Static_assert(MXCFB_SEND_UPDATE_V2 == 0x4048462eUL, "EPDC send");
_Static_assert(MXCFB_WAIT_FOR_UPDATE_COMPLETE_V3 == 0xc008462fUL, "EPDC wait");

enum { WIDTH = 1264, HEIGHT = 1680, STRIDE = 1280 };
struct surface {
	uint32_t *pixels;
	size_t bytes;
	int fd;
	uint32_t marker;
	int stopped;
};

static int channel(struct fb_bitfield b, int offset)
{
	return b.length == 8 && b.offset == (unsigned)offset && !b.msb_right;
}

static int portrait(const struct fb_var_screeninfo *v, const struct fb_fix_screeninfo *f)
{
	return !strncmp(f->id, "mxc_epdc_fb", sizeof(f->id)) &&
		f->type == FB_TYPE_PACKED_PIXELS && f->visual == FB_VISUAL_TRUECOLOR &&
		v->rotate == FB_ROTATE_CW && v->bits_per_pixel == 32 &&
		v->xres == WIDTH && v->yres == HEIGHT && !v->xoffset && !v->yoffset &&
		v->xres_virtual == STRIDE && v->yres_virtual == 1792 &&
		f->line_length == STRIDE * 4 && f->smem_len >= f->line_length * 1792 &&
		channel(v->red, 16) && channel(v->green, 8) &&
		channel(v->blue, 0) && channel(v->transp, 24);
}

static int geometry(int fd)
{
	struct fb_var_screeninfo v;
	struct fb_fix_screeninfo f;
	if (ioctl(fd, FBIOGET_FSCREENINFO, &f) || ioctl(fd, FBIOGET_VSCREENINFO, &v))
		return -EIO;
	return portrait(&v, &f) ? 0 : -ENODEV;
}

/* Begin once with a zeroed surface. No mode setting or implicit rearm. */
int vendor_map(struct surface *s, int fd)
{
	if (s->stopped || s->pixels) return -EBUSY;
	int rc = geometry(fd);
	if (rc) return rc;
	size_t bytes = STRIDE * HEIGHT * sizeof(uint32_t);
	void *map = mmap(NULL, bytes, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
	if (map == MAP_FAILED) return -errno;
	*s = (struct surface){.fd = fd, .pixels = map, .bytes = bytes};
	return 0;
}

int vendor_unmap(struct surface *s)
{
	s->stopped = 1;
	if (s->pixels && munmap(s->pixels, s->bytes)) return -errno;
	s->pixels = NULL;
	s->bytes = 0;
	return 0;
}

/* Keep potentially blocking send/wait ioctls out of the supervising process.
 * No retry, even after EINTR. A hung kernel worker may survive SIGKILL until
 * it returns from the driver. Its surface stays retired in the parent. */
static int submit(int fd, struct mxcfb_update_data *req, int timeout_ms)
{
	int fds[2], status;
	if (pipe(fds)) return -errno;
	pid_t pid = fork();
	if (pid == 0) {
		struct mxcfb_update_marker_data done = { .update_marker = req->update_marker };
		close(fds[0]);
		if (ioctl(fd, MXCFB_SEND_UPDATE_V2, req) < 0 ||
		    ioctl(fd, MXCFB_WAIT_FOR_UPDATE_COMPLETE_V3, &done) < 0 ||
		    done.collision_test || done.update_marker != req->update_marker)
			_exit(1);
		_exit(0);
	}
	int err = errno;
	close(fds[1]);
	if (pid < 0) {
		close(fds[0]);
		return -err;
	}
	struct pollfd notice = { .fd = fds[0], .events = POLLIN };
	int ready = poll(&notice, 1, timeout_ms);
	close(fds[0]);
	if (ready <= 0 || !(notice.revents & POLLHUP)) {
		kill(pid, SIGKILL);
		waitpid(pid, NULL, WNOHANG);
		return ready == 0 ? -ETIMEDOUT : -EIO;
	}
	if (waitpid(pid, &status, 0) != pid || !WIFEXITED(status) || WEXITSTATUS(status))
		return -EIO;
	return 0;
}

/* Called serially by a single-threaded supervisor. */
int vendor_frame(struct surface *s, const uint8_t *gray, size_t count, int timeout_ms)
{
	struct mxcfb_update_data req = {
		.update_region = { .width = WIDTH, .height = HEIGHT },
		.waveform_mode = 2, /* NTX_WFM_MODE_GC16 */
		.update_mode = UPDATE_MODE_FULL,
		.temp = TEMP_USE_AMBIENT
	};

	if (s->stopped) return -ESHUTDOWN;
	s->stopped = 1;
	if (timeout_ms <= 0 || !gray || count != WIDTH * HEIGHT || !s->pixels ||
	    s->bytes < STRIDE * HEIGHT * 4 || s->marker == UINT32_MAX)
		return -EINVAL;
	int rc = geometry(s->fd);
	if (rc) return rc;
	for (unsigned y = 0; y < HEIGHT; y++)
		for (unsigned x = 0; x < WIDTH; x++)
			s->pixels[y * STRIDE + x] = 0xff000000u | (*gray++ * 0x010101u);

	req.update_marker = ++s->marker;
	int result = submit(s->fd, &req, timeout_ms);
	if (result) return result;
	s->stopped = 0;
	return 0;
}
