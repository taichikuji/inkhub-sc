// SPDX-License-Identifier: GPL-2.0
// Linux include/net/bluetooth/mgmt.h, mgmt.c:read_controller_info.
// Decode only the controller fields. Never print raw packets, address or names.
#include <errno.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

enum { COMPLETE = 1, STATUS = 2, READ_INFO = 4, INVALID_INDEX = 0x11,
       INFO_BYTES = 6 + 1 + 2 + 4 + 4 + 3 + 249 + 11 };
enum result { READY, REJECT, WAIT, RETRY };

static unsigned le16(const uint8_t *p)
{
	return p[0] | p[1] << 8;
}

static unsigned le32(const uint8_t *p)
{
	return le16(p) | le16(p + 2) << 16;
}

static enum result parse(const uint8_t *p, size_t n)
{
	if (n < 6) {
		printf("BT READ_INFO short header bytes=%zu\n", n);
		return REJECT;
	}
	unsigned event = le16(p), index = le16(p+2), length = le16(p+4);
	if (event != COMPLETE && event != STATUS)
		return WAIT;
	if (index || length + 6 != n || length < 3 || (event == STATUS && length != 3)) {
		printf("BT READ_INFO framing event=%u index=%u payload=%u bytes=%zu\n",
		       event, index, length, n);
		return REJECT;
	}
	unsigned opcode = le16(p+6), status = p[8];
	if (opcode != READ_INFO) {
		printf("BT READ_INFO wrong opcode=0x%04x\n", opcode);
		return REJECT;
	}
	if (event == STATUS && status == INVALID_INDEX)
		return RETRY;
	if (status || event == STATUS) {
		printf("BT READ_INFO event=%u status=0x%02x bytes=%zu\n", event, status, n);
		return status ? REJECT : WAIT;
	}
	if (length != 3 + INFO_BYTES) {
		printf("BT READ_INFO size=%u expected=%u\n", length-3, INFO_BYTES);
		return REJECT;
	}
	const uint8_t *rp = p+9;
	unsigned version = rp[6], vendor = le16(rp+7), caps = le32(rp+9);
	int bredr = !!(caps & (1u << 7)), le = !!(caps & (1u << 9));

	printf("BT READ_INFO complete bytes=%zu hci=%u manufacturer=%u supported=0x%08x current=0x%08x BR/EDR=%d LE=%d\n",
	       n, version, vendor, caps, le32(rp+13), bredr, le);
	// Post-download version measured on E70K10B. air-cycle checks ROM separately.
	if (version != 7 || vendor != 93 || !bredr || !le) {
		printf("BT profile mismatch:%s%s%s%s\n", version != 7 ? " hci(expected 7)" : "",
		       vendor != 93 ? " manufacturer(expected 93)" : "",
		       bredr ? "" : " BR/EDR", le ? "" : " LE");
		return REJECT;
	}
	return READY;
}

static int failure(const char *op)
{
	printf("BT READ_INFO %s errno=%d\n", op, errno);
	return 1;
}

static int64_t now_ms(void)
{
	struct timespec t;
	if (clock_gettime(CLOCK_MONOTONIC, &t))
		return -1;
	return (int64_t)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

static int query(int fd, int budget)
{
	const uint8_t cmd[] = {READ_INFO, 0, 0, 0, 0, 0};
	struct pollfd f = { .fd = fd, .events = POLLIN };
	uint8_t reply[512];
	int64_t start = now_ms();
	int attempts = 0, waiting = 0;
	if (start < 0)
		return failure("clock");
	for (;;) {
		int64_t now = now_ms();
		if (now < 0)
			return failure("clock");
		int left = budget - (now - start);
		if (left <= 0)
			break;
		if (!waiting) {
			ssize_t sent = write(fd, cmd, sizeof(cmd));
			if (sent < 0)
				return failure("write");
			// hci_mgmt_cmd can return mgmt_cmd_status's zero after
			// queuing a rejection. Consume it before deciding to retry.
			if (sent != sizeof(cmd) && sent != 0) {
				printf("BT READ_INFO short write=%zd\n", sent);
				return 1;
			}
			attempts++;
			waiting = 1;
			if (!sent && attempts == 1)
				puts("BT READ_INFO write=0 checking queued status");
		}
		int rc = poll(&f, 1, left);
		if (rc < 0) {
			if (errno == EINTR)
				continue;
			return failure("poll");
		}
		if (!rc)
			break;
		ssize_t n = recv(fd, reply, sizeof(reply), MSG_DONTWAIT);
		if (n < 0)
			return failure("recv");
		switch (parse(reply, n)) {
		case READY:
			printf("BT controller ready attempts=%d\n", attempts);
			return 0;
		case REJECT:
			return 1;
		case RETRY:
			if (attempts == 1)
				puts("BT READ_INFO status=0x11 index unavailable");
			waiting = 0;
			usleep(200000);
			break;
		case WAIT:
			break;
		}
	}
	printf("BT READ_INFO timeout attempts=%d waiting=%s\n", attempts,
	       waiting ? "response" : "index(status=0x11)");
	return 1;
}

int main(void)
{
	struct { sa_family_t family; uint16_t device, channel; } addr =
		{ AF_BLUETOOTH, 0xffff, 3 };
	int fd = socket(AF_BLUETOOTH, SOCK_RAW | SOCK_CLOEXEC, 1);
	if (fd < 0)
		return failure("socket");
	if (bind(fd, (struct sockaddr *)&addr, sizeof(addr)))
		return failure("bind");
	return query(fd, 8000);
}
