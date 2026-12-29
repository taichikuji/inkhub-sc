//! Cooperative lifecycle for resident apps. Use `checkpoint` before input,
//! `take_refresh` at presentation, and `wait` when idle. The shared layer
//! handles panel handover and stale input; the app handles saving or pausing.
//!
//! ROUND 97: EVERY APP TAKES PART IN THE IDLE WORK LOCK HERE. Justin, 23
//! September 2026: the device sleeps behind the screen in every app, as it
//! does in a book, except in those that need a constant refresh. The lock
//! (`idlework::Work`, `INKHUB_IDLE_WORK_LOCK`) is held from `Surface::open`,
//! let go only inside a `wait` the app calls quiet, and taken back before the
//! app sees any input. `libra2-powerd` suspends only while every participant
//! has let it go. An app with a clock running, a piece falling, an engine
//! thinking, a save pending or a press still settling passes `quiet: false`
//! and so keeps the device awake; that is the exception Justin named.
use std::{io, ops::{Deref, DerefMut}, path::PathBuf, sync::atomic::{AtomicBool, AtomicI32, Ordering}, time::Duration};
use crate::fb::Framebuffer;
use std::os::unix::{net::UnixStream, io::{AsRawFd, RawFd}};

static SIGNAL_FD: AtomicI32 = AtomicI32::new(-1);
static PARK: AtomicBool = AtomicBool::new(false);
static RESUME: AtomicBool = AtomicBool::new(false);
extern "C" fn signal(sig: libc::c_int) {
    if sig == libc::SIGUSR1 { PARK.store(true, Ordering::SeqCst); }
    if sig == libc::SIGUSR2 { RESUME.store(true, Ordering::SeqCst); }
    let fd = SIGNAL_FD.load(Ordering::SeqCst);
    if fd >= 0 {
        // Nonblocking and async-signal-safe. A full socket is already readable.
        unsafe { libc::write(fd, b"x".as_ptr().cast(), 1); }
    }
}

pub struct Surface {
    panel: Option<Framebuffer>,
    wake: (UnixStream, UnixStream),
    path: String,
    release: Option<PathBuf>,
    wake_refresh: std::cell::Cell<bool>,
    work: crate::idlework::Work,
}

#[derive(Debug, PartialEq)]
pub enum Wake { Idle, Resumed, Stopped }

impl Surface {
    pub fn open(path: &str) -> io::Result<Self> {
        // First, before anything is drawn: rendering is work, and an app
        // that could not take part must not start drawing unowned.
        let work = crate::idlework::Work::from_env().map_err(|e| {
            io::Error::new(e.kind(), format!("cannot take part in the idle work lock: {e}"))
        })?;
        let wake = UnixStream::pair()?;
        wake.0.set_nonblocking(true)?;
        wake.1.set_nonblocking(true)?;
        unsafe {
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = signal as *const () as usize;
            libc::sigemptyset(&mut sa.sa_mask);
            // Interrupt input polling so even an idle app hands over promptly.
            for sig in [libc::SIGUSR1, libc::SIGUSR2] {
                if libc::sigaction(sig, &sa, std::ptr::null_mut()) != 0 {
                    return Err(io::Error::last_os_error());
                }
            }
        }
        let panel = Framebuffer::open(path)?;
        SIGNAL_FD.store(wake.1.as_raw_fd(), Ordering::SeqCst);
        let surface=Self { panel: Some(panel), wake, path: path.into(),
            release: crate::platform::session::LifecyclePaths::from_env().panel_release,
            wake_refresh: std::cell::Cell::new(false), work };
        crate::platform::session::LifecyclePaths::from_env().acknowledge_ready(true)?;
        Ok(surface)
    }

    /// Ask for the same handover used by a launcher sleep signal.
    /// Used by apps temporarily owning the power key during a transfer.
    pub fn request_sleep(&self) {
        PARK.store(true, Ordering::SeqCst);
        let byte = 1u8;
        unsafe { libc::write(self.wake.1.as_raw_fd(), (&byte as *const u8).cast(), 1); }
    }

    /// Include this descriptor in input waiting to retain signals arriving
    /// between the loop's request check and its blocking poll.
    pub fn wake_fd(&self) -> RawFd { self.wake.0.as_raw_fd() }

