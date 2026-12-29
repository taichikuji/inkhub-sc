//! Kernel wake locks, for a board whose stock software runs kernel autosleep.
//!
//! THE PAPER PURE SLEEPS BY ITSELF. Its stock firmware arms
//! `/sys/power/autosleep` thirty seconds after boot, and from then on the
//! kernel suspends the moment nothing holds a wakeup source. Stock's own
//! services hold wake locks while they are busy; InkHub held none, which is
//! why it used to switch autosleep off. Ruled 23 September 2026: where we run
//! on stock code we use its tested capabilities, so autosleep stays on and
//! InkHub holds a wake lock while it works. Measured the same day, 15 minutes
//! idle: 106 mA awake under InkHub against 10 to 18 mA under autosleep.
//!
//! TWO PIECES, and both are here:
//!
//! 1. `wait` blocks on a set of descriptors through epoll, with `EPOLLWAKEUP`
//!    on the input devices. The kernel then holds a wakeup source from the
//!    moment a finger or a pen event is queued until this process has woken
//!    and taken its own lock, so autosleep cannot suspend between a tap and
//!    the app reading it (evdev itself holds nothing).
//! 2. Whenever that wait returns with anything ready, this process takes a
//!    TIMED wake lock for the quiet period. Drawing that follows input is
//!    inside it; when the process has been quiet that long the lock lapses by
//!    itself and autosleep is free to sleep. There is no unlock to forget.
//!
//! OFF UNLESS ASKED FOR: `INKHUB_KERNEL_WAKE_LOCK` names the directory that
//! holds `wake_lock` (on the Paper Pure, `/sys/power`), and only the Paper
//! Pure's unit sets it. Unset, or a directory without `wake_lock`, and `wait`
//! is the plain `poll` it replaces, so the Kobo, whose kernel has no autosleep
//! and whose sleep is powerd's alone, and the reMarkable 1 and 2, whose
//! kernels have no wake locks, are untouched.
use std::io::{self, Write};
use std::os::unix::io::RawFd;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What a descriptor in a wait is to the device's sleep.
///
/// Refined after the first review, 23 September 2026: a lock on ANY ready
/// descriptor let InkHub's own background jobs (every `nmcli` child's
/// SIGCHLD, a file watch) keep the tablet awake five seconds at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A touch, pen or key device: it can wake a sleeping device
    /// (EPOLLWAKEUP), and an event on it keeps the device awake.
    Input,
    /// A request to draw or to sleep: it cannot wake a sleeping device, but
    /// when one arrives the device stays awake to carry it out.
    Work,
    /// Everything else: waited on, holding nothing.
    Idle,
}

/// The environment variable naming the wake lock directory.
pub const DIR_ENV: &str = "INKHUB_KERNEL_WAKE_LOCK";
/// The environment variable overriding the quiet period, in milliseconds.
pub const QUIET_ENV: &str = "INKHUB_WAKE_QUIET_MS";
/// How long the device stays awake after the last thing this process woke
/// for. A starting value for the bench: long enough for a page turn's
/// rendering and hand-off to the display bridge, short enough that a reader
/// resting between pages is asleep within seconds.
pub const DEFAULT_QUIET_MS: u64 = 5000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    dir: PathBuf,
    name: String,
    quiet_ns: u64,
}

impl Config {
    /// The configuration from its parts, `None` when wake locks are off.
    pub fn from_parts(dir: Option<&std::ffi::OsStr>, quiet_ms: Option<&str>,
                      comm: &str, pid: u32) -> Option<Self> {
        let dir = PathBuf::from(dir?);
        if dir.as_os_str().is_empty() || !dir.join("wake_lock").exists() {
            return None;
        }
        let quiet_ms = quiet_ms.and_then(|v| v.trim().parse::<u64>().ok())
            .filter(|&ms| ms > 0).unwrap_or(DEFAULT_QUIET_MS);
        // The name is one token to the kernel: letters, digits, dash.
        let comm: String = comm.trim().chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
        Some(Self {
            dir,
            name: format!("inkhub-{}-{}", if comm.is_empty() { "app" } else { &comm }, pid),
            quiet_ns: quiet_ms.saturating_mul(1_000_000),
        })
    }

