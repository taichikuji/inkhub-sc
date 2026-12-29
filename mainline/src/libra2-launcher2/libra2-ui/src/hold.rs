//! What the reader holds while it has the panel, and how it gives the panel
//! back without exiting.
//!
//! Two things live here and they are the same round's two halves.
//!
//! # The inhibitor hook
//!
//! `docs/apps.md` section 4: "While an app is in front, the app may own the
//! power key and the cover, for exactly as long as it holds the daemon off.
//! The way to do that is the hook file: create `POWER_INHIBIT_NAME` before you
//! start, and remove it on every path out, crash included."
//!
//! Round 3 left this undone and said so at length in
//! `mainline/apps/reader/libra2-reader-launch.sh`: "No sleep hook. This reader
//! does not own sleep this round, so it takes no hook and libra2-powerd goes
//! on doing what it does on the launcher's own pages. The consequence is
//! honest and worth knowing: the sleep splash can land on top of a page."
//! Round 9 takes it, and takes the other half with it, because the hook is not
//! half a thing: `powerd_core.c` holds the BUTTON off as well as the idle
//! clock while the file is there, so an app that takes the hook and does not
//! also own the key is an app inside which the power button does nothing at
//! all. `libra2-reader/src/app.rs` reads the key through
//! `input::Watch::WithPower` and this file is where the ownership is decided.
//!
//! **A file that was already there when this started is NOT ours.** Something
//! else is holding sleep off - an install, `pm inhibit`, a person with a
//! reason - and taking their hold away on the way out would be worse than
//! never taking one. `koreader-launch.sh`'s `hold_sleep_off` says the same
//! thing at the same length, and `libra2-update` says it a third time. The
//! consequence here is bigger than there: with a hook that is not ours, the
//! reader does not act on the power key either, because a device somebody
//! deliberately held awake must not be slept by a book.
//!
//! # The panel handshake
//!
//! `docs/apps.md` section 4a. Two files, one each way, and neither is a
//! message queue: each is a small piece of state whose presence is the whole
//! of what it says, which is the shape every other contract in this project
//! uses (the low-battery file, the orientation file, the sleep card).
//!
//! - `panel` is the APP's. It writes one word into it - the reason - AFTER it
//!   has closed the framebuffer, and then signals the launcher. Its presence
//!   means the panel is free; the signal only means "look now".
//! - `open` is the LAUNCHER's. It is `LIBRA2_OPEN` and `LIBRA2_OPEN_FROM`
//!   refreshed, written before the launcher sends `SIGUSR2`, because a process
//!   cannot rewrite another process's environment and those two variables are
//!   where the contract already keeps this.
//!
//! Both paths are handed over in the environment, so a reader started by hand
//! - `tools/page-turn-probe.sh` with no launcher in front of it - gets working
//! defaults under `LIBRA2_STATE_DIR` and the probe can drive the whole cycle.

use std::path::{Path, PathBuf};
use std::time::Instant;

/// `POWER_INHIBIT_NAME` in `layout.conf`.
pub const INHIBIT_NAME: &str = crate::platform::session::INHIBIT_NAME;

/// `POWER_LAUNCHER_PROCESS` in `layout.conf`: what the launcher's `argv[0]`
/// basename is, and the only process this reader will ever signal.
pub const LAUNCHER_PROCESS: &str = "libra2-launcher2";

/// The default name of the file the app writes when it lets the panel go.
pub const PANEL_FILE: &str = "panel";

/// The default name of the file the launcher writes before it asks for the
/// panel back.
pub const OPEN_FILE: &str = "open";

/// Where `libra2-powerd` and `pm` publish.
///
/// `libra2-launcher/src/power.rs`'s rule, which is `layout.conf`'s: every one of those names
/// is joined to `/run`, or to `/var/run` on a rootfs that has none
/// (DEVIATIONS 28). `LIBRA2_RUN_DIR` overrides it, exactly as it does for the
/// launcher, so a bench can point this at a directory it wrote.
pub fn run_dir() -> PathBuf {
    crate::platform::storage::RuntimePaths::from_env().run
}

/// The daemon's hook file, and whether this process is the one holding it.
pub struct Hook {
    inner: crate::platform::session::Inhibitor,
}

impl Hook {
    /// The hook this reader would take, not yet taken.
    ///
    /// `LIBRA2_POWER_INHIBIT_FILE` overrides the path, which is the same
    /// override `koreader-launch.sh` takes and for the same reason: it is what
    /// lets a test drive this exact code rather than assert about a copy of
    /// it.
    ///
    /// ROUND 97: THE HOOK ALLOWS A TRANSPARENT IDLE. Justin, 23 September
    /// 2026: the device sleeps behind the page in a book, as stock does. The
    /// reader still owns its sleep and the power key while it holds this, and
    /// `libra2-powerd` still stands its timers and the key down for it; what
    /// the mark changes is that the daemon no longer counts this hold against
    /// a suspend behind the screen. The reader takes part in the idle work
    /// lock (`idlework::Work`), and the lock is what says it is quiet.
    pub fn new() -> Hook {
        Hook {
            inner: crate::platform::session::Inhibitor::from_env().allowing_transparent_idle(),
        }
    }

