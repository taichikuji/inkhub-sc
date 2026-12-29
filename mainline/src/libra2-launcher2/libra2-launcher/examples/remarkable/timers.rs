//! Settings for the shared policy, enabled only with its active private service.
use std::{io,path::Path};
use libra2_launcher::{MainWindow,power::{self,Row,Timer,Timers}};
use slint::ComponentHandle;
fn owner(root:&Path)->Option<i32> {
    let pid=std::fs::read_to_string(root.join("run/powerd.pid")).ok()?.trim().parse::<i32>().ok()?;
    if pid<=0 || std::fs::read_link(format!("/proc/{pid}/exe")).ok()?!=root.join("bin/libra2-powerd") {return None;}
    let args=std::fs::read(format!("/proc/{pid}/cmdline")).ok()?;
    if args.split(|b|*b==0).any(|a|a==b"-n") {return None;}
    Some(pid)
}
fn save(root:&Path,row:Row,word:&str)->io::Result<Timers> {
    let pid=owner(root).ok_or_else(||io::Error::other("Automatic power management is not running"))?;
    let timer=Timer::from_word(word).filter(|t|row.options().contains(t))
        .ok_or_else(||io::Error::other("Invalid timer choice"))?;
    let path=root.join("preferences/power.conf");
    let before=std::fs::read_to_string(&path)?;
    let after=power::rewrite(&before,row.key(),timer);
    let temporary=path.with_extension("new");
    std::fs::write(&temporary,&after)?;
    std::fs::rename(&temporary,&path)?;
    if owner(root)!=Some(pid) || unsafe {libc::kill(pid,libc::SIGHUP)}!=0 {
        std::fs::write(&temporary,&before)?;
        std::fs::rename(&temporary,&path)?;
        return Err(io::Error::other("Power management stopped before reloading the timer"));
    }
    Ok(Timers::parse(&after))
}
/// What the page says about the cable, from this tablet's own power.conf.
///
/// 23 September 2026: stock on the reMarkable 2 and the Paper Pure still puts
/// its sleep screen up at "Sleep after" with the cable in (it just does not
/// suspend the kernel there), and InkHub now does the same on both, so the old
/// sentence that the timers pause on power was only still true where
/// suspend_on_power is no. Missing or unreadable reads as powerd's own
/// default, which is yes.
fn notice(conf:&Path)->&'static str {
    let on_power=std::fs::read_to_string(conf).ok().and_then(|text| {
        text.lines().filter_map(|line| {
            let line=line.trim();
            if line.starts_with('#') { return None; }
            let (key,value)=line.split_once('=')?;
            (key.trim()=="suspend_on_power").then(|| value.trim().to_owned())
        }).last()
    });
    if on_power.as_deref()==Some("no") {
        "Automatic timers pause while connected to power or an active SSH session."
    } else {
        "Sleep after still runs while connected to power, as on reMarkable; Power off waits until the cable is out. An active SSH session pauses both."
    }
}

pub fn refresh(ui:&MainWindow,root:&Path) {
    if owner(root).is_none() {
        ui.set_sleep_after("Not enabled".into());
        ui.set_power_off_after("Not enabled".into());
        ui.set_sleep_options(Default::default());
        ui.set_power_off_options(Default::default());
        ui.set_sleep_current(-1);
        ui.set_power_off_current(-1);
        ui.set_power_drop("".into());
        ui.set_power_notice("Automatic power management is not running. Use Sleep or Power off here until it is available again.".into());
        return;
    }
    let mut timers=power::read_conf(&root.join("preferences/power.conf"));
    timers.notice=notice(&root.join("preferences/power.conf")).into();
    power::publish_timers(ui,&timers);
}
pub fn attach(ui:&MainWindow,root:&Path) {
    refresh(ui,root);
    for row in [Row::Sleep,Row::PowerOff] {
        let weak=ui.as_weak();let root=root.to_owned();
        let picked=move |word:slint::SharedString| {
            if let Some(ui)=weak.upgrade() {
                match save(&root,row,&word) {
                    Ok(_)=>refresh(&ui,&root),
                    Err(error)=>{
                        refresh(&ui,&root);
                        ui.set_power_notice(format!("Could not update the timer: {error}").into());
                    },
                }
            }
        };
        match row {Row::Sleep=>ui.on_sleep_after_picked(picked),Row::PowerOff=>ui.on_power_off_picked(picked)}
    }
}
pub fn low_battery(ui:&MainWindow,root:&Path) {
    let warning=power::read_charge(&root.join("run"));
    ui.set_low_battery(if warning==power::Charge::Clear {""} else {power::LOW}.into());
}

#[cfg(test)]
mod tests {
    use super::notice;

    fn conf(text:&str)->std::path::PathBuf {
        let path=std::env::temp_dir().join(format!("inkhub-timers-{}-{}",std::process::id(),text.len()));
        std::fs::write(&path,text).unwrap();
        path
    }

    #[test]
    fn the_notice_follows_this_tablets_own_cable_setting() {
        assert!(notice(&conf("idle_minutes = 5\nsuspend_on_power = no\n")).starts_with("Automatic timers pause"));
        assert!(notice(&conf("# suspend_on_power = no\nsuspend_on_power = yes\n")).starts_with("Sleep after still runs"));
        assert!(notice(&conf("idle_minutes = 5\n")).starts_with("Sleep after still runs"), "absent is powerd's default, yes");
        assert!(notice(std::path::Path::new("/nonexistent/power.conf")).starts_with("Sleep after still runs"));
    }
}
