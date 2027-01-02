// SPDX-License-Identifier: GPL-2.0
#define _POSIX_C_SOURCE 200809L
#include <assert.h>
#include <stdio.h>
#include <stdarg.h>
#include <sys/ioctl.h>
static int fake(int, unsigned long, ...);
#define ioctl fake
#include "fb.c"

static int expected_fd = 7, calls, fail, hang, rotate = FB_ROTATE_CW;
static int fake(int fd, unsigned long op, ...)
{
	va_list args;
	va_start(args, op);
	assert(fd == expected_fd);
	if (op == FBIOGET_FSCREENINFO) {
		*va_arg(args, struct fb_fix_screeninfo *) = (struct fb_fix_screeninfo){
			.id="mxc_epdc_fb", .visual=FB_VISUAL_TRUECOLOR,
			.line_length=5120, .smem_len=5120*1792 };
	} else if (op == FBIOGET_VSCREENINFO) {
		*va_arg(args, struct fb_var_screeninfo *) = (struct fb_var_screeninfo){
			.xres=1264, .yres=1680, .xres_virtual=1280, .yres_virtual=1792,
			.rotate=rotate, .bits_per_pixel=32, .red={16,8,0}, .green={8,8,0},
			.blue={0,8,0}, .transp={24,8,0} };
	} else if (op == MXCFB_SEND_UPDATE_V2) {
		struct mxcfb_update_data *r = va_arg(args, struct mxcfb_update_data *);
		assert(r->update_mode == 1 && r->waveform_mode == 2 && r->update_marker);
		assert(r->update_region.width == WIDTH && r->update_region.height == HEIGHT);
	} else {
		assert(op == MXCFB_WAIT_FOR_UPDATE_COMPLETE_V3);
		assert(va_arg(args, struct mxcfb_update_marker_data *)->update_marker);
	}
	va_end(args);
	if (hang && op == MXCFB_WAIT_FOR_UPDATE_COMPLETE_V3) pause();
	return ++calls == fail ? -1 : 0;
}

int main(void)
{
	static uint32_t pixels[STRIDE * HEIGHT];
	static uint8_t gray[WIDTH * HEIGHT] = {128,255};
	struct surface s = {pixels, sizeof pixels, 7, 0, 0};
	assert(!vendor_frame(&s, gray, sizeof gray, 3000));
	assert(!vendor_frame(&s, gray, sizeof gray, 3000) && s.marker == 2);
	assert(pixels[0] == 0xff808080 && pixels[1] == UINT32_MAX && !pixels[WIDTH]);
	for (fail = 1; fail <= 4; fail++) {
		calls = s.stopped = 0;
		assert(vendor_frame(&s, gray, sizeof gray, 3000) == -EIO && calls == (fail > 2 ? 2 : fail));
		assert(vendor_frame(&s, gray, sizeof gray, 3000) == -ESHUTDOWN && calls == (fail > 2 ? 2 : fail));
	}
	fail = s.stopped = 0;
	hang = 1;
	assert(vendor_frame(&s, gray, sizeof gray, 25) == -ETIMEDOUT);
	assert(vendor_frame(&s, gray, sizeof gray, 25) == -ESHUTDOWN);
	waitpid(-1, NULL, 0);
	rotate = FB_ROTATE_UR;
	s.stopped = 0;
	assert(vendor_frame(&s, gray, sizeof gray, 3000) == -ENODEV);

	FILE *mem = tmpfile();
	assert(mem);
	expected_fd = fileno(mem);
	assert(!ftruncate(expected_fd, sizeof pixels));
	struct surface mapped = {0};
	assert(vendor_map(&mapped, expected_fd) == -ENODEV);
	rotate = FB_ROTATE_CW;
	hang = 0;
	assert(!vendor_map(&mapped, expected_fd));
	assert(!vendor_frame(&mapped, gray, sizeof gray, 3000));
	assert(!vendor_unmap(&mapped) && !vendor_unmap(&mapped));
	assert(vendor_map(&mapped, expected_fd) == -EBUSY);
	uint32_t pixel;
	assert(fread(&pixel, sizeof pixel, 1, mem) == 1 && pixel == pixels[0]);
	fclose(mem);
}
