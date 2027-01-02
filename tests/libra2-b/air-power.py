"""Run the actual radio control paths against fake GPIO and OF operations."""
import subprocess
from pathlib import Path
import tempfile

src = (Path(__file__).resolve().parents[2]/'mainline/phase2/try-b/air/libra_air.c').read_text()
control = src[src.index('struct host {'):src.index('static int prepare(')]
control += src[src.index('static int drive('):src.index('static ssize_t cycle_show(')]
stub = r'''
#include <assert.h>
#include <errno.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
struct device { void *r; };
struct device_attribute {};
struct mutex {};
struct work_struct {};
struct delayed_work { struct work_struct work; };
struct notifier_block {};
struct gpio_desc { char name; int level; };
struct device_node { const char *name; int enabled; };
struct of_changeset { struct device_node *node; };
#define dev_get_drvdata(d) ((d)->r)
#define container_of(p,t,m) ((t *)((char *)(p)-offsetof(t,m)))
#define to_delayed_work(p) container_of(p,struct delayed_work,work)
#define sysfs_streq(a,b) (!strcmp(a,b))
#define dev_err(...) ((void)0)
#define mutex_lock(x) ((void)0)
#define mutex_unlock(x) ((void)0)
#define NOTIFY_DONE 0
#define IS_ERR(p) (!(p))
#define PTR_ERR(p) (-EIO)
#define HZ 100
#define schedule_delayed_work(p,t) assert((t)==6000)
#define mod_delayed_work(q,p,t) assert((t)==6000)
#define pinctrl_select_default_state(d) 0
#define cancel_delayed_work(p) ((void)0)
#define msleep(t) assert((t)==20)
#define of_device_is_available(n) ((n)->enabled)
#define devm_gpiod_get(...) (&bt)
#define devm_gpiod_put(d,p) assert((p)==&bt && !bt.level)
#define pinctrl_select_state(...) note('i')
static struct gpio_desc bt = {'B'};
static char trace[64], fail;
static int note(char c) {
    trace[strlen(trace)] = c;
    return fail == c ? -EIO : 0;
}
static int gpiod_set_value_cansleep(struct gpio_desc *g,int v) {
    int err = note(g->name+(v ? 0 : 32));
    if (!err) g->level = v;
    return err;
}
static int gpiod_get_value_cansleep(struct gpio_desc *g) { return g->level; }
static int of_changeset_apply(struct of_changeset *c) {
    c->node->enabled=1;
    return note(*c->node->name);
}
static int of_changeset_revert(struct of_changeset *c) {
    c->node->enabled=0;
    return note(*c->node->name+32);
}
'''
tests = r'''
int main(void) {
    for (const char *f="PWSTtbswip-!@"; *f; f++) {
        struct radio r = {0};
        struct device d = {&r};
        struct gpio_desc supply = {'P'}, wlan = {'W'};
        struct device_node sd = {"S"}, uart = {"T"};
        r.dev=&d; r.power=&supply; r.wlan=&wlan; r.bt=&bt;
        r.sd.node=r.sd.changes.node=&sd;
        r.uart.node=r.uart.changes.node=&uart;
        memset(trace,0,sizeof(trace));
        fail=*f;
        if (cycle_store(&d,NULL,"wifi",4)==4)
            cycle_store(&d,NULL,"bt",2);
        if (fail=='-') {
            for (int i=0; i<100; i++) {
                assert(cycle_store(&d,NULL,"renew",5)==5);
                assert(cycle_store(&d,NULL,"idle",4)==4 && r.state==READY);
                assert(!strcmp(trace,"PWSTtbswip"));
                memset(trace,0,sizeof(trace));
                assert(cycle_store(&d,NULL,"wifi",4)==4);
                assert(cycle_store(&d,NULL,"bt",2)==2);
            }
        }
        if (fail=='!') expire(&r.timeout.work);
        else if (fail=='@') restarting(&r.reboot,0,NULL);
        else cycle_store(&d,NULL,"stop",4);
        assert(r.state==STOPPED);
        assert(trace[strlen(trace)-1]=='p');
        assert(!!r.fault == (fail!='-' && fail!='@'));
        if (fail!='p') assert(!supply.level);
        if (fail=='-' || fail=='!' || fail=='@') assert(!strcmp(trace,"PWSTtbswip"));
        size_t n=strlen(trace);
        assert(cycle_store(&d,NULL,"wifi",4)<0 && strlen(trace)==n);
        assert(cycle_store(&d,NULL,"renew",5)<0 && r.state==STOPPED);
        assert(cycle_store(&d,NULL,"idle",4)<0 && r.state==STOPPED);
    }
    puts("Radio sequence, error cutoffs, timeout, reboot and latch OK");
}
'''
with tempfile.TemporaryDirectory() as tmp:
    target = Path(tmp)/'control'
    subprocess.run(['cc', '-std=gnu11', '-Wall', '-Werror', '-x', 'c', '-', '-o', target],
                   input=stub+control+tests, text=True, check=True)
    subprocess.run([target], check=True)
