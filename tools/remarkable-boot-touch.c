/* Is a finger on the reMarkable 2 glass at boot, and what does the owner
 * want, on a board whose only button is power.
 *
 * Exit 0: a contact is on the glass, so this boot is stock.
 *      1: no contact, so InkHub may start.
 *      2: unavailable, so this boot is stock.
 *      3: NEVER THIS PROGRAM'S OWN. It can only ever leave with 3 by having
 *         exec'd a chooser that answered InkHub, which replaces this process
 *         and whose exit status becomes this one's.
 *
 * The same three answers the reMarkable 1's `remarkable-boot-key` gives, in
 * the same order and for the same reason: one selector serves both boards, so
 * a probe's status means the same thing on either of them.
 *
 * WHAT IT WILL NOT DO. It never grabs the node, so it consumes nobody's
 * events: each open of an evdev node has its own client queue, and the read
 * window below drains this process's queue and takes nothing out of anybody
 * else's. It never opens the framebuffer. It reads nothing under
 * /sys/bus/i2c, where an attribute read on this controller is an attribute
 * EXECUTED. It refuses any model but "reMarkable 2.0", and it finds the touch
 * node by what the node says it can do rather than by its number.
 *
 * WHY IT WAITS FOR THE NODE. Measured on this tablet on 17 September 2026,
 * the node is there 3.9 s before the selector runs (dmesg puts
 * `input: pt_mt ... input2` at 3.050 s; inkhub-select.service's
 * ExecMainStartTimestampMonotonic is 6,956,145). So the wait below is a
 * backstop for a boot that does not look like that one, not the expected
 * path. What the same dmesg does show is the Parade controller re-issuing
 * PT_GET_HID_DESCRIPTOR_TIMEOUT at 5.80, 8.26, 11.20 and 11.71 s, which
 * straddles the selector's own 6.96 to 7.27 s window on both sides: the slot
 * read can land in the middle of a controller re-enumeration, which is a far
 * likelier way to read nothing than the node being absent. That is what the
 * read window is for, and the stderr line is what tells the two apart.
 *
 * WHAT A FAILED ASK ANSWERS, because the difference decides a boot. A node
 * never found is 2 and a node whose EVIOCGMTSLOTS is refused is 2, both
 * unavailable: a tablet that cannot read its own glass cannot be asked
 * anything on it. A read window that ends having heard nothing is 1, no
 * contact: that is the controller answering that the glass is clear, and only
 * 1 lets an InkHub-selected tablet start InkHub.
 */
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/input.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <time.h>
#include <unistd.h>

#include "remarkable-boot-touch.h"

/* THE TWO BUDGETS, AND THE ARITHMETIC THEY ARE PART OF.
 *
 * 2,500 ms for the node and 1,000 ms for the read window is 3,500 ms at worst
 * (the window was 400 ms until the bench of 18 September 2026, where a finger
 * tapping three or four times a second fell outside it on two boots of five:
 * a full second always holds a landing, and a boot with no finger pays it),
 * and this probe now runs on EVERY boot with an installed payload rather than
 * only where InkHub is the selected startup, because the selector answers a
 * held finger before it reads preferences/startup at all. The unit that runs
 * it (tools/remarkable-startup/inkhub-select.service.rm2) budgets 90 s for
 * the whole start: 0.3 s of select.sh's own shell reads, these 3.5 s, the
 * chooser's 20 s deadline and the crate's 30 s flush ceiling, with the rest
 * for the ext4 mount of a 6.5 GB partition.
 *
 * The node wait costs nothing at all on an ordinary boot (measured at zero on
 * this tablet, above) and is headroom against a boot that is not ordinary.
 *
 * Both are overridable by ARGUMENT and never by the environment, and the
 * override is the host-compiled test binary's rather than the tablet's.
 * select.sh reads four environment variables itself and is right to: its
 * environment is a unit file the installer owns and backs up. This helper's
 * environment is whatever exec'd it, and a helper that could be told from
 * there how long to wait is a helper that could be told to say "no finger".
 */
#define NODE_WAIT_MS 2500
#define READ_WINDOW_MS 1000
/* Never more than one second of listening, whatever an argument asks for:
 * the read window is a second chance at a question that has already been
 * asked once, and the boot is waiting on it. */
#define READ_WINDOW_CEILING_MS 1000

static long now_ms(void) {
    struct timespec ts;
    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0) return 0;
    return (long)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

static int has_bit(const unsigned char *bits, unsigned int bit) {
    return (bits[bit / 8] >> (bit % 8)) & 1u;
}

/* Does this node carry the three things a direct multitouch panel carries:
 * a multitouch X axis, a tracking id, and INPUT_PROP_DIRECT (the sensor is
 * on the glass rather than beside it). A pen, a key node and a Wacom
 * digitizer each fail at least one of the three.
 */