    pub fn path(&self) -> &Path {
        self.inner.path()
    }

    /// A hook at a path of the caller's choosing, for tests.
    pub fn at(path: PathBuf) -> Hook {
        Hook { inner: crate::platform::session::Inhibitor::at(path).allowing_transparent_idle() }
    }

    /// Is this process the one holding sleep off?
    ///
    /// The whole of the power key's ownership hangs off this. False means one
    /// of two things and neither of them is ours: nobody is holding sleep off,
    /// so `libra2-powerd` still owns the key exactly as it does on the
    /// launcher's own pages; or somebody else is, and a device held awake on
    /// purpose must not be slept by a book.
    pub fn ours(&self) -> bool {
        self.inner.ours()
    }

    /// Take the hook, unless somebody else already has it.
    ///
    /// Loud and never fatal, which is `hold_sleep_off`'s rule: refusing to
    /// open a book because a tmpfs would not take a zero-byte file helps
    /// nobody, and what the reader would meet then is the daemon sleeping the
    /// device under them mid-page, said in the log in advance.
    pub fn take(&mut self) {
        if self.inner.ours() {
            return;
        }
        let stale = crate::platform::session::Inhibitor::is_stale(self.inner.path());
        match self.inner.take() {
            Ok(true) => say!(
                "libra2-reader: holding libra2-powerd off for this book; the reader owns \
                 sleep and the power key while it is in front, and the device may still \
                 sleep behind the page when the reader is quiet ({}){}",
                self.inner.path().display(),
                if stale { ", taken over from a holder that is no longer running" } else { "" }
            ),
            Ok(false) => say!(
                "libra2-reader: something else is already holding sleep off, so this leaves \
                 it alone ({} exists). libra2-powerd still owns the power key here.",
                self.inner.path().display()
            ),
            Err(e) => say!(
                "libra2-reader: WARNING: could not create {}: {e}, so libra2-powerd may sleep \
                 the device out from under the reader and the power key stays the daemon's",
                self.inner.path().display()
            ),
        }
    }

    /// Give it back, if it was ever ours.
    pub fn release(&mut self) {
        if !self.inner.ours() {
            return;
        }
        if let Err(e) = self.inner.release() {
            say!(
                "libra2-reader: could not remove {}: {e}. libra2-powerd ignores it once this \
                 process is gone, and the launcher removes it on the way back.",
                self.inner.path().display()
            );
        }
    }
}

impl Drop for Hook {
    /// The last line of defence, and it is not the only one: `run` releases
    /// the hook on every path it knows about, and this catches the paths it
    /// does not - a panic, an early return added later. A `SIGKILL` defeats
    /// both, which is why `S45libra2-power` removes a stale hook at boot.
    fn drop(&mut self) {
        self.release();
    }
}

// --------------------------------------------------------------- the two files

/// Where the app says it has let the panel go.
pub fn panel_file(state: &Path) -> PathBuf {
    crate::platform::session::LifecyclePaths::from_env().panel_file(state)
}

/// Where the launcher says what to open next.
pub fn open_file(state: &Path) -> PathBuf {
    crate::platform::session::LifecyclePaths::from_env().open_file(state)
}

/// Say the panel is free, and why.
///
/// Written whole and renamed into place, for the reason every file in this
/// project is: the launcher is watching for it and must not be able to catch
/// half a word. It is written AFTER the framebuffer has been closed, and that
/// order is the whole contract - the file means the panel is free, not that it
/// is about to be.
pub fn release_panel(path: &Path, reason: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let temp = path.with_extension("new");
    let body = format!("{reason}\n");
    if let Err(e) = std::fs::write(&temp, body.as_bytes()) {
        say!(
            "libra2-reader: cannot write {}: {e}. The launcher will not know the panel is \
             free until this process exits.",
            temp.display()
        );
        return;
    }
    if let Err(e) = std::fs::rename(&temp, path) {
        say!("libra2-reader: cannot put {} in place: {e}", path.display());
        let _ = std::fs::remove_file(&temp);
    }
}

// ---------------------------------------------------------- the way out

