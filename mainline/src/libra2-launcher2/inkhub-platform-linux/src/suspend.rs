//! Stock-service suspend, with the Paper Pure's measured handover refusal.
use std::{io, path::Path, process::Command, time::{Duration, Instant}};
use crate::platform::DeviceId;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Counts { success: u64, fail: u64, freeze: u64 }
fn counts(root: &Path) -> Option<Counts> {
    let read = |name| std::fs::read_to_string(root.join(name)).ok()?.trim().parse().ok();
    Some(Counts { success: read("success")?, fail: read("fail")?, freeze: read("failed_freeze")? })
}
fn freezer_refusal(before: Option<Counts>, after: Option<Counts>, step: &str, errno: &str) -> bool {
    let (Some(before), Some(after)) = (before, after) else { return false };
    after.success == before.success && before.fail.checked_add(1) == Some(after.fail)
        && before.freeze.checked_add(1) == Some(after.freeze)
        && step.trim() == "freeze" && errno.trim() == "-16"
}

fn retry_once(
    mut service: impl FnMut() -> io::Result<bool>,
    retryable: impl FnOnce() -> bool,
    mut wait_cancelled: impl FnMut() -> io::Result<bool>,
) -> io::Result<bool> {
    if service()? { return Ok(true); }
    if !retryable() { return Ok(false); }
    eprintln!("InkHub: freezer refused suspend with EBUSY before sleeping; one guarded retry after the stock resume hold");
    if wait_cancelled()? {
        eprintln!("InkHub: the power key or cable cancelled the suspend retry");
        return Ok(true);
    }
    service()
}

/// Caller has already drawn the sleep face and parked the panel. Cancellation
/// must observe the key from before the first attempt, including during hooks.
pub fn stock_service(device: Option<DeviceId>, mut wait_cancelled: impl FnMut() -> io::Result<bool>) -> io::Result<bool> {
    let service = || Command::new("systemctl").args(["start", "systemd-suspend.service"])
        .status().map(|status| status.success());
    if device != Some(DeviceId::RemarkablePaperPure) { return service(); }
    if wait_cancelled()? { return Ok(true); }
    let root = Path::new("/sys/power/suspend_stats");
    let before = counts(root);
    retry_once(service, || freezer_refusal(before, counts(root),
        &std::fs::read_to_string(root.join("last_failed_step")).unwrap_or_default(),
        &std::fs::read_to_string(root.join("last_failed_errno")).unwrap_or_default()), || {
        // Stock's post hook holds sleep.resume for eight seconds. Use elapsed
        // time, not event counts: touch traffic must not shorten this wait.
        let until = Instant::now() + Duration::from_secs(9);
        loop {
            if wait_cancelled()? { return Ok(true); }
            if Instant::now() >= until { return Ok(false); }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    #[test] fn only_one_new_ebusy_freezer_failure_without_sleep_is_retryable() {
        let before = Counts { success: 3, fail: 2, freeze: 2 };
        let after = Counts { success: 3, fail: 3, freeze: 3 };
        assert!(freezer_refusal(Some(before), Some(after), "freeze\n", "-16\n"));
        for changed in [before, Counts { success: 4, ..after }, Counts { freeze: 2, ..after }, Counts { fail: 4, ..after }] {
            assert!(!freezer_refusal(Some(before), Some(changed), "freeze", "-16"));
        }
        assert!(!freezer_refusal(Some(before), Some(after), "suspend", "-16"));
        assert!(!freezer_refusal(Some(before), Some(after), "freeze", "-5"));
        assert!(!freezer_refusal(None, Some(after), "freeze", "-16"));
    }
    #[test] fn success_never_retries_or_waits() {
        assert!(retry_once(|| Ok(true), || panic!("already slept"), || panic!("already slept")).unwrap());
    }
    #[test] fn unrelated_failure_is_not_retried() {
        assert!(!retry_once(|| Ok(false), || false, || panic!("not retryable")).unwrap());
    }
    #[test] fn retry_is_once_and_waits_for_the_stock_hold() {
        let calls = Cell::new(0);
        let waits = Cell::new(0);
        assert!(!retry_once(|| { calls.set(calls.get()+1); Ok(false) }, || true,
            || { waits.set(waits.get()+1); Ok(false) }).unwrap());
        assert_eq!(calls.get(), 2);
        assert_eq!(waits.get(), 1);
    }
    #[test] fn power_or_cable_cancels_without_a_second_suspend() {
        let calls = Cell::new(0);
        assert!(retry_once(|| { calls.set(calls.get()+1); Ok(false) }, || true, || Ok(true)).unwrap());
        assert_eq!(calls.get(), 1);
    }
    #[test] fn io_error_does_not_trigger_retry() {
        assert!(retry_once(|| Err(io::Error::other("no service")), || panic!("no kernel failure"),
                          || panic!("no retry")).is_err());
    }
}
