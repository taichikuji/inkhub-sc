//! Giving the panel up, and taking it back.
//!
//! # The bug this module exists for
//!
//! The EPDC driver's mxcfb ioctl surface carries a latch. The first client to
//! issue SEND_UPDATE has declared that IT decides when the panel is driven, so
//! the driver's own deferred-io auto-refresh goes passive and stops
//! second-guessing it - otherwise every frame would be driven twice, once by
//! the 50 ms flush timer with the driver's default waveform and once by the
//! client's ioctl with the right one (mainline/patches/0012).
//!
//! That latch is released in `fb_release`, which the kernel calls when the
//! LAST userspace opener of /dev/fb0 closes it.
//!
//! The launcher used to open /dev/fb0 once at startup and hold it for its
//! entire life. So when an app latched and then exited, the open count went
//! from two to one rather than to zero, `fb_release` never ran, the latch
//! never released, and the panel was never driven again. Every write after
//! that landed in framebuffer memory and stopped there. The launcher was
//! alive, idle and rendering correct frames into a buffer nothing would ever
//! push to the glass.
//!
//! Measured on the device, every step, on 31 August:
//!
//!   1. dmesg carried "mxcfb: a client has taken explicit update control" and
//!      never carried the matching "explicit update control released".
//!   2. /proc showed `pid 177 (libra2-launcher) -> /dev/fb0`, which is the
//!      opener that kept the count off zero.
//!   3. Writing to the panel with fbink after the app had exited changed the
//!      bytes of /dev/fb0 and did not refresh the glass. The write lands; the
//!      update never fires.
//!
//! The owner reports this as "KOReader will not exit" and "the screen is stuck
//! and will not respond". Both are this, and neither is about KOReader.
//!
//! # And since round 16a the launcher is one of those clients
//!
//! It takes the latch itself, on its first paint, because it now sends its own
//! `MXCFB_SEND_UPDATE` for every update (libra2-ui/src/refresh.rs, libra2-ui/src/fb.rs). That does
//! not weaken anything below - it sharpens it. The launcher was always
//! obliged to let the node go so an APP's latch could release; it is now also
//! obliged to let it go so its OWN latch does, or the app would come up on a
//! panel whose deferred-io has been switched off by a process that is no
//! longer drawing. The mechanism is the same one either way, and the fresh
//! Framebuffer that comes back re-takes the latch with the full GC16 repaint
//! at the end of `launch` (main.rs).
//!
//! # The fix
//!
//! Do not be an opener while an app runs. The launcher drops its
//! [`crate::fb::Framebuffer`] before it starts the child and opens a fresh one
//! after the child is reaped, so the open count really does reach zero, the
//! app's own close is the last one, and the latch releases exactly as the
//! driver intends it to.
//!
//! Dropping is the entire mechanism, so it has to be a real drop. A leaked
//! mmap would be as damaging as a leaked descriptor and far harder to see: an
//! outstanding mapping holds the file description open by itself, so
//! `fb_release` would still not run and the count would still not reach zero,
//! while every entry in /proc/PID/fd looked closed. `fb::Framebuffer`'s `Drop`
//! unmaps and then closes, and fb.rs has a test that proves it does both.
//!
//! # Why this is a module and not four lines in `launch`
//!
//! Because it has to be testable off the device. [`hand_over`] is generic over
//! what a panel is, so a test can pass a stand-in that counts how many are
//! alive and assert the count is zero for the whole time the app is running.
//! That is the assertion the old "repaint after app exits" check could never
//! make: the in-memory frame was always correct, and the bug was entirely in
//! whether the frame reached the glass.

use std::time::Duration;

/// How long to wait between asking for the panel back.
pub const REOPEN_WAIT: Duration = Duration::from_millis(100);