/// One thing the way out of a book does (round 37).
///
/// # The rule, and the measurement it comes from
///
/// Build 425, one Back out of a book, from the launcher's own log: the reader
/// wrote the position, rendered a 1006 by 1520 cover with the engine and wrote
/// 1.5 MB of it to a vfat card mounted `flush`, rendered a second cover for
/// Home's plate and wrote that, wrote `face.conf` and the Home record, ended
/// the session - the speed record, the sittings file, a network push and a
/// sidecar edit - saved `reader.conf`, and only THEN dropped the panel and
/// told the launcher. Every one of those is a synchronous write on a class 4
/// card, and all of them were in front of the launcher's first frame with a
/// finger waiting on the glass.
///
/// **The finger owns the glass: anything that is not the next frame happens
/// after the next frame.** So the position goes first, because it is one small
/// file and it is the only thing the launcher's next frame could be wrong
/// about; then the panel; then everything else, while the launcher is already
/// drawing and this reader is parked with all the time in the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    /// The page, into the `.pos`. One small file, and the only one the
    /// launcher's next frame could be wrong about.
    Position,
    /// The panel, handed back: the framebuffer and the input closed, the sleep
    /// hook released, the panel file written and the launcher signalled.
    Panel,
    /// `face.conf`, the Home record, and any picture this book still owes.
    Face,
    /// The powered-off face, pre-rendered for the halt.
    OffFace,
    /// The reading record: this book's, the device's, and the sittings file.
    ///
    /// BEFORE THE PANEL, since round 79. The launcher composes Home's stats
    /// card off `sessions.read` the moment it sees the panel is free, and a
    /// sitting appended four hundred milliseconds after that is a card that
    /// is one sitting behind on every return (bench, 7 September 2026:
    /// "76 pages" for a device that had read 81). The three records are tens
    /// of bytes, and the launcher's first frame is the frame this card is on.
    Session,
    /// `reader.conf`.
    Conf,
    /// The position, pushed to the other device.
    Push,
}

impl Step {
    pub fn as_str(self) -> &'static str {
        match self {
            Step::Position => "position",
            Step::Panel => "panel",
            Step::Face => "face",
            Step::OffFace => "off-face",
            Step::Session => "session",
            Step::Conf => "conf",
            Step::Push => "push",
        }
    }
}

/// What one way out did, in the order it did it.
///
/// The reader appends to one of these as it goes and prints it at the end, so
/// the order is a FACT IN THE LOG rather than a claim in a comment - and
/// [`Order::panel_is_third`] can be walked by a test over a recorded run with
/// no panel, no card and no engine anywhere near it.
#[derive(Clone, Debug, Default)]
pub struct Order(Vec<Step>);

impl Order {
    pub fn new() -> Order {
        Order::default()
    }

    pub fn did(&mut self, step: Step) {
        self.0.push(step);
    }

    pub fn steps(&self) -> &[Step] {
        &self.0
    }

    /// The rule: the position, the sitting, then the panel, then everything
    /// else.
    ///
    /// `Ok` or one sentence saying which step got in front of the panel, or
    /// that the sitting was written behind it, so a way out that has drifted
    /// says so in the log of the device it drifted on rather than in a
    /// comment nobody reads. Round 37 made it "position, panel"; round 79 put
    /// the sitting in front of the panel too, for the reason on
    /// [`Step::Session`].
    pub fn panel_is_third(&self) -> Result<(), String> {
        let Some(at) = self.0.iter().position(|s| *s == Step::Panel) else {
            return Err("the panel was never handed back".to_string());
        };
        for step in &self.0[..at] {
            if !matches!(step, Step::Position | Step::Session) {
                return Err(format!(
                    "{} happened before the panel went back, and the launcher was waiting \
                     for it",
                    step.as_str()
                ));
            }
        }
        if !self.0[..at].contains(&Step::Session) {
            return Err(
                "the sitting was written after the panel went back, so Home's card read \
                 the record without it"
                    .to_string(),
            );
        }
        Ok(())
    }

    /// The order, for the log.
    pub fn line(&self) -> String {
        self.0.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")
    }
}

/// What the launcher wants opened next.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Request {
    pub book: PathBuf,
    /// `library` or `home`, which is the whole of the top bar's Back label.
    pub from: String,
    /// Where in the book to land, from round 21's `open-to=`. Empty is the
    /// page, which is every resume that is not a menu row.
    pub to: String,
    /// True when this resume is the first frame after a DEEP SLEEP, from
    /// round 14k's `wake=deep`.
    ///
    /// The reader cannot work this out for itself: a `SIGUSR2` is the same
    /// signal whether the reader has been parked behind My Library for a
    /// second or behind an unpowered panel for a fortnight, and only the
    /// launcher was awake for the difference. What it changes is one line of
    /// the log and, on a build that asks for it, whether the page is opened
    /// by a white pass (`refresh::WAKE_CLEARS_FIRST`).
    ///
    /// False is the ordinary resume AND every case where the answer could not
    /// be read, which is the safe direction: the page still goes down as one
    /// GC16 full either way.
    pub wake: bool,
    /// ROUND 49: a book, or a document, from `open-kind=`.
    ///
    /// The launcher's own word, carried through as it was written rather than
    /// parsed here, because the one place that turns a word into an answer is
    /// `openkind::Kind::parse` and this module's job is to read the file. An
    /// empty string is a launcher that never wrote the key, which every build
    /// before this round is, and that parses as a book.
    pub kind: String,
}

/// The word `wake=` carries when the resume is a wake from a deep sleep.
///
/// One word rather than a `1`, because `power.log` and `pm` already call this
/// sleep `deep` and a second vocabulary for the same thing is a second thing
/// to get wrong.
pub const WAKE_DEEP: &str = "deep";