    /// The common loop entry. Only app state (saving, pausing) belongs in the
    /// hook. Input accumulated while sleeping is never delivered to the app.
    pub fn checkpoint(&mut self, stop: &AtomicBool, inputs: &mut crate::input::Input,
        inhibit: &mut crate::input::Inhibit, before_sleep: impl FnOnce()) -> io::Result<Wake> {
        if let Some(wake) = panel_fault_wake() { return Ok(wake); }
        let result = self.sleep_if_requested(stop, before_sleep)?;
        if result == Wake::Resumed {
            let _ = inputs.poll();
            inhibit.arm(std::time::Instant::now());
            self.wake_refresh.set(true);
        }
        Ok(result)
    }

    /// Includes the signal socket automatically; callers cannot lose a sleep
    /// request arriving immediately before an otherwise indefinite input wait.
    ///
    /// `wait` says how long, and whether the app has nothing of its own
    /// running: no timer, no background job, no save pending, no press
    /// settling. Only when it is quiet and Slint has nothing moving either
    /// (`slint_quiet`) is the idle work lock let go for the wait, so the
    /// device may sleep behind the screen; it is taken back before this
    /// returns. An error is fatal to the app, since carrying on would be work
    /// nobody owns.
    pub fn wait(&mut self, inputs: &crate::input::Input, extra: &[RawFd], wait: Wait,
        window: &slint::platform::software_renderer::MinimalSoftwareWindow) -> io::Result<()> {
        let mut fds = Vec::with_capacity(extra.len() + 1);
        fds.push(self.wake_fd());
        fds.extend_from_slice(extra);
        // SLINT'S OWN TIMERS ARE RUN HERE (23 September 2026). Most apps draw
        // for themselves and never called update_timers_and_animations, so
        // the zero-delay single shot Slint queues on a window property change
        // stayed pending for good and `slint_quiet` never agreed: the app held
        // the idle work lock for as long as it was open. Anything still due
        // later bounds the wait instead.
        slint::platform::update_timers_and_animations();
        let next = slint::platform::duration_until_next_timer_update();
        let timeout_ms = bounded_by_timer(wait.timeout_ms, next);
        self.work.wait(lets_go(wait, slint_quiet(window)), || inputs.wait(&fds, timeout_ms))
    }

    /// Call at the actual presentation point, including orientation changes.
    /// The first wake presentation is always a complete clean, even if the
    /// app's ordinary comparison reports no changes.
    pub fn take_refresh(&self, ordinary: Option<crate::refresh::Reason>) -> Option<crate::refresh::Reason> {
        wake_reason(self.wake_refresh.replace(false), ordinary)
    }

    fn sleep_if_requested(&mut self, stop: &AtomicBool, before_sleep: impl FnOnce()) -> io::Result<Wake> {
        let mut bytes = [0u8; 64];
        while unsafe { libc::read(self.wake_fd(), bytes.as_mut_ptr().cast(), bytes.len()) } > 0 {}
        if !PARK.swap(false, Ordering::SeqCst) { return Ok(Wake::Idle); }
        let release = self.release.as_ref().ok_or_else(||
            io::Error::new(io::ErrorKind::InvalidInput, "sleep handover needs LIBRA2_PANEL_FILE"))?;
        before_sleep();
        let rotation = self.rotation;
        // A PARKED APP IS DOING NOTHING, so the lock goes once the panel is
        // given back and comes back before the app draws again. Holding it
        // while parked would keep the device awake behind the launcher's own
        // screens for as long as the app stayed resident.
        hand_back(&mut self.panel, &RESUME, || crate::hold::release_panel(release, "sleep"));
        self.work.wait(true, || await_resume(stop, &RESUME))?;
        if stop.load(Ordering::SeqCst) { return Ok(Wake::Stopped); }
        let mut panel = Framebuffer::open(&self.path)?;
        panel.rotation = rotation;
        self.panel = Some(panel);
        Ok(Wake::Resumed)
    }
}

