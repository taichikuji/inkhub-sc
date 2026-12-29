/* The reMarkable 2 boot probe's decisions, proved on the build host.
 *
 * WHY THIS BINARY EXISTS. The helper itself can only be run under
 * qemu-arm-static on the build host, where it opens the absolute path
 * /proc/device-tree/model, finds the host's own, and exits 2 before it
 * decides anything: tools/remarkable-startup-build.sh's qemu check for it is
 * therefore "no model, exit 2", exactly like remarkable-boot-key's, and it
 * cannot be more than that. A fixture model file is unreachable without an
 * environment override inside the helper, and the helper takes no environment
 * at all on purpose.
 *
 * So the two things worth proving are compiled a second time, natively, out
 * of tools/remarkable-boot-touch.h, which is the same code the helper links:
 *
 *   the slot table, which is what a tracking-id array means;
 *   the handover, which is the whole of the answer channel between the probe
 *   and the chooser, argv included, and the proof that exactly one touch
 *   descriptor crosses the exec and that it is the one argv names.
 *
 * It writes only inside a directory it makes itself and removes, opens no
 * device and touches no tablet.
 */
#define _GNU_SOURCE
#include <fcntl.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <sys/wait.h>
#include <unistd.h>

#include "remarkable-boot-touch.h"

static int failures;
static int checks;

static void ok(int condition, const char *what) {
    ++checks;
    if (condition) {
        printf("   ok  %s\n", what);
    } else {
        ++failures;
        printf(" FAIL  %s\n", what);
    }
}

static void equal(int got, int want, const char *what) {
    ++checks;
    if (got == want) {
        printf("   ok  %s (%d)\n", what, got);
    } else {
        ++failures;
        printf(" FAIL  %s: got %d, wanted %d\n", what, got, want);
    }
}

/* ------------------------------------------------------------------ */
/* The slot table                                                      */

static void slot_table(void) {
    const int32_t none[] = { -1, -1, -1, -1, -1 };
    const int32_t one[] = { -1, -1, 47, -1, -1 };
    const int32_t several[] = { 12, -1, 47, 48, -1 };
    const int32_t longer[] = { 1, 2, 3, 4, 5, 6, 7, 8 };

    equal(boot_touch_contacts(none, 5), 0, "every slot at -1 is a clear glass");
    equal(boot_touch_contacts(one, 5), 1, "one tracking id is one finger");
    equal(boot_touch_contacts(several, 5), 3, "three tracking ids are three fingers");
    /* A short array is an array the kernel said nothing about: no slots is no
     * contacts rather than a read of whatever is next in memory. */
    equal(boot_touch_contacts(none, 0), 0, "a slot count of zero is no contacts");
    equal(boot_touch_contacts(none, -3), 0, "a negative slot count is no contacts");
    equal(boot_touch_contacts(NULL, 5), 0, "no array at all is no contacts");
    /* And an array longer than the count reads the count and stops: the
     * kernel's own answer is what says how much of the buffer means anything. */
    equal(boot_touch_contacts(longer, 3), 3, "an array longer than the count is read to the count");
    equal(boot_touch_contacts(longer, 8), 8, "and the whole of it when the count says so");
}

/* ------------------------------------------------------------------ */
/* The handover                                                        */

static char work[128];

static void write_stub(const char *path, const char *node, const char *count,
                       const char *asset, int code) {
    FILE *f = fopen(path, "w");
    if (f == NULL) { perror(path); exit(1); }
    /* THE STUB IS THE ASSERTION. It checks what the exec handed it before it
     * answers at all, so a probe that composed its own asset path, passed a
     * fifth argument or did NOT hand the node's descriptor over fails here
     * rather than on the glass. Since 18 September 2026 the descriptor is
     * meant to cross (the controller sleeps when the node has no client, and
     * wakes deaf to a finger that is tapping): the fourth argument is its
     * number, that number is open on the node, and it is the ONLY descriptor
     * on the node. 90 and up are the stub's own complaints and are not
     * answers the chooser may ever give. */
    fprintf(f,
        "#!/bin/sh\n"
        "[ \"$#\" = 4 ] || exit 90\n"
        "[ \"$1\" = '%s' ] || exit 91\n"
        "[ \"$2\" = '%s' ] || exit 92\n"
        "[ \"$3\" = '%s' ] || exit 93\n"
        "[ \"$(readlink /proc/self/fd/$4 2>/dev/null)\" = '%s' ] || exit 94\n"
        "held=0\n"
        "for fd in /proc/self/fd/*; do\n"
        "    target=$(readlink \"$fd\" 2>/dev/null) || continue\n"
        "    [ \"$target\" = '%s' ] && held=$((held + 1))\n"
        "done\n"
        "[ \"$held\" = 1 ] || exit 97\n"
        "exit %d\n",
        node, count, asset, node, node, code);
    fclose(f);
    if (chmod(path, 0755) != 0) { perror(path); exit(1); }
}

/* Run the probe's tail in a child, with a descriptor open on the stand-in
 * node exactly as the helper has one, and give back the child's exit status.
 * The child's stderr goes to `log` so the line can be read afterwards.
 */
