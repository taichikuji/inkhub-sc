/* Non-destructive transport proof. No filesystem or flash commands exist.
 * Framing and buffer limits are deliberately exercised before adding writes.
 */
#define _DEFAULT_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdio.h>
#include <string.h>
#include <termios.h>
#include <unistd.h>

static int respond(int fd, const char *text) {
    size_t left = strlen(text);
    while (left) {
        struct pollfd p = {fd, POLLOUT, 0};
        if (poll(&p, 1, 5000) <= 0 || !(p.revents & POLLOUT)) return -1;
        ssize_t n = write(fd, text, left);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return -1;
        text += n; left -= (size_t)n;
    }
    return 0;
}

static void serve(int input, int output) {
    char line[128]; size_t used = 0; int overflow = 0;
    for (;;) {
        char c; ssize_t n = read(input, &c, 1);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return;
        if (c == '\n') {
            line[used] = 0;
            const char *answer = "{\"error\":\"unsupported-command\"}\n";
            if (overflow) answer = "{\"error\":\"line-too-long\"}\n";
            else if (!strcmp(line, "HELLO"))
                answer = "{\"protocol\":1,\"device\":\"kobo-libra2\",\"state\":\"transport-proof\",\"writes\":false}\n";
            else if (!strcmp(line, "PING")) answer = "{\"pong\":true}\n";
            if (respond(output, answer)) return;
            used = 0; overflow = 0;
        } else if (used < sizeof(line)-1 && c != '\0') line[used++] = c;
        else overflow = 1;
    }
}

int main(int argc, char **argv) {
    if (argc == 2 && !strcmp(argv[1], "--stdio")) { serve(0, 1); return 0; }
    if (argc != 1) return 2;
    for (;;) {
        int fd = open("/dev/ttyGS0", O_RDWR | O_NOCTTY);
        if (fd >= 0) {
            struct termios t;
            if (!tcgetattr(fd, &t)) {
                cfmakeraw(&t); t.c_cflag |= CLOCAL | CREAD;
                if (!tcsetattr(fd, TCSANOW, &t)) serve(fd, fd);
            }
            close(fd);
        }
        sleep(1);
    }
}
