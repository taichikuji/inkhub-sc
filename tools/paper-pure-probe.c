/* Read-only Paper Pure inventory. Build with the target's native Linux headers.
 * cc -std=c11 -Wall -Wextra -Werror -O2 paper-pure-probe.c -o paper-pure-probe
 * Only model and display-info properties are read from the device tree.
 */
#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <inttypes.h>
#include <linux/input.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/stat.h>
#include <sys/utsname.h>
#include <unistd.h>

#define READ_FLAGS (O_RDONLY | O_NONBLOCK | O_CLOEXEC)
#define WORD_BITS (8U * sizeof(unsigned long))
#define BIT_WORDS(max) ((max) / WORD_BITS + 1U)

static int bit(const unsigned long *bits, unsigned int code)
{
    return !!(bits[code / WORD_BITS] & (1UL << (code % WORD_BITS)));
}

static int model_matches(const unsigned char *data, size_t length)
{
    static const char expected[] = "reMarkable Tatsu";
    return length == sizeof(expected) && !memcmp(data, expected, sizeof(expected));
}

static int be32(const unsigned char *data, size_t length, uint32_t *value)
{
    if (length != 4) return -1;
    *value = ((uint32_t)data[0] << 24) | ((uint32_t)data[1] << 16) |
             ((uint32_t)data[2] << 8) | (uint32_t)data[3];
    return *value ? 0 : -1;
}

static int event_name(const char *name)
{
    if (strncmp(name, "event", 5) || !name[5]) return 0;
    for (const char *p = name + 5; *p; ++p)
        if (*p < '0' || *p > '9') return 0;
    return 1;
}

/* Quote bytes so device names cannot inject lines or terminal controls. */
static void quoted(const unsigned char *data, size_t length)
{
    putchar('"');
    for (size_t i = 0; i < length; ++i) {
        unsigned char c = data[i];
        if (c == '"' || c == '\\') printf("\\%c", c);
        else if (c >= 32 && c <= 126) putchar(c);
        else printf("\\x%02x", (unsigned int)c);
    }
    putchar('"');
}

static int failure(const char *path, const char *operation)
{
    int saved = errno;
    fprintf(stderr, "%s: %s: %s\n", path, operation, strerror(saved));
    return -1;
}

/* Read one extra byte to reject oversized properties, including extra NULs. */
static int property(const char *path, unsigned char *data, size_t capacity,
                    size_t *length)
{
    int fd = open(path, READ_FLAGS);
    if (fd < 0) return failure(path, "open");
    size_t used = 0;
    while (used < capacity) {
        ssize_t n = read(fd, data + used, capacity - used);
        if (n < 0 && errno == EINTR) continue;
        if (n < 0) {
            failure(path, "read");
            close(fd);
            return -1;
        }
        if (!n) break;
        used += (size_t)n;
    }
    if (close(fd) < 0) return failure(path, "close");
    *length = used;
    return 0;
}

static int model_gate(void)
{
    const char *path = "/proc/device-tree/model";
    unsigned char data[sizeof("reMarkable Tatsu") + 1];
    size_t length;
    if (property(path, data, sizeof(data), &length)) return -1;
    if (!model_matches(data, length)) {
        fprintf(stderr, "%s: expected exactly reMarkable Tatsu with one terminating NUL; refusing inspection\n", path);
        return -1;
    }
    puts("model=\"reMarkable Tatsu\"");
    return 0;
}

static int display(void)
{
    static const char *paths[] = {
        "/proc/device-tree/display-info/display-width",
        "/proc/device-tree/display-info/display-height",
        "/proc/device-tree/display-info/display-dpi"
    };
    static const char *labels[] = { "width", "height", "dpi" };
    int result = 0;
    for (size_t i = 0; i < sizeof(paths) / sizeof(paths[0]); ++i) {
        unsigned char data[5];
        size_t length;
        uint32_t value;
        if (property(paths[i], data, sizeof(data), &length)) {
            result = -1;
        } else if (be32(data, length, &value)) {
            fprintf(stderr, "%s: expected one non-zero BE32 cell\n", paths[i]);
            result = -1;
        } else {
            printf("display.%s=%" PRIu32 "\n", labels[i], value);
        }
    }
    return result;
}

static int presence(const char *path)
{
    struct stat st;
    if (stat(path, &st) == 0) {
        printf("node=%s present=yes character_device=%s\n", path,
               S_ISCHR(st.st_mode) ? "yes" : "no");
        return 0;
    }
    if (errno != ENOENT) return failure(path, "stat");
    printf("node=%s present=no\n", path);
    return 0;
}

