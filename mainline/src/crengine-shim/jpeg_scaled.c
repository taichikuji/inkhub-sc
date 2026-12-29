/* SPDX-License-Identifier: GPL-2.0-or-later
 * JPEG shrink-on-load, with strict errors and bounded intermediate storage.
 * C keeps libjpeg's longjmp away from C++ objects and their destructors. */
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <string.h>
#include <setjmp.h>
#include <sys/stat.h>
#include <jpeglib.h>
#include "jpeg_scaled.h"
struct decode {
    struct jpeg_decompress_struct jpeg;
    struct jpeg_error_mgr error;
    jmp_buf jump;
    FILE *file;
    unsigned char *pixels;
    unsigned char *row;
    int created;
};
static void fail(j_common_ptr info) { longjmp(((struct decode *)info)->jump, 1); }
static void message(j_common_ptr info, int level) { if (level < 0) fail(info); }
static unsigned int number(const unsigned char *p, int little, int size) {
    unsigned int n = 0;
    for (int i = 0; i < size; ++i) n = (n << 8) | p[little ? size - 1 - i : i];
    return n;
}
static int exif_orientation(jpeg_saved_marker_ptr marker) {
    for (; marker; marker = marker->next) {
        const unsigned char *p = marker->data;
        size_t n = marker->data_length;
        if (n < 14 || memcmp(p, "Exif\0\0", 6)) continue;
        p += 6; n -= 6;
        int little = p[0] == 'I' && p[1] == 'I';
        if (!little && !(p[0] == 'M' && p[1] == 'M')) continue;
        if (number(p + 2, little, 2) != 42) continue;
        size_t at = number(p + 4, little, 4);
        if (at > n || n - at < 2) continue;
        unsigned int count = number(p + at, little, 2); at += 2;
        for (unsigned int i = 0; i < count && at <= n && n - at >= 12; ++i, at += 12) {
            if (number(p + at, little, 2) == 0x112 && number(p + at + 2, little, 2) == 3
                && number(p + at + 4, little, 4) == 1) {
                int value = (int)number(p + at + 8, little, 2);
                if (value >= 1 && value <= 8) return value;
            }
        }
    }
    return 1;
}
static unsigned char *decode_scaled(const char *path, int width, int height, int *out_w, int *out_h, int *orientation) {
    *out_w = -1; *out_h = 0; *orientation = 1;
    struct decode *d = calloc(1, sizeof(*d));
    if (!d) return NULL;
    d->jpeg.err = jpeg_std_error(&d->error);
    d->error.error_exit = fail;
    d->error.emit_message = message;
    if (setjmp(d->jump)) {
        if (d->created) jpeg_destroy_decompress(&d->jpeg);
        if (d->file) fclose(d->file);
        free(d->row); free(d->pixels); free(d); return NULL;
    }
    if (path) {
        d->file = fopen(path, "rb");
        if (!d->file) fail((j_common_ptr)d);
        struct stat info;
        if (fstat(fileno(d->file), &info) || info.st_size <= 0 || info.st_size > 32 * 1024 * 1024) fail((j_common_ptr)d);
    }
    jpeg_create_decompress(&d->jpeg); d->created = 1;
    if (path) {
        jpeg_stdio_src(&d->jpeg, d->file);
        jpeg_save_markers(&d->jpeg, JPEG_APP0 + 1, 65535);
    }
    jpeg_read_header(&d->jpeg, TRUE);
    int orient = exif_orientation(d->jpeg.marker_list);
    *orientation = orient;
    if (orient >= 5) { int swap = width; width = height; height = swap; }
    unsigned int sw = d->jpeg.image_width, sh = d->jpeg.image_height;
    if (!sw || !sh || (uint64_t)sw * sh > 20000000) fail((j_common_ptr)d);
    if (d->jpeg.jpeg_color_space != JCS_YCbCr && d->jpeg.jpeg_color_space != JCS_GRAYSCALE && d->jpeg.jpeg_color_space != JCS_RGB)
        { *out_w = 0; fail((j_common_ptr)d); }
    double ratio = (double)width / sw;
    if ((double)height / sh < ratio) ratio = (double)height / sh;
    unsigned int dw = (unsigned int)(sw * ratio), dh = (unsigned int)(sh * ratio);
    if (!dw) dw = 1;
    if (!dh) dh = 1;
    int denom = 1;
    /* Retain at least 1.5 source pixels per final pixel for the smooth scaler. */
    for (int n = 2; n <= 8; n *= 2)
        if (((sw + n - 1) / n) * 2 >= dw * 3 && ((sh + n - 1) / n) * 2 >= dh * 3) denom = n;
    d->jpeg.scale_num = 1; d->jpeg.scale_denom = denom;
    d->jpeg.out_color_space = JCS_EXT_BGRX;
    jpeg_start_decompress(&d->jpeg);
    unsigned int w = d->jpeg.output_width, h = d->jpeg.output_height;
    if (!w || !h || (uint64_t)w * h * 4 > 16 * 1024 * 1024) { if (orient == 1) *out_w = 0; fail((j_common_ptr)d); }
    d->pixels = malloc((size_t)w * h * 4);
    if (!d->pixels) fail((j_common_ptr)d);
    unsigned int ow = orient >= 5 ? h : w, oh = orient >= 5 ? w : h;
    d->row = malloc((size_t)w * 4);
    if (!d->row) fail((j_common_ptr)d);
    while (d->jpeg.output_scanline < h) {
        unsigned int y = d->jpeg.output_scanline;
        unsigned char *row = orient == 1 ? d->pixels + (size_t)y * w * 4 : d->row;
        if (jpeg_read_scanlines(&d->jpeg, &row, 1) != 1) fail((j_common_ptr)d);
        for (unsigned int x = 0; x < w; ++x) {
            row[x * 4 + 3] = 0;
            if (orient == 1) continue;
            unsigned int tx = x, ty = y;
            switch (orient) {
            case 2: tx = w - 1 - x; break;
            case 3: tx = w - 1 - x; ty = h - 1 - y; break;
            case 4: ty = h - 1 - y; break;
            case 5: tx = y; ty = x; break;
            case 6: tx = h - 1 - y; ty = x; break;
            case 7: tx = h - 1 - y; ty = w - 1 - x; break;
            case 8: tx = y; ty = w - 1 - x; break;
            }
            memcpy(d->pixels + ((size_t)ty * ow + tx) * 4, row + x * 4, 4);
        }
    }
    jpeg_finish_decompress(&d->jpeg);
    jpeg_destroy_decompress(&d->jpeg);
    if (d->file) fclose(d->file);
    unsigned char *result = d->pixels;
    free(d->row);
    free(d);
    *out_w = (int)ow; *out_h = (int)oh;
    return result;
}

unsigned char *inkhub_jpeg_scaled(const char *path, int width, int height, int *out_w, int *out_h, int *orientation) {
    return decode_scaled(path, width, height, out_w, out_h, orientation);
}
