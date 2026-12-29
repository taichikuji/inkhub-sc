//! Bound housekeeping waits without making input wait for a timer.
//! Input, terminal output and orientation/power signals interrupt poll.
use std::time::Duration;

pub const QUIET_MS: i32 = 2_000;
pub const BUSY_MS: i32 = 250;

pub fn wait_ms(work: bool, animation: bool, timer: Option<Duration>) -> i32 {
    let cap = if animation { 16 } else if work { BUSY_MS } else { QUIET_MS };
    timer.map_or(cap, |left| cap.min(left.as_millis().min(i32::MAX as u128) as i32))
}

/// WHAT THE LAUNCHER ITSELF IS WAITING ON WHILE AN APP HAS THE PANEL (round 97).
///
/// Each pair is a helper the launcher runs as a child process and whether it
/// is running. The first one running is named, and while it is the launcher
/// keeps the idle work lock, because a helper halfway through a download, a
/// sync or an update must not be frozen behind the screen. Nothing running is
/// `None`, and the lock is the app's to decide.
///
/// Only children count. The launcher's in-process jobs (the shelf scan, the
/// thumbnails) do not advance while it waits for an app, so a sleep behind
/// the screen interrupts nothing of theirs.
pub fn in_front_hold(helpers: &[(&'static str, bool)]) -> Option<&'static str> {
    helpers.iter().find(|(_, running)| *running).map(|(name, _)| *name)
}

/// One rest of the launcher while a resident app has the panel (round 97).
///
/// UNTIL THIS ROUND THE LAUNCHER HELD THE IDLE WORK LOCK FOR THE WHOLE TIME
/// AN APP WAS IN FRONT. It takes the lock at start and gives it up only in the
/// quiet wait at the foot of its own loop, and an app in front is a call out of
/// that loop that does not come back until the app does. So libra2-powerd
/// never had the lock to itself with a book or an app on the glass, whatever
/// the book or the app was doing. Now the launcher lets it go for each of its
/// quarter-second rests, when none of its helpers is running, and the app's own
/// participation (the reader's, and every app's through `appsleep`) is what
/// decides. Taken back before the next look, as every participant does.
pub fn rest_in_front(
    work: &mut libra2_ui::idlework::Work,
    hold: Option<&str>,
    pause: impl FnOnce(),
) -> std::io::Result<()> {
    work.wait(hold.is_none(), pause)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quiet_screen_sleeps_but_pending_work_keeps_its_cadence() {
        assert_eq!(wait_ms(false, false, None), 2_000);
        assert_eq!(wait_ms(true, false, None), 250);
        assert_eq!(wait_ms(false, true, None), 16);
    }

    #[test]
    fn the_first_running_helper_is_what_holds_the_lock_while_an_app_is_in_front() {
        assert_eq!(in_front_hold(&[]), None);
        assert_eq!(in_front_hold(&[("the updater", false), ("a sync", false)]), None);
        assert_eq!(
            in_front_hold(&[("the updater", false), ("a sync", true), ("the radio", true)]),
            Some("a sync")
        );
    }

    /// ROUND 97: the launcher's rests while an app is in front give the lock
    /// up when it has nothing running, and keep it when it has.
    #[test]
    fn a_launcher_with_nothing_running_lets_the_lock_go_while_an_app_is_in_front() {
        use std::os::fd::AsRawFd;
        let path = std::env::temp_dir()
            .join(format!("libra2-launcher-rest-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut work = libra2_ui::idlework::Work::at(&path).unwrap();
        let daemon = std::fs::OpenOptions::new().read(true).write(true).open(&path).unwrap();
        let try_sleep = || unsafe { libc::flock(daemon.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0;
        let let_go = || unsafe { libc::flock(daemon.as_raw_fd(), libc::LOCK_UN) };
        assert!(!try_sleep(), "the launcher holds it between rests");
        rest_in_front(&mut work, None, || {
            assert!(try_sleep(), "a quiet launcher's rest is the daemon's to sleep in");
            let_go();
        })
        .unwrap();
        assert!(!try_sleep(), "and it is taken back before the next look");
        rest_in_front(&mut work, Some("a sync"), || {
            assert!(!try_sleep(), "a running helper keeps it through the rest");
        })
        .unwrap();
        drop(work);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_timer_is_never_delayed_by_housekeeping() {
        for work in [false, true] {
            for animation in [false, true] {
                assert_eq!(wait_ms(work, animation, Some(Duration::ZERO)), 0);
                assert_eq!(wait_ms(work, animation, Some(Duration::from_millis(7))), 7);
                assert!(wait_ms(work, animation, Some(Duration::from_secs(60))) <= 2_000);
            }
        }
    }
}

use std::io::Read;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicI32, Ordering};

static SIGNAL_FD: AtomicI32 = AtomicI32::new(-1);

/// A signal arriving just before poll must leave something readable behind.
/// Merely setting a flag can otherwise lose a wake until the idle timeout.
pub struct Wake {
    read: UnixStream,
    _write: UnixStream,
}

impl Wake {
    pub fn new() -> std::io::Result<Self> {
        let (read, write) = UnixStream::pair()?;
        read.set_nonblocking(true)?;
        write.set_nonblocking(true)?;
        SIGNAL_FD.store(write.as_raw_fd(), Ordering::SeqCst);
        Ok(Self { read, _write: write })
    }

    pub fn fd(&self) -> RawFd { self.read.as_raw_fd() }

    pub fn drain(&self) {
        let mut read = &self.read;
        let mut bytes = [0u8; 64];
        while matches!(read.read(&mut bytes), Ok(n) if n > 0) {}
    }
}

impl Drop for Wake {
    fn drop(&mut self) { SIGNAL_FD.store(-1, Ordering::SeqCst); }
}

/// Called only by signal handlers: write is async-signal-safe and cannot
/// block. A full socket is already readable, so a failed write loses no wake.
pub fn notify() {
    let fd = SIGNAL_FD.load(Ordering::SeqCst);
    if fd < 0 { return; }
    unsafe {
        #[cfg(target_os = "linux")]
        let saved_errno = *libc::__errno_location();
        let byte = 1u8;
        libc::write(fd, (&byte as *const u8).cast(), 1);
        #[cfg(target_os = "linux")]
        { *libc::__errno_location() = saved_errno; }
    }
}

#[cfg(test)]
mod wake_tests {
    use super::*;
    #[test]
    fn a_signal_before_the_wait_is_still_readable_and_drains_once() {
        let wake = Wake::new().unwrap();
        let readable = || {
            let mut fd = libc::pollfd { fd: wake.fd(), events: libc::POLLIN, revents: 0 };
            unsafe { libc::poll(&mut fd, 1, 0) == 1 }
        };
        assert!(!readable());
        notify();
        notify();
        assert!(readable(), "a notification before poll must not get lost");
        wake.drain();
        assert!(!readable(), "draining cannot leave an idle spin behind");
    }
}
