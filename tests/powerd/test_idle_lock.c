#include "powerd_idle_lock.h"
#include <assert.h>
#include <stdlib.h>
#include <unistd.h>
#include <stdio.h>
#include <sys/wait.h>

int main(void)
{
    char dir[]="/tmp/inkhub-idle-lock.XXXXXX", path[256], link[256];
    int a,b,s,status;
    assert(mkdtemp(dir));
    snprintf(path,sizeof(path),"%s/work",dir);
    snprintf(link,sizeof(link),"%s/link",dir);
    a=pd_idle_work_lock(path); b=pd_idle_work_lock(path);
    assert(a>=0 && b>=0);
    assert(pd_idle_try_sleep_lock(path)<0);
    close(a); assert(pd_idle_try_sleep_lock(path)<0);
    close(b); s=pd_idle_try_sleep_lock(path); assert(s>=0);
    assert(pd_idle_try_sleep_lock(path)<0); close(s);
    assert(symlink(path,link)==0); assert(pd_idle_work_lock(link)<0);
    pid_t child=fork(); assert(child>=0);
    if (!child) { assert(pd_idle_work_lock(path)>=0); _exit(0); }
    assert(waitpid(child,&status,0)==child && WIFEXITED(status) && WEXITSTATUS(status)==0);
    s=pd_idle_try_sleep_lock(path); assert(s>=0); close(s);
    unlink(link); unlink(path); rmdir(dir);
    puts("transparent idle lease checks passed");
}