/// How many times to ask before giving up and letting inittab respawn us.
///
/// Twenty tries at 100 ms is a bounded wait of about 1.9 seconds. It is not a
/// cap on anything the launcher does; it is the line between two failures.
///
/// Below it: an app's teardown is milliseconds. The child is already reaped
/// when we ask, so what could still be in flight is its own munmap and close,
/// the driver's release path, and whatever modeset the DRM helper does on the
/// way out. Two seconds is far past all of that.
///
/// Above it: retrying forever is the exact failure this whole module exists to
/// remove - a launcher that runs and runs and never draws. Some reopen
/// failures are permanent by construction, `fb::Framebuffer::open` refusing a
/// pixel format it cannot pack being the obvious one, and no amount of waiting
/// fixes those. So the launcher gives up loudly and exits, inittab respawns
/// it, and the failure is visible in the log as a restart rather than
/// invisible as a silent freeze.
pub const REOPEN_TRIES: u32 = 20;

/// Hand the panel over, run something, take the panel back.
///
/// `panel` is CONSUMED rather than borrowed, and that is the whole point: it
/// must stop existing before `body` runs. Rust's ownership is what makes the
/// property checkable at all, because a caller cannot keep a copy.
///
/// `reopen` is called with the attempt number, starting at zero, and is the
/// caller's business rather than this function's - which is what keeps the
/// waiting out of the tests. The launcher's closure sleeps [`REOPEN_WAIT`]
/// before every attempt after the first; a test's closure sleeps not at all.
///
/// Returns whatever `body` returned, and the panel or the last error from
/// trying to get it back. The panel is returned as a `Result` rather than
/// unwrapped here because what to do about a lost panel is a policy decision,
/// and it belongs at the call site that knows the launcher is init's respawn
/// child.
pub fn hand_over<P, R>(
    panel: P,
    body: impl FnOnce() -> R,
    mut reopen: impl FnMut(u32) -> std::io::Result<P>,
    tries: u32,
) -> (R, std::io::Result<P>) {
    // Explicit rather than implicit. Letting `panel` fall out of scope at the
    // end of the function would put the close AFTER the body, which is the bug
    // rather than the fix.
    drop(panel);

    let out = body();

    let mut last = std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        "the panel was never asked for: tries was zero",
    );
    for attempt in 0..tries {
        match reopen(attempt) {
            Ok(panel) => {
                if attempt > 0 {
                    say!(
                        "libra2-launcher2: panel came back on attempt {}",
                        attempt + 1
                    );
                }
                return (out, Ok(panel));
            }
            Err(e) => {
                say!(
                    "libra2-launcher2: panel reopen attempt {} of {tries} failed: {e}",
                    attempt + 1
                );
                last = e;
            }
        }
    }

    (out, Err(last))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    /// A panel that exists only to be counted. `Drop` decrements, so a live
    /// count of zero means the same thing it means on the device: nothing here
    /// is holding the node open.
    struct Handle(Rc<Cell<i32>>);

    impl Handle {
        fn open(live: &Rc<Cell<i32>>) -> Self {
            live.set(live.get() + 1);
            Handle(live.clone())
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            self.0.set(self.0.get() - 1);
        }
    }

    #[test]
    fn the_launcher_holds_no_panel_while_an_app_runs() {
        // The regression, stated as an assertion: this is what the device
        // could not do, and what the driver's fb_release counts.
        let live = Rc::new(Cell::new(0));
        let panel = Handle::open(&live);
        assert_eq!(live.get(), 1, "the launcher starts holding the panel");

        let seen = Rc::new(Cell::new(-1));
        let (_, back) = hand_over(
            panel,
            || seen.set(live.get()),
            |_| Ok(Handle::open(&live)),
            REOPEN_TRIES,
        );

        assert_eq!(
            seen.get(),
            0,
            "the launcher still held the framebuffer open while the app ran, \
             so the driver's open count never reached zero and the mxcfb latch \
             never released"
        );
        assert!(back.is_ok(), "the panel came back");
        assert_eq!(live.get(), 1, "and exactly one panel is held afterwards");
    }

    #[test]
    fn the_panel_is_reopened_after_the_app_and_never_before_it() {
        // Reopening early would be the same bug wearing a different hat: the
        // count would go back to one while the app still owned the screen.
        let order = Rc::new(std::cell::RefCell::new(Vec::<&str>::new()));
        let o = order.clone();
        let o2 = order.clone();
        let (_, back) = hand_over(
            (),
            move || o.borrow_mut().push("app"),
            move |_| {
                o2.borrow_mut().push("reopen");
                Ok(())
            },
            REOPEN_TRIES,
        );
        assert!(back.is_ok());
        assert_eq!(order.borrow().as_slice(), &["app", "reopen"]);
    }

    #[test]
    fn a_transient_reopen_failure_is_ridden_out() {
        // The case the retries exist for: the node is not ready the instant
        // the child is reaped, and is a moment later.
        let attempts = Rc::new(Cell::new(0u32));
        let a = attempts.clone();
        let (_, back) = hand_over(
            (),
            || (),
            move |attempt| {
                a.set(a.get() + 1);
                if attempt < 3 {
                    Err(std::io::Error::from_raw_os_error(libc::ENODEV))
                } else {
                    Ok(())
                }
            },
            REOPEN_TRIES,
        );
        assert!(back.is_ok(), "a panel that comes back late still comes back");
        assert_eq!(attempts.get(), 4);
    }

    #[test]
    fn a_lost_panel_is_reported_and_not_swallowed() {
        // The failure mode that must never be silent. A launcher that loses
        // the framebuffer and cannot get it back is a dead device, so the
        // caller has to be told rather than handed something that looks fine.
        let attempts = Rc::new(Cell::new(0u32));
        let a = attempts.clone();
        let (ran, back) = hand_over(
            (),
            || true,
            move |_| {
                a.set(a.get() + 1);
                Err::<(), _>(std::io::Error::from_raw_os_error(libc::ENODEV))
            },
            REOPEN_TRIES,
        );
        assert!(ran, "the app still ran");
        let e = back.expect_err("a panel that never comes back is an error");
        assert_eq!(e.raw_os_error(), Some(libc::ENODEV), "and it is the real error");
        assert_eq!(
            attempts.get(),
            REOPEN_TRIES,
            "every try was spent before giving up"
        );
    }

    #[test]
    fn the_body_runs_even_when_the_panel_is_lost() {
        // The app's exit status is still the caller's to log. Losing the panel
        // must not lose that too.
        let (out, back) = hand_over(
            (),
            || 7,
            |_| Err::<(), _>(std::io::Error::from_raw_os_error(libc::ENODEV)),
            2,
        );
        assert_eq!(out, 7);
        assert!(back.is_err());
    }
}