static void codes(const char *label, const unsigned long *bits, unsigned int max)
{
    printf(" %s=[", label);
    int separator = 0;
    for (unsigned int i = 0; i <= max; ++i) {
        if (bit(bits, i)) {
            printf("%s%u", separator ? "," : "", i);
            separator = 1;
        }
    }
    putchar(']');
}

static int input_node(int directory, const char *name)
{
    int fd = openat(directory, name, READ_FLAGS | O_NOFOLLOW);
    if (fd < 0) return failure(name, "open evdev");
    int result = -1;
    struct stat st;
    unsigned long events[BIT_WORDS(EV_MAX)] = {0};
    unsigned long keys[BIT_WORDS(KEY_MAX)] = {0};
    unsigned long axes[BIT_WORDS(ABS_MAX)] = {0};
    /* Use the native ioctl size limit, with no smaller name-length policy. */
    char device_name[_IOC_SIZEMASK] = {0};
    if (fstat(fd, &st) < 0) { failure(name, "fstat"); goto done; }
    if (!S_ISCHR(st.st_mode)) {
        fprintf(stderr, "%s: expected an evdev character device\n", name);
        goto done;
    }
    int n = ioctl(fd, EVIOCGNAME(sizeof(device_name)), device_name);
    if (n < 0) { failure(name, "EVIOCGNAME"); goto done; }
    if (n == 0 || (size_t)n > sizeof(device_name) || device_name[n - 1] != '\0') {
        fprintf(stderr, "%s: missing or truncated evdev name\n", name);
        goto done;
    }
    if (ioctl(fd, EVIOCGBIT(0, sizeof(events)), events) < 0) {
        failure(name, "EVIOCGBIT event types"); goto done;
    }
    if (bit(events, EV_KEY) && ioctl(fd, EVIOCGBIT(EV_KEY, sizeof(keys)), keys) < 0) {
        failure(name, "EVIOCGBIT keys"); goto done;
    }
    if (bit(events, EV_ABS) && ioctl(fd, EVIOCGBIT(EV_ABS, sizeof(axes)), axes) < 0) {
        failure(name, "EVIOCGBIT absolute axes"); goto done;
    }
    printf("input=/dev/input/%s name=", name);
    quoted((const unsigned char *)device_name, (size_t)n - 1);
    printf(" pen=%s touch=%s",
           bit(keys, BTN_TOOL_PEN) || bit(keys, BTN_TOOL_RUBBER) ? "yes" : "no",
           bit(keys, BTN_TOUCH) || (bit(axes, ABS_MT_POSITION_X) &&
                                   bit(axes, ABS_MT_POSITION_Y)) ? "yes" : "no");
    codes("event_types", events, EV_MAX);
    codes("keys", keys, KEY_MAX);
    codes("absolute_axes", axes, ABS_MAX);
    putchar('\n');
    result = 0;
    for (unsigned int axis = 0; axis <= ABS_MAX; ++axis) {
        if (!bit(axes, axis)) continue;
        struct input_absinfo info;
        if (ioctl(fd, EVIOCGABS(axis), &info) < 0) {
            failure(name, "EVIOCGABS");
            result = -1;
            continue;
        }
        printf("input=/dev/input/%s axis=%u value=%d min=%d max=%d fuzz=%d flat=%d resolution=%d\n",
               name, axis, info.value, info.minimum, info.maximum,
               info.fuzz, info.flat, info.resolution);
    }
done:
    if (close(fd) < 0) result = failure(name, "close");
    return result;
}

static int inputs(void)
{
    int fd = open("/dev/input", READ_FLAGS | O_DIRECTORY);
    if (fd < 0) return failure("/dev/input", "open directory");
    DIR *directory = fdopendir(fd);
    if (!directory) {
        failure("/dev/input", "fdopendir");
        close(fd);
        return -1;
    }
    int result = 0, found = 0;
    for (;;) {
        errno = 0;
        struct dirent *entry = readdir(directory);
        if (!entry) {
            if (errno) result = failure("/dev/input", "readdir");
            break;
        }
        if (!event_name(entry->d_name)) continue;
        found = 1;
        if (input_node(dirfd(directory), entry->d_name)) result = -1;
    }
    if (!found) {
        fprintf(stderr, "/dev/input: no event nodes found\n");
        result = -1;
    }
    if (closedir(directory) < 0) result = failure("/dev/input", "closedir");
    return result;
}

