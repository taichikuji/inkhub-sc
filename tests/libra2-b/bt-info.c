// SPDX-License-Identifier: GPL-2.0
#include <assert.h>
#define main bt_main
#include "../../mainline/phase2/try-b/air/bt-info.c"
#undef main
int main(void)
{
	uint8_t info[289] = {1, 0, 0, 0, 27, 1, 4, 0, 0};
	int fields[] = {0, 2, 4, 6, 8, 15, 16, 18, 19};

	info[15] = 8;
	info[16] = 93;
	info[18] = 128;
	info[19] = 2;
	assert(supported(info, sizeof(info)));
	for (int i = 0; i < sizeof(info); i++)
		assert(!supported(info, i));
	for (int i = 0; i < sizeof(fields)/sizeof(*fields); i++) {
		info[fields[i]] ^= 0xff;
		assert(!supported(info, sizeof(info)));
		info[fields[i]] ^= 0xff;
	}
	puts("Bluetooth management response checks OK");
}
