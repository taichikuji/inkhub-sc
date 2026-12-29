/* Exercise the daemon's atomic deadline publisher with synthetic clocks. */
#define main powerd_program_main
#include "../../br2-external/package/libra2-powerd/src/powerd.c"
#undef main
#include <assert.h>

int main(void)
{
    char dir[] = "/tmp/libra2-deadline-XXXXXX", file[256];
    struct pd_config cfg;
    struct pd_core core;
    struct pd_env env;
    struct pd_paths paths;
    long pid;
    long long deadline;
    int minutes;
    FILE *f;
    assert(mkdtemp(dir));
    pd_paths_defaults(&paths);
    paths.root = dir;
    paths.pm_lock_file = "/pm.lock";
    snprintf(file, sizeof(file), "%s/pm.lock.deadline", dir);
    pd_config_defaults(&cfg);
    cfg.power_off_minutes = 30;
    pd_core_init(&core, &cfg, 0);
    memset(&env, 0, sizeof(env));
    env.battery_status = PD_BATT_DISCHARGING;
    env.inhibit_file_present = 1;
    env.ssh_sessions = 1;
    publish_deadline(&paths, &core, &env, 100000, 100000);
    f = fopen(file, "r"); assert(f);
    assert(fscanf(f, "%ld %lld %d", &pid, &deadline, &minutes) == 3);
    fclose(f);
    assert(pid == getpid() && deadline == 1800 && minutes == 30);
    /* Existing foreground ownership does not erase the sleeping deadline. */
    pd_core_notice_activity(&core, 120000);
    publish_deadline(&paths, &core, &env, 120000, 120000);
    f = fopen(file, "r"); assert(f);
    assert(fscanf(f, "%ld %lld %d", &pid, &deadline, &minutes) == 3);
    fclose(f); assert(deadline == 1920);
    env.ac_online = 1;
    publish_deadline(&paths, &core, &env, 120000, 120000);
    f = fopen(file, "r"); assert(f);
    assert(fscanf(f, "%ld %lld %d", &pid, &deadline, &minutes) == 3);
    fclose(f); assert(deadline == 0);
    env.ac_online = 0; env.card_shared = 1;
    publish_deadline(&paths, &core, &env, 120000, 120000);
    f = fopen(file, "r"); assert(f);
    assert(fscanf(f, "%ld %lld %d", &pid, &deadline, &minutes) == 3);
    fclose(f); assert(deadline == 0);
    env.card_shared = 0; core.cfg.power_off_minutes = 0;
    publish_deadline(&paths, &core, &env, 120000, 120000);
    f = fopen(file, "r"); assert(f);
    assert(fscanf(f, "%ld %lld %d", &pid, &deadline, &minutes) == 3);
    fclose(f); assert(deadline == 0 && minutes == 0);
    unlink(file); rmdir(dir);
    puts("deadline publisher: passed");
    return 0;
}
