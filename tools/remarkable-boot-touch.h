/* The reMarkable 2 boot probe's decisions, in a header so that the helper and
 * a host-compiled test binary compile the same code.
 *
 * Nothing here opens a device, reads a clock or knows what a panel is. The
 * first function is arithmetic over the array the kernel hands back from
 * EVIOCGMTSLOTS; the second is the exec that makes the chooser the probe's
 * own process; the third is the probe's whole tail, the one line and the
 * answer. tools/remarkable-boot-touch-test.c drives all three off device and
 * tools/remarkable-startup-build.sh runs it.
 */
#ifndef REMARKABLE_BOOT_TOUCH_H
#define REMARKABLE_BOOT_TOUCH_H

#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <unistd.h>

/* A contact is on the glass, so this boot is stock. */
#define BOOT_TOUCH_CONTACT 0
/* No contact, so InkHub may start. */
#define BOOT_TOUCH_CLEAR 1
/* The glass could not be read at all, so this boot is stock. */
#define BOOT_TOUCH_UNAVAILABLE 2

/* How many of the kernel's slots hold a tracking id.
 *
 * `ids` is EVIOCGMTSLOTS's answer with its leading code word already
 * stripped: one int32 per slot, -1 for a slot with nothing on it, and any
 * other value a finger. `slots` is what the kernel said it has, which is
 * the only thing that says how much of the array means anything: a caller
 * that passes fewer than it allocated reads fewer, and a count that is not
 * a count at all is no contacts rather than a walk off the end.
 */
static int boot_touch_contacts(const int32_t *ids, int slots) {
    int held = 0;
    int i;
    if (ids == NULL || slots <= 0) return 0;
    for (i = 0; i < slots; ++i) {
        if (ids[i] != -1) ++held;
    }
    return held;
}

/* Hand this process to the chooser, and never come back from it.
 *
 * THE ANSWER CHANNEL IS THE EXIT STATUS, so the chooser replaces this
 * process rather than being spawned by it: whatever select.sh reads is one
 * exit status from one process whether the chooser ran or not. Four things
 * go in argv, and THE NODE'S DESCRIPTOR GOES WITH THEM, which is the bench's
 * correction of 18 September 2026. The first build closed the node on the
 * exec and let the chooser open it again after its frame, four seconds
 * later, and the chooser then heard nothing at all: on this board the
 * driver's close callback is pm_runtime_put (pt_mt_common.c, pt_mt_close),
 * so a node with no client lets the controller sleep, and the open that
 * follows wakes it with the owner's finger still tapping, which it takes for
 * its resting baseline. Two runs chose a tile and were counted as no answer.
 * So the descriptor stays open across the exec (FD_CLOEXEC is cleared just
 * before it, and the number is the fourth argument), the controller never
 * sleeps between the probe and the chooser, and the chooser throws away
 * whatever is queued when its frame reaches the glass, which is what keeps a
 * tap made before the tiles were visible from answering them.
 *
 * The asset path arrives from select.sh and is carried through untouched.
 * The chooser reads no environment and $root is overridable, so a path
 * composed here would be wrong on every fixture tree and on every tree an
 * operator staged elsewhere.
 *
 * A chooser that cannot be exec'd is not a refusal: it is the answer the
 * finger hold gave before the chooser existed, so this returns 0 and the
 * tablet boots stock.
 */
static int boot_touch_hand_over(const char *chooser, const char *node,
                                int contacts, const char *asset, int fd) {
    char count[16], descriptor[16];
    int flags;
    snprintf(count, sizeof(count), "%d", contacts);
    snprintf(descriptor, sizeof(descriptor), "%d", fd);
    /* The one descriptor that crosses: read only, non-blocking, on the node. */
    flags = fcntl(fd, F_GETFD);
    if (flags >= 0) fcntl(fd, F_SETFD, flags & ~FD_CLOEXEC);
    execl(chooser, chooser, node, count, asset, descriptor, (char *)NULL);
    fprintf(stderr, "remarkable-boot-touch: %s would not start, so this boot is "
                    "stock, which is what a finger held on the glass has always meant\n",
            chooser);
    return BOOT_TOUCH_CONTACT;
}

/* The one line, and then the answer.
 *
 * THE LINE IS PRINTED BEFORE THE EXEC on every path, because without it a
 * bench step cannot tell "no finger" from "never asked the controller", and
 * those are the two outcomes the override turns on. It says the node that was
 * chosen, how long the wait for it cost, how many slots the kernel reported
 * and how many of them held a tracking id.
 *
 * The descriptor on the node is deliberately NOT closed here: on the paths
 * that do not exec it goes with the process, and on the one that does it is
 * the thing handed over, which the test binary proves by walking the stub's
 * own descriptors after the exec.
 */
static int boot_touch_answer(const char *node, int waited, int slots, int contacts,
                             long read_window, const char *chooser, const char *asset,
                             int fd) {
    fprintf(stderr, "remarkable-boot-touch: %s after %d ms, %d slots, %d with a tracking id "
                    "(read window %ld ms); %s\n",
            node, waited, slots, contacts, read_window,
            contacts > 0
                ? (chooser != NULL ? "asking on the glass" : "a finger is on the glass, so stock")
                : "the glass is clear, so InkHub may start");
    fflush(stderr);
    if (contacts == 0) return BOOT_TOUCH_CLEAR;
    if (chooser == NULL) return BOOT_TOUCH_CONTACT;
    return boot_touch_hand_over(chooser, node, contacts, asset, fd);
}

#endif