static int run_answer(const char *node, int contacts, const char *chooser,
                      const char *asset, const char *log) {
    pid_t child = fork();
    int status = 0;
    if (child < 0) { perror("fork"); exit(1); }
    if (child == 0) {
        int fd = open(log, O_WRONLY | O_CREAT | O_TRUNC, 0644);
        if (fd < 0) _exit(95);
        if (dup2(fd, 2) < 0) _exit(95);
        close(fd);
        /* The descriptor the helper holds when it hands over: read only and
         * opened O_CLOEXEC as the helper opens it, so what lets it cross the
         * exec is the hand-over clearing that flag and nothing else. */
        fd = open(node, O_RDONLY | O_CLOEXEC);
        if (fd < 0) _exit(96);
        _exit(boot_touch_answer(node, 0, 10, contacts, 1000, chooser, asset, fd));
    }
    if (waitpid(child, &status, 0) < 0) { perror("waitpid"); exit(1); }
    if (!WIFEXITED(status)) return -1;
    return WEXITSTATUS(status);
}

static int log_has(const char *log, const char *needle) {
    char buffer[4096];
    size_t got;
    FILE *f = fopen(log, "r");
    if (f == NULL) return 0;
    got = fread(buffer, 1, sizeof(buffer) - 1, f);
    fclose(f);
    buffer[got] = '\0';
    return strstr(buffer, needle) != NULL;
}

static void handover_table(void) {
    char node[192], asset[192], log[192], stub[192], missing[192], unreadable[192];
    FILE *f;
    int code;

    snprintf(node, sizeof(node), "%s/event-stand-in", work);
    snprintf(asset, sizeof(asset), "%s/chooser.pgm", work);
    snprintf(log, sizeof(log), "%s/stderr", work);
    snprintf(stub, sizeof(stub), "%s/chooser", work);
    snprintf(missing, sizeof(missing), "%s/no-such-chooser", work);
    snprintf(unreadable, sizeof(unreadable), "%s/not-executable", work);
    f = fopen(node, "w"); if (f == NULL) { perror(node); exit(1); } fclose(f);
    f = fopen(asset, "w"); if (f == NULL) { perror(asset); exit(1); } fclose(f);
    f = fopen(unreadable, "w"); if (f == NULL) { perror(unreadable); exit(1); }
    fputs("#!/bin/sh\nexit 3\n", f); fclose(f);

    /* Without a chooser the old behaviour, which is what a payload staged
     * before the chooser existed still has. */
    equal(run_answer(node, 1, NULL, NULL, log), BOOT_TOUCH_CONTACT,
          "a contact with no chooser is stock");
    ok(log_has(log, "a finger is on the glass, so stock"),
       "and the line says which reading it was");
    equal(run_answer(node, 0, NULL, NULL, log), BOOT_TOUCH_CLEAR,
          "a clear glass with no chooser lets InkHub start");

    /* And a clear glass never reaches the chooser at all, whatever it would
     * have said: the question is only asked of somebody who is holding it. */
    write_stub(stub, node, "1", asset, 3);
    equal(run_answer(node, 0, stub, asset, log), BOOT_TOUCH_CLEAR,
          "a clear glass does not exec the chooser");

    /* The answer channel, in full: the chooser's status becomes the probe's,
     * and the stub has already asserted the four argv items and that the
     * node's descriptor, and only that one, crossed the exec. */
    for (code = 0; code <= 3; ++code) {
        char what[96];
        if (code == 1) continue; /* 1 is the probe's own and the chooser never answers it */
        write_stub(stub, node, "1", asset, code);
        snprintf(what, sizeof(what), "a chooser that exits %d makes the probe exit %d", code, code);
        equal(run_answer(node, 1, stub, asset, log), code, what);
        ok(log_has(log, "asking on the glass"),
           "and the probe's own line was printed before the exec");
        ok(log_has(log, node), "naming the node it opened");
    }

    /* The slot count goes across as the number the probe actually read, for
     * the chooser's own line and for nothing else. */
    write_stub(stub, node, "3", asset, 3);
    equal(run_answer(node, 3, stub, asset, log), 3, "the slot count crosses the exec");

    /* A chooser that is not there and one that cannot be exec'd are not
     * refusals: they are the answer the finger hold gave before it existed. */
    write_stub(stub, node, "1", asset, 3);
    equal(run_answer(node, 1, missing, asset, log), BOOT_TOUCH_CONTACT,
          "a chooser that is not there falls back to stock");
    ok(log_has(log, "would not start"), "and says so");
    equal(run_answer(node, 1, unreadable, asset, log), BOOT_TOUCH_CONTACT,
          "a chooser that cannot be exec'd falls back to stock");

    /* The asset path is the one the shell handed over and never one the probe
     * composed: the stub is written to expect this one and no other. */
    write_stub(stub, node, "1", "/some/other/chooser.pgm", 3);
    equal(run_answer(node, 1, stub, asset, log), 93,
          "the asset path in argv is the one --chooser-asset was given");
}

int main(void) {
    int status;
    char command[256];
    snprintf(work, sizeof(work), "/tmp/remarkable-boot-touch-test-%d", (int)getpid());
    if (mkdir(work, 0755) != 0) { perror(work); return 1; }

    printf("the slot table\n");
    slot_table();
    printf("the handover\n");
    handover_table();

    snprintf(command, sizeof(command), "rm -rf %s", work);
    status = system(command);
    (void)status;
    printf("%d checks, %d failures\n", checks, failures);
    return failures == 0 ? 0 : 1;
}
