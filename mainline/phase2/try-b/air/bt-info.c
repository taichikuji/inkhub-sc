// SPDX-License-Identifier: GPL-2.0
// Read-only Linux Bluetooth management API, HCI_CHANNEL_CONTROL, index 0.
// Report only controller capabilities. Never print address or local name.
#include <errno.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/socket.h>
#include <unistd.h>

static int supported(const uint8_t *p, ssize_t n)
{
	// MGMT_EV_CMD_COMPLETE, controller 0, MGMT_OP_READ_INFO, success.
	if (n != 289 || p[0] != 1 || p[1] || p[2] || p[3] ||
	    p[4] + (p[5] << 8) != n - 6 || p[6] != 4 || p[7] || p[8])
		return 0;
	// Skip BD_ADDR. Bluetooth 4.2 (HCI 8), Realtek, BR/EDR and LE.
	return p[15] == 8 && p[16] == 93 && !p[17] && (p[18] & 128) && (p[19] & 2);
}

int main(void)
{
	struct { sa_family_t family; uint16_t device, channel; } addr =
		{ AF_BLUETOOTH, 0xffff, 3 };
	uint8_t cmd[] = {4, 0, 0, 0, 0, 0}, reply[512];
	int fd = socket(AF_BLUETOOTH, SOCK_RAW | SOCK_CLOEXEC, 1);

	if (fd < 0 || bind(fd, (struct sockaddr *)&addr, sizeof(addr)))
		return 1;
	alarm(12);
	// The firmware version event precedes HCI setup completion. Retry only
	// the local read-info query while the management index is unavailable.
	for (int i = 0; i < 40; i++) {
		if (write(fd, cmd, sizeof(cmd)) != sizeof(cmd))
			return 1;
		for (;;) {
			ssize_t n = read(fd, reply, sizeof(reply));
			if (n < 6)
				return 1;
			if (supported(reply, n)) {
				puts("BT hci0 Realtek 4.2 BR/EDR + LE controller ready");
				return 0;
			}
			if (reply[0] == 1 || reply[0] == 2)
				break;
		}
		usleep(200000);
	}
	return 1;
}
