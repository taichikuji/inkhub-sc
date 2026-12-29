//! Own only the temporary RTC alarm installed for this sleep.
use std::{io, path::{Path, PathBuf}};

trait Rtc {
    fn now(&self) -> io::Result<u64>;
    fn alarm(&self) -> io::Result<u64>;
    fn set(&self, value: u64) -> io::Result<()>;
}
struct Sysfs(PathBuf);
impl Rtc for Sysfs {
    fn now(&self)->io::Result<u64> { number(&self.0.join("since_epoch"),false) }
    fn alarm(&self)->io::Result<u64> { number(&self.0.join("wakealarm"),true) }
    fn set(&self,value:u64)->io::Result<()> {
        std::fs::write(self.0.join("wakealarm"),format!("{value}\n"))
    }
}
fn number(path:&Path,empty_zero:bool)->io::Result<u64> {
    let text=std::fs::read_to_string(path)?;
    if empty_zero && text.trim().is_empty() {return Ok(0);}
    text.trim().parse().map_err(|_|io::Error::other("Invalid RTC counter"))
}
struct Owned<R:Rtc> {rtc:R,previous:u64,installed:u64}
impl<R:Rtc> Owned<R> {
    fn arm(rtc:R,seconds:u32)->io::Result<Self> {
        if !(1..=86400).contains(&seconds) {return Err(io::Error::other("Invalid wake interval"));}
        let now=rtc.now()?;
        let target=now.checked_add(seconds as u64).ok_or_else(||io::Error::other("RTC counter overflow"))?;
        let previous=rtc.alarm()?;
        // Preserve an earlier recovery alarm. It must never be delayed.
        if previous>now && previous<=target {return Ok(Self {rtc,previous,installed:0});}
        rtc.set(0)?;
        let result=rtc.set(target).and_then(|()| {
            if rtc.alarm()?==target {Ok(())} else {Err(io::Error::other("Wake alarm verification failed"))}
        });
        if let Err(error)=result {
            let _=rtc.set(0);
            if previous>now {let _=rtc.set(previous);}
            return Err(error);
        }
        Ok(Self {rtc,previous,installed:target})
    }
    fn release(&mut self)->io::Result<()> {
        if self.installed==0 {return Ok(());}
        let current=self.rtc.alarm()?;
        // A fired alarm may read zero. Do not erase another owner's new alarm.
        if current!=0 && current!=self.installed {self.installed=0;return Ok(());}
        self.rtc.set(0)?;
        if self.previous>self.rtc.now()? {self.rtc.set(self.previous)?;}
        self.installed=0;
        Ok(())
    }
}
impl<R:Rtc> Drop for Owned<R> {fn drop(&mut self) {if let Err(e)=self.release() {eprintln!("wake alarm cleanup failed: {e}");}}}
pub struct Alarm(Owned<Sysfs>);
impl Alarm {
    pub fn arm(seconds:u32)->io::Result<Self> {
        // Either tablet: both carry the snvs RTC, and the alarm this
        // installs is the same file with the same contract on both.
        if !libra2_ui::mxcfb::is_remarkable() {return Err(io::Error::other("Unexpected RTC device"));}
        Owned::arm(Sysfs(PathBuf::from("/sys/class/rtc/rtc0")),seconds).map(Self)
    }
    pub fn release(&mut self)->io::Result<()> {self.0.release()}
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell,rc::Rc};
    #[derive(Clone)] struct Fake {now:Rc<Cell<u64>>,alarm:Rc<Cell<u64>>}
    impl Rtc for Fake {
        fn now(&self)->io::Result<u64>{Ok(self.now.get())}
        fn alarm(&self)->io::Result<u64>{Ok(self.alarm.get())}
        fn set(&self,n:u64)->io::Result<()>{self.alarm.set(n);Ok(())}
    }
    fn rtc(alarm:u64)->Fake {Fake {now:Rc::new(Cell::new(100)),alarm:Rc::new(Cell::new(alarm))}}
    #[test] fn restores_later_alarm_after_early_wake() {
        let r=rtc(200);let mut a=Owned::arm(r.clone(),45).unwrap();
        assert_eq!(r.alarm.get(),145);r.now.set(120);a.release().unwrap();assert_eq!(r.alarm.get(),200);
    }
    #[test] fn preserves_earlier_recovery_alarm() {
        let r=rtc(110);drop(Owned::arm(r.clone(),45).unwrap());assert_eq!(r.alarm.get(),110);
    }
    #[test] fn clears_fired_alarm_without_restoring_expired_alarm() {
        let r=rtc(160);let a=Owned::arm(r.clone(),45).unwrap();r.now.set(170);r.alarm.set(0);drop(a);assert_eq!(r.alarm.get(),0);
    }
    #[test] fn respects_alarm_installed_by_another_owner() {
        let r=rtc(0);let a=Owned::arm(r.clone(),45).unwrap();r.alarm.set(125);drop(a);assert_eq!(r.alarm.get(),125);
    }
    #[test] fn rejects_invalid_intervals_without_writes() {
        let r=rtc(200);assert!(Owned::arm(r.clone(),0).is_err());assert!(Owned::arm(r.clone(),86401).is_err());assert_eq!(r.alarm.get(),200);
    }
}