// ---------------------------------------------------------------------------
// Round 9: residency
//
// Everything above is about ONE app run: the panel goes, the app runs, the
// panel comes back. Residency changes what "the app runs" means, and nothing
// else: the app hands the panel back without exiting, and the launcher leaves
// it alive so the next open costs a signal rather than a process.
//
// docs/apps.md section 4a is the contract. The parts that live here are the
// parts that can be checked off the device: what the app says when it lets go,
// how long the launcher waits for a park it asked for, and where the memory
// floor is. The choreography - the signals, the framebuffer, the repaint - is
// main.rs's, for the reason the hand-over's already is.

/// How long the launcher waits between looks while an app has the panel.
///
/// The launcher's OWN main loop wait, and deliberately not a second number:
/// while an app is in front this loop is what the launcher is instead of that
/// one, and a device that answers a parked reader in a quarter of a second
/// answers everything else in a quarter of a second too.
///
/// It is not a poll interval in the sense that matters for battery. The app
/// signals the launcher when it lets go, and a signal interrupts the wait, so
/// the response is immediate; this is the backstop against a signal that
/// arrived in the window between one look and the next, and the clock the
/// memory floor is measured on.
pub const RESIDENT_POLL: Duration = Duration::from_millis(250);

/// How many looks the launcher gives a park it ASKED for before it stops
/// asking and takes the app down.
///
/// Forty at 250 ms is ten seconds. Below it: a park is a save and two closes,
/// which is milliseconds on this device even with a cover to write; ten
/// seconds is three orders of magnitude past it. Above it: an app that has
/// been asked for the panel and does not answer is an app the launcher cannot
/// draw over, and waiting for ever is the exact failure `REOPEN_TRIES` exists
/// to refuse - a launcher that runs and runs and never draws. So the wait ends
/// loudly, the child is terminated, and the reader gets their screen back.
pub const PARK_TRIES: u32 = 40;

