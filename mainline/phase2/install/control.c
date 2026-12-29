/* Fixed-command RAM installer controller. No command text reaches a shell.
 * After INSTALL, the worker owns no USB descriptors: reconnecting or closing
 * Chrome cannot interrupt a raw write. STATUS remains available throughout.
 */
#define _DEFAULT_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <termios.h>
#include <unistd.h>

#ifndef WORKER
#define WORKER "/sbin/inkhub-install-worker"
#endif
#ifndef INSTALL_LOG
#define INSTALL_LOG "/run/inkhub-install.log"
#endif
static const char *state = "idle";
static pid_t job;

static int reply(int fd, const char *s) {
    size_t left = strlen(s);
    while (left) {
        struct pollfd p = {fd, POLLOUT, 0};
        int ready;
        do ready = poll(&p, 1, 5000); while (ready < 0 && errno == EINTR);
        if (ready <= 0 || !(p.revents & POLLOUT)) return -1;
        ssize_t n = write(fd, s, left);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return -1;
        s += n; left -= (size_t)n;
    }
    return 0;
}
static void reap(void) {
    int status;
    if (job > 0 && waitpid(job, &status, WNOHANG) == job) {
        state = WIFEXITED(status) && WEXITSTATUS(status) == 0 ? "installed" : "failed";
        job = 0;
    }
}
static pid_t worker(const char *action, int input, int output) {
    pid_t pid = fork();
    if (pid != 0) return pid;
    if (dup2(input, 0) < 0 || dup2(output, 1) < 0 || dup2(output, 2) < 0) _exit(126);
    /* The daemon opens its only nonstandard descriptor with CLOEXEC. */
    execl(WORKER, WORKER, action, (char *)NULL);
    _exit(127);
}
static int command(const char *line, int input, int output) {
    reap();
    if (!strcmp(line, "HELLO"))
        return reply(output, "{\"protocol\":2,\"device\":\"kobo-libra2\"}\n");
    if (!strcmp(line, "STATUS")) {
        char answer[80];
        snprintf(answer, sizeof answer, "{\"state\":\"%s\"}\n", state);
        return reply(output, answer);
    }
    if (!strcmp(line, "RECEIVE") && (!strcmp(state, "idle") || !strcmp(state, "transfer-failed"))) {
        pid_t pid = worker("receive", input, output);
        int status = 0;
        if (pid < 0) return reply(output, "ERROR worker\n");
        pid_t waited;
        do waited = waitpid(pid, &status, 0); while (waited < 0 && errno == EINTR);
        state = waited == pid && WIFEXITED(status) && WEXITSTATUS(status) == 0 ? "received" : "transfer-failed";
        return 0; /* receiver owns all transfer acknowledgements */
    }
    if (!strcmp(line, "INSTALL") && !strcmp(state, "received")) {
        int in = open("/dev/null", O_RDONLY|O_CLOEXEC);
        int out = open(INSTALL_LOG, O_WRONLY|O_CREAT|O_TRUNC|O_CLOEXEC|O_NOFOLLOW, 0600);
        if (in < 0 || out < 0) {
            if (in >= 0) close(in);
            if (out >= 0) close(out);
            return reply(output, "ERROR log\n");
        }
        job = worker("install", in, out);
        close(in); close(out);
        if (job < 0) { job = 0; return reply(output, "ERROR worker\n"); }
        state = "installing";
        return reply(output, "INSTALLING\n");
    }
    if (!strcmp(line, "REBOOT") && !strcmp(state, "installed")) {
        if (reply(output, "REBOOTING\n")) return -1;
        sync();
        execl("/sbin/reboot", "reboot", "-f", (char *)NULL);
        return reply(output, "ERROR reboot\n");
    }
    return reply(output, "ERROR command-or-state\n");
}
static void serve(int input, int output) {
    char line[128]; size_t used = 0; int invalid = 0;
    for (;;) {
        char c; ssize_t n = read(input, &c, 1);
        if (n < 0 && errno == EINTR) continue;
        if (n <= 0) return;
        if (c == '\n') {
            line[used] = 0;
            int status = invalid ? reply(output, "ERROR line\n") : command(line, input, output);
            if (status) return;
            used = 0; invalid = 0;
        } else if (used < sizeof line - 1 && c) line[used++] = c;
        else invalid = 1;
    }
}
int main(int argc, char **argv) {
    signal(SIGPIPE, SIG_IGN);
    if (argc == 2 && !strcmp(argv[1], "--stdio")) { serve(0, 1); return 0; }
    if (argc != 1) return 2;
    for (;;) {
        reap();
        int fd = open("/dev/ttyGS0", O_RDWR|O_NOCTTY|O_CLOEXEC);
        if (fd >= 0) {
            struct termios t;
            if (!tcgetattr(fd, &t)) {
                cfmakeraw(&t); t.c_cflag |= CLOCAL|CREAD;
                if (!tcsetattr(fd, TCSANOW, &t)) serve(fd, fd);
            }
            close(fd);
        }
        sleep(1);
    }
}
