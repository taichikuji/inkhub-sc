/* remarkable2-fb-neutral: put the reMarkable 2 panel in its neutral state.
 *
 * The LCDIF scans /dev/fb0 continuously while the panel is unblanked. With
 * prevent-frying-pan the driver re-points the next-buffer register at the
 * last slot (16) after every flip, and both software TCONs keep slot 16 as
 * the zero pan buffer (no drive), so a dead TCON leaves a neutral frame
 * scanning with the rails on. This helper is for that case (SIGKILL, OOM,
 * a crash before the blank): it makes sure slot 16 carries no drive
 * commands (rewriting it with the zero pan buffer if not), pans to slot
 * 16 and blanks (FB_BLANK_POWERDOWN: controller stopped, SDOE and
 * EPD_VCOM released, the sy7636a rails off). Blanking an already blanked
 * panel is harmless.
 *
 *   remarkable2-fb-neutral [--root DIR] [--fb PATH] [--dry-run]
 *                          [--governor NAME]
 *
 * THE DRIVER NAME IS THE GATE, AND THE GEOMETRY IS NOT. mxs-lcdif is
 * what says this framebuffer is the LCDIF ring rather than some other
 * board's panel, and a wrong name is the one thing that makes writing to
 * it dangerous. The 260 x 23936 at 32 bpp with stride 1040 is what fb0
 * reads once a TCON has configured it, and this helper's whole reason for
 * existing is the boot where none did: on a cold InkHub boot with no
 * xochitl, fb0 carries the mxsfb probe default until a session sets it.
 * Refusing there would refuse to put the rails down on exactly the
 * tablet that needs it. So: the three values are read and said out loud,
 * the pan to slot 16 is skipped unless they are the proved ones (panning
 * a ring that is not seventeen slots is how a wrong frame reaches the
 * glass), and the blank and the governor happen either way. Blanking is
 * safe on any geometry: it stops the controller rather than writing
 * through it.
 *
 * --dry-run reads sysfs and stops before opening the device. --root
 * prefixes /sys and /dev/fb0 so the refusals run under qemu.
 * Exit: 0 done, 2 usage, 3 refused (not an mxs-lcdif fb0), 5 ioctl
 * failure.
 *
 * --governor NAME writes NAME into the one cpufreq policy of this SoC
 * (policy0; cpu1 cpufreq is a symlink to it). An InkHub session holds
 * the cores at performance for the whole of its life, because the
 * generator misses its tick at 792 MHz, and the clock is volatile: a
 * session that died without putting it back leaves the tablet running
 * stock at 1.2 GHz until it reboots. This is the one place that is
 * fixed without a session, so the recovery unit, inkhub.service's
 * ExecStopPost and --select stock all pass the board default, ondemand.
 * NAME is the fallback: if the session wrote down what it replaced
 * (/run/inkhub-startup/governor-previous, tmpfs) that value wins, and
 * the note is removed once the clock is back. Without the option nothing
 * is written.
 *
 * Never run this while xochitl (or any TCON) holds fb0.
 */
#include <errno.h>
#include <fcntl.h>
#include <linux/fb.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <unistd.h>

#define SLOT_LINES 1408
#define LINE_BYTES 1040
#define CELLS 260
#define SLOTS 17
#define NEUTRAL_SLOT 16
#define SLOT_BYTES ((size_t)SLOT_LINES * LINE_BYTES)

static const char *root = "";
static const char *fb_path = NULL;
static const char *governor = NULL;

/* What the session wrote down before it took the clock, if it got that
 * far. A session records the governor it replaced in this tmpfs file
 * (inkhub-platform-linux swtcon::GOVERNOR_RECORD), because by the time
 * this helper runs there is no session left to ask. The board default on
 * the command line is the fallback, not the first choice: a tablet whose
 * governor was something else when the session started should get that
 * something else back.
 *
 * Anything that is not a plain governor name is ignored rather than
 * written into sysfs. */