/// One panel surface, in bytes: the whole glass at two bytes a pixel.
///
/// 1264 by 1680 is `Theme.page-w` by `Theme.page-h` and the framebuffer's own
/// logical size in the portrait every page in this launcher is laid out on.
pub const PANEL_SURFACE: u64 = 1264 * 1680 * 2;

/// Reserve in KiB of MemAvailable for a new app and launcher recovery.
///
/// Round 72, Kobo Libra 2, 10 September 2026 (see
/// docs/plans/round-72-memory-line.md): The Wealth of Nations reached
/// 88,044 KiB peak RSS in the full reader. The launcher ranged from 25,500
/// KiB while the reader owned the panel to a 48,184 KiB high water mark.
/// Add one not-yet-allocated native sleep buffer (8,295 KiB): 119,023 KiB.
/// Round up to 128 MiB, leaving 12,049 KiB for sampling uncertainty and
/// kernel allocations. Existing launcher/parked-reader RSS is already
/// excluded from MemAvailable and must not be added again.
///
/// This is a measured workload plus explicit headroom, not an upper bound
/// for arbitrary books or apps. Re-measure when their allocation behaviour
/// changes. Missing memory readings still refuse optional residency.
/// The old 33,180 KiB panel-surface estimate did not cover the observed
/// reader startup peak.
pub const MEMORY_FLOOR_KB: u64 = 128 * 1024;

/// One panel MAPPING, in bytes: the whole glass at four bytes a pixel, which
/// is what this device's fbdev node reports and therefore what one surface
/// kept in the panel's own layout costs (`libra2-ui/src/fb.rs`'s `Native`).
///
/// Twice `PANEL_SURFACE`, and it is here rather than in a comment so that the
/// floor's own test can say the arithmetic out loud.
pub const PANEL_MAPPING: u64 = 1680 * 1264 * 4;

/// How much memory this device can hand out without taking it from something,
/// in kibibytes, from the text of `/proc/meminfo`.
///
/// `MemAvailable` and not `MemFree`, because free memory on a device that has
/// been reading a book off a FAT card is a number near zero that means nothing
/// - the page cache is holding the rest and will give it back. MemAvailable is
/// the kernel's own estimate of exactly the question being asked.
///
/// A kernel too old to publish it falls back to MemFree plus the reclaimable
/// pair, LOUDLY, because that sum is a worse estimate and a reader looking at
/// a log should know which of the two numbers a decision was made on. A
/// meminfo with neither is an error and not a guess: the caller's answer to
/// "I cannot measure the memory" must not be "carry on as though it were
/// fine".
pub fn available_kb(meminfo: &str) -> Result<u64, String> {
    let field = |key: &str| -> Option<u64> {
        for line in meminfo.lines() {
            let Some((k, v)) = line.split_once(':') else { continue };
            if k.trim() != key {
                continue;
            }
            // "MemAvailable:   123456 kB" - the number is the first field of
            // the value and the unit is always kB on Linux.
            let v = v.trim();
            let n = v.split_whitespace().next()?;
            return n.parse::<u64>().ok();
        }
        None
    };
    if let Some(n) = field("MemAvailable") {
        return Ok(n);
    }
    let free = field("MemFree");
    let buffers = field("Buffers");
    let cached = field("Cached");
    match (free, buffers, cached) {
        (Some(f), Some(b), Some(c)) => {
            say!(
                "libra2-launcher2: this kernel's /proc/meminfo has no MemAvailable, so the \
                 residency floor is measured on MemFree + Buffers + Cached instead, which \
                 is a looser estimate of the same thing"
            );
            Ok(f + b + c)
        }
        _ => Err(
            "/proc/meminfo has neither MemAvailable nor MemFree, Buffers and Cached, so \
             there is no number to hold a resident app against"
                .to_string(),
        ),
    }
}

