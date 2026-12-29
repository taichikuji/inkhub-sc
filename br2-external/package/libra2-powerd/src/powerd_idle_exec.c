#include "powerd_idle_exec.h"
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int read_value(const char *path, char *value, size_t size)
{
    int fd=open(path,O_RDONLY|O_CLOEXEC); ssize_t n; int saved;
    if (fd<0) return -1;
    do { n=read(fd,value,size-1); } while(n<0 && errno==EINTR);
    saved=errno; close(fd); errno=saved;
    if(n<0) return -1;
    if((size_t)n==size-1) { errno=EOVERFLOW; return -1; }
    value[n]=0;
    while(n>0 && (value[n-1]=='\n' || value[n-1]=='\r')) value[--n]=0;
    return 0;
}

static int write_value(const char *path,const char *value)
{
    int fd=open(path,O_WRONLY|O_CLOEXEC); ssize_t n; int saved;
    if(fd<0) return -1;
    do { n=write(fd,value,strlen(value)); } while(n<0 && errno==EINTR);
    saved=errno; close(fd); errno=saved;
    if(n<0) return -1;
    if((size_t)n!=strlen(value)) { errno=EIO; return -1; }
    return 0;
}

static int input_pending(const int *fds,size_t count)
{
    size_t i;
    if(!count || !fds) { errno=EINVAL; return -1; }
    for(i=0;i<count;i++) {
        struct pollfd p={.fd=fds[i],.events=POLLIN};
        int rc;
        if(fds[i]<0) { errno=ENODEV; return -1; }
        rc=poll(&p,1,0);
        if(rc<0) return -1;
        if(rc>0) { errno=EBUSY; return -1; }
    }
    return 0;
}

int pd_idle_execute(const struct pd_idle_files *f,const int *fds,
                    size_t count,long long seconds)
{
    char old_wake[32],old_accel[32],alarm[64],counter[64],text[64],*end;
    int lock=-1,rc=-1,saved=0,touch_owned=0,alarm_owned=0;
    int accel_present=0,accel_owned=0;
    long long rtc;
    if(!f || seconds<0) { errno=EINVAL; return -1; }
    if(input_pending(fds,count)<0) return -1;
    lock=open(f->pm_lock,O_WRONLY|O_CREAT|O_EXCL|O_CLOEXEC|O_NOFOLLOW,0600);
    if(lock<0) return -1;
    snprintf(text,sizeof(text),"%ld transparent\n",(long)getpid());
    if(write(lock,text,strlen(text))!=(ssize_t)strlen(text)) { errno=EIO; goto done; }
    if(read_value(f->touch_wake,old_wake,sizeof(old_wake))<0) goto done;
    if(strcmp(old_wake,"disabled")) { errno=EBUSY; goto done; }
    /* The tilt wake rides along with touch where the kernel has one. A
     * file that is not there is a kernel or board without it, which is not
     * a reason to stay awake; any other failure to read it is. */
    if(f->accel_wake && *f->accel_wake) {
        if(read_value(f->accel_wake,old_accel,sizeof(old_accel))<0) {
            if(errno!=ENOENT) goto done;
        } else {
            if(strcmp(old_accel,"disabled")) { errno=EBUSY; goto done; }
            accel_present=1;
        }
    }
    if(read_value(f->alarm,alarm,sizeof(alarm))<0) goto done;
    if(*alarm) { errno=EBUSY; goto done; }
    if(seconds) {
        if(read_value(f->rtc_seconds,text,sizeof(text))<0) goto done;
        errno=0; rtc=strtoll(text,&end,10);
        if(errno || end==text || *end || rtc<0 || rtc>LLONG_MAX-seconds) {
            errno=EINVAL; goto done;
        }
        snprintf(alarm,sizeof(alarm),"%lld\n",rtc+seconds);
        alarm_owned=1;
        if(write_value(f->alarm,alarm)<0) goto done;
    }
    touch_owned=1;
    if(write_value(f->touch_wake,"enabled\n")<0) goto done;
    if(accel_present) {
        accel_owned=1;
        if(write_value(f->accel_wake,"enabled\n")<0) goto done;
    }
    /* Snapshot first, then check unread input. Any subsequent hardware wake
     * invalidates wakeup_count; an already queued event refuses here. */
    if(read_value(f->wakeup_count,counter,sizeof(counter))<0) goto done;
    if(input_pending(fds,count)<0) goto done;
    if(write_value(f->wakeup_count,counter)<0) goto done;
    if(input_pending(fds,count)<0) goto done;
    rc=write_value(f->state,"mem\n");
done:
    saved=errno;
    if(touch_owned && write_value(f->touch_wake,"disabled\n")<0) { rc=-1; saved=errno; }
    if(accel_owned && write_value(f->accel_wake,"disabled\n")<0) { rc=-1; saved=errno; }
    if(alarm_owned && write_value(f->alarm,"0\n")<0) { rc=-1; saved=errno; }
    close(lock);
    if(unlink(f->pm_lock)<0) { rc=-1; saved=errno; }
    errno=saved;
    return rc;
}
