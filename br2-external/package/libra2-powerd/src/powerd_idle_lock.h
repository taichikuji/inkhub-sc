#ifndef POWERD_IDLE_LOCK_H
#define POWERD_IDLE_LOCK_H
/* Return a close-on-exec descriptor. Work holds SH, suspend holds EX.
 * Close releases ownership, including on process death. Never unlink the
 * lock inode while participants exist. Root owns its parent directory. */
int pd_idle_work_lock(const char *path);
int pd_idle_try_sleep_lock(const char *path);
#endif