#define GOVERNOR_RECORD "/run/inkhub-startup/governor-previous"
static int recorded_governor(char *out, size_t n) {
    char path[512], line[64];
    snprintf(path, sizeof path, "%s%s", root, GOVERNOR_RECORD);
    FILE *f = fopen(path, "r");
    if (!f) return -1;
    int got = fgets(line, (int)sizeof line, f) != NULL;
    fclose(f);
    if (!got) return -1;
    size_t l = strlen(line);
    while (l && (line[l - 1] == '\n' || line[l - 1] == '\r' || line[l - 1] == ' ')) line[--l] = 0;
    if (l == 0 || l >= n) return -1;
    for (size_t i = 0; i < l; i++) {
        char c = line[i];
        int ok = (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') ||
                 (c >= '0' && c <= '9') || c == '_' || c == '-';
        if (!ok) { printf("neutral: %s holds %s, which is not a governor name; ignoring it\n", path, line); return -1; }
    }
    memcpy(out, line, l + 1);
    printf("neutral: %s says the session took the clock from %s\n", path, out);
    return 0;
}

/* The one cpufreq policy. Written with the same fopen/fputs a shell
 * redirect would use: the kernel takes the whole string as the value. */
static int write_governor(const char *fallback) {
    char path[512], recorded[64], value[64];
    snprintf(value, sizeof value, "%s", recorded_governor(recorded, sizeof recorded) == 0 ? recorded : fallback);
    snprintf(path, sizeof path, "%s/sys/devices/system/cpu/cpufreq/policy0/scaling_governor", root);
    FILE *f = fopen(path, "w");
    if (!f) { printf("neutral: %s: %s\n", path, strerror(errno)); return -1; }
    int ok = fputs(value, f) >= 0;
    if (fclose(f) != 0) ok = 0;
    if (!ok) { printf("neutral: %s: %s\n", path, strerror(errno)); return -1; }
    printf("neutral: governor %s written to %s\n", value, path);
    char record[512];
    snprintf(record, sizeof record, "%s%s", root, GOVERNOR_RECORD);
    if (remove(record) == 0) printf("neutral: %s removed; the clock is the board's again\n", record);
    return 0;
}

static int read_sysfs(const char *rel, char *out, size_t n) {
    char path[512];
    snprintf(path, sizeof path, "%s%s", root, rel);
    FILE *f = fopen(path, "r");
    if (!f) { fprintf(stderr, "neutral: %s: %s\n", path, strerror(errno)); return -1; }
    if (!fgets(out, (int)n, f)) { fclose(f); fprintf(stderr, "neutral: %s: empty\n", path); return -1; }
    fclose(f);
    size_t l = strlen(out);
    while (l && (out[l - 1] == '\n' || out[l - 1] == ' ')) out[--l] = 0;
    return 0;
}

/* The zero pan buffer, as the TCONs build it: preamble rows 0..3 and one
 * content row per panel column, all with the control bits in the high
 * half of each cell and no drive commands in the low half. */
static void or_range(uint32_t *line, uint32_t v, int start, int len) {
    for (int i = start; i < start + len; i++) line[i] |= v;
}
static void fill_first_line(uint32_t *line) {
    for (int i = 0; i < CELLS; i++) line[i] = 0x00430000u;
    or_range(line, 0x00040000u, 20, 123);
    for (int i = 40; i < 103; i++) line[i] &= 0xfffdffffu;
}
static void fill_line(uint32_t *line, int content) {
    for (int i = 0; i < CELLS; i++) line[i] = 0x00410000u;
    or_range(line, 0x00200000u, 8, 0xb);
    or_range(line, 0x00020000u, 0x37, 200);
    if (content) or_range(line, 0x00100000u, 0x1a, 0xea);
}
static void fill_zero_slot(uint8_t *slot) {
    uint32_t *cells = (uint32_t *)slot;
    fill_first_line(cells);
    fill_line(cells + CELLS, 0);
    fill_line(cells + 2 * CELLS, 0);
    fill_line(cells + 3 * CELLS, 1);
    for (int r = 4; r < SLOT_LINES; r++)
        memcpy(cells + r * CELLS, cells + 3 * CELLS, LINE_BYTES);
}

/* True when no content cell of the slot carries a drive command. */
static int slot_is_neutral(const uint8_t *slot) {
    const uint32_t *cells = (const uint32_t *)slot;
    for (int r = 3; r < SLOT_LINES; r++)
        for (int c = 0x1a; c < 0x1a + 0xea; c++)
            if (cells[r * CELLS + c] & 0xffffu) return 0;
    return 1;
}

int main(int argc, char **argv) {
    int dry = 0;
    for (int i = 1; i < argc; i++) {
        if (!strcmp(argv[i], "--dry-run")) dry = 1;
        else if (!strcmp(argv[i], "--root") && i + 1 < argc) root = argv[++i];
        else if (!strcmp(argv[i], "--fb") && i + 1 < argc) fb_path = argv[++i];
        else if (!strcmp(argv[i], "--governor") && i + 1 < argc) governor = argv[++i];
        else { fprintf(stderr, "usage: remarkable2-fb-neutral [--root DIR] [--fb PATH] [--dry-run] [--governor NAME]\n"); return 2; }
    }
    /* The clock first, and whatever the panel checks below say: a
     * session that died left the cores at performance, and a board
     * whose fb0 is not what we expected is still a board running at
     * 1.2 GHz. */
    if (governor) {
        if (dry) printf("neutral: dry run, the governor would go to %s\n", governor);
        else write_governor(governor);
    }
    char name[64], vsize[64], bpp[16], stride[16];
    if (read_sysfs("/sys/class/graphics/fb0/name", name, sizeof name) ||
        read_sysfs("/sys/class/graphics/fb0/virtual_size", vsize, sizeof vsize) ||
        read_sysfs("/sys/class/graphics/fb0/bits_per_pixel", bpp, sizeof bpp) ||
        read_sysfs("/sys/class/graphics/fb0/stride", stride, sizeof stride))
        return 3;
    printf("neutral: fb0 is %s, virtual %s, %s bpp, stride %s\n", name, vsize, bpp, stride);
    if (strcmp(name, "mxs-lcdif")) {
        printf("neutral: REFUSED, fb0 is not an mxs-lcdif framebuffer (it says %s)\n", name);
        return 3;
    }
    int proved = !strcmp(vsize, "260,23936") && !strcmp(bpp, "32") && !strcmp(stride, "1040");
    if (!proved)
        printf("neutral: this is not the proved geometry (260,23936, 32 bpp, stride 1040), "
               "so slot 16 is left alone and not panned; the rails still come down\n");
    if (dry) { printf("neutral: dry run, device not opened\n"); return 0; }

    char path[512];
    if (fb_path) snprintf(path, sizeof path, "%s", fb_path);
    else snprintf(path, sizeof path, "%s/dev/fb0", root);
    int fd = open(path, O_RDWR | O_CLOEXEC);
    if (fd < 0) { fprintf(stderr, "neutral: open %s: %s\n", path, strerror(errno)); return 5; }

    struct fb_var_screeninfo var;
    if (ioctl(fd, FBIOGET_VSCREENINFO, &var) < 0) {
        fprintf(stderr, "neutral: FBIOGET_VSCREENINFO on %s: %s\n", path, strerror(errno)); close(fd); return 5;
    }
    printf("neutral: var %ux%u virtual %ux%u yoffset %u %u bpp\n",
           var.xres, var.yres, var.xres_virtual, var.yres_virtual, var.yoffset, var.bits_per_pixel);
    if (var.xres != CELLS || var.yres != SLOT_LINES || var.yres_virtual < SLOTS * SLOT_LINES || var.bits_per_pixel != 32) {
        printf("neutral: the var geometry is not %dx%d with %d slots at 32 bpp, "
               "so slot 16 is left alone and not panned\n", CELLS, SLOT_LINES, SLOTS);
        proved = 0;
    }

    /* Slot 16 starts at 16 * 1408 * 1040 = 23,429,120 bytes, page aligned.
     * Only on the proved ring: on any other geometry that offset is not
     * the last slot and the pan would put an arbitrary frame in front of
     * the LCDIF. The blank below needs none of it. */
    if (proved) {
        off_t off = (off_t)NEUTRAL_SLOT * SLOT_BYTES;
        uint8_t *slot = mmap(NULL, SLOT_BYTES, PROT_READ | PROT_WRITE, MAP_SHARED, fd, off);
        if (slot == MAP_FAILED) {
            fprintf(stderr, "neutral: mmap slot 16: %s\n", strerror(errno));
        } else {
            if (slot_is_neutral(slot)) {
                printf("neutral: slot 16 carries no drive commands\n");
            } else {
                printf("neutral: slot 16 carried drive commands, rewriting it with the zero pan buffer\n");
                uint8_t *zero = malloc(SLOT_BYTES);
                if (!zero) { fprintf(stderr, "neutral: out of memory\n"); munmap(slot, SLOT_BYTES); close(fd); return 5; }
                fill_zero_slot(zero);
                memcpy(slot, zero, SLOT_BYTES);
                free(zero);
            }
            munmap(slot, SLOT_BYTES);
        }

        var.yoffset = NEUTRAL_SLOT * SLOT_LINES;
        var.xoffset = 0;
        if (ioctl(fd, FBIOPAN_DISPLAY, &var) < 0) {
            if (errno == EINVAL) printf("neutral: pan to slot 16 refused with EINVAL (already blanked)\n");
            else printf("neutral: pan to slot 16 failed: %s\n", strerror(errno));
        } else {
            printf("neutral: panned to slot 16\n");
        }
    }
    if (ioctl(fd, FBIOBLANK, FB_BLANK_POWERDOWN) < 0) {
        fprintf(stderr, "neutral: FBIOBLANK POWERDOWN failed: %s\n", strerror(errno)); close(fd); return 5;
    }
    printf("neutral: blanked (FB_BLANK_POWERDOWN), controller stopped, rails released\n");
    close(fd);
    return 0;
}