static int is_touch_node(int fd) {
    unsigned char abs_bits[(ABS_MAX + 8) / 8];
    unsigned char props[(INPUT_PROP_MAX + 8) / 8];
    memset(abs_bits, 0, sizeof(abs_bits));
    memset(props, 0, sizeof(props));
    if (ioctl(fd, EVIOCGBIT(EV_ABS, sizeof(abs_bits)), abs_bits) < 0) return 0;
    if (!has_bit(abs_bits, ABS_MT_POSITION_X)) return 0;
    if (!has_bit(abs_bits, ABS_MT_TRACKING_ID)) return 0;
    if (ioctl(fd, EVIOCGPROP(sizeof(props)), props) < 0) return 0;
    return has_bit(props, INPUT_PROP_DIRECT);
}

/* The lowest-numbered /dev/input/eventN that answers to the three
 * capabilities, opened read only and non-blocking, or -1.
 *
 * By capability and never by number, and the lowest rather than the first the
 * directory happens to hand back, so two boots of the same tablet choose the
 * same node.
 */
static int open_touch_node(char *path, size_t path_len) {
    DIR *dir = opendir("/dev/input");
    struct dirent *entry;
    int best = -1;
    int best_fd = -1;
    char best_path[64];
    if (dir == NULL) return -1;
    best_path[0] = '\0';
    while ((entry = readdir(dir)) != NULL) {
        char candidate[64];
        char *end = NULL;
        long number;
        int fd;
        if (strncmp(entry->d_name, "event", 5) != 0) continue;
        number = strtol(entry->d_name + 5, &end, 10);
        if (end == NULL || *end != '\0' || number < 0) continue;
        if (best >= 0 && number >= best) continue;
        /* Composed from the number rather than from the directory entry, so
         * the length is this file's own arithmetic and not the kernel's. */
        snprintf(candidate, sizeof(candidate), "/dev/input/event%ld", number);
        fd = open(candidate, O_RDONLY | O_NONBLOCK | O_CLOEXEC);
        if (fd < 0) continue;
        if (!is_touch_node(fd)) { close(fd); continue; }
        if (best_fd >= 0) close(best_fd);
        best = (int)number;
        best_fd = fd;
        snprintf(best_path, sizeof(best_path), "%s", candidate);
    }
    closedir(dir);
    if (best_fd >= 0) snprintf(path, path_len, "%s", best_path);
    return best_fd;
}

/* How many slots this kernel says the node has, or -1 if it will not say.
 * EVIOCGABS on ABS_MT_SLOT is the only thing that knows, and it is also what
 * sizes the EVIOCGMTSLOTS buffer below.
 */
static int slot_count(int fd) {
    struct input_absinfo slot;
    memset(&slot, 0, sizeof(slot));
    if (ioctl(fd, EVIOCGABS(ABS_MT_SLOT), &slot) < 0) return -1;
    if (slot.maximum < slot.minimum) return -1;
    /* A kernel answer this side of sense. EVIOCGMTSLOTS carries its buffer
     * length in fourteen bits of the request, so an absurd slot count would
     * not fit in the ioctl at all, let alone in a panel: this controller
     * reports ten. A number past this is the ask having failed. */
    if (slot.maximum - slot.minimum >= 1024) return -1;
    return (int)(slot.maximum - slot.minimum) + 1;
}

/* Listen on this process's own queue for a contact starting, for at most
 * `budget` ms. 1 if one arrived, 0 if the window ended having heard nothing,
 * and 0 as well on a read that fails: a window that heard nothing is a clear
 * glass, which is what "the controller answered that nothing is on it" means.
 */
static int contact_arrived(int fd, long budget) {
    long deadline = now_ms() + budget;
    for (;;) {
        struct pollfd pfd;
        struct input_event events[32];
        ssize_t got;
        size_t i;
        int ready;
        long left = deadline - now_ms();
        if (left <= 0) return 0;
        pfd.fd = fd;
        pfd.events = POLLIN;
        pfd.revents = 0;
        ready = poll(&pfd, 1, (int)left);
        if (ready == 0) return 0;
        if (ready < 0) {
            if (errno == EINTR) continue;
            return 0;
        }
        got = read(fd, events, sizeof(events));
        if (got <= 0) {
            if (got < 0 && errno == EINTR) continue;
            if (got < 0 && errno == EAGAIN) continue;
            return 0;
        }
        for (i = 0; i < (size_t)got / sizeof(events[0]); ++i) {
            if (events[i].type == EV_ABS && events[i].code == ABS_MT_TRACKING_ID &&
                events[i].value >= 0) {
                return 1;
            }
        }
    }
}

