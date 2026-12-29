#include "powerd_idle_exec.h"
#include <assert.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/wait.h>
#include <unistd.h>

static void put(const char *path, const char *value)
{
    int fd=open(path,O_WRONLY|O_CREAT|O_TRUNC,0600);
    assert(fd>=0);
    assert(write(fd,value,strlen(value))==(ssize_t)strlen(value));
    assert(close(fd)==0);
}
static void starts(const char *path, const char *value)
{
    char buf[128]={0};
    int fd=open(path,O_RDONLY);
    assert(fd>=0);
    assert(read(fd,buf,sizeof(buf)-1)>=0);
    close(fd);
    assert(strncmp(buf,value,strlen(value))==0);
}
int main(void)
{
    char dir[]="/tmp/pd-idle-exec-XXXXXX", paths[6][256], missing[256], ch;
    struct pd_idle_files f;
    int pipes[2],i;
    assert(mkdtemp(dir));
    for(i=0;i<6;i++) snprintf(paths[i],sizeof(paths[i]),"%s/%d",dir,i);
    snprintf(missing,sizeof(missing),"%s/missing/state",dir);
    f=(struct pd_idle_files){paths[0],paths[1],paths[2],paths[3],paths[4],paths[5],NULL};
    assert(pipe(pipes)==0);
    put(f.touch_wake,"disabled\n"); put(f.alarm,"");
    put(f.rtc_seconds,"1000\n"); put(f.wakeup_count,"42\n"); put(f.state,"");

    assert(pd_idle_execute(NULL,pipes,1,0)==-1 && errno==EINVAL);
    assert(pd_idle_execute(&f,pipes,1,-1)==-1 && errno==EINVAL);
    assert(pd_idle_execute(&f,NULL,0,0)==-1);
    /* The first tap stays queued for its owner. No files change. */
    assert(write(pipes[1],"x",1)==1);
    assert(pd_idle_execute(&f,pipes,1,0)==-1 && errno==EBUSY);
    assert(read(pipes[0],&ch,1)==1 && ch=='x');
    assert(access(f.pm_lock,F_OK)==-1);
    starts(f.touch_wake,"disabled\n");

    put(f.pm_lock,"another owner\n");
    assert(pd_idle_execute(&f,pipes,1,0)==-1 && errno==EEXIST);
    starts(f.pm_lock,"another owner\n"); assert(unlink(f.pm_lock)==0);
    put(f.alarm,"12345\n");
    assert(pd_idle_execute(&f,pipes,1,0)==-1 && errno==EBUSY);
    starts(f.alarm,"12345\n"); assert(access(f.pm_lock,F_OK)==-1);
    put(f.alarm,"");
    put(f.touch_wake,"enabled\n");
    assert(pd_idle_execute(&f,pipes,1,0)==-1 && errno==EBUSY);
    starts(f.touch_wake,"enabled\n"); put(f.touch_wake,"disabled\n");

    /* Failed suspend releases only resources this attempt acquired. */
    f.state=missing;
    assert(pd_idle_execute(&f,pipes,1,30)==-1 && errno==ENOENT);
    starts(f.touch_wake,"disabled\n"); starts(f.alarm,"0\n");
    assert(access(f.pm_lock,F_OK)==-1);
    put(f.alarm,""); f.state=paths[5];
    assert(pd_idle_execute(&f,pipes,1,0)==0);
    starts(f.state,"mem\n"); starts(f.touch_wake,"disabled\n");
    assert(access(f.pm_lock,F_OK)==-1);
    /* No deadline produces no periodic alarm. */
    { char byte; int fd=open(f.alarm,O_RDONLY); assert(fd>=0);
      assert(read(fd,&byte,1)==0); close(fd); }
    put(f.rtc_seconds,"9223372036854775807\n");
    assert(pd_idle_execute(&f,pipes,1,30)==-1 && errno==EINVAL);
    starts(f.touch_wake,"disabled\n");
    put(f.rtc_seconds,"1000\n");

    /* Round 97: the accelerometer's tilt wake rides along with touch. */
    {
        char accel[256], fifo[256], seen[64]={0};
        int report[2], status; ssize_t got; pid_t child;
        snprintf(accel,sizeof(accel),"%s/accel",dir);
        snprintf(fifo,sizeof(fifo),"%s/count",dir);
        f.accel_wake=accel;
        /* No switch there: a kernel or board without it idles on touch. */
        assert(pd_idle_execute(&f,pipes,1,0)==0);
        assert(access(accel,F_OK)==-1);
        starts(f.touch_wake,"disabled\n");
        /* Somebody else's enabled switch is refused and left alone. */
        put(accel,"enabled\n");
        assert(pd_idle_execute(&f,pipes,1,0)==-1 && errno==EBUSY);
        starts(accel,"enabled\n"); starts(f.touch_wake,"disabled\n");
        assert(access(f.pm_lock,F_OK)==-1);
        put(accel,"disabled\n");
        /* ENABLED FOR THE SLEEP. wakeup_count is a FIFO here, and the
         * executor blocks reading it until the child has looked at the
         * switch, which is the moment just before the sleep. The child then
         * takes the count written back, as the kernel would. */
        assert(mkfifo(fifo,0600)==0);
        assert(pipe(report)==0);
        child=fork();
        assert(child>=0);
        if(child==0) {
            char buf[64];
            int w=open(fifo,O_WRONLY), a, r;
            ssize_t n;
            if(w<0) _exit(1);
            a=open(accel,O_RDONLY);
            if(a<0) _exit(2);
            n=read(a,buf,sizeof(buf)-1);
            close(a);
            if(n<0) _exit(3);
            if(write(report[1],buf,(size_t)n)!=n) _exit(4);
            if(write(w,"42\n",3)!=3) _exit(5);
            close(w);
            r=open(fifo,O_RDONLY);
            if(r<0) _exit(6);
            while(read(r,buf,sizeof(buf))>0) {}
            close(r);
            _exit(0);
        }
        close(report[1]);
        f.wakeup_count=fifo;
        assert(pd_idle_execute(&f,pipes,1,0)==0);
        assert(waitpid(child,&status,0)==child && WIFEXITED(status) && WEXITSTATUS(status)==0);
        got=read(report[0],seen,sizeof(seen)-1);
        assert(got>0);
        /* A prefix, because a regular file stands in for sysfs here and a
         * shorter write over a longer word leaves its tail behind. */
        assert(strncmp(seen,"enabled\n",8)==0);
        close(report[0]);
        f.wakeup_count=paths[4];
        starts(accel,"disabled\n"); starts(f.touch_wake,"disabled\n");
        starts(f.state,"mem\n");
        /* A failed suspend gives it back too. */
        f.state=missing;
        assert(pd_idle_execute(&f,pipes,1,0)==-1 && errno==ENOENT);
        starts(accel,"disabled\n"); starts(f.touch_wake,"disabled\n");
        f.state=paths[5];
        /* A switch that is there and cannot be read is a refusal, not a
         * reason to go ahead without it. */
        assert(unlink(accel)==0); assert(mkdir(accel,0700)==0);
        assert(pd_idle_execute(&f,pipes,1,0)==-1 && errno==EISDIR);
        starts(f.touch_wake,"disabled\n"); assert(access(f.pm_lock,F_OK)==-1);
        assert(rmdir(accel)==0);
        assert(unlink(fifo)==0);
        f.accel_wake=NULL;
    }
    close(pipes[0]); close(pipes[1]);
    for(i=1;i<6;i++) assert(unlink(paths[i])==0);
    assert(rmdir(dir)==0);
    puts("idle executor: queued input, ownership, failure cleanup, alarm and tilt wake checks passed");
    return 0;
}
