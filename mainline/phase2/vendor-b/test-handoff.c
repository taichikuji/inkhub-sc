// SPDX-License-Identifier: GPL-2.0
#include <assert.h>
#include <errno.h>
#include <stdio.h>
#include <stdint.h>
#include <string.h>
static uint16_t get_unaligned_le16(const unsigned char *p)
{
	return p[0] | p[1] << 8;
}
static uint32_t get_unaligned_le32(const unsigned char *p)
{
	return get_unaligned_le16(p) | (uint32_t)get_unaligned_le16(p + 2) << 16;
}
#include "handoff.h"
int main(void)
{
	static unsigned char hw[1024], fw[131072];
	struct b_items data;
	unsigned int i;
	assert(fread(hw, sizeof hw, 1, stdin) == 1);
	assert(fread(fw, sizeof fw, 1, stdin) == 1);
	assert(!b_windows(hw, sizeof hw, fw, sizeof fw, &data));
	assert(data.header == fw + 108 && data.rows == fw + 180);
	assert(b_windows(hw, 1023, fw, sizeof fw, &data));
	assert(b_windows(hw, sizeof hw, fw, 131071, &data));
	for (i = 0; i < 2; i++) {
		const int fields[] = {0, 15, 16, 43, 57, 58, 60, 61};
		unsigned int j;
		for (j = 0; j < sizeof fields / sizeof fields[0]; j++) {
			hw[fields[j]] ^= 0x80;
			assert(b_windows(hw, sizeof hw, fw, sizeof fw, &data));
			hw[fields[j]] ^= 0x80;
		}
		fw[52 + i * 72 + 19] = 255;
		assert(b_windows(hw, sizeof hw, fw, sizeof fw, &data));
		fw[52 + i * 72 + 19] = 0;
	}
	fw[180 + 136] = 32;
	assert(b_windows(hw, sizeof hw, fw, sizeof fw, &data));
}