    /// The line `wake_lock` takes: the name and the timeout in nanoseconds.
    pub fn lock_line(&self) -> String {
        format!("{} {}", self.name, self.quiet_ns)
    }

    pub fn name(&self) -> &str { &self.name }

    /// Keep the device awake for the quiet period from now.
    pub fn awake_for_quiet(&self) {
        write_line(&self.dir.join("wake_lock"), &self.lock_line());
    }
}

fn write_line(path: &Path, line: &str) {
    // Loud-free and never fatal: a lock that could not be written is a device
    // that may sleep a little early, and the next input tries again.
    let _ = std::fs::OpenOptions::new().write(true).open(path)
        .and_then(|mut f| f.write_all(line.as_bytes()));
}

static CONFIG: OnceLock<Option<Config>> = OnceLock::new();

/// This process's configuration, read once.
pub fn config() -> Option<&'static Config> {
    CONFIG.get_or_init(|| {
        let comm = std::fs::read_to_string("/proc/self/comm").unwrap_or_default();
        Config::from_parts(std::env::var_os(DIR_ENV).as_deref(),
                           std::env::var(QUIET_ENV).ok().as_deref(),
                           &comm, std::process::id())
    }).as_ref()
}

/// Whether this process holds wake locks at all.
pub fn enabled() -> bool { config().is_some() }

/// Keep the device awake for the quiet period from now, when enabled.
pub fn awake_for_quiet() {
    if let Some(c) = config() { c.awake_for_quiet(); }
}

/// Keep the device awake for `ms` from now under a lock of this process's
/// own called `<name>-<suffix>`, when enabled: for a piece of work with its
/// own deadline, such as a notice that has to be taken off the glass again.
pub fn awake_for(suffix: &str, ms: u64) {
    if let Some(c) = config() {
        let line = format!("{}-{} {}", c.name(), suffix, ms.saturating_mul(1_000_000));
        write_line(&c.dir.join("wake_lock"), &line);
    }
}

/// Wait for any of `fds` to be readable, at most `timeout_ms` (negative waits
/// for ever). Each descriptor carries its `Mark`: input devices get
/// `EPOLLWAKEUP`, and input or work that is ready takes the timed lock, when
/// wake locks are on. Returns the descriptors that were ready; an empty list
/// is a timeout or an interrupted wait.
///
/// With wake locks on, anything ready takes this process's timed lock BEFORE
/// the epoll instance is closed, and closing it is what lets go of the
/// kernel's own wakeup source, so there is no moment between the two with
/// nothing held.
pub fn wait(fds: &[(RawFd, Mark)], timeout_ms: i32) -> Vec<RawFd> {
    match config() {
        Some(c) => epoll_wait(c, fds, timeout_ms).unwrap_or_else(|_| poll_wait(fds, timeout_ms)),
        None => poll_wait(fds, timeout_ms),
    }
}