/// What the launcher wants opened next: the path, where it came from, and
/// where in the book to land.
///
/// `None` is no file and no request, which is what a resume of the same book
/// looks like and is not a failure. A file that is there and names nothing is
/// the same answer with a line in the log, because a resume that opened
/// nothing at all would be a black screen.
pub fn requested(path: &Path) -> Option<Request> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            say!(
                "libra2-reader: cannot read {}: {e}. Resuming the book that is already open.",
                path.display()
            );
            return None;
        }
    };
    let mut open = String::new();
    let mut from = String::new();
    let mut to = String::new();
    let mut kind = String::new();
    let mut wake = String::new();
    for (k, v) in crate::conf::pairs(&text) {
        match k.as_str() {
            "open" => open = v,
            "open-from" => from = v,
            "open-to" => to = v,
            "open-kind" => kind = v,
            "wake" => wake = v,
            other => say!(
                "libra2-reader: {}: {other}= is not a key this build knows - ignored",
                path.display()
            ),
        }
    }
    if open.trim().is_empty() {
        say!(
            "libra2-reader: {} names no book, so the book that is already open is the one \
             that comes back",
            path.display()
        );
        return None;
    }
    // A word this build does not know is reported and then treated as an
    // ordinary resume, which is `Release::from_word`'s rule and for its
    // reason: a launcher from a later build saying something new must get the
    // safe half of what it asked for rather than a reader that refuses.
    let wake = wake.trim();
    if !wake.is_empty() && wake != WAKE_DEEP {
        say!(
            "libra2-reader: {}: wake={wake} is not a word this build knows, so this resume \
             is being treated as an ordinary one",
            path.display()
        );
    }
    Some(Request {
        book: PathBuf::from(open.trim()),
        from: from.trim().to_string(),
        to: to.trim().to_string(),
        kind: kind.trim().to_string(),
        wake: wake == WAKE_DEEP,
    })
}

/// Tell the launcher to look at the panel file.
///
/// `SIGUSR1`, which is the signal the launcher has answered since round 14f
/// and whose meaning is exactly this: the panel is not where you left it
/// (DEVIATIONS 237). It has three senders already - `pm` on resume,
/// `libra2-weather` on a new forecast and `libra2-orientd` on a turn - and the
/// launcher's answer to all of them is the conservative one, re-read and
/// repaint, which is what this wants too.
///
/// THE PARENT, and not a scan of `/proc`. `libra2-powerd` scans because it is
/// a daemon that never met the launcher; this process was forked by it, so
/// `getppid` is the answer and cannot pick the wrong process. It is checked
/// rather than trusted: started by hand, by `tools/page-turn-probe.sh`, the
/// parent is a shell, and signalling a shell with SIGUSR1 kills it.
///
/// Returns whether anybody was told, so the caller can say so.
pub fn tell_launcher() -> bool {
    let Some(ppid) = launcher_pid() else { return false };
    // SAFETY: kill with a signal number and a pid we just read.
    if unsafe { libc::kill(ppid, libc::SIGUSR1) } != 0 {
        say!(
            "libra2-reader: could not signal the launcher at pid {ppid}: {}",
            std::io::Error::last_os_error()
        );
        return false;
    }
    true
}

/// Is this reader a child of the launcher, and what is its pid?
///
/// THE WHOLE OF WHETHER THIS PROCESS CAN PARK AT ALL hangs off this. Parking
/// is giving the panel to somebody and then blocking until they hand it back;
/// with nobody there to hand it back it is a reader that has closed their book
/// and got a dead screen. So a reader started by hand -
/// `tools/page-turn-probe.sh` with no launcher in front of it, or a shell on
/// the Terminal page - closes the book by EXITING, exactly as every build
/// before round 9 did.
pub fn launcher_pid() -> Option<i32> {
    // SAFETY: getppid cannot fail and takes no arguments.
    let ppid = unsafe { libc::getppid() };
    if ppid <= 1 {
        return None;
    }
    let cmdline = format!("/proc/{ppid}/cmdline");
    let Ok(raw) = std::fs::read(&cmdline) else {
        say!("libra2-reader: cannot read {cmdline}, so this reader is on its own");
        return None;
    };
    // argv[0] is the first NUL-terminated string, and the basename of it is
    // the name: `comm` is sixteen bytes including the terminator and would
    // read `libra2-launcher`, a different program's name (docs/apps.md 7).
    let argv0 = raw.split(|b| *b == 0).next().unwrap_or(&[]);
    let argv0 = String::from_utf8_lossy(argv0);
    let base = argv0.rsplit('/').next().unwrap_or("");
    // The board's own supervisor, by the profile: the Kobo launcher, or the
    // session on a port, which also says so in the environment it hands out.
    let supervisor = crate::platform::supervisor_process();
    let session_parent = supervisor != LAUNCHER_PROCESS
        && base == supervisor
        && std::env::var("INKHUB_REMARKABLE_SESSION").as_deref() == Ok("1");
    if base != LAUNCHER_PROCESS && !session_parent {
        say!(
            "libra2-reader: this reader's parent is {base:?} and not {LAUNCHER_PROCESS}, so \
             it will close the book by exiting rather than parking"
        );
        return None;
    }
    Some(ppid)
}

