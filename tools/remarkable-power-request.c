/* Private session request client. No display, sysfs or shutdown operations. */
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/time.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <time.h>
#include <poll.h>
#include <errno.h>

static long long awake_ms(void)
{
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) return -1;
    return (long long)t.tv_sec * 1000 + t.tv_nsec / 1000000;
}

int main(int argc, char **argv)
{
    const char *action;
    char request[32];
    char model[64] = {0}, reply[16];
    FILE *f = fopen("/proc/device-tree/model", "r");
    if (!f) return 2;
    size_t n = fread(model, 1, sizeof(model)-1, f); fclose(f);
    /* Either tablet. The reMarkable 2 gains power management in round 7,
     * and this client is how libra2-powerd asks the session for a sleep or
     * a power off on both: the panel is the session's on this board and a
     * bare systemctl suspend from a daemon would leave it held. */
    if (!n || (strcmp(model, "reMarkable 1.0") && strcmp(model, "reMarkable 2.0")
               && strcmp(model, "reMarkable Tatsu"))) return 2;
    if (argc == 2 && (!strcmp(argv[1], "sleep") || !strcmp(argv[1], "suspend") || !strcmp(argv[1], "off"))) {
        action = !strcmp(argv[1], "off") ? "off" : "sleep";
    } else if (argc == 4 && (!strcmp(argv[1], "sleep") || !strcmp(argv[1], "suspend")) && !strcmp(argv[2], "--wake-in")) {
        char *end;
        errno = 0;
        unsigned long seconds = strtoul(argv[3], &end, 10);
        if (!argv[3][0] || strspn(argv[3], "0123456789") != strlen(argv[3]) || *end || errno || seconds < 1 || seconds > 86400) return 2;
        snprintf(request, sizeof(request), "%s %lu", !strcmp(argv[1], "suspend") ? "sleep-off" : "sleep", seconds);
        action = request;
    } else {
        fprintf(stderr, "usage: remarkable-power-request sleep|suspend [--wake-in SECONDS] | off\n"); return 2;
    }
    char dir[] = "/run/inkhub-power-client-XXXXXX";
    if (!mkdtemp(dir)) return 1;
    int fd = socket(AF_UNIX, SOCK_DGRAM, 0), result = 1;
    struct sockaddr_un local = {0}, remote = {0};
    local.sun_family = remote.sun_family = AF_UNIX;
    snprintf(local.sun_path, sizeof(local.sun_path), "%s/reply", dir);
    const char *root = getenv("INKHUB_REMARKABLE_ROOT");
    if (!root || !*root) root = "/home/root/inkhub-dev";
    if (root[0] != '/' || snprintf(remote.sun_path, sizeof(remote.sun_path), "%s/run/power.sock", root)
        >= (int)sizeof(remote.sun_path)) goto done;
    if (fd < 0 ||
        bind(fd, (struct sockaddr *)&local, sizeof(local)) ||
        connect(fd, (struct sockaddr *)&remote, sizeof(remote))) goto done;
    if (send(fd, action, strlen(action), 0) != (ssize_t)strlen(action)) goto done;
    long long started = awake_ms();
    if (started < 0) goto done;
    for (;;) {
        long long now = awake_ms();
        if (now < 0 || now - started >= 30000) break;
        ssize_t got = recv(fd, reply, sizeof(reply), MSG_DONTWAIT);
        if (got >= 0) {if (got == 2 && !memcmp(reply, "ok", 2)) result = 0; break;}
        if (errno != EAGAIN && errno != EWOULDBLOCK && errno != EINTR) break;
        struct pollfd ready = {fd, POLLIN, 0};
        /* A kernel poll timeout may expire across suspend. Recheck the
         * monotonic deadline after every wake instead of treating it as failure. */
        if (poll(&ready, 1, (int)(30000 - (now - started))) < 0 && errno != EINTR) break;
    }
done:
    if (result) fprintf(stderr, "InkHub did not complete the power request\n");
    if (fd >= 0) close(fd);
    unlink(local.sun_path); rmdir(dir);
    return result;
}