fn poll_wait(fds: &[(RawFd, Mark)], timeout_ms: i32) -> Vec<RawFd> {
    let mut polls: Vec<libc::pollfd> = fds.iter()
        .map(|&(fd, _)| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    // SAFETY: polls is a valid array of the length passed.
    let n = unsafe { libc::poll(polls.as_mut_ptr(), polls.len() as libc::nfds_t, timeout_ms) };
    if n <= 0 { return Vec::new(); }
    polls.iter().filter(|p| p.revents != 0).map(|p| p.fd).collect()
}

fn epoll_wait(config: &Config, fds: &[(RawFd, Mark)], timeout_ms: i32) -> io::Result<Vec<RawFd>> {
    // SAFETY: plain syscalls on descriptors this function owns or borrows.
    let ep = unsafe { libc::epoll_create1(libc::EPOLL_CLOEXEC) };
    if ep < 0 { return Err(io::Error::last_os_error()); }
    struct Close(RawFd);
    impl Drop for Close { fn drop(&mut self) { unsafe { libc::close(self.0); } } }
    let ep_guard = Close(ep);
    for &(fd, mark) in fds {
        let mut ev = libc::epoll_event {
            events: (libc::EPOLLIN | if mark == Mark::Input { libc::EPOLLWAKEUP } else { 0 }) as u32,
            u64: fd as u64,
        };
        if unsafe { libc::epoll_ctl(ep, libc::EPOLL_CTL_ADD, fd, &mut ev) } < 0 {
            let e = io::Error::last_os_error();
            // The same descriptor twice is one wait, not a failure.
            if e.raw_os_error() != Some(libc::EEXIST) { return Err(e); }
        }
    }
    let mut events = vec![libc::epoll_event { events: 0, u64: 0 }; fds.len().max(1)];
    let n = unsafe { libc::epoll_wait(ep, events.as_mut_ptr(), events.len() as i32, timeout_ms) };
    let ready: Vec<RawFd> = if n > 0 {
        events[..n as usize].iter().map(|e| e.u64 as RawFd).collect()
    } else {
        Vec::new()
    };
    // Only input and work keep the device awake; the lock is taken before the
    // epoll instance, and with it the kernel's wakeup source, is let go.
    if ready.iter().any(|fd| fds.iter().any(|&(f, m)| f == *fd && m != Mark::Idle)) {
        config.awake_for_quiet();
    }
    drop(ep_guard);
    Ok(ready)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("inkhub-wakelock-{}-{}", tag, std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        std::fs::write(d.join("wake_lock"), "").unwrap();
        d
    }

    #[test]
    fn off_unless_the_directory_offers_wake_lock() {
        assert_eq!(Config::from_parts(None, None, "x", 1), None);
        assert_eq!(Config::from_parts(Some("".as_ref()), None, "x", 1), None);
        let empty = std::env::temp_dir().join(format!("inkhub-wakelock-none-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&empty);
        assert_eq!(Config::from_parts(Some(empty.as_os_str()), None, "x", 1), None);
    }

    #[test]
    fn the_lock_line_is_one_named_token_and_a_timeout_in_nanoseconds() {
        let d = scratch("line");
        let c = Config::from_parts(Some(d.as_os_str()), None, "remarkable-sess\n", 42).unwrap();
        assert_eq!(c.lock_line(), "inkhub-remarkable-sess-42 5000000000");
        let c = Config::from_parts(Some(d.as_os_str()), Some("1500"), "a b", 7).unwrap();
        assert_eq!(c.lock_line(), "inkhub-a-b-7 1500000000");
        let c = Config::from_parts(Some(d.as_os_str()), Some("nonsense"), "", 7).unwrap();
        assert_eq!(c.lock_line(), "inkhub-app-7 5000000000");
        c.awake_for_quiet();
        assert_eq!(std::fs::read_to_string(d.join("wake_lock")).unwrap(), "inkhub-app-7 5000000000");
    }

    #[test]
    fn a_ready_descriptor_is_reported_and_takes_the_lock() {
        let d = scratch("ready");
        let c = Config::from_parts(Some(d.as_os_str()), Some("2000"), "t", 9).unwrap();
        let mut p = [0; 2];
        assert_eq!(unsafe { libc::pipe(p.as_mut_ptr()) }, 0);
        assert!(epoll_wait(&c, &[(p[0], Mark::Input)], 0).unwrap().is_empty(), "nothing written, nothing ready");
        assert_eq!(std::fs::read_to_string(d.join("wake_lock")).unwrap(), "", "a timeout takes no lock");
        assert_eq!(unsafe { libc::write(p[1], b"x".as_ptr() as *const _, 1) }, 1);
        // Idle that is ready is reported but holds nothing.
        assert_eq!(epoll_wait(&c, &[(p[0], Mark::Idle)], 0).unwrap(), vec![p[0]]);
        assert_eq!(std::fs::read_to_string(d.join("wake_lock")).unwrap(), "", "idle takes no lock");
        assert_eq!(epoll_wait(&c, &[(p[0], Mark::Work), (p[0], Mark::Idle)], 0).unwrap(), vec![p[0]]);
        assert_eq!(std::fs::read_to_string(d.join("wake_lock")).unwrap(), "inkhub-t-9 2000000000");
        assert_eq!(poll_wait(&[(p[0], Mark::Idle)], 0), vec![p[0]]);
        unsafe { libc::close(p[0]); libc::close(p[1]); }
    }
}