// --- the power key after a resume (round 14l item 2) ------------------------

/// How long the power key is ignored after the device comes back.
///
/// `resume_settle_ms` in `powerd_core.h`, and deliberately the same number:
/// the daemon and this reader own the same key at different moments, so a
/// second length for the same window would be a second thing to get wrong.
///
/// **WHY THE KEY HAS TO BE IGNORED AT ALL.** The press that ends a sleep is
/// classified on its RELEASE (`libra2-ui/src/input.rs`), and the release lands as soon
/// as userspace runs again. This reader has by then retaken the hook and the
/// key, so that release reads as a fresh short press and this reader parks for
/// a second sleep - which is what build 460 did on the bench, 55 ms after the
/// page came back, and the kernel refused the second `mem` because the first
/// cycle was still on its way up. Stock ignores the key for a moment after a
/// wake and this is that moment.
pub const RESUME_SETTLE_MS: u64 = 1_000;

/// How much the gap between the two clocks has to grow before it is a sleep.
///
/// `PD_FOREIGN_SLEEP_MS` in `powerd_core.h`, and the same number for the same
/// reason as the window above. Half a second sits between two numbers that are
/// nowhere near each other: the two clocks are read one after the other, so a
/// preemption between the reads adds a few milliseconds of jitter, and a
/// suspend and resume on this hardware is seconds.
pub const FOREIGN_SLEEP_MS: u64 = 500;

/// The two clocks, subtracted: how long this device has spent suspended since
/// it booted, in milliseconds.
///
/// `CLOCK_BOOTTIME` counts the time a device spends asleep and
/// `CLOCK_MONOTONIC` does not, so the difference is the total. It is the
/// reading `libra2-powerd` takes on every pass of its own loop and the reading
/// `do_suspend` has measured its own sleeps with since round 14d.
///
/// `None` when either clock cannot be read, which is not a failure worth a
/// line of its own: the caller's window still opens on the launcher's word,
/// and a clock that cannot be read cannot be compared with itself either.
pub fn slept_since_boot_ms() -> Option<u64> {
    // SAFETY: clock_gettime writes one timespec through the pointer it is
    // given, and both are on this stack for the length of the call.
    let read = |id| unsafe {
        let mut ts: libc::timespec = std::mem::zeroed();
        if libc::clock_gettime(id, &mut ts) != 0 {
            return None;
        }
        Some(ts.tv_sec as i64 * 1_000 + ts.tv_nsec as i64 / 1_000_000)
    };
    let boot = read(libc::CLOCK_BOOTTIME)?;
    let mono = read(libc::CLOCK_MONOTONIC)?;
    Some(boot.saturating_sub(mono).max(0) as u64)
}

/// The window in which a power-key event is one press arriving twice.
///
/// **TWO THINGS OPEN IT AND THEY AGREE.**
///
/// - The launcher's word. A resume carrying `wake=deep` in the open file is a
///   wake from a deep sleep, said by the one process that was awake for the
///   difference (round 14k). It is exact and it costs nothing.
/// - The reader's own two clocks, [`slept_since_boot_ms`], which is the rule
///   `libra2-powerd` uses and is here for the case the launcher's word cannot
///   cover: a sleep this reader was never told about, which is `pm suspend`
///   run by hand over ssh with a book in front. The daemon needed this rule
///   because the launcher sleeps the device behind its back; this reader needs
///   it because a person can.
///
/// A sleep this reader already knows about is BASELINED rather than noticed,
/// exactly as `pd_core_baseline_clocks` does it, or the pass after the resume
/// would find the same seconds in the gap and say so a second time.
#[derive(Clone, Copy, Debug, Default)]
pub struct Woke {
    opened: Option<Instant>,
    /// The last gap reading, or `None` before the first one. A first reading
    /// has nothing to be compared with and so decides nothing, which is
    /// `pd_core_notice_clocks`'s own rule.
    gap_ms: Option<u64>,
}

impl Woke {
    pub fn new() -> Woke {
        Woke::default()
    }

    /// The launcher says this resume is a wake from a deep sleep.
    ///
    /// The gap is taken at the same moment and recorded rather than read, so
    /// the sleep that has just ended is not found a second time by the pass
    /// after it.
    pub fn resumed(&mut self, at: Instant, gap_ms: Option<u64>) {
        self.opened = Some(at);
        if gap_ms.is_some() {
            self.gap_ms = gap_ms;
        }
    }

