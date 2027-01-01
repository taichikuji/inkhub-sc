// SPDX-License-Identifier: GPL-2.0
#include <assert.h>
#include <string.h>
#include <unistd.h>
#include <sys/socket.h>

static int zero;
static ssize_t mock_write(int fd, const void *buf, size_t n)
{
	if (zero) { zero = 0; return 0; }
	return write(fd, buf, n);
}
#define write mock_write
#define main bt_main
#include "../../mainline/phase2/try-b/air/bt-info.c"
#undef main
#undef write
int main(void)
{
	uint8_t info[289] = {1, 0, 0, 0, 27, 1, 4, 0, 0};
	uint8_t status[] = {2,0,0,0,3,0,4,0,0x11};
	unsigned fields[] = {2, 4, 6, 8, 15, 16, 18, 19};
	int sockets[2];

	memcpy(info+9, "SECRET", 6);
	memcpy(info+29, "PRIVATE", 7);
	info[15] = 8;
	info[16] = 93;
	info[18] = 0xff;
	info[19] = 0xbe;
	info[20] = 1;
	info[22] = 0x80;
	assert(parse(info, sizeof(info)) == REJECT); // ROM version
	info[15] = 7;
	assert(parse(info, sizeof(info)) == READY);
	assert(parse(info, 5) == REJECT);
	assert(parse(info, 288) == REJECT);
	info[4]--;
	assert(parse(info, 288) == REJECT);
	info[4]++;
	for (unsigned i = 0; i < sizeof(fields)/sizeof(*fields); i++) {
		info[fields[i]] ^= 0xff;
		assert(parse(info, sizeof(info)) == REJECT);
		info[fields[i]] ^= 0xff;
	}
	assert(parse(status, 9) == RETRY);
	assert(!socketpair(AF_UNIX, SOCK_DGRAM, 0, sockets));
	zero = 1;
	assert(write(sockets[1], status, 9) == 9);
	status[0] = 4;
	assert(write(sockets[1], status, 9) == 9);
	assert(write(sockets[1], info, 289) == 289);
	assert(!query(sockets[0], 1500));
	status[0] = 2;
	status[8] = 0x14;
	assert(write(sockets[1], status, 9) == 9);
	assert(query(sockets[0], 500));
	assert(query(sockets[0], 10));
	assert(query(-1, 500));
	puts("Bluetooth management response checks OK");
}