static int probe_main(int argc, char **argv)
{
    if (argc == 2 && !strcmp(argv[1], "--help")) {
        puts("Usage: paper-pure-probe [--help]\n"
             "Read-only inventory, gated on the exact reMarkable Tatsu model.\n"
             "Reads /proc/device-tree/model and\n"
             "/proc/device-tree/display-info/{display-width,display-height,display-dpi}.\n"
             "Reports uname, presence of /dev/fb0 and /dev/dri/card0, and evdev\n"
             "names, event/key/absolute capability codes and all absolute ranges.\n"
             "Codes use native Linux input headers; pen/touch flags may overlap.\n"
             "No event reads, grabs, write ioctls, or display device opens.\n"
             "Exit: 0 complete, 1 incomplete/error, 2 usage or model gate failure.");
        return 0;
    }
    if (argc != 1) {
        fputs("Usage: paper-pure-probe [--help]\n", stderr);
        return 2;
    }
    if (model_gate()) return 2;
    int result = 0;
    struct utsname host;
    if (uname(&host) < 0) result = failure("uname", "query");
    else {
        printf("uname.machine="); quoted((const unsigned char *)host.machine, strlen(host.machine));
        printf("\nuname.release="); quoted((const unsigned char *)host.release, strlen(host.release));
        putchar('\n');
    }
    if (display()) result = -1;
    if (presence("/dev/fb0")) result = -1;
    if (presence("/dev/dri/card0")) result = -1;
    if (inputs()) result = -1;
    if (fflush(stdout) == EOF) result = failure("stdout", "flush");
    return result ? 1 : 0;
}

#ifndef PAPER_PURE_PROBE_TEST
int main(int argc, char **argv) { return probe_main(argc, argv); }
#else
#define CHECK(condition) do { \
    if (!(condition)) { \
        fprintf(stderr, "line %d: failed: %s\n", __LINE__, #condition); \
        return 1; \
    } \
} while (0)

int main(void)
{
    const unsigned char model[] = "reMarkable Tatsu";
    CHECK(model_matches(model, sizeof(model)));
    CHECK(!model_matches(model, sizeof(model) - 1));
    CHECK(!model_matches((const unsigned char *)"reMarkable Tatsu\0", sizeof(model) + 1));
    CHECK(!model_matches((const unsigned char *)"reMarkable tatsu", sizeof(model)));
    CHECK(!model_matches(model, 0));
    uint32_t value = 0;
    CHECK(be32((const unsigned char *)"\x00\x00\x05\x7c", 4, &value) == 0 && value == 1404);
    CHECK(be32((const unsigned char *)"\x00\x00\x07\x50", 4, &value) == 0 && value == 1872);
    CHECK(be32((const unsigned char *)"\x00\x00\x00\xe2", 4, &value) == 0 && value == 226);
    const unsigned char cell[] = {0x12, 0x34, 0x56, 0x78, 0};
    CHECK(be32(cell, 4, &value) == 0 && value == UINT32_C(0x12345678));
    CHECK(be32((const unsigned char *)"\xff\xff\xff\xff", 4, &value) == 0 && value == UINT32_MAX);
    CHECK(be32(cell, 3, &value) == -1);
    CHECK(be32(cell, 5, &value) == -1);
    CHECK(be32(cell, 0, &value) == -1);
    CHECK(be32((const unsigned char *)"\0\0\0\0", 4, &value) == -1);
    CHECK(event_name("event0") && event_name("event12345678901234567890"));
    CHECK(!event_name("event") && !event_name("event-1"));
    CHECK(!event_name("event0x") && !event_name("mouse0") && !event_name(""));
    unsigned long bits[BIT_WORDS(KEY_MAX)] = {0};
    bits[0] = 1UL | (1UL << (WORD_BITS - 1));
    bits[1] = 1UL;
    bits[KEY_MAX / WORD_BITS] |= 1UL << (KEY_MAX % WORD_BITS);
    CHECK(bit(bits, 0) && bit(bits, WORD_BITS - 1) && bit(bits, WORD_BITS));
    CHECK(!bit(bits, 1) && bit(bits, KEY_MAX));
    char *help[] = {"paper-pure-probe", "--help", NULL};
    char *bad[] = {"paper-pure-probe", "--unknown", NULL};
    CHECK(probe_main(2, help) == 0);
    CHECK(probe_main(2, bad) == 2);
    CHECK(probe_main(3, help) == 2);
    puts("paper-pure-probe: parsing and CLI tests passed");
    return 0;
}
#endif