    /// One pass of the loop, before a single byte of input is fed in.
    ///
    /// Returns the milliseconds of sleep this reader was not told about, or 0
    /// when there was none, so the caller can say so once per resume.
    ///
    /// IT NO LONGER OPENS THE WINDOW (23 September 2026). A sleep nobody told
    /// this reader about is, since round 97, a sleep behind the page: powerd's
    /// transparent idle, with the book still on the glass. A power press that
    /// ends one of those is the reader asking for sleep, and stock Nickel
    /// sleeps on it; swallowing it made the bench take two presses to sleep.
    /// Only the launcher's `wake=deep` (`resumed`) opens the window now.
    pub fn clocks(&mut self, gap_ms: u64, _at: Instant) -> u64 {
        let Some(was) = self.gap_ms.replace(gap_ms) else { return 0 };
        let grew = gap_ms.saturating_sub(was);
        if grew < FOREIGN_SLEEP_MS {
            return 0;
        }
        grew
    }

    /// Is a power-key event at `at` one press arriving twice?
    pub fn swallows(&self, at: Instant) -> bool {
        self.left_ms(at) > 0
    }

    /// How much of the window is left, for the one line that says a press was
    /// dropped and why.
    pub fn left_ms(&self, at: Instant) -> u64 {
        let Some(opened) = self.opened else { return 0 };
        let gone = at.saturating_duration_since(opened).as_millis() as u64;
        RESUME_SETTLE_MS.saturating_sub(gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-hold-test-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch");
            Scratch(p)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A hook this process took is this process's to give back, and a hook it
    /// found is not.
    #[test]
    fn a_hook_somebody_else_holds_is_left_exactly_where_it_is() {
        let s = Scratch::new("hook");
        let path = s.0.join("libra2-nosuspend");

        let mut mine = Hook::at(path.clone());
        assert!(!mine.ours(), "nothing is held until it is taken");
        mine.take();
        assert!(mine.ours());
        assert!(path.exists());
        // Taking it twice is not two holds.
        mine.take();
        assert!(mine.ours());
        mine.release();
        assert!(!path.exists());
        assert!(!mine.ours());
        // Releasing a hook that is not ours does nothing at all.
        mine.release();

        // THE CASE THIS EXISTS FOR: the installer is holding it.
        std::fs::write(&path, "").expect("somebody else's hook");
        let mut theirs = Hook::at(path.clone());
        theirs.take();
        assert!(!theirs.ours(), "a file that was already there is not ours");
        drop(theirs);
        assert!(
            path.exists(),
            "dropping a reader that did not take the hook must not take somebody else's away"
        );
    }

    /// The hook goes even when nobody remembered to remove it.
    #[test]
    fn a_hook_that_is_ours_goes_when_the_reader_does() {
        let s = Scratch::new("drop");
        let path = s.0.join("libra2-nosuspend");
        {
            let mut h = Hook::at(path.clone());
            h.take();
            assert!(path.exists());
        }
        assert!(!path.exists(), "Drop is the path nobody wrote down");
    }

    /// A hook left by a reader that was killed names a pid that is gone, and
    /// the next reader takes it over rather than waiting for a reboot.
    #[test]
    fn a_hook_a_dead_reader_left_is_taken_over() {
        let s = Scratch::new("stale");
        let path = s.0.join("libra2-nosuspend");
        std::fs::write(&path, "4194305\n").expect("a dead reader's hook");
        let mut h = Hook::at(path.clone());
        h.take();
        assert!(h.ours(), "a pid no kernel hands out is nobody's hold");
        assert_eq!(
            std::fs::read_to_string(&path).unwrap().trim(),
            format!("{} transparent-idle", std::process::id()),
            "and the file now names this process, and says a transparent idle may go ahead"
        );
    }

    /// ROUND 97: the reader's hook lets libra2-powerd sleep behind the page.
    /// The pid is the first word, which is what the daemon, the launcher's
    /// reaper and the boot's stale-hook sweep all read.
    #[test]
    fn the_readers_hook_allows_a_transparent_idle_and_names_its_pid_first() {
        let s = Scratch::new("transparent");
        let path = s.0.join("libra2-nosuspend");
        let mut h = Hook::at(path.clone());
        h.take();
        assert!(h.ours());
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(text, format!("{} transparent-idle\n", std::process::id()));
        assert!(crate::platform::session::Inhibitor::marked_transparent(&path));
        assert_eq!(
            crate::platform::session::Inhibitor::holder(&path),
            Some(std::process::id())
        );
        h.release();
        assert!(!path.exists());
    }

    /// The word the launcher reads, and the fact that it is written whole.
    #[test]
    fn the_panel_file_is_one_word_and_never_half_of_one() {
        let s = Scratch::new("panel");
        let p = s.0.join("panel");
        release_panel(&p, "back");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "back\n");
        release_panel(&p, "sleep");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "sleep\n");
        assert!(!s.0.join("panel.new").exists(), "nothing is left behind");
    }

