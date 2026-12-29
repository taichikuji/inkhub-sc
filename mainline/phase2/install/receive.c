/* Bounded file reception for the RAM installer. Never opens a block device.
 * The caller supplies an already-created staging directory on the books
 * partition after its RAM/board/storage gates. Received files are UNTRUSTED
 * until the signed release verifier has checked them. No shell commands or
 * client-supplied paths are accepted here. A lost connection fails closed.
 */
#define _POSIX_C_SOURCE 200809L
#define _DARWIN_C_SOURCE
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <unistd.h>

static int wait_for(int fd, short events) {
    struct pollfd p = {fd, events, 0};
    int n;
    do n = poll(&p, 1, 30000); while (n < 0 && errno == EINTR);
    return n > 0 && (p.revents & events) ? 0 : -1;
}
static int output(const char *s) {
    size_t n = strlen(s);
    while (n) {
        if (wait_for(1, POLLOUT)) return -1;
        ssize_t done = write(1, s, n);
        if (done < 0 && errno == EINTR) continue;
        if (done <= 0) return -1;
        s += done; n -= (size_t)done;
    }
    return 0;
}
static int line(char *s, size_t capacity) {
    size_t n = 0;
    while (n + 1 < capacity) {
        if (wait_for(0, POLLIN)) return -1;
        char c;
        ssize_t got = read(0, &c, 1);
        if (got < 0 && errno == EINTR) continue;
        if (got != 1 || c == 0) return -1;
        if (c == '\n') { s[n] = 0; return 0; }
        s[n++] = c;
    }
    return -1;
}
static int receive(int dir, const char *name, uint64_t size) {
    struct statvfs space;
    if (fstatvfs(dir, &space) || size + 32*1024*1024ULL >
        (uint64_t)space.f_bavail * space.f_frsize) {
        output("ERROR space\n"); return -1;
    }
    // One receiver per staging directory. Never truncate a stale partial file.
    int fd = openat(dir, "incoming.part", O_WRONLY|O_CREAT|O_EXCL|O_NOFOLLOW, 0600);
    if (fd < 0) { output("ERROR staging\n"); return -1; }
    int ok = output("READY\n") == 0;
    uint64_t left = size;
    unsigned char buffer[65536];
    while (ok && left) {
        if (wait_for(0, POLLIN)) { ok = 0; break; }
        size_t want = left < sizeof buffer ? (size_t)left : sizeof buffer;
        ssize_t n = read(0, buffer, want);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) { ok = 0; break; }
        size_t at = 0;
        while (at < (size_t)n) {
            ssize_t written = write(fd, buffer+at, (size_t)n-at);
            if (written < 0 && errno == EINTR) continue;
            if (written <= 0) { ok = 0; break; }
            at += (size_t)written;
        }
        left -= (uint64_t)n;
    }
    if (ok && fsync(fd)) ok = 0;
    if (close(fd)) ok = 0;
    if (ok && renameat(dir, "incoming.part", dir, name)) ok = 0;
    if (ok && fsync(dir)) ok = 0;
    if (!ok) { unlinkat(dir, "incoming.part", 0); output("ERROR incomplete\n"); return -1; }
    return output("SAVED\n");
}
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    int dir = open(argv[1], O_RDONLY|O_DIRECTORY|O_NOFOLLOW);
    if (dir < 0) return 2;
    char request[128];
    int result = 0;
    while (!line(request, sizeof request)) {
        if (!strcmp(request, "END")) { result = output("DONE\n"); close(dir); return result ? 1 : 0; }
        char key[24], digits[24], extra;
        if (sscanf(request, "PUT %23s %23s %c", key, digits, &extra) != 2 ||
            strspn(digits, "0123456789") != strlen(digits)) { result = 1; break; }
        const char *name = NULL; uint64_t limit = 0;
        if (!strcmp(key, "manifest")) { name = "manifest.json"; limit = 1024*1024; }
        if (!strcmp(key, "signature")) { name = "manifest.json.minisig"; limit = 16384; }
        if (!strcmp(key, "bundle")) { name = "release.tar"; limit = 1024*1024*1024ULL; }
        errno = 0;
        unsigned long long size = strtoull(digits, NULL, 10);
        if (!name || errno || !size || size > limit) { result = 1; break; }
        if (receive(dir, name, size)) { close(dir); return 1; }
    }
    output("ERROR protocol\n"); close(dir); return 1;
}