/// A PANEL FAULT REACHES EVERY APP THROUGH THE PATH IT ALREADY HAS.
///
/// On the reMarkable 2 the session owns the timing controller, so when a
/// drive fails it is the session that faults and the session that exits
/// 70. An app whose frames are going into a surface nobody is driving
/// any more has nothing left to do, and every app already breaks its
/// loop on [`Wake::Stopped`], so this is one line rather than thirteen.
///
/// It is its own function because [`Surface::checkpoint`] cannot be
/// reached in a test: `Surface::open` opens a `Framebuffer`, which asks
/// a node for its geometry with two fbdev ioctls and cannot be done off
/// the device. This is the whole of `checkpoint`'s first line.
pub fn panel_fault_wake() -> Option<Wake> {
    if crate::fb::panel_fault_seen() { Some(Wake::Stopped) } else { None }
}

/// How long an app's next wait is, and whether it is quiet (round 97).
///
/// Quiet means nothing of the app's own is running, so the device may sleep
/// behind the screen for the length of the wait. A poll that survives a sleep
/// is quiet: following the device's rotation is one, because the next poll
/// after the wake finds the new position. A clock, a falling piece, an engine
/// thinking, a save pending, a press settling or a transfer is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wait {
    pub timeout_ms: i32,
    pub quiet: bool,
}

impl Wait {
    /// The app has work of its own that the device must stay awake for.
    pub fn busy(timeout_ms: i32) -> Wait {
        Wait { timeout_ms, quiet: false }
    }

    /// The app is waiting for input, or polling something a sleep cannot
    /// spoil.
    pub fn quiet(timeout_ms: i32) -> Wait {
        Wait { timeout_ms, quiet: true }
    }

    /// The shape most of our apps share: a press still settling (its
    /// highlight owed a redraw at `press::IDLE`) is work; following the
    /// rotation is a quiet poll at `follow_ms`; otherwise the app waits for
    /// input for `idle_ms`.
    pub fn press_follow_idle(settling: bool, following: bool, follow_ms: i32, idle_ms: i32) -> Wait {
        if settling {
            Wait::busy(crate::press::IDLE.as_millis() as i32)
        } else if following {
            Wait::quiet(follow_ms)
        } else {
            Wait::quiet(idle_ms)
        }
    }
}

/// Is the lock let go for this wait? Only if the app says quiet and Slint
/// agrees.
/// The input wait, cut short so a Slint timer still due fires on time.
/// A negative timeout is an indefinite wait.
fn bounded_by_timer(timeout_ms: i32, next: Option<std::time::Duration>) -> i32 {
    match next {
        Some(next) => {
            let next = next.as_millis().min(i32::MAX as u128) as i32;
            if timeout_ms < 0 { next } else { timeout_ms.min(next) }
        }
        None => timeout_ms,
    }
}

fn lets_go(wait: Wait, slint_quiet: bool) -> bool {
    wait.quiet && slint_quiet
}

/// Nothing of Slint's own is moving: no animation running and no Slint timer
/// due. Every app's `quiet` includes this, as the reader's and the launcher's
/// do, so a Slint timer an app starts keeps the device awake until it fires.
pub fn slint_quiet(window: &slint::platform::software_renderer::MinimalSoftwareWindow) -> bool {
    !slint::platform::WindowAdapter::window(window).has_active_animations()
        && slint::platform::duration_until_next_timer_update().is_none()
}

fn wake_reason(waking: bool, ordinary: Option<crate::refresh::Reason>) -> Option<crate::refresh::Reason> {
    if waking { Some(crate::refresh::Reason::ScreenChange) } else { ordinary }
}

/// Retain software-rendered pixels across same-size turns and wakes. Slint
/// reuses unchanged pixels; allocating white without resizing loses them.
pub fn resize_reused(
    window: &slint::platform::software_renderer::MinimalSoftwareWindow,
    frame: &mut Vec<slint::platform::software_renderer::Rgb565Pixel>,
    before: (usize, usize), after: (usize, usize),
) {
    if before != after {
        window.set_size(slint::PhysicalSize::new(after.0 as u32, after.1 as u32));
        *frame = vec![slint::platform::software_renderer::Rgb565Pixel(0xffff); after.0 * after.1];
    }
}

#[cfg(test)]
fn park<T>(resource: &mut Option<T>, stop: &AtomicBool, resume: &AtomicBool, release: impl FnOnce()) {
    hand_back(resource, resume, release);
    await_resume(stop, resume);
}