    /// ROUND 37: the way out of a book, and the two things that may stand in
    /// front of the panel (the sitting since round 79).
    ///
    /// A fake panel and a fake set of files: `release_panel` is the real
    /// function, so what this walks is the moment the launcher can first see
    /// the panel is free against the moment each file lands.
    #[test]
    fn the_panel_goes_back_before_anything_but_the_position_and_the_sitting() {
        let s = Scratch::new("order");
        let panel = s.0.join("panel");
        let mut landed: Vec<&str> = Vec::new();
        let mut order = Order::new();

        // The way out, in the order libra2-reader/src/app.rs runs it.
        order.did(Step::Position);
        std::fs::write(s.0.join("book.pos"), "/body/p[3].0\n").expect("the position");
        landed.push("position");

        // THE SITTING LANDS BEFORE THE PANEL (round 79), so the card the
        // launcher composes on seeing the panel counts it.
        order.did(Step::Session);
        std::fs::write(s.0.join("sessions.read"), "1 5 7\n").expect("the sitting");
        landed.push("sessions.read");
        assert!(!panel.is_file(), "the sitting is written while the reader still holds the panel");

        order.did(Step::Panel);
        release_panel(&panel, "back");

        // Everything from here happens while the launcher is already drawing.
        for (step, name) in [
            (Step::Face, "face.conf"),
            (Step::OffFace, "face-off.pgm"),
            (Step::Conf, "reader.conf"),
            (Step::Push, "push"),
        ] {
            assert!(
                panel.is_file(),
                "{name} was written while the launcher was still waiting for the panel"
            );
            order.did(step);
            std::fs::write(s.0.join(name), "x").expect(name);
            landed.push(name);
        }

        // TWO FILES LANDED BEFORE THE PANEL: the position and the sitting.
        assert_eq!(&landed[..2], ["position", "sessions.read"]);
        assert_eq!(order.steps()[2], Step::Panel);
        assert_eq!(order.panel_is_third(), Ok(()));
        assert!(order.line().starts_with("position, session, panel, face"), "{}", order.line());

        // AND THE ORDER BUILD 425 SHIPPED IS REFUSED, by name.
        let mut old = Order::new();
        old.did(Step::Position);
        old.did(Step::Face);
        old.did(Step::Session);
        old.did(Step::Conf);
        old.did(Step::Panel);
        let why = old.panel_is_third().expect_err("the old order passed");
        assert!(why.contains("face"), "{why}");

        // AND SO IS ROUND 37'S OWN, which wrote the sitting behind the panel:
        // that is the card one sitting behind, said by name.
        let mut lagging = Order::new();
        lagging.did(Step::Position);
        lagging.did(Step::Panel);
        lagging.did(Step::Face);
        lagging.did(Step::Session);
        let why = lagging.panel_is_third().expect_err("the lagging order passed");
        assert!(why.contains("sitting"), "{why}");

        // A way out that never handed the panel back is not a way out.
        let mut never = Order::new();
        never.did(Step::Position);
        assert!(never.panel_is_third().is_err());
    }

    /// The refreshed LIBRA2_OPEN, and every way it can say nothing.
    #[test]
    fn the_open_file_is_the_two_variables_the_contract_already_has() {
        let s = Scratch::new("open");
        let p = s.0.join("open");
        assert_eq!(requested(&p), None, "no file is no request");

        std::fs::write(&p, "open=/mnt/onboard/books/x.epub\nopen-from=library\n").unwrap();
        let r = requested(&p).expect("a request");
        assert_eq!(r.book, PathBuf::from("/mnt/onboard/books/x.epub"));
        assert_eq!(r.from, "library");
        assert_eq!(r.to, "", "no open-to is the ordinary open");

        // A file with no book in it is not a request either, and says so.
        std::fs::write(&p, "open-from=home\n").unwrap();
        assert_eq!(requested(&p), None);

        // A key from a later build costs its own line in the log and nothing
        // else, which is prefs.rs's rule.
        std::fs::write(&p, "open=/books/y.epub\npage=12\n").unwrap();
        assert_eq!(requested(&p).unwrap().book, PathBuf::from("/books/y.epub"));

        // ROUND 21'S THIRD KEY. The launcher writes it before a SIGUSR2 when
        // the row's menu asked for somewhere other than the page.
        std::fs::write(
            &p,
            "open=/books/y.epub\nopen-from=home\nopen-to=annotations\n",
        )
        .unwrap();
        let r = requested(&p).expect("a request");
        assert_eq!(r.to, "annotations");

        // ROUND 49'S FOURTH KEY: a book, or a document. The word is carried
        // through as the launcher wrote it; what it MEANS is
        // `openkind::Kind::parse`, which is the one place that decides.
        std::fs::write(
            &p,
            "open=/mnt/onboard/libra2-linux/report.txt\nopen-from=home\nopen-kind=document\n",
        )
        .unwrap();
        assert_eq!(requested(&p).expect("a request").kind, "document");
        std::fs::write(&p, "open=/books/y.epub\nopen-kind=book\n").unwrap();
        assert_eq!(requested(&p).expect("a request").kind, "book");
        // And an empty value, which is a launcher from before this round: it
        // is carried through empty rather than guessed at here.
        std::fs::write(&p, "open=/books/y.epub\nopen-kind=\n").unwrap();
        assert_eq!(requested(&p).expect("a request").kind, "");
        std::fs::write(&p, "open=/books/y.epub\n").unwrap();
        assert_eq!(requested(&p).expect("a request").kind, "");
    }