static int usage(void) {
    fprintf(stderr, "usage: remarkable-boot-touch [--chooser PATH --chooser-asset PATH] "
                    "[--node-wait MS] [--read-window MS]\n");
    return BOOT_TOUCH_UNAVAILABLE;
}

int main(int argc, char **argv) {
    const char *chooser = NULL;
    const char *asset = NULL;
    long node_wait = NODE_WAIT_MS;
    long read_window = READ_WINDOW_MS;
    char model[64];
    char node[64];
    int fd, slots, contacts, waited, i;
    int32_t *ids;
    long started;

    for (i = 1; i < argc; ++i) {
        if (!strcmp(argv[i], "--chooser") && i + 1 < argc) { chooser = argv[++i]; }
        else if (!strcmp(argv[i], "--chooser-asset") && i + 1 < argc) { asset = argv[++i]; }
        else if (!strcmp(argv[i], "--node-wait") && i + 1 < argc) { node_wait = atol(argv[++i]); }
        else if (!strcmp(argv[i], "--read-window") && i + 1 < argc) { read_window = atol(argv[++i]); }
        else return usage();
    }
    if (node_wait < 0) node_wait = 0;
    if (read_window < 0) read_window = 0;
    if (read_window > READ_WINDOW_CEILING_MS) read_window = READ_WINDOW_CEILING_MS;
    /* The chooser needs its picture and the picture's path is the shell's to
     * know. Half a pair is a chooser that would meet its own missing-asset
     * rule and answer stock without anybody being told why. */
    if ((chooser == NULL) != (asset == NULL)) return usage();

    memset(model, 0, sizeof(model));
    fd = open("/proc/device-tree/model", O_RDONLY | O_CLOEXEC);
    if (fd < 0) return BOOT_TOUCH_UNAVAILABLE;
    if (read(fd, model, sizeof(model) - 1) <= 0) { close(fd); return BOOT_TOUCH_UNAVAILABLE; }
    close(fd);
    if (strcmp(model, "reMarkable 2.0")) return BOOT_TOUCH_UNAVAILABLE;

    node[0] = '\0';
    started = now_ms();
    for (;;) {
        fd = open_touch_node(node, sizeof(node));
        if (fd >= 0) break;
        if (now_ms() - started >= node_wait) {
            fprintf(stderr, "remarkable-boot-touch: no node under /dev/input answered to a "
                            "direct multitouch panel in %ld ms, so this boot is stock\n",
                    node_wait);
            return BOOT_TOUCH_UNAVAILABLE;
        }
        /* Ten milliseconds between looks: the node appears when the driver
         * publishes it and nothing here can be told about it any sooner. */
        poll(NULL, 0, 10);
    }
    waited = (int)(now_ms() - started);

    slots = slot_count(fd);
    if (slots < 0) {
        fprintf(stderr, "remarkable-boot-touch: %s after %d ms: the kernel would not say how "
                        "many slots it has (%s), so this boot is stock\n",
                node, waited, strerror(errno));
        close(fd);
        return BOOT_TOUCH_UNAVAILABLE;
    }
    /* The buffer EVIOCGMTSLOTS wants: the code it is asked about, then one
     * value per slot. Sized from what the kernel just said rather than from a
     * number chosen here. */
    ids = calloc((size_t)slots + 1, sizeof(int32_t));
    if (ids == NULL) {
        fprintf(stderr, "remarkable-boot-touch: %s after %d ms: no memory for %d slots, "
                        "so this boot is stock\n", node, waited, slots);
        close(fd);
        return BOOT_TOUCH_UNAVAILABLE;
    }
    ids[0] = ABS_MT_TRACKING_ID;
    if (ioctl(fd, EVIOCGMTSLOTS(((size_t)slots + 1) * sizeof(int32_t)), ids) < 0) {
        fprintf(stderr, "remarkable-boot-touch: %s after %d ms, %d slots: EVIOCGMTSLOTS was "
                        "refused (%s), so this boot is stock\n",
                node, waited, slots, strerror(errno));
        free(ids);
        close(fd);
        return BOOT_TOUCH_UNAVAILABLE;
    }
    contacts = boot_touch_contacts(ids + 1, slots);
    free(ids);

    if (contacts == 0 && read_window > 0) {
        /* The controller said nothing useful, which on this board is as
         * likely to be a re-enumeration as an empty glass. One more listen,
         * bounded, before an answer that costs an InkHub boot. */
        if (contact_arrived(fd, read_window)) contacts = 1;
    }

    /* The line, and then the answer: both are boot_touch_answer's, which the
     * host-compiled test binary compiles from the same header. */
    return boot_touch_answer(node, waited, slots, contacts, read_window, chooser, asset, fd);
}