/// Whether the current read is opened before it is tapped, and why not when it
/// is not (round 38 item 2).
///
/// The policy lives here for `in_front`'s own reason, said again: it is the
/// residency contract and it can be decided with no device, no card and no
/// child. What is in `main.rs` is the four measurements this takes and the
/// fork it authorises.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PreOpen {
    /// Start the system reader on this book, parked. The first tap on Home's
    /// plate is then a resume.
    Start,
    /// There is no system reader installed, or its manifest does not claim
    /// residency. Everything about this is `docs/apps.md` section 4a, and an
    /// app that has never heard of it would be killed by the first signal.
    NoReader,
    /// Something is parked already. One resident app is the bound, and the
    /// memory a parked app holds is the memory the next launch wants.
    AlreadyResident,
    /// Nothing has been read on this device yet, so there is no current read
    /// to open.
    NoBook,
    /// A reader has already been started on this book. It is not started
    /// again until the current read changes, so a reader that will not stay up
    /// costs one start per book rather than a start a second for ever.
    AlreadyTried,
    /// `MemAvailable` is under [`MEMORY_FLOOR_KB`]. Starting a reader here
    /// would be starting something the floor takes away again a second later.
    UnderTheFloor(u64),
    /// `/proc/meminfo` could not be read or parsed, which is treated as a
    /// device under the floor for `available_kb`'s own reason: the answer to
    /// "I cannot measure the memory" must not be "carry on as though it were
    /// fine".
    CannotMeasure,
}

impl PreOpen {
    /// One line for the log, said when the answer CHANGES rather than on every
    /// look: this question is asked once a second for the life of the device.
    pub fn why(&self) -> String {
        match self {
            PreOpen::Start => "it is being opened now".to_string(),
            PreOpen::NoReader => {
                "no system reader is installed, or its manifest does not claim residency"
                    .to_string()
            }
            PreOpen::AlreadyResident => "an app is already parked, and one is the bound".to_string(),
            PreOpen::NoBook => "nothing has been read on this device yet".to_string(),
            PreOpen::AlreadyTried => "a reader has already been started on it".to_string(),
            PreOpen::UnderTheFloor(kb) => {
                format!("{kb} kB available is under the {MEMORY_FLOOR_KB} kB floor")
            }
            PreOpen::CannotMeasure => {
                "/proc/meminfo could not be read, which is treated as a device under the floor"
                    .to_string()
            }
        }
    }
}

/// Should the launcher open the current read before it is tapped?
///
/// `reader` is whether a system reader is installed AND claims residency;
/// `parked` is whether anything is resident already; `tried` is the book a
/// reader was last started on and `want` is the current read; `available_kb`
/// is `MemAvailable`, or `None` for a `/proc/meminfo` that could not be read.
///
/// THE ORDER OF THE REFUSALS IS THE CHEAPNESS ORDER, and it is here rather
/// than at the call site because the call site asks this once a second: the
/// two questions that cost nothing come first, and `/proc/meminfo` - a file
/// the kernel composes on every read - is asked last and only when the answer
/// could still be yes.
pub fn pre_open(
    reader: bool,
    parked: bool,
    tried: Option<&std::path::Path>,
    want: Option<&std::path::Path>,
    available_kb: Option<u64>,
) -> PreOpen {
    if !reader {
        return PreOpen::NoReader;
    }
    if parked {
        return PreOpen::AlreadyResident;
    }
    let Some(want) = want else { return PreOpen::NoBook };
    if tried == Some(want) {
        return PreOpen::AlreadyTried;
    }
    match available_kb {
        Some(kb) if kb >= MEMORY_FLOOR_KB => PreOpen::Start,
        Some(kb) => PreOpen::UnderTheFloor(kb),
        None => PreOpen::CannotMeasure,
    }
}