fn hand_back<T>(resource: &mut Option<T>, resume: &AtomicBool, release: impl FnOnce()) {
    // Clear before publishing: a fast wake after publication must not be lost.
    resume.store(false, Ordering::SeqCst);
    drop(resource.take());
    release();
}

fn await_resume(stop: &AtomicBool, resume: &AtomicBool) {
    while !resume.load(Ordering::SeqCst) && !stop.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(50));
    }
}
impl Drop for Surface {
    fn drop(&mut self) { SIGNAL_FD.store(-1, Ordering::SeqCst); }
}
impl Deref for Surface {
    type Target = Framebuffer;
    fn deref(&self) -> &Framebuffer { self.panel.as_ref().expect("awake panel") }
}
impl DerefMut for Surface {
    fn deref_mut(&mut self) -> &mut Framebuffer { self.panel.as_mut().expect("awake panel") }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Resource<'a>(&'a AtomicBool);
    impl Drop for Resource<'_> { fn drop(&mut self) { self.0.store(true, Ordering::SeqCst); } }
    #[test]
    fn panel_is_closed_before_release_and_immediate_wake_is_retained() {
        let dropped = AtomicBool::new(false);
        let resume = AtomicBool::new(true);
        let mut panel = Some(Resource(&dropped));
        park(&mut panel, &AtomicBool::new(false), &resume, || {
            assert!(dropped.load(Ordering::SeqCst));
            assert!(!resume.load(Ordering::SeqCst));
            resume.store(true, Ordering::SeqCst);
        });
        assert!(panel.is_none());
    }
    #[test]
    fn signal_before_poll_remains_readable() {
        let (read, write) = UnixStream::pair().unwrap();
        write.set_nonblocking(true).unwrap();
        SIGNAL_FD.store(write.as_raw_fd(), Ordering::SeqCst);
        signal(libc::SIGUSR1);
        let mut poll = libc::pollfd { fd: read.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        assert_eq!(unsafe { libc::poll(&mut poll, 1, 0) }, 1);
        assert_ne!(poll.revents & libc::POLLIN, 0);
        assert!(PARK.swap(false, Ordering::SeqCst));
        SIGNAL_FD.store(-1, Ordering::SeqCst);
    }
    #[test]
    fn wake_requires_a_full_frame_even_when_the_app_has_no_damage() {
        assert!(matches!(wake_reason(true, None), Some(crate::refresh::Reason::ScreenChange)));
        assert!(wake_reason(false, None).is_none());
    }
    #[test]
    fn only_a_quiet_app_with_nothing_of_slints_moving_lets_the_lock_go() {
        assert_eq!(bounded_by_timer(-1, None), -1, "no timer, still indefinite");
        assert_eq!(bounded_by_timer(-1, Some(std::time::Duration::from_millis(40))), 40);
        assert_eq!(bounded_by_timer(5000, Some(std::time::Duration::from_millis(40))), 40);
        assert_eq!(bounded_by_timer(30, Some(std::time::Duration::from_millis(40))), 30);
        assert_eq!(bounded_by_timer(5000, None), 5000);
        assert!(lets_go(Wait::quiet(-1), true));
        assert!(!lets_go(Wait::quiet(-1), false), "a Slint animation or timer is work");
        assert!(!lets_go(Wait::busy(1000), true), "the app's own clock is work");
        assert!(!lets_go(Wait::busy(1000), false));
    }
    #[test]
    fn a_settling_press_is_work_and_a_rotation_follow_is_not() {
        let settle = crate::press::IDLE.as_millis() as i32;
        assert_eq!(Wait::press_follow_idle(true, true, 500, -1), Wait::busy(settle));
        assert_eq!(Wait::press_follow_idle(true, false, 500, -1), Wait::busy(settle));
        assert_eq!(Wait::press_follow_idle(false, true, 500, -1), Wait::quiet(500));
        assert_eq!(Wait::press_follow_idle(false, false, 500, -1), Wait::quiet(-1));
    }
    #[test]
    fn termination_releases_panel_without_waiting_for_resume() {
        let mut panel = Some(());
        park(&mut panel, &AtomicBool::new(true), &AtomicBool::new(false), || {});
        assert!(panel.is_none());
    }
}
