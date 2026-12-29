/* Bench-only bounded kernel recorder. Usage: kmsg-record INPUT NEW_DIRECTORY
 * INPUT is /dev/kmsg on device, a regular file/FIFO in tests. Two 256 KiB
 * files bound storage. Each read is synced before accepting the next one.
 * This preserves completed writes across reboot, not messages never emitted
 * by a hard-locked CPU, nor a storage controller's uncompleted writes.
 */
#define _POSIX_C_SOURCE 200809L
#include <errno.h>
#include <fcntl.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

#define LIMIT (256u * 1024u)
static volatile sig_atomic_t stopping;
static void stop(int sig) { (void)sig; stopping = 1; }
static void die(const char *what) { perror(what); exit(1); }
static void write_all(int fd, const char *p, size_t n) {
    while (n) {
        ssize_t done = write(fd, p, n);
        if (done < 0 && errno == EINTR) continue;
        if (done <= 0) die("write log");
        p += done;
        n -= (size_t)done;
    }
    if (fsync(fd)) die("sync log");
}
static int checkpoint(const char *directory, const char *label) {
    if (strlen(label) > 255 || strchr(label, '\n')) {
        fprintf(stderr, "checkpoint must be one line of at most 255 bytes\n");
        return 2;
    }
    int dir = open(directory, O_RDONLY | O_DIRECTORY);
    if (dir < 0) die("open checkpoint directory");
    int fd = openat(dir, "checkpoints.log", O_WRONLY | O_CREAT | O_APPEND, 0600);
    if (fd < 0) die("open checkpoints");
    struct stat st;
    if (fstat(fd, &st)) die("stat checkpoints");
    if (st.st_size + (off_t)strlen(label) + 1 > 65536) {
        fprintf(stderr, "checkpoint log full\n");
        return 1;
    }
    char line[257];
    int n = snprintf(line, sizeof(line), "%s\n", label);
    write_all(fd, line, (size_t)n);
    if (fsync(dir)) die("sync checkpoint directory");
    close(fd);
    close(dir);
    return 0;
}
int main(int argc, char **argv) {
    if (argc == 4 && !strcmp(argv[1], "--mark"))
        return checkpoint(argv[2], argv[3]);
    if (argc != 3) {
        fprintf(stderr, "usage: kmsg-record INPUT NEW_DIRECTORY\n");
        return 2;
    }
    int input = open(argv[1], O_RDONLY);
    if (input < 0) die("open input");
    /* Refuse reuse: neither earlier evidence nor another recorder is erased. */
    if (mkdir(argv[2], 0700)) die("create new evidence directory");
    int dir = open(argv[2], O_RDONLY | O_DIRECTORY);
    if (dir < 0) die("open evidence directory");
    int files[2];
    for (int i = 0; i < 2; i++) {
        const char *name = i ? "kernel.1.log" : "kernel.0.log";
        files[i] = openat(dir, name, O_WRONLY | O_CREAT | O_EXCL, 0600);
        if (files[i] < 0) die("create log");
        if (fsync(files[i])) die("sync new log");
    }
    if (fsync(dir)) die("sync evidence directory");
    /* Persist its entry in the parent as well. */
    int parent = openat(dir, "..", O_RDONLY | O_DIRECTORY);
    if (parent < 0 || fsync(parent)) die("sync evidence parent");
    close(parent);
    struct sigaction action = {0};
    action.sa_handler = stop;
    sigemptyset(&action.sa_mask);
    if (sigaction(SIGTERM, &action, NULL) || sigaction(SIGINT, &action, NULL))
        die("signal handler");
    char buffer[65536];
    size_t used = 0;
    int slot = 0;
    while (!stopping) {
        ssize_t n = read(input, buffer, sizeof(buffer));
        if (n < 0 && errno == EINTR) continue;
        if (n < 0 && errno == EPIPE) {
            /* /dev/kmsg reports overwritten unread records this way. */
            const char *lost = "KMSG-RECORDER: kernel records lost before read\n";
            n = (ssize_t)strlen(lost);
            memcpy(buffer, lost, (size_t)n);
        } else if (n < 0) die("read input");
        if (!n) break;
        if (used + (size_t)n > LIMIT) {
            slot ^= 1;
            if (ftruncate(files[slot], 0) || lseek(files[slot], 0, SEEK_SET) < 0)
                die("rotate log");
            used = 0;
        }
        write_all(files[slot], buffer, (size_t)n);
        used += (size_t)n;
    }
    close(input);
    close(files[0]);
    close(files[1]);
    close(dir);
    return 0;
}