/// Why an app gave the panel back, which is the one word in the panel file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Release {
    /// The reader left the app the ordinary way. The launcher goes back to the
    /// screen they came from.
    Back,
    /// The app is putting the device to sleep and wants the launcher to draw
    /// the face. The launcher brings the app back on the resume.
    Sleep,
    /// A word this build does not know. The panel is STILL taken back - the
    /// file's presence is the release and its contents are only the reason -
    /// and the word is reported so that an app from a later build talking to
    /// an older launcher gets the safe half of what it asked for.
    Unknown(String),
}

impl Release {
    pub fn from_word(word: &str) -> Release {
        match word.trim() {
            "sleep" => Release::Sleep,
            "back" | "" => Release::Back,
            other => {
                say!(
                    "libra2-launcher2: an app gave the panel back saying {other:?}, which is \
                     not a word this build knows. Taking the panel and treating it as back."
                );
                Release::Unknown(other.to_string())
            }
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Release::Back => "back",
            Release::Sleep => "sleep",
            Release::Unknown(w) => w,
        }
    }
}

/// What one look at a running app found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Look<E> {
    /// Nothing yet.
    Waiting,
    /// The app exited. It is not resident any more whatever its manifest says.
    Exited(E),
    /// The app closed the panel and is still alive.
    Parked(Release),
    /// Something the launcher must draw wants the panel now - a sleep the
    /// daemon asked for, or a memory floor that has been crossed. The app is
    /// asked to park.
    Wanted(&'static str),
}

/// How an app run ended.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Front<E> {
    Exited(E),
    Parked(Release),
}

/// Wait while an app has the panel.
///
/// `look` is one pass over the world: has the child gone, has it written its
/// panel file, does anything want the screen. `ask` is sent once, the first
/// time something wants the screen, and is the SIGUSR1 in the contract.
/// `settle` is one poll period and is the caller's, so the tests run the same
/// code without sleeping through it.
///
/// `give_up` is called when an app that was asked to park has not answered
/// within [`PARK_TRIES`] looks. It is the caller's because what to do about it
/// is a policy decision - the launcher terminates the child - and it must
/// return the status the run then ended with, so the outcome is still an
/// honest `Exited` rather than a park that never happened.
pub fn in_front<E>(
    mut look: impl FnMut() -> Look<E>,
    mut ask: impl FnMut(&str),
    mut settle: impl FnMut(),
    mut give_up: impl FnMut(&str) -> E,
) -> Front<E> {
    let mut asked: Option<&'static str> = None;
    let mut waited: u32 = 0;
    loop {
        match look() {
            Look::Exited(e) => return Front::Exited(e),
            Look::Parked(why) => return Front::Parked(why),
            Look::Wanted(why) => {
                if asked.is_none() {
                    asked = Some(why);
                    waited = 0;
                    ask(why);
                }
            }
            Look::Waiting => {}
        }
        if let Some(why) = asked {
            if waited >= PARK_TRIES {
                return Front::Exited(give_up(why));
            }
            waited += 1;
        }
        settle();
    }
}

