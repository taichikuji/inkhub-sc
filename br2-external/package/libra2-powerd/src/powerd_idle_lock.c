#include "powerd_idle_lock.h"
#include <sys/file.h>
#include <sys/stat.h>
#include <fcntl.h>
#include <unistd.h>
#include <errno.h>

static int acquire(const char *path, int op)
{
    struct stat st;
    int rc, saved, fd = open(path, O_RDWR | O_CREAT | O_CLOEXEC | O_NOFOLLOW, 0600);
    if (fd < 0) return -1;
    if (fstat(fd, &st) < 0) goto fail;
    if (!S_ISREG(st.st_mode) || st.st_nlink != 1 || st.st_uid != geteuid()) {
        errno = EPERM;
        goto fail;
    }
    do { rc = flock(fd, op); } while (rc < 0 && errno == EINTR);
    if (rc == 0) return fd;
fail:
    saved = errno;
    close(fd);
    errno = saved;
    return -1;
}

int pd_idle_work_lock(const char *path) { return acquire(path, LOCK_SH); }
int pd_idle_try_sleep_lock(const char *path) { return acquire(path, LOCK_EX | LOCK_NB); }
