//! Read the shared power daemon's boot-clock deadline without inventing a timer.
use std::{io, path::Path};
use libra2_launcher::power::{Timer,Timers};

fn interval(record:&str,owner:u32,minutes:u32,now:u64)->Option<u32> {
    let mut words=record.split_whitespace();
    let pid=words.next()?.parse::<u32>().ok()?;
    let deadline=words.next()?.parse::<u64>().ok()?;
    let published_minutes=words.next()?.parse::<u32>().ok()?;
    if words.next().is_some() || owner==0 || pid!=owner || minutes==0 || published_minutes!=minutes || deadline==0 {return None;}
    let left=deadline.saturating_sub(now).max(1);
    // A corrupt record must not arm an alarm beyond the configured interval.
    if left>u64::from(minutes).checked_mul(60)? || left>86400 {return None;}
    Some(left as u32)
}
pub fn boot_seconds()->io::Result<u64> {
    let mut ts:libc::timespec=unsafe {std::mem::zeroed()};
    if unsafe {libc::clock_gettime(libc::CLOCK_BOOTTIME,&mut ts)}!=0 {return Err(io::Error::last_os_error());}
    u64::try_from(ts.tv_sec).map_err(|_|io::Error::other("Invalid boot clock"))
}
pub fn wake_seconds(root:&Path)->Option<u32> {
    let conf=std::fs::read_to_string(root.join("preferences/power.conf")).ok()?;
    let minutes=match Timers::parse(&conf).power_off {Timer::After(n)=>n,Timer::Never=>return None};
    let owner=std::fs::read_to_string(root.join("run/powerd.pid")).ok()?.trim().parse::<u32>().ok()?;
    // A surviving pid file alone is insufficient after a daemon restart.
    let executable=std::fs::read_link(format!("/proc/{owner}/exe")).ok()?;
    if executable!=root.join("bin/libra2-powerd") {return None;}
    let record=std::fs::read_to_string(root.join("run/power-sleep.lock.deadline")).ok()?;
    interval(&record,owner,minutes,boot_seconds().ok()?)
}
pub fn earliest(explicit:Option<u32>,published:Option<u32>)->Option<u32> {
    match (explicit,published) {(Some(a),Some(b))=>Some(a.min(b)),(a,b)=>a.or(b)}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn includes_time_already_idle_and_asleep() {
        assert_eq!(interval("42 1800 30\n",42,30,600),Some(1200));
        assert_eq!(interval("42 1800 30\n",42,30,1790),Some(10));
        assert_eq!(interval("42 1800 30\n",42,30,1805),Some(1));
    }
    #[test] fn rejects_stale_disabled_and_malformed_records() {
        for record in ["41 1800 30","42 1800 15","42 0 30","42 1800 30 extra","42 -1 30","42 999999 30"] {
            assert_eq!(interval(record,42,30,600),None);
        }
        assert_eq!(interval("42 1800 30",42,0,600),None);
        assert_eq!(interval("0 1800 30",0,30,600),None);
    }
    #[test] fn explicit_probe_keeps_its_earlier_alarm() {
        assert_eq!(earliest(Some(45),Some(900)),Some(45));
        assert_eq!(earliest(Some(900),Some(45)),Some(45));
        assert_eq!(earliest(None,Some(45)),Some(45));
        assert_eq!(earliest(None,None),None);
    }
}