#[cfg(test)]
mod resident_tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::path::Path;
    use std::rc::Rc;

    /// ROUND 38 ITEM 2: the pre-open happens once, and only when all four of
    /// its conditions hold.
    ///
    /// Every arm is walked, in the order the function refuses in, because an
    /// arm that stopped being reachable would be a pre-open that started a
    /// reader for a reason nobody wrote down.
    #[test]
    fn the_current_read_is_opened_once_and_only_when_everything_allows_it() {
        let book = Path::new("/mnt/onboard/books/regime-change.epub");
        let other = Path::new("/mnt/onboard/books/the-other-one.epub");
        let plenty = Some(MEMORY_FLOOR_KB + 1);

        // The whole point: a reader, nothing parked, a book, nothing tried.
        assert_eq!(pre_open(true, false, None, Some(book), plenty), PreOpen::Start);

        // No reader installed, or one that does not claim residency. It is
        // asked first because it costs nothing and because signalling an app
        // that has never heard of the contract would kill it.
        assert_eq!(pre_open(false, false, None, Some(book), plenty), PreOpen::NoReader);

        // One resident app is the bound.
        assert_eq!(
            pre_open(true, true, None, Some(book), plenty),
            PreOpen::AlreadyResident
        );

        // A device nobody has read anything on.
        assert_eq!(pre_open(true, false, None, None, plenty), PreOpen::NoBook);

        // ONCE PER BOOK. A reader that was started and is not there any more
        // is not started again for the same book, which is what stops a reader
        // that will not stay up from being forked once a second for ever.
        assert_eq!(
            pre_open(true, false, Some(book), Some(book), plenty),
            PreOpen::AlreadyTried
        );
        // But a DIFFERENT current read is a different question, and this is
        // the line that makes "after a book is closed for another" happen.
        assert_eq!(
            pre_open(true, false, Some(other), Some(book), plenty),
            PreOpen::Start
        );

        // The floor, both sides of it, and it is the same floor that takes a
        // parked app DOWN: starting one under it would be starting something
        // the next second removes.
        assert_eq!(
            pre_open(true, false, None, Some(book), Some(MEMORY_FLOOR_KB)),
            PreOpen::Start
        );
        assert_eq!(
            pre_open(true, false, None, Some(book), Some(MEMORY_FLOOR_KB - 1)),
            PreOpen::UnderTheFloor(MEMORY_FLOOR_KB - 1)
        );
        // And a device that cannot be measured is a device under the floor,
        // which is `available_kb`'s own rule.
        assert_eq!(
            pre_open(true, false, None, Some(book), None),
            PreOpen::CannotMeasure
        );

        // Every refusal says something, and none of them says the same thing.
        let said: Vec<String> = [
            PreOpen::Start,
            PreOpen::NoReader,
            PreOpen::AlreadyResident,
            PreOpen::NoBook,
            PreOpen::AlreadyTried,
            PreOpen::UnderTheFloor(1),
            PreOpen::CannotMeasure,
        ]
        .iter()
        .map(|p| p.why())
        .collect();
        for line in &said {
            assert!(!line.is_empty());
            assert_eq!(said.iter().filter(|o| *o == line).count(), 1, "{line}");
        }
    }

    #[test]
    fn the_reserve_covers_measured_startup_and_launcher_recovery() {
        let reader_peak_kb = 88_044;
        let launcher_growth_kb = 48_184 - 25_500;
        let future_sleep_buffer_kb = PANEL_MAPPING.div_ceil(1024);
        let measured = reader_peak_kb + launcher_growth_kb + future_sleep_buffer_kb;
        assert_eq!(measured, 119_023);
        assert!(MEMORY_FLOOR_KB > measured);
        assert!(MEMORY_FLOOR_KB - measured >= 11 * 1024);
    }

    #[test]
    fn memavailable_is_what_the_floor_is_measured_against() {
        let real = "MemTotal:         498152 kB\n\
                    MemFree:           12044 kB\n\
                    MemAvailable:     301188 kB\n\
                    Buffers:            2100 kB\n\
                    Cached:           280000 kB\n";
        assert_eq!(available_kb(real), Ok(301_188));
        // MemFree alone would have said this device was under the floor while
        // 294 MB of it was page cache waiting to be handed back.
        assert!(12_044 < MEMORY_FLOOR_KB);
        assert!(301_188 > MEMORY_FLOOR_KB);
    }

    #[test]
    fn a_kernel_without_memavailable_falls_back_and_one_without_either_is_an_error() {
        let old = "MemTotal:  498152 kB\nMemFree: 12044 kB\nBuffers: 2100 kB\nCached: 8000 kB\n";
        assert_eq!(available_kb(old), Ok(12_044 + 2_100 + 8_000));
        let nothing = "SwapTotal: 0 kB\n";
        assert!(available_kb(nothing).is_err(), "no number is not a number");
    }

    #[test]
    fn the_release_word_is_the_reason_and_an_unknown_one_still_gives_the_panel_back() {
        assert_eq!(Release::from_word("back"), Release::Back);
        assert_eq!(Release::from_word(" sleep \n"), Release::Sleep);
        assert_eq!(Release::from_word(""), Release::Back);
        // The half that matters: a word from a later build is still a release.
        match Release::from_word("hibernate") {
            Release::Unknown(w) => assert_eq!(w, "hibernate"),
            other => panic!("an unknown word must not be read as {other:?}"),
        }
    }

    #[test]
    fn an_app_that_parks_is_left_alive() {
        let looks = RefCell::new(vec![
            Look::<i32>::Waiting,
            Look::Waiting,
            Look::Parked(Release::Back),
        ]);
        let asks = Cell::new(0);
        let out = in_front(
            || looks.borrow_mut().remove(0),
            |_| asks.set(asks.get() + 1),
            || {},
            |_| panic!("nobody was asked to park, so nobody can have failed to"),
        );
        assert_eq!(out, Front::Parked(Release::Back));
        assert_eq!(asks.get(), 0, "an app that parks on its own is never asked to");
    }

    #[test]
    fn an_app_that_exits_is_not_resident_whatever_its_manifest_says() {
        let looks = RefCell::new(vec![Look::Waiting, Look::Exited(7)]);
        let out = in_front(
            || looks.borrow_mut().remove(0),
            |_| {},
            || {},
            |_| panic!("not asked"),
        );
        assert_eq!(out, Front::Exited(7));
    }

    #[test]
    fn the_launcher_asks_once_and_the_app_parks() {
        // The sleep path: something wants the screen, the app is asked, and it
        // answers two looks later. The ask must not be repeated - a second
        // SIGUSR1 arriving while the reader is mid-save is a second park.
        let looks = RefCell::new(vec![
            Look::<i32>::Wanted("a sleep"),
            Look::Wanted("a sleep"),
            Look::Wanted("a sleep"),
            Look::Parked(Release::Sleep),
        ]);
        let asks = Rc::new(RefCell::new(Vec::<String>::new()));
        let a = asks.clone();
        let out = in_front(
            || looks.borrow_mut().remove(0),
            move |why| a.borrow_mut().push(why.to_string()),
            || {},
            |_| panic!("it parked"),
        );
        assert_eq!(out, Front::Parked(Release::Sleep));
        assert_eq!(asks.borrow().len(), 1, "asked once, not once per look");
        assert_eq!(asks.borrow()[0], "a sleep");
    }

    #[test]
    fn an_app_that_will_not_park_is_taken_down_rather_than_waited_on_for_ever() {
        // The failure this bound exists for: a resident app that has stopped
        // answering owns a panel nobody can draw on, and a launcher that waits
        // for it is a device that never draws again.
        let asks = Cell::new(0);
        let gave_up = Cell::new(false);
        let out = in_front(
            || Look::<i32>::Wanted("a sleep"),
            |_| asks.set(asks.get() + 1),
            || {},
            |why| {
                assert_eq!(why, "a sleep");
                gave_up.set(true);
                -9
            },
        );
        assert_eq!(out, Front::Exited(-9));
        assert!(gave_up.get());
        assert_eq!(asks.get(), 1);
    }

    #[test]
    fn the_wait_is_bounded_in_time_and_the_bound_is_ten_seconds() {
        let settles = Cell::new(0u32);
        let _ = in_front(
            || Look::<i32>::Wanted("a sleep"),
            |_| {},
            || settles.set(settles.get() + 1),
            |_| 0,
        );
        assert_eq!(settles.get(), PARK_TRIES);
        assert_eq!(
            PARK_TRIES as u128 * RESIDENT_POLL.as_millis(),
            10_000,
            "the number in the doc comment and the number in the code are one number"
        );
    }
}
