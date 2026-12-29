/* SPDX-License-Identifier: GPL-2.0-or-later */
#ifndef INKHUB_JPEG_SCALED_H
#define INKHUB_JPEG_SCALED_H
#ifdef __cplusplus
extern "C" {
#endif
/* Returns an owned BGR0 buffer, or NULL to use the existing checked decoder.
 * Shrink when useful; intermediate storage is always capped at 16 MiB. */
unsigned char *inkhub_jpeg_scaled(const char *path, int width, int height, int *out_w, int *out_h, int *orientation);
#ifdef __cplusplus
}
#endif
#endif
