//! Bounded clock jobs using the stock reMarkable RTC, without changing NTP policy.
use libra2_ui::clock::{self, Job, Page};
use std::{process::Child, time::{Duration, Instant}};

#[derive(Default)]
pub struct Jobs { child: Option<(Child, Instant)> }

fn argv(job: &Job) -> (&'static str, Vec<String>) {
    match job {
        Job::SetTime(value) => ("/bin/date", vec!["-u".into(), "-s".into(), value.clone()]),
        Job::WriteRtc => ("/usr/sbin/hwclock", vec!["-w".into(), "-u".into(), "-f".into(), "/dev/rtc0".into()]),
    }
}
impl Jobs {
    pub fn working(&self) -> bool { self.child.is_some() }
    pub fn start(&mut self, page: &mut Page, job: Job) {
        if self.working() { return; }
        let (program, args) = argv(&job);
        page.began(job);
        match clock::spawn(program, &args) {
            Ok(child) => self.child = Some((child, Instant::now())),
            Err(error) => page.finished(false, "", &error.to_string()),
        }
    }
    pub fn poll(&mut self, page: &mut Page) -> bool {
        let Some((child, started)) = self.child.as_mut() else { return false; };
        let result = child.try_wait();
        if matches!(result, Ok(None)) && started.elapsed() < Duration::from_secs(10) { return false; }
        let (mut child, _) = self.child.take().unwrap();
        let error = match result {
            Ok(Some(_)) => None,
            Ok(None) => Some("The clock operation timed out. Please try again.".to_string()),
            Err(error) => Some(error.to_string()),
        };
        if let Some(error) = error {
            let _ = child.kill();
            let _ = child.wait();
            page.finished(false, "", &error);
        } else {
            match child.wait_with_output() {
                Ok(out) => page.finished(out.status.success(), "", &String::from_utf8_lossy(&out.stderr)),
                Err(error) => page.finished(false, "", &error.to_string()),
            }
        }
        if let Some(next) = page.next.take() { self.start(page, next); }
        true
    }
}
impl Drop for Jobs {
    fn drop(&mut self) {
        if let Some((mut child, _)) = self.child.take() { let _ = child.kill(); let _ = child.wait(); }
    }
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn rtc_write_uses_stock_realtime_clock_in_utc() {
        assert_eq!(argv(&Job::WriteRtc), ("/usr/sbin/hwclock", vec!["-w".into(), "-u".into(), "-f".into(), "/dev/rtc0".into()]));
    }
    #[test] fn failed_system_clock_does_not_schedule_rtc_write() {
        let mut page = Page::new();
        page.began(Job::SetTime("invalid".into()));
        page.finished(false, "", "Permission denied");
        assert!(page.next.is_none()); assert!(!page.setting()); assert!(page.notice.contains("Permission denied"));
    }
    #[test] fn successful_system_clock_schedules_rtc_before_success_notice() {
        let mut page = Page::new();
        page.began(Job::SetTime("2026-09-14 12:00:00".into()));
        page.finished(true, "", "");
        assert!(matches!(page.next, Some(Job::WriteRtc))); assert!(page.setting());
        let next = page.next.take().unwrap();
        page.began(next);
        page.finished(true, "", "");
        assert!(!page.setting()); assert_eq!(page.notice, "The time is set.");
    }
}
