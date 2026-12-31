// SPDX-License-Identifier: GPL-2.0
// Observe the Elan evdev stream for one short single-finger test.
#include <fcntl.h>
#include <linux/input.h>
#include <poll.h>
#include <stdio.h>
#include <time.h>
#include <unistd.h>

static int sample(int fd, int xcode, int ycode)
{
    struct pollfd p = { .fd = fd, .events = POLLIN };
    struct input_event ev;
    int x = -1, y = -1, dirty = 0, frames = 0;
    struct timespec start, now;

    if (clock_gettime(CLOCK_MONOTONIC, &start)) return 1;
    while (!clock_gettime(CLOCK_MONOTONIC, &now) && now.tv_sec - start.tv_sec < 20) {
        int ready = poll(&p, 1, 200);
        if (!ready) continue;
        if (ready < 0 || read(fd, &ev, sizeof ev) != sizeof ev) return 1;
        if (ev.type == EV_ABS && ev.code == xcode) { x = ev.value; dirty = 1; }
        if (ev.type == EV_ABS && ev.code == ycode) { y = ev.value; dirty = 1; }
        if (ev.type == EV_SYN && ev.code == SYN_DROPPED) return 1;
        if (ev.type == EV_SYN && ev.code == SYN_REPORT && dirty && x >= 0 && y >= 0) {
            printf("x=%d y=%d\n", x, y);
            frames++;
            dirty = 0;
        }
    }
    printf("frames=%d\n", frames);
    return frames ? 0 : 1;
}

int main(int argc, char **argv)
{
    struct input_absinfo x, y;
    int fd, a = ABS_MT_POSITION_X, b = ABS_MT_POSITION_Y;

    if (argc != 2 || (fd = open(argv[1], O_RDONLY | O_CLOEXEC)) < 0) return 1;
    if (ioctl(fd, EVIOCGABS(a), &x) || ioctl(fd, EVIOCGABS(b), &y) ||
        x.maximum <= x.minimum || y.maximum <= y.minimum) return 1;
    setbuf(stdout, NULL);
    printf("Elan X %d..%d Y %d..%d. Touch corners and centre, one finger, 20s.\n",
           x.minimum, x.maximum, y.minimum, y.maximum);
    return sample(fd, a, b);
}