    /// Round 14k item 2: the launcher tells the reader that this resume is
    /// the wake's own frame, because nothing the reader can see says so.
    #[test]
    fn the_open_file_says_when_a_resume_is_a_wake_from_a_deep_sleep() {
        let s = Scratch::new("wake");
        let p = s.0.join("open");

        // The ordinary resume: a tap on a book that is already parked.
        std::fs::write(&p, "open=/books/y.epub\nopen-from=library\n").unwrap();
        assert!(!requested(&p).expect("a request").wake, "no key is no wake");

        // The wake, which is what pm's SIGUSR1 turned into.
        std::fs::write(&p, "open=/books/y.epub\nopen-from=home\nwake=deep\n").unwrap();
        let r = requested(&p).expect("a request");
        assert!(r.wake, "wake=deep is the wake");
        assert_eq!(r.from, "home", "the way back is untouched by it");

        // An empty value is the launcher saying nothing, not saying something
        // it cannot spell.
        std::fs::write(&p, "open=/books/y.epub\nwake=\n").unwrap();
        assert!(!requested(&p).expect("a request").wake);

        // And a word from a later build is a line in the log and an ordinary
        // resume, never a refusal.
        std::fs::write(&p, "open=/books/y.epub\nwake=hibernate\n").unwrap();
        let r = requested(&p).expect("a request");
        assert!(!r.wake, "an unknown wake word is not a wake");
        assert_eq!(r.book, PathBuf::from("/books/y.epub"), "and the book still opens");
    }

    // --- the power key after a resume (round 14l item 2) --------------------

    /// Build 460's own numbers: the page came back and the wake press arrived
    /// 55 ms after it.
    #[test]
    fn the_wake_press_lands_inside_the_window_and_is_not_a_second_sleep() {
        let woke_at = Instant::now();
        let mut w = Woke::new();
        assert!(!w.swallows(woke_at), "with no resume behind it the key is the reader's");

        w.resumed(woke_at, Some(4_000));
        assert!(w.swallows(woke_at + std::time::Duration::from_millis(55)));
        assert_eq!(
            w.left_ms(woke_at + std::time::Duration::from_millis(55)),
            RESUME_SETTLE_MS - 55,
            "the line says how much of the window is left"
        );
    }

    #[test]
    fn a_press_after_the_window_sleeps_the_device_exactly_as_it_always_did() {
        let woke_at = Instant::now();
        let mut w = Woke::new();
        w.resumed(woke_at, None);
        let ms = |n| woke_at + std::time::Duration::from_millis(n);
        assert!(w.swallows(ms(999)), "a second is the window");
        assert!(!w.swallows(ms(RESUME_SETTLE_MS)), "and the edge of it is out");
        assert!(!w.swallows(ms(1_500)), "which is what makes it a window and not a refusal");
        assert_eq!(w.left_ms(ms(1_500)), 0);
    }

    /// The daemon's own rule, in the reader: `pm suspend` run by hand over ssh
    /// with a book in front tells this reader nothing at all.
    #[test]
    fn the_two_clocks_find_a_sleep_nobody_mentioned() {
        let at = Instant::now();
        let mut w = Woke::new();
        // A FIRST READING DECIDES NOTHING. There is nothing to compare it
        // with, which is pd_core_notice_clocks's own rule.
        assert_eq!(w.clocks(4_000, at), 0);
        assert!(!w.swallows(at));

        // A gap that did not grow is not a sleep.
        assert_eq!(w.clocks(4_000, at), 0);
        // Nor is jitter between two reads of two clocks.
        assert_eq!(w.clocks(4_000 + FOREIGN_SLEEP_MS - 1, at), 0);
        assert!(!w.swallows(at), "and neither opens the window");

        // Six seconds of it is.
        let slept = w.clocks(4_000 + FOREIGN_SLEEP_MS - 1 + 6_000, at);
        assert_eq!(slept, 6_000, "the line names the number it measured");
        assert!(!w.swallows(at + std::time::Duration::from_millis(55)),
            "a sleep behind the page leaves the power key to sleep the device, as stock's does");
    }

    #[test]
    fn a_sleep_the_reader_was_told_about_is_not_found_a_second_time() {
        let at = Instant::now();
        let mut w = Woke::new();
        w.clocks(4_000, at);
        // The launcher's word, with the gap taken at the same moment: this is
        // pd_core_baseline_clocks and it is here for its reason.
        w.resumed(at, Some(10_000));
        assert_eq!(w.clocks(10_000, at), 0, "the same seconds are not counted twice");
        // And the window the word opened is still the window.
        assert!(w.swallows(at + std::time::Duration::from_millis(500)));
    }
}
