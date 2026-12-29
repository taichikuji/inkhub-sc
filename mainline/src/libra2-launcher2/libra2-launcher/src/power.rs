//! The launcher's half of libra2-powerd's three contracts: the low-battery
//! notice, the sleep card, and the two idle timers on the Power page.
//!
//! Three contracts and one module, because they are one daemon's.
//! `docs/apps.md` section 7 is the low battery; `docs/power/sleep.md` section 6
//! is the sleep card; `docs/apps.md` section 7c is the two timers. The first
//! two work the same way and it is the way `libra2-ui/src/orient.rs` already works: a
//! file somebody else writes, a signal that says "read it again", and a
//! launcher that reads the file rather than trusting the signal to carry the
//! news. The third runs the other way round - the launcher writes one line of
//! a file the reader also owns, and then tells the daemon to read it.
//!
//! # Two signals, and neither implies the other
//!
//! `SIGUSR1` means "the panel is not where you left it" (DEVIATIONS 237). It
//! has four senders now: `pm` on the way into a sleep and again on the way
//! back up, `/usr/sbin/libra2-weather` when it has written a new forecast, and
//! `/usr/sbin/libra2-orientd` when the device has been turned.
//!
//! `SIGUSR2` means "the low-battery file has changed", and it is
//! `libra2-powerd`'s alone (`powerd.c`, `signal_launcher`). Until this module
//! landed the launcher installed no handler for it at all, so the default
//! disposition applied and a low battery KILLED the launcher; inittab respawned
//! it, which is why the symptom was a launcher that vanished and came back
//! rather than a warning (DEVIATIONS 361, and `sleep.md` section 6's second
//! finding). That is also why the sleep card is asked for with `SIGUSR1` and
//! not with `SIGUSR2`.
//!
//! # Nothing here draws and nothing here signals
//!
//! This module reads files, parses them, and holds the two small state
//! machines the surfaces are drawn from. `main.rs` owns the choreography, for
//! the reason it owns the orientation's: drawing the sleep card is set the
//! screen, render, blit the whole panel and wait, which is the same sequence
//! `show_handover` already runs, and there must be exactly one copy of it.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

// ------------------------------------------------------------------- the dir

/// Where libra2-powerd and `pm` publish. `layout.conf` joins every one of these
/// names to `/run`, or to `/var/run` on a rootfs that has none.
pub const RUN: &str = "/run";

/// The other half of that choice, which the stock rootfs is (DEVIATIONS 28).
/// This launcher only ever runs on our own image, which has `/run`, so this is
/// the branch that should never be taken; it is here so that the one rule is
/// written down once rather than assumed.
pub const RUN_FALLBACK: &str = "/var/run";

/// The directory the three files below live in.
///
/// `LIBRA2_RUN_DIR` overrides it, which is what lets a bench point the
/// launcher at a directory it wrote, exactly as `LIBRA2_ORIENTATION_FILE`
/// does for the orientation. The tests do not go through here: they pass their
/// own directory in, because an environment variable set by one test is set for
/// every other test in the binary.
pub fn run_dir() -> PathBuf {
    let paths=libra2_ui::platform::storage::RuntimePaths::from_env();
    if paths.run_fallback_used {
        say!("libra2-launcher2: power: there is no {RUN} on this system, so {RUN_FALLBACK} is where the low-battery and sleep-card files are looked for");
    }
    paths.run
}

// --------------------------------------------------------- the low battery

/// `POWER_LOW_BATTERY_NAME` in layout.conf.
pub const LOW_BATTERY: &str = "libra2-low-battery";

/// What the low-battery file says, if anything.
///
/// Its PRESENCE is the whole state: the file exists exactly while a warning is
/// outstanding, and it is removed when the charge climbs back above the
/// threshold (docs/apps.md section 7).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Charge {
    /// No file. There is nothing to warn about, which is the ordinary case.
    Clear,
    /// One line, one decimal integer: the percentage.
    At(i32),
    /// A file with something else in it. Said out loud rather than guessed at,
    /// because a number the launcher invented for a warning about a battery is
    /// the worst kind of invented content this UI could carry.
    Unreadable(String),
}

/// Read the file. Called on startup AND on every `SIGUSR2`, per section 7:
/// powerd can reach the threshold before the launcher exists, and can clear it
/// while the launcher is busy inside an app.
///
/// The signal means "re-read the file", not "show a warning". A file that has
/// gone by the time the read happens is a cleared warning and not an error.
pub fn read_charge(dir: &Path) -> Charge {
    let path = dir.join(LOW_BATTERY);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Charge::Clear,
        Err(e) => {
            say!("libra2-launcher2: power: cannot read {}: {e}", path.display());
            return Charge::Unreadable(String::new());
        }
    };
    let line = text.lines().next().unwrap_or("").trim();
    match line.parse::<i32>() {
        Ok(pct) => Charge::At(pct),
        Err(_) => {
            say!(
                "libra2-launcher2: power: {} holds {line:?}, and section 7 says one decimal \
                 integer - so the warning is shown without a percentage rather than with an \
                 invented one",
                path.display()
            );
            Charge::Unreadable(line.to_string())
        }
    }
}

/// The sentence the notice carries.
///
/// It does NOT repeat the number. The card this goes on already draws the
/// charge, the pack's own status word and the estimate, all from one read of
/// the gauge, and a sentence saying "4%" over a row saying "4%" is the
/// redundancy DEVIATIONS 243 took off every other surface in this launcher.
///
/// One plain sentence, en-GB, nothing about thresholds, daemons or files.
pub const LOW: &str = "The battery is low. Charge the device soon.";

/// Whether a warning is outstanding, and whether it has been put in front of
/// the reader yet.
///
/// The state is here rather than in `main.rs` because of the one rule that
/// makes the warning usable: **it must be dismissable**. A warning that cannot
/// be dismissed is a device that cannot be used. powerd writes the file again
/// for each lower percentage point and never twice at the same one, so a notice
/// that is raised once per percentage is raised at most a handful of times on
/// the way down, and dismissing one is safe.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Warning {
    /// The reading the last raise was made at. `None` when nothing is
    /// outstanding, which is also what a cleared file resets it to.
    shown: Option<Charge>,
}

impl Warning {
    pub fn new() -> Warning {
        Warning::default()
    }

    /// Fold a fresh read in. True when the notice should be put up NOW.
    ///
    /// False for the same reading twice: that is either a second signal about
    /// one change or a startup read of a file the reader has already
    /// dismissed, and raising the card over the page they walked to afterwards
    /// would be the launcher taking the device back off them.
    pub fn reread(&mut self, charge: Charge) -> bool {
        if charge == Charge::Clear {
            // The battery came back up. The next fall warns again, which is the
            // whole reason this is cleared rather than left at its last value.
            self.shown = None;
            return false;
        }
        if self.shown.as_ref() == Some(&charge) {
            return false;
        }
        self.shown = Some(charge);
        true
    }

    /// Is a warning outstanding at all? The line is drawn on the battery card
    /// for as long as it is, so a reader who dismissed the card and opens it
    /// again still finds out why it came up.
    pub fn outstanding(&self) -> bool {
        self.shown.is_some()
    }

    /// The line for the card, or nothing.
    pub fn line(&self) -> &'static str {
        if self.outstanding() {
            LOW
        } else {
            ""
        }
    }
}

// ---------------------------------------------------------- the sleep card

/// `POWER_SLEEP_CARD_NAME`. `pm` writes it before it writes `/sys/power/state`
/// and removes it on the way back up. Its presence is the request.
pub const SLEEP_CARD: &str = "libra2-sleep-card";

/// `POWER_SLEEP_CARD_ACK_NAME`. The launcher creates it once the card is on the
/// glass. Its existence is the whole acknowledgement; its contents are not
/// read, and `pm` removes it at the start of every cycle so a stale one can
/// never be read as this cycle's answer.
pub const SLEEP_CARD_ACK: &str = "libra2-sleep-card-drawn";

/// The screen `ui/app.slint` routes a sleeping device at, which since round
/// 14j is an empty sheet of paper.
///
/// It used to be `ui/screens.slint`'s `SleepScreen`, a text card that the
/// launcher drew on the pass after the face and therefore over it. The card is
/// gone; the name is not, and it still does three things. The page it routes
/// has no touch target on it, so a finger on a sleeping glass cannot open a
/// card or launch an app. Both bars are excluded from it, so no chrome of ours
/// is standing on a frame the panel holds unpowered. And `refresh::Tracker`
/// records it as the screen the sleeping frame was drawn at, which is what
/// makes the reader's own page a page CHANGE on the resume and so a GC16 flash
/// rather than a partial over a picture.
pub const SCREEN: &str = "sleep";

/// The one word in the request file: which sleep this is.
///
/// It does not change what is drawn - the card is the card - and it is carried
/// because the log of a sleep that went wrong should say which kind it was.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Reason {
    /// `echo mem > /sys/power/state`, which is the real one.
    Deep,
    /// `standby`, which is what the probe's unattended leg uses.
    Standby,
    /// A word this does not know. The card is STILL DRAWN: the request's
    /// presence is the request, and a launcher that refused an unfamiliar word
    /// would leave the splash on the glass over a reason it merely did not
    /// recognise. Said out loud, and carried so the log can name it.
    Unknown,
}

impl Reason {
    pub fn from_word(word: &str) -> Reason {
        match word {
            "deep" => Reason::Deep,
            "standby" => Reason::Standby,
            _ => Reason::Unknown,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Deep => "deep",
            Reason::Standby => "standby",
            Reason::Unknown => "an unfamiliar reason",
        }
    }
}

/// Is a sleep card being asked for? Read on the pass a `SIGUSR1` wakes, BEFORE
/// the repaint decision, per section 6 item 1.
///
/// A request file that cannot be read is still a request. `pm` has already
/// removed the ack and is counting down to a write to `/sys/power/state`, so
/// the choice here is between the card and the splash, and an unreadable line
/// is not a reason to take the splash.
pub fn requested(dir: &Path) -> Option<Reason> {
    let path = dir.join(SLEEP_CARD);
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let word = text.lines().next().unwrap_or("").trim().to_string();
            let reason = Reason::from_word(&word);
            if reason == Reason::Unknown {
                say!(
                    "libra2-launcher2: sleep: {} says {word:?}, which is neither deep nor \
                     standby - the card is drawn anyway, because its presence is the request",
                    path.display()
                );
            }
            Some(reason)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            // The file is THERE and unreadable, which is not the same as absent.
            say!(
                "libra2-launcher2: sleep: cannot read {}: {e} - the card is drawn anyway",
                path.display()
            );
            Some(Reason::Unknown)
        }
    }
}

/// The acknowledgement, and section 6 item 4 is the whole of it: it is created
/// AFTER the wait, because what it means is "the card is on the glass" rather
/// than "the card has been asked for".
///
/// Loud on failure, and never fatal. `pm` waits `POWER_SLEEP_CARD_WAIT_MS` and
/// then draws the splash, so a failure here costs the card and nothing else -
/// but it must not cost it silently, because the splash is also what a
/// launcher that is not running produces and the two look identical in the
/// power log otherwise.
pub fn acknowledge(dir: &Path) -> bool {
    let path = dir.join(SLEEP_CARD_ACK);
    match std::fs::write(&path, b"") {
        Ok(()) => true,
        Err(e) => {
            say!(
                "libra2-launcher2: sleep: the card is drawn but {} could not be created: {e} \
                 - pm will wait out its timeout and draw the splash over it",
                path.display()
            );
            false
        }
    }
}

/// What a resume has to put back.
///
/// Two fields, and the second one is round 14l's: a sleep that never happened
/// takes the same route back as one that did, and the frame at the end of that
/// route is not the same frame.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Back {
    /// The screen the reader was on when the sleep began.
    pub screen: String,
    /// Whether the sleeping face ever went up.
    ///
    /// True is the ordinary sleep: the glass is carrying a picture this
    /// launcher composed, every pixel of it has to be replaced, and the page
    /// that replaces it is the wake's frame - which is the word `wake=deep`
    /// carries to a parked reader (round 14k) and what makes that page a
    /// `Resume` rather than an ordinary screen change.
    ///
    /// False is `pm` ending without ever asking for the face
    /// (docs/power/sleep.md 17.5, the `none`/`no` row). Nothing slept and
    /// nothing was drawn, so the glass still holds whatever the parked app
    /// left on it; the panel still has to go back to that app, because only
    /// this launcher can hand it over, but calling that page a wake's frame
    /// would be a lie in the log and a white pass on a build that asks for
    /// one.
    pub face_was_up: bool,
}

/// The launcher's side of one sleep cycle.
///
/// It carries the whole of what a resume has to put back: the screen the
/// reader was on when the sleep began, and whether the face ever went up.
/// `pm` sends one more `SIGUSR1` on the way back up and the launcher owes the
/// glass the page they left, not the card.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Cycle {
    came_from: Option<String>,
    face_was_up: bool,
    /// Round 14o part B: the face went up before `pm` asked for it, so the
    /// request is answered with the acknowledgement alone.
    drawn_ahead: bool,
}

impl Cycle {
    pub fn new() -> Cycle {
        Cycle::default()
    }

    /// The card is going up over `screen`. Returns the screen to route to.
    ///
    /// The reader's screen is remembered ONLY the first time. A second request
    /// with no resume between them - a cycle that did not sleep, or a signal
    /// the launcher answered twice - would otherwise record `sleep` as the
    /// place to go back to, and the reader would wake to the sleeping face
    /// with no way off it but a tap.
    pub fn asked(&mut self, screen: &str) -> &'static str {
        if self.came_from.is_none() {
            self.came_from = Some(screen.to_string());
        }
        // Set on every request and not only the first, because it is about the
        // glass rather than about the screen underneath: a second request is a
        // second face, and the face is up either way.
        self.face_was_up = true;
        SCREEN
    }

    /// The face is on the glass and `pm` has NOT asked for it yet (round 14o
    /// part B).
    ///
    /// Called AFTER [`Cycle::asked`] and only when a frame really went down,
    /// which is why it is two calls rather than one: a park whose face could
    /// not be composed leaves the cycle in exactly the state a failed request
    /// leaves it in, and the request that follows takes the long way round and
    /// acknowledges nothing.
    ///
    /// **WHY THERE IS A SECOND DOOR INTO THE SAME STATE.** A sleep that comes
    /// from a book is one this launcher started itself: the reader parks, the
    /// launcher runs `pm suspend`, and `pm` then does its own work before it
    /// writes the request file. Waiting for that request is waiting for
    /// nothing - the panel is already back, the picture is already composed,
    /// and the launcher knows the sleep is coming because it is the process
    /// that started it. So the face goes down at the park and this records it.
    ///
    /// Every state this leaves behind is [`Cycle::asked`]'s: the screen to
    /// come back to, and a face that is up. What it adds is one flag, taken by
    /// [`Cycle::take_drawn_ahead`] when the request finally arrives, so that
    /// the request is answered with the acknowledgement and nothing else.
    ///
    /// **THE ACKNOWLEDGEMENT IS NOT WRITTEN HERE AND MUST NOT BE.** `pm`
    /// removes the ack at the start of every cycle and writes the request
    /// after it, so a file created before the request would be deleted by the
    /// very cycle it was meant to answer, and `pm` would wait out
    /// `POWER_SLEEP_CARD_WAIT_MS` and draw its splash over a face that was
    /// already on the glass.
    pub fn drew_ahead(&mut self) {
        self.drawn_ahead = true;
    }

    /// Was the face on the glass drawn before this request arrived?
    ///
    /// Taken rather than read: a SECOND request in the same cycle is `pm`
    /// asking again, and what it is owed is a fresh face and a fresh ack
    /// rather than an ack for a picture nobody has checked.
    pub fn take_drawn_ahead(&mut self) -> bool {
        std::mem::take(&mut self.drawn_ahead)
    }

    /// The sleep this launcher started never happened (round 14l,
    /// docs/power/sleep.md 17.5).
    ///
    /// `pm suspend` ended without ever asking for the face, so nothing was
    /// drawn, nothing slept, and `pm` sent no signal at all - which is right,
    /// because a bare `SIGUSR1` there would be Home replacing a book for no
    /// reason. What is left is a launcher holding a panel that a parked reader
    /// is waiting for, and only this process can hand it back.
    ///
    /// So the route back is the resume's, exactly: one way home rather than
    /// two, with the parked app given the panel by the same hand-over and the
    /// same signal. What differs is the frame at the end of it, which is
    /// [`Back::face_was_up`].
    ///
    /// The screen is remembered on [`Cycle::asked`]'s rule and for its reason.
    /// Reaching here with the face already up would be a `pm` that asked and
    /// then ended without a resume, and the face's own screen is still the one
    /// to go back to.
    pub fn never_happened(&mut self, screen: &str) {
        if self.came_from.is_none() {
            self.came_from = Some(screen.to_string());
        }
    }

    /// Is the card up?
    ///
    /// The face rather than the record: a sleep that never happened has a
    /// screen to put back and nothing on the glass, and a loop that stopped
    /// painting for it would be a launcher that never painted again.
    pub fn showing(&self) -> bool {
        self.came_from.is_some() && self.face_was_up
    }

    /// The device is awake again. What to put back, or nothing when no sleep
    /// of ours is outstanding - which is the ordinary `SIGUSR1`, from the
    /// weather or the orientation daemon, and must not move the reader
    /// anywhere.
    pub fn resumed(&mut self) -> Option<Back> {
        let screen = self.came_from.take()?;
        // The cycle is over, so the flag goes with it. A face drawn ahead of a
        // request that never came is still a face that has been resumed away
        // from, and the next sleep asks its own question.
        self.drawn_ahead = false;
        Some(Back { screen, face_was_up: std::mem::take(&mut self.face_was_up) })
    }
}

/// The stretch between a park that said "sleep" and the face going up
/// (round 14l item 1).
///
/// **THE BUG THIS EXISTS FOR.** The reader parks for a sleep, the launcher
/// starts `pm suspend` itself, and the reader's own park signal - `SIGUSR1`,
/// "the panel is not where you left it" - is still in flight. The launcher
/// answered it with its ordinary whole-panel repaint, because `pm` had not
/// written the request file yet, so Home went down with a GC16 flash and the
/// face landed on top of it three seconds later. From the bench, build 460:
///
/// ```text
/// [ 2573.794] Reader parked for a sleep, so /usr/sbin/pm suspend was started
/// [ 2573.938] SIGUSR1: repainting the whole panel
/// [ 2577.170] sleep: one frame for a deep sleep: the face is on the glass
/// ```
///
/// Round 14j's rule is that a sleep draws ONE frame and it is the face. That
/// rule was written against a sleep asked for from a launcher screen, where
/// the first thing the launcher hears about the sleep is `pm`'s own request.
/// A sleep that came from a book is heard about a beat earlier, at the park,
/// and this is that beat: from the moment `pm suspend` is started until the
/// moment it asks for the face, the only frame this launcher may draw is the
/// face, so it draws nothing.
///
/// **AND IT IS BOUNDED BY `pm` ITSELF RATHER THAN BY A CLOCK.** A hold that
/// outlived a `pm` which never asked would be a launcher that never painted
/// again, so the caller watches the child it started: while `pm` runs the hold
/// stands, and the pass that reaps it ends the hold. No timer, and nothing to
/// choose a number for. `Instant` would have been the wrong tool in any case -
/// it is `CLOCK_MONOTONIC`, which does not run while the device is suspended.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Coming {
    holding: bool,
}

impl Coming {
    pub fn new() -> Coming {
        Coming::default()
    }

    /// A park said "sleep" and `pm suspend` has been started.
    pub fn started(&mut self) {
        self.holding = true;
    }

    /// Is the face the only frame this launcher may draw?
    pub fn holding(&self) -> bool {
        self.holding
    }

    /// The hold is over, either because the face has been asked for or because
    /// `pm` ended without ever asking. True when there was a hold to end, so
    /// the caller says so once and not on every pass.
    pub fn over(&mut self) -> bool {
        std::mem::replace(&mut self.holding, false)
    }
}

/// Put the UI where a sleeping device's is, which since round 14j is nowhere
/// at all.
///
/// IT PUBLISHES NOTHING AND THAT IS THE ROUND. It used to set the title and
/// the author of a text card; the card is deleted, the picture on the glass is
/// `face::sleeping`'s, and what is left here is a page with nothing on it and
/// the four things that must not be standing over it.
///
/// HERE rather than in main.rs, for the reason `wifi::publish` and
/// `usb::publish` are here: the preview harness and the hit test call this
/// same function, so what the owner is shown is composed by the code the
/// device runs.
pub fn publish(ui: &crate::MainWindow) {
    // Nothing may be left standing, for the reason handover::publish clears
    // the same four - and one of this page's own. A quick-settings card, a
    // delete confirmation or either sheet captured a listing that will be a
    // fortnight old by the time the device is picked up, and the resume puts
    // the reader back on the screen they left: a sheet is the one thing on it
    // that should not survive the sleep.
    ui.set_open_card("".into());
    ui.set_confirm_name("".into());
    ui.set_rename_open(false);
    ui.set_place_open(false);
    ui.set_screen(SCREEN.into());
}

// ------------------------------------------------------- the two idle timers

/// `POWER_CONF_NAME` in layout.conf, under `LOG_SUBDIR` on the FAT partition.
///
/// It sits BESIDE the launcher's own directory rather than inside it, and that
/// is the whole shape of section 7c: `power.conf` is the daemon's file and the
/// reader's, openable from any computer over the cable, and the launcher is
/// only the third thing that touches it. `libra2-ui/src/prefs.rs` owns `home.conf`, which
/// is the launcher's own and lives one level down in `launcher/`.
pub const CONF: &str = "power.conf";

/// The one word the file takes for a timer that is off, and the one spelling of
/// it: `powerd_core.c`'s `PD_NEVER_WORD`. `0` still means the same thing and
/// still parses, because that is what the file has meant since round 2b, but
/// the word is what this launcher writes.
pub const NEVER_WORD: &str = "never";

/// The largest number of minutes libra2-powerd will take for either timer
/// (`PD_TIMER_KEY`). It is here so that the row can read a file back the same
/// way the daemon does: a value the daemon refuses is a value the daemon keeps
/// its default over, and a row showing it would be a row disagreeing with the
/// device.
pub const MAX_MINUTES: u32 = 100_000;

/// The daemon, and the one place its path is written down.
pub const POWERD: &str = "/usr/sbin/libra2-powerd";

/// The power manager's own front door.
///
/// `pm suspend` is the whole sleep cycle in one command: it writes the
/// sleep-card request this launcher answers, waits `POWER_SLEEP_CARD_WAIT_MS`
/// for the acknowledgement, and then writes `/sys/power/state`
/// (docs/power/sleep.md section 6). The launcher runs it in exactly one place
/// - a resident app that has parked for a sleep, reader round 9 - and answers
/// its own request on the next pass of the loop.
///
/// It IGNORES the inhibitor hook, and that is the documented rule rather than
/// a hole: "pm suspend still ignores it, because running pm by hand is as
/// explicit as it gets" (`powerd_core.c`). By the time this is run the reader
/// has released its hook in any case; what the exemption buys is a sleep that
/// still happens when somebody else is holding one.
pub const PM: &str = "/usr/sbin/pm";

// --------------------------------------------------- one sleep at a time

/// The file `pm` holds for the whole of a sleep.
///
/// `POWER_PM_LOCK_NAME` in `layout.conf`, joined to [`run_dir`] exactly as the
/// low-battery file and the sleep card are. Round 14q put it there and gave it
/// two readers: `pm` itself, which takes it with `O_EXCL` before it draws
/// anything, and `libra2-powerd`, which drops a power-key press while somebody
/// else holds it. This launcher is the third, and the reason is round 14q's
/// own item 3.
pub const PM_LOCK: &str = "libra2-pm.lock";

/// Where a live process leaves its mark.
///
/// A constant rather than a literal because the tests point it at a fixture
/// tree, which is how `tests/46-powerd-core.sh` holds the daemon's half of
/// this same question without a process anywhere.
pub const PROC: &str = "/proc";

/// Who holds the lock, if anybody.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PmLock {
    /// Nobody is sleeping the device. No file, a file that will not read, or a
    /// first field that is not a pid: `pm`'s own rule, which is that
    /// everything that is not a live pid answers the same way.
    Free,
    /// A `pm` that was killed mid-cycle left this behind. It is not a holder
    /// and the next `pm` takes it over, which is `pm`'s own behaviour; this
    /// launcher only has to know that it does not stop a sleep.
    Stale { pid: i32, line: String },
    /// A live `pm` is running a sleep right now.
    Held { pid: i32, line: String },
}

/// The lock file's one line: `PID DEPTH STAMP`.
///
/// The process holding it, the sleep it is running, and the monotonic instant
/// it started, which is the number every other line in `power.log` subtracts
/// against. `pm`'s `take_lock` writes it and this parses it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PmLockLine {
    pub pid: i32,
    pub depth: String,
    pub stamp: String,
}

/// One line of the lock file, or nothing at all.
///
/// THE FIRST FIELD MUST BE A PID AND NOTHING ELSE, which is `pd_pm_lock_pid`'s
/// rule in `powerd_core.c` said in Rust: digits, then whitespace or the end of
/// the line. A first field that is not a pid is a file somebody else wrote,
/// and guessing at it would be a launcher deciding not to sleep the device for
/// a reason nobody can name.
pub fn parse_pm_lock(text: &str) -> Option<PmLockLine> {
    let line = text.lines().next()?.trim_end_matches(['\r', '\n']);
    let mut fields = line.split_whitespace();
    let pid = fields.next()?;
    if pid.is_empty() || !pid.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let pid: i32 = pid.parse().ok()?;
    if pid <= 0 {
        return None;
    }
    Some(PmLockLine {
        pid,
        depth: fields.next().unwrap_or_default().to_string(),
        stamp: fields.next().unwrap_or_default().to_string(),
    })
}

/// Read the lock, and ask `/proc` whether the pid in it is still there.
///
/// LIVE IS "`/proc/PID` EXISTS", which is the question `pm`'s own `take_lock`,
/// `S45libra2-power`'s `pid_alive` and the daemon's `pd_pm_lock_holder` all
/// already ask. It costs no fork and no signal. A system with no `/proc` reads
/// every lock as free, which is the safe direction of the two: two sleeps
/// rather than none, and it is the behaviour every build before round 14q had.
///
/// `proc_dir` is a parameter for the tests' sake, which is the daemon's own
/// arrangement: `tests/46` holds every shape of this file without a process
/// anywhere by pointing the reader at a fixture tree.
pub fn pm_lock(dir: &Path, proc_dir: &Path) -> PmLock {
    let path = dir.join(PM_LOCK);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return PmLock::Free,
        Err(e) => {
            say!(
                "libra2-launcher2: power: cannot read {}: {e}. Nobody is taken to be sleeping \
                 the device, which is what {} does with the same file.",
                path.display(),
                PM
            );
            return PmLock::Free;
        }
    };
    let Some(held) = parse_pm_lock(&text) else {
        return PmLock::Free;
    };
    let line = text.lines().next().unwrap_or_default().trim().to_string();
    if proc_dir.join(held.pid.to_string()).is_dir() {
        PmLock::Held { pid: held.pid, line }
    } else {
        PmLock::Stale { pid: held.pid, line }
    }
}

/// The daemon the launcher will actually run. Overridable in the field without
/// a rebuild, in the tradition of LIBRA2_WIFI, LIBRA2_BT and LIBRA2_USB.
pub fn powerd() -> String {
    std::env::var("LIBRA2_POWERD").unwrap_or_else(|_| POWERD.to_string())
}

/// One timer's setting: a number of minutes, or off.
///
/// `After(0)` is not a state. The file may say `0` and it means the same thing
/// as the word, so [`Timer::from_minutes`] folds it into `Never` at the door
/// and nothing downstream has to know there were ever two spellings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Timer {
    Never,
    After(u32),
}

impl Timer {
    pub fn from_minutes(minutes: u32) -> Timer {
        if minutes == 0 {
            Timer::Never
        } else {
            Timer::After(minutes)
        }
    }

    /// The word on the glass: the row's value and the option in the list.
    ///
    /// ONE MAPPING FOR BOTH ROWS, which is why an hour reads as "1 hour" on the
    /// sleep row as well as the power-off one. Two mappings would be two ways
    /// to write the same number, and [`Timer::from_word`] has to take back
    /// exactly what this hands out.
    pub fn word(self) -> String {
        let minutes = match self {
            Timer::Never => return "Never".to_string(),
            Timer::After(m) => m,
        };
        if minutes % 60 == 0 {
            let hours = minutes / 60;
            return if hours == 1 {
                "1 hour".to_string()
            } else {
                format!("{hours} hours")
            };
        }
        if minutes == 1 {
            "1 minute".to_string()
        } else {
            format!("{minutes} minutes")
        }
    }

    /// The word, back. The other half of the round trip: the chooser hands the
    /// picked option back as its own word, so the list the reader saw and the
    /// value the file gets are the same fact travelling in two directions
    /// rather than two tables that can drift.
    ///
    /// `None` for anything this did not write, which is a fault in the pair
    /// rather than a state a reader can reach, and the caller says so out loud.
    pub fn from_word(word: &str) -> Option<Timer> {
        let word = word.trim();
        if word == "Never" {
            return Some(Timer::Never);
        }
        let (count, unit) = word.split_once(' ')?;
        let count: u32 = count.parse().ok()?;
        match unit {
            "minute" | "minutes" => Some(Timer::from_minutes(count)),
            "hour" | "hours" => Some(Timer::from_minutes(count.checked_mul(60)?)),
            _ => None,
        }
    }

    /// What goes in the file. The word for off, the bare number otherwise,
    /// which is exactly what `libra2-powerd --dump-config` prints back.
    pub fn conf_value(self) -> String {
        match self {
            Timer::Never => NEVER_WORD.to_string(),
            Timer::After(m) => m.to_string(),
        }
    }
}

/// Which of the two rows, and everything that differs between them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    Sleep,
    PowerOff,
}

/// The sleep row's list.
///
/// OURS, and the tree says so. Stock's Energy saving page is named on the
/// Settings root in the reference photographs and the page itself was never
/// shot, so `kobostockui/jpg/INDEX.md` has no row for it and nothing in this
/// repository records what stock offers here (DEVIATIONS 371 makes the same
/// statement about the two defaults). Five steps and the word: ten minutes is
/// the default and sits in the middle, five is for a reader who wants the
/// device down quickly, and an hour is the longest that is still a sleep timer
/// rather than a way of turning one off.
const SLEEP_OPTIONS: &[Timer] = &[
    Timer::After(5),
    Timer::After(10),
    Timer::After(15),
    Timer::After(30),
    Timer::After(60),
    Timer::Never,
];

/// The power-off row's list, ours for the same reason and starting later: this
/// timer counts the time the device spends asleep as well (section 7c), so
/// anything under a quarter of an hour would switch the device off while the
/// reader was making tea.
const POWER_OFF_OPTIONS: &[Timer] = &[
    Timer::After(15),
    Timer::After(30),
    Timer::After(60),
    Timer::After(120),
    Timer::Never,
];

impl Row {
    /// The key in power.conf. Section 7c's table, and `powerd_core.c`'s.
    pub fn key(self) -> &'static str {
        match self {
            Row::Sleep => "idle_minutes",
            Row::PowerOff => "power_off_minutes",
        }
    }

    /// What the device does with no line in the file, which is what the row
    /// then shows. A MISSING LINE IS A DEFAULT AND NOT A BLANK ROW.
    ///
    /// `POWER_SLEEP_AFTER_MINUTES` and `POWER_POWEROFF_AFTER_MINUTES` in
    /// layout.conf, and the test at the bottom of this file holds the two
    /// copies together the way `tests/46` holds layout.conf and the daemon's
    /// own `pd_config_defaults()` together.
    pub fn default_minutes(self) -> u32 {
        match self {
            Row::Sleep => 10,
            Row::PowerOff => 60,
        }
    }

    pub fn options(self) -> &'static [Timer] {
        match self {
            Row::Sleep => SLEEP_OPTIONS,
            Row::PowerOff => POWER_OFF_OPTIONS,
        }
    }

    /// The name this row goes by in the log. Not a label: the two labels are
    /// on the glass in `ui/screens.slint` and belong there.
    pub fn as_str(self) -> &'static str {
        match self {
            Row::Sleep => "sleep after",
            Row::PowerOff => "power off after",
        }
    }
}

// ------------------------------------------------------------ the power key
//
// THE KEY HAS TWO GESTURES AND POWER.CONF DECIDES NEITHER OF THEM, which is
// the whole reason the two rows on the Power page are words rather than
// settings.
//
// A press shorter than the PMIC's mid threshold arrives as `KEY_POWER` and
// libra2-powerd suspends on it. A press past that threshold arrives as
// `KEY_POWER2` and `S46libra2-powerkey` switches the device off. The threshold
// between them is the chip's, it is not settable from userspace and it has not
// been measured (DEVIATIONS 382, docs/power/sleep.md 4.1 and 13). Round 16d
// read `long_press_ms` for the hold row's label and took it out again when
// round 14g landed beside it: that key still guards the daemon against a
// `KEY_POWER` held past it, which on this hardware cannot happen, and it
// decides nothing a reader can see.
//
// So neither row is drawn from the file, and the page says no number.

/// What a short press does. One word, and not a setting.
///
/// It read "Ignored" from round 9e until round 16d, which was true when it was
/// typed - nothing slept then - and stopped being true on build 284, when the
/// daemon started suspending on the button (DEVIATIONS 376). A row nobody
/// changed carried the old device's behaviour for ten builds.
///
/// NOTHING TURNS IT OFF, either: `pd_decide` lets a deliberate sleep past every
/// inhibitor except the nosuspend hook file, which is a tool holding the device
/// open for the length of an install rather than a setting anybody keeps. The
/// test at the bottom of this file reads the daemon's own key table to hold
/// that true, so a yes/no key about the button appearing there fails this
/// launcher's tests rather than quietly making a row on the glass a lie.
pub const SHORT_PRESS: &str = "Sleep";

/// What holding it does, which is `S46libra2-powerkey`'s and not this
/// launcher's or the daemon's.
pub const LONG_PRESS: &str = "Power off";

/// Split one line into its content and whatever ends it.
///
/// The terminator is carried rather than dropped so a file written on a
/// computer keeps its CRLFs: every line this rewriter does not own goes back
/// byte for byte, and the one it does own keeps the ending its neighbours have.
fn split_eol(piece: &str) -> (&str, &str) {
    if let Some(body) = piece.strip_suffix("\r\n") {
        return (body, "\r\n");
    }
    if let Some(body) = piece.strip_suffix('\n') {
        return (body, "\n");
    }
    if let Some(body) = piece.strip_suffix('\r') {
        return (body, "\r");
    }
    (piece, "")
}

/// One line of power.conf, read the way libra2-powerd reads it.
///
/// `powerd_core.c`'s `pd_config_load`, step for step: trailing whitespace off,
/// leading whitespace off, an empty line or one starting `#` is nothing, the
/// key is everything before the first `=` trimmed, the value is everything
/// after it trimmed. There are NO inline comments in this format - the daemon
/// takes the whole of the rest of the line as the value - so nothing here goes
/// looking for one, and the writer below never creates one.
fn key_and_value(line: &str) -> Option<(&str, &str)> {
    let line = line.trim_end();
    let line = line.trim_start();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let (key, value) = line.split_once('=')?;
    let key = key.trim();
    if key.is_empty() {
        return None;
    }
    Some((key, value.trim()))
}

/// What the file says for one key, or `None` when it says nothing usable.
///
/// `None` covers two cases on purpose, because the device cannot tell them
/// apart either: no line at all, and a line the daemon refuses. Both leave the
/// daemon on its default, so both leave the row showing the default, and the
/// difference between them is a sentence in the log rather than a difference on
/// the glass.
///
/// The LAST line wins, which is what a parser that assigns as it reads does,
/// and a line the daemon would refuse does not unseat an earlier one it
/// accepted - `pd_config_load` breaks without assigning. The two parsers agree
/// about a file that contradicts itself as well as about one that does not.
pub fn read_timer(text: &str, key: &str) -> Option<Timer> {
    let mut found = None;
    for line in text.lines() {
        let Some((k, value)) = key_and_value(line) else { continue };
        if k != key {
            continue;
        }
        if value == NEVER_WORD {
            found = Some(Timer::Never);
            continue;
        }
        match value.parse::<i64>() {
            Ok(v) if (0..=i64::from(MAX_MINUTES)).contains(&v) => {
                found = Some(Timer::from_minutes(v as u32));
            }
            _ => say!(
                "libra2-launcher2: power.conf: {key} = {value:?} is neither a whole number \
                 of minutes up to {MAX_MINUTES} nor the word {NEVER_WORD}, so the device \
                 keeps its own setting and the row shows that"
            ),
        }
    }
    found
}

/// Rewrite the one line the row owns, and keep every other byte of the file.
///
/// SECTION 7C'S FIRST STEP, and the reason it is written this way rather than
/// as a render of a struct: the file belongs to the reader as much as to the
/// launcher. Their comments, their other settings, their line endings and the
/// order they put things in all survive a tap on a chooser. `libra2-ui/src/prefs.rs`
/// renders `home.conf` whole because that file is the launcher's own; this one
/// is not.
///
/// A COMMENTED LINE IS NOT THE KEY. `#idle_minutes = 10` is the example file's
/// own documentation and stays exactly where it is, so a device set for the
/// first time gains a line at the end rather than losing a paragraph.
///
/// Every line that sets the key is rewritten, not just the effective one. A
/// file with the key twice already contradicts itself, and leaving the loser
/// behind is how a reader later reads the wrong one and believes it.
pub fn rewrite(text: &str, key: &str, timer: Timer) -> String {
    let value = timer.conf_value();
    let mut out = String::with_capacity(text.len() + value.len() + key.len() + 4);
    let mut written = false;

    for piece in text.split_inclusive('\n') {
        let (body, eol) = split_eol(piece);
        let is_ours = key_and_value(body).map(|(k, _)| k == key).unwrap_or(false);
        if !is_ours {
            out.push_str(piece);
            continue;
        }
        // Everything up to and including the `=` is the reader's spacing and it
        // is kept: `idle_minutes=10` stays tight and `idle_minutes = 10` stays
        // spaced. What follows the `=` is this row's, so the old value and any
        // whitespace trailing it go.
        let eq = body.find('=').expect("key_and_value found one");
        out.push_str(&body[..=eq]);
        let after = &body[eq + 1..];
        let gap = after.len() - after.trim_start().len();
        out.push_str(&after[..gap]);
        out.push_str(&value);
        out.push_str(eol);
        written = true;
    }

    if written {
        return out;
    }

    // Not in the file, so it goes at the end - which is section 7c's own
    // instruction. The ending is the one the rest of the file uses, because a
    // lone LF appended to a file a Windows editor wrote is the sort of thing
    // that makes the next diff unreadable.
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(key);
    out.push_str(" = ");
    out.push_str(&value);
    out.push_str(eol);
    out
}

/// What the two rows show.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Timers {
    pub sleep: Timer,
    pub power_off: Timer,
    /// What the daemon said when it was told, or nothing. Cleared by the next
    /// choice, so a sentence never outlives the change it was about.
    pub notice: String,
}

impl Default for Timers {
    fn default() -> Timers {
        Timers {
            sleep: Timer::from_minutes(Row::Sleep.default_minutes()),
            power_off: Timer::from_minutes(Row::PowerOff.default_minutes()),
            notice: String::new(),
        }
    }
}

impl Timers {
    /// Both rows, out of the text of power.conf.
    pub fn parse(text: &str) -> Timers {
        Timers {
            sleep: read_timer(text, Row::Sleep.key())
                .unwrap_or_else(|| Timer::from_minutes(Row::Sleep.default_minutes())),
            power_off: read_timer(text, Row::PowerOff.key())
                .unwrap_or_else(|| Timer::from_minutes(Row::PowerOff.default_minutes())),
            notice: String::new(),
        }
    }

    pub fn get(&self, row: Row) -> Timer {
        match row {
            Row::Sleep => self.sleep,
            Row::PowerOff => self.power_off,
        }
    }

    pub fn set(&mut self, row: Row, timer: Timer) {
        match row {
            Row::Sleep => self.sleep = timer,
            Row::PowerOff => self.power_off = timer,
        }
    }

    /// Where the reader's value sits in the row's list, or below zero when it
    /// sits nowhere.
    ///
    /// NOWHERE IS A REAL ANSWER. Somebody who put `idle_minutes = 7` in the
    /// file from a computer gets a row reading "7 minutes" and a list with no
    /// tick in it, which is the truth: the device will sleep after seven
    /// minutes, and none of the five things on offer is what it is doing.
    pub fn current(&self, row: Row) -> i32 {
        let want = self.get(row);
        row.options()
            .iter()
            .position(|o| *o == want)
            .map(|i| i as i32)
            .unwrap_or(-1)
    }
}

/// Read power.conf, or say why not.
///
/// A missing file is not a fault: it is a device nobody has changed a setting
/// on, and section 7c says what that means - both rows show the layout defaults
/// because that is what the device will do. A file that is THERE and unreadable
/// is different and is said out loud, and the rows still show the defaults
/// because there is nothing else honest to show.
pub fn read_conf(path: &Path) -> Timers {
    match std::fs::read_to_string(path) {
        Ok(text) => Timers::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Timers::default(),
        Err(e) => {
            say!(
                "libra2-launcher2: power: cannot read {}: {e} - the two rows show what \
                 the device does with no settings file at all",
                path.display()
            );
            Timers::default()
        }
    }
}

/// Tell the daemon to read the file again. Section 7c's second step and the
/// whole of it: `reload` is a SIGHUP, and a restart of `S45libra2-power` would
/// drop the idle clock and the resume settle window with it.
///
/// STDIN IS NEVER INHERITED, for `bt::spawn`'s reason: a launcher started from
/// a shell would hand a child the shell's terminal, and nothing here reads a
/// line.
pub fn spawn_reload(powerd: &str) -> std::io::Result<Child> {
    Command::new(powerd)
        .arg("reload")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        .spawn()
}

/// Collect an exited reload. Returns whether it worked and what it said.
pub fn collect(child: Child) -> (bool, String) {
    match child.wait_with_output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        Err(e) => {
            say!("libra2-launcher2: power: cannot collect the reload: {e}");
            (false, String::new())
        }
    }
}

/// Is this word the timestamp `libra2-powerd` puts in front of every line it
/// says? `2026-09-02T20:14:03`, which is `timestamp()` in `powerd.c`.
fn is_timestamp(word: &str) -> bool {
    word.len() == 19
        && word.as_bytes()[10] == b'T'
        && word
            .char_indices()
            .all(|(i, c)| match i {
                4 | 7 => c == '-',
                10 => c == 'T',
                13 | 16 => c == ':',
                _ => c.is_ascii_digit(),
            })
}

/// The daemon's own sentence, ready to put in front of the reader.
///
/// `bt::reason`'s edits and one more, because this program's line carries the
/// time it was said: the timestamp comes off, the `powerd: ` prefix comes off,
/// only the first line is kept because the rest is detail for the log, and it
/// gets a capital and a stop so it reads as a sentence on a page of sentences.
///
/// IT IS NOT A FAILED SETTING and the words must not suggest one. Section 7c is
/// explicit: `S45libra2-power` is still a stub on this image, so a reload has
/// nobody to ask, and the value has still been written and will be read the
/// moment a daemon starts. The daemon's own sentence says exactly that and no
/// more, which is why it goes in front of the reader unedited.
pub fn reason(stderr: &str) -> String {
    let first = stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let first = match first.split_once(' ') {
        Some((word, rest)) if is_timestamp(word) => rest.trim(),
        _ => first,
    };
    let first = first.strip_prefix("powerd: ").unwrap_or(first).trim();
    if first.is_empty() {
        // Said out loud rather than papered over, and it says what is true
        // either way: the file has the new value in it.
        return "The setting is saved. The device could not be told about it just now."
            .to_string();
    }
    let mut out = String::with_capacity(first.len() + 1);
    let mut chars = first.chars();
    if let Some(c) = chars.next() {
        out.extend(c.to_uppercase());
        out.push_str(chars.as_str());
    }
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// The two rows, into the UI's own properties.
///
/// HERE rather than in main.rs, for `wifi::publish`'s reason: the preview
/// harness and the hit test call this same function, so what the owner is shown
/// is composed by the code the device runs.
///
/// THE LISTS COME FROM RUST, which is the rule My Library's Filter and Sort
/// already follow (DEVIATIONS 332): the .slint cannot offer an option the
/// device does not have, and the word the chooser hands back is a word
/// [`Timer::from_word`] takes.
pub fn publish_timers(ui: &crate::MainWindow, t: &Timers) {
    let words = |row: Row| {
        let rows: Vec<slint::SharedString> =
            row.options().iter().map(|o| o.word().into()).collect();
        slint::ModelRc::new(slint::VecModel::from(rows))
    };
    ui.set_sleep_after(t.sleep.word().into());
    ui.set_power_off_after(t.power_off.word().into());
    ui.set_sleep_options(words(Row::Sleep));
    ui.set_power_off_options(words(Row::PowerOff));
    ui.set_sleep_current(t.current(Row::Sleep));
    ui.set_power_off_current(t.current(Row::PowerOff));
    ui.set_power_notice(t.notice.as_str().into());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of our own to be powerd and pm in. Named after the test, so
    /// the whole file can run on threads of one process without two tests
    /// writing one file.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Scratch {
            let p = std::env::temp_dir()
                .join(format!("libra2-launcher2-power-{}-{tag}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch dir");
            Scratch(p)
        }
        fn path(&self) -> &Path {
            &self.0
        }
        /// What powerd's writer does: a line and a newline.
        fn write(&self, name: &str, body: &str) {
            std::fs::write(self.0.join(name), body).expect("write");
        }
        fn remove(&self, name: &str) {
            let _ = std::fs::remove_file(self.0.join(name));
        }
        fn exists(&self, name: &str) -> bool {
            self.0.join(name).exists()
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    // --- one sleep at a time (round 14q item 3) -------------------------------

    /// A fixture `/proc`: one directory per pid that is meant to be alive.
    fn proc_with(scratch: &Scratch, alive: &[i32]) -> PathBuf {
        let proc = scratch.path().join("proc");
        std::fs::create_dir_all(&proc).expect("fixture proc");
        for pid in alive {
            std::fs::create_dir_all(proc.join(pid.to_string())).expect("fixture pid");
        }
        proc
    }

    #[test]
    fn the_lock_line_is_a_pid_a_depth_and_a_stamp() {
        let l = parse_pm_lock("1181 0 54251.560\n").expect("pm writes exactly this");
        assert_eq!(l.pid, 1181);
        assert_eq!(l.depth, "0");
        assert_eq!(l.stamp, "54251.560");
        // A pid on its own is still a pid: the fields after it are what pm
        // writes for the log and nothing here depends on them.
        let l = parse_pm_lock("42").expect("a bare pid");
        assert_eq!((l.pid, l.depth.as_str(), l.stamp.as_str()), (42, "", ""));
    }

    #[test]
    fn a_first_field_that_is_not_a_pid_is_nobody() {
        // pd_pm_lock_pid's own rule, in Rust: everything that is not a pid
        // answers the same way, and the answer is that nobody is sleeping the
        // device.
        for text in ["", "\n", "   \n", "pm 0 1.0\n", "-1 0 1.0\n", "0 0 1.0\n", "12x 0 1\n"] {
            assert_eq!(parse_pm_lock(text), None, "{text:?}");
        }
    }

    #[test]
    fn no_lock_file_at_all_is_free() {
        let s = Scratch::new("pm-lock-free");
        let proc = proc_with(&s, &[]);
        assert_eq!(pm_lock(s.path(), &proc), PmLock::Free);
    }

    #[test]
    fn a_lock_whose_pid_is_running_is_held() {
        let s = Scratch::new("pm-lock-held");
        let proc = proc_with(&s, &[1181]);
        s.write(PM_LOCK, "1181 0 54251.560\n");
        assert_eq!(
            pm_lock(s.path(), &proc),
            PmLock::Held { pid: 1181, line: "1181 0 54251.560".to_string() }
        );
    }

    #[test]
    fn a_lock_whose_pid_is_gone_is_stale_and_stops_nothing() {
        // /run is a tmpfs and a lock cannot survive a reboot, but a pm killed
        // mid-cycle leaves one, and a device that would not sleep again until
        // somebody deleted a file by hand would be a worse fault than the race
        // the lock closes.
        let s = Scratch::new("pm-lock-stale");
        let proc = proc_with(&s, &[7]);
        s.write(PM_LOCK, "1181 0 54251.560\n");
        assert_eq!(
            pm_lock(s.path(), &proc),
            PmLock::Stale { pid: 1181, line: "1181 0 54251.560".to_string() }
        );
    }

    #[test]
    fn a_lock_that_says_something_else_is_free() {
        let s = Scratch::new("pm-lock-junk");
        let proc = proc_with(&s, &[1181]);
        s.write(PM_LOCK, "something a person typed\n");
        assert_eq!(pm_lock(s.path(), &proc), PmLock::Free);
    }

    #[test]
    fn a_system_with_no_proc_reads_every_lock_as_free() {
        // The safe direction of the two: two sleeps rather than none, which is
        // what every build before round 14q did.
        let s = Scratch::new("pm-lock-no-proc");
        s.write(PM_LOCK, "1181 0 54251.560\n");
        assert!(matches!(
            pm_lock(s.path(), &s.path().join("no-such-proc")),
            PmLock::Stale { pid: 1181, .. }
        ));
    }

    #[test]
    fn the_lock_is_named_where_layout_conf_names_it() {
        // POWER_PM_LOCK_NAME, joined to the run directory exactly as the
        // low-battery file and the sleep card are. tests/89g compares this
        // constant with layout.conf's own line.
        assert_eq!(PM_LOCK, "libra2-pm.lock");
        assert_eq!(
            Path::new("/run").join(PM_LOCK).display().to_string(),
            "/run/libra2-pm.lock"
        );
    }

    // --- the low battery ------------------------------------------------------

    #[test]
    fn no_file_is_no_warning_rather_than_a_fault() {
        let s = Scratch::new("clear");
        assert_eq!(read_charge(s.path()), Charge::Clear);
    }

    #[test]
    fn the_file_is_one_decimal_integer_and_a_newline() {
        let s = Scratch::new("read");
        // Exactly what powerd writes: docs/apps.md section 7.
        s.write(LOW_BATTERY, "4\n");
        assert_eq!(read_charge(s.path()), Charge::At(4));
    }

    #[test]
    fn anything_else_in_it_is_said_rather_than_guessed_at() {
        let s = Scratch::new("junk");
        s.write(LOW_BATTERY, "very low\n");
        assert_eq!(read_charge(s.path()), Charge::Unreadable("very low".into()));
        // And the warning still goes up: the file's presence is the state, so a
        // percentage that cannot be read is a warning without a number, not a
        // battery nobody is told about.
        let mut w = Warning::new();
        assert!(w.reread(read_charge(s.path())));
        assert_eq!(w.line(), LOW);
    }

    #[test]
    fn the_warning_is_raised_once_per_reading_so_it_can_be_dismissed() {
        let s = Scratch::new("dismiss");
        let mut w = Warning::new();
        s.write(LOW_BATTERY, "10\n");
        assert!(w.reread(read_charge(s.path())), "the first signal raises it");
        // The reader dismisses the card. powerd does not re-raise at the same
        // percentage, and a second signal about the same reading must not put
        // the card back over whatever they walked to.
        assert!(!w.reread(read_charge(s.path())), "the same reading again does not");
        // A percentage point lower IS news.
        s.write(LOW_BATTERY, "9\n");
        assert!(w.reread(read_charge(s.path())));
    }

    #[test]
    fn a_battery_that_came_back_up_clears_it_and_the_next_fall_warns_again() {
        let s = Scratch::new("recovered");
        let mut w = Warning::new();
        s.write(LOW_BATTERY, "8\n");
        assert!(w.reread(read_charge(s.path())));
        assert!(w.outstanding());
        s.remove(LOW_BATTERY);
        assert!(!w.reread(read_charge(s.path())), "a removal shows nothing");
        assert!(!w.outstanding(), "and nothing is outstanding");
        assert_eq!(w.line(), "");
        // Plugged in, unplugged, low again: the same 8 warns a second time,
        // because the state in between was cleared rather than remembered.
        s.write(LOW_BATTERY, "8\n");
        assert!(w.reread(read_charge(s.path())));
    }

    #[test]
    fn the_sentence_says_nothing_the_card_under_it_already_says() {
        // The card draws the percentage, the pack's status word and the
        // estimate. The line is the reason the card came up, in one plain
        // en-GB sentence, and it carries no number of its own.
        assert!(!LOW.contains('%'), "{LOW}");
        assert!(!LOW.contains('-'), "no dashes in reader copy: {LOW}");
        for word in ["threshold", "powerd", "SIGUSR", "/run", "percent"] {
            assert!(!LOW.contains(word), "{word} is engineering, not a sentence: {LOW}");
        }
        assert!(LOW.ends_with('.'));
    }

    // --- the sleep card -------------------------------------------------------

    #[test]
    fn no_request_file_is_not_a_sleep() {
        let s = Scratch::new("awake");
        assert_eq!(requested(s.path()), None);
    }

    #[test]
    fn the_request_carries_the_reason_as_one_word() {
        let s = Scratch::new("reason");
        // pm writes `printf '%s\n' "${reason}"`.
        s.write(SLEEP_CARD, "deep\n");
        assert_eq!(requested(s.path()), Some(Reason::Deep));
        s.write(SLEEP_CARD, "standby\n");
        assert_eq!(requested(s.path()), Some(Reason::Standby));
    }

    #[test]
    fn a_reason_we_do_not_know_still_draws_the_card() {
        let s = Scratch::new("odd-reason");
        s.write(SLEEP_CARD, "hibernate\n");
        // The alternative is the splash, on a device that is about to hold one
        // frame for a fortnight, over a word we merely did not recognise.
        assert_eq!(requested(s.path()), Some(Reason::Unknown));
    }

    #[test]
    fn the_whole_cycle_in_order_request_card_ack_resume() {
        let s = Scratch::new("cycle");
        let mut c = Cycle::new();
        assert!(!c.showing());

        // 1. pm removes any stale ack, writes the reason, signals.
        s.remove(SLEEP_CARD_ACK);
        s.write(SLEEP_CARD, "deep\n");
        let reason = requested(s.path()).expect("the request is there");
        assert_eq!(reason, Reason::Deep);

        // 2. The launcher routes to the card and remembers where the reader was.
        assert_eq!(c.asked("home"), SCREEN);
        assert!(c.showing());

        // 4. The ack goes down after the wait. main.rs owns the wait; what is
        // held here is that the ack is the launcher's and the request is not.
        assert!(acknowledge(s.path()));
        assert!(s.exists(SLEEP_CARD_ACK), "pm polls for exactly this file");
        assert!(
            s.exists(SLEEP_CARD),
            "the request is pm's and the launcher leaves it alone (section 6 item 5)"
        );

        // 5. pm removes both on the way back up and sends one more SIGUSR1.
        s.remove(SLEEP_CARD);
        s.remove(SLEEP_CARD_ACK);
        assert_eq!(requested(s.path()), None, "that signal is a resume, not a request");
        let back = c.resumed().expect("a screen to put back");
        assert_eq!(back.screen, "home");
        assert!(back.face_was_up, "the face was on the glass, so the page after it is a wake's");
        assert!(!c.showing());
        assert_eq!(c.resumed(), None, "one resume puts the reader back once");
    }

    #[test]
    fn a_second_request_before_a_resume_does_not_send_the_reader_to_the_card() {
        let mut c = Cycle::new();
        c.asked("library");
        // The signal answered twice, or a cycle that never slept. Either way
        // the screen to go back to is still the reader's.
        c.asked(SCREEN);
        assert_eq!(c.resumed().expect("a screen").screen, "library");
    }

    #[test]
    fn an_ordinary_sigusr1_moves_nobody() {
        // The weather fetcher and libra2-orientd send SIGUSR1 too. With no card
        // up there is nothing to put back, and a resume that set a screen
        // anyway would move the reader off the page they were reading.
        let mut c = Cycle::new();
        assert_eq!(c.resumed(), None);
        assert!(!c.showing());
    }

    /// Round 14l, docs/power/sleep.md 17.5's `none`/`no` row: pm ended without
    /// ever asking for the face, so nothing was drawn and nothing slept.
    #[test]
    fn a_sleep_that_never_happened_takes_the_resume_route_and_is_not_a_wake() {
        let mut c = Cycle::new();
        c.never_happened("home");
        // NOTHING IS ON THE GLASS THAT THIS LAUNCHER PUT THERE, so the loop
        // goes on painting. A `showing` that answered the record rather than
        // the face would be a launcher that never drew again.
        assert!(!c.showing(), "no face went up, so nothing is holding the loop's paint");
        let back = c.resumed().expect("a parked reader is still waiting for the panel");
        assert_eq!(back.screen, "home", "the screen the sleep came from, once");
        assert!(!back.face_was_up, "nothing was drawn, so the page that follows is not a wake's");
        assert_eq!(c.resumed(), None, "one route back and not two");
    }

    /// The other order, which is the failed write rather than the refused
    /// start: the face DID go up, pm then could not write /sys/power/state,
    /// and the way up sends one signal (17.5's `card` row).
    #[test]
    fn a_face_that_went_up_before_a_failed_write_still_wakes_into_the_book() {
        let mut c = Cycle::new();
        c.asked("library");
        assert!(c.showing());
        // pm ends after that, and the launcher has already recorded the face.
        c.never_happened(SCREEN);
        let back = c.resumed().expect("a screen to put back");
        assert_eq!(back.screen, "library", "the face's own screen, not the face's page");
        assert!(back.face_was_up, "the glass is carrying our picture, so the page over it is a wake's");
    }

    /// Round 14l item 1: the hold between the park and the face.
    #[test]
    fn a_sleep_that_is_coming_holds_every_frame_until_the_face_or_until_pm_ends() {
        let mut coming = Coming::new();
        assert!(!coming.holding(), "an ordinary pass draws whatever it likes");
        assert!(!coming.over(), "and there is nothing to say about it");

        // The park said "sleep" and pm suspend was started. Build 460's
        // repaint of Home happened in the 144 ms after this line.
        coming.started();
        assert!(coming.holding());

        // The face is asked for: the hold ends, once.
        assert!(coming.over(), "the hold is worth one line");
        assert!(!coming.holding());
        assert!(!coming.over(), "and not one line a pass for ever after");
    }

    /// Round 14o part B: the park draws the face, and the request that follows
    /// costs the acknowledgement and nothing else.
    #[test]
    fn a_face_drawn_at_the_park_answers_pms_request_with_the_ack_alone() {
        let mut c = Cycle::new();
        // The reader parked for a sleep, this launcher started pm itself, and
        // the picture went down before pm had written a request file.
        c.asked("library");
        c.drew_ahead();
        assert!(c.showing(), "the face is on the glass, so nothing else may paint");

        // pm's request arrives. It is answered once, and the answer is the ack.
        assert!(c.take_drawn_ahead(), "the picture it is asking for is already up");
        // AND ONLY ONCE. A SECOND request in the same cycle is pm asking
        // again, which is a cycle that did not sleep: it is owed a fresh face
        // and a fresh ack rather than an ack for a picture nobody rechecked.
        assert!(!c.take_drawn_ahead(), "the second request draws again");

        // The resume is untouched: the same screen and the same wake.
        let back = c.resumed().expect("a screen to put back");
        assert_eq!(back.screen, "library");
        assert!(back.face_was_up, "our picture was on the glass, so the page over it is a wake's");
    }

    /// And the flag does not survive a cycle. A face drawn ahead of a request
    /// that never came is still a face that has been resumed away from.
    #[test]
    fn a_resume_clears_the_face_that_was_drawn_ahead() {
        let mut c = Cycle::new();
        c.asked("home");
        c.drew_ahead();
        assert!(c.resumed().is_some());
        assert!(
            !c.take_drawn_ahead(),
            "the next sleep asks its own question rather than inheriting this one's answer"
        );
    }

    /// A park whose face could not be composed leaves the cycle exactly where a
    /// failed request leaves it: a screen to go back to, and no promise that
    /// anything is on the glass to acknowledge.
    #[test]
    fn a_park_that_drew_nothing_promises_nothing() {
        let mut c = Cycle::new();
        c.asked("home");
        // `drew_ahead` is deliberately NOT called: main.rs calls it only when
        // a frame really went down.
        assert!(!c.take_drawn_ahead(), "the request takes the long way round");
    }

    #[test]
    fn a_pm_that_ended_without_asking_ends_the_hold_too() {
        // The bound is pm's own life rather than a clock: CLOCK_MONOTONIC does
        // not run while the device is suspended, so a timer would be the wrong
        // tool even if a number could be chosen for it.
        let mut coming = Coming::new();
        coming.started();
        assert!(coming.over(), "pm was reaped while the hold was still on");
        assert!(!coming.holding(), "so the launcher paints again");
    }


    // --- the two idle timers --------------------------------------------------

    /// A power.conf as a reader would have it, with their comments, their
    /// spacing and settings this page has no row for. Every writer test below
    /// is measured against this file coming back unchanged apart from one line.
    const READERS: &str = include_str!("../fixtures/power.conf");

    /// The example file this tree actually ships, read from the tree rather
    /// than copied here. Two files claiming to document one format is how the
    /// documentation comes to be wrong (clock.rs's RTC test, and the layout
    /// test below).
    fn shipped_example() -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(
            "../../../../br2-external/board/kobo/libra2/rootfs-overlay/usr/share/libra2-linux/\
             power.conf.example",
        );
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    #[test]
    fn a_missing_line_is_a_default_and_not_a_blank_row() {
        // docs/apps.md section 7c, in as many words. The fixture carries
        // idle_minutes commented out, which is the example's own state.
        let t = Timers::parse(READERS);
        assert_eq!(t.sleep, Timer::After(10));
        assert_eq!(t.sleep.word(), "10 minutes");
        assert_eq!(t.power_off, Timer::After(120));
        assert_eq!(t.power_off.word(), "2 hours");
    }

    #[test]
    fn the_shipped_example_is_every_default_because_every_line_in_it_is_a_comment() {
        let t = Timers::parse(&shipped_example());
        assert_eq!(t, Timers::default());
        assert_eq!(t.sleep.word(), "10 minutes");
        assert_eq!(t.power_off.word(), "1 hour");
    }

    #[test]
    fn no_file_at_all_is_the_same_as_no_line() {
        let s = Scratch::new("no-conf");
        assert_eq!(read_conf(&s.path().join(CONF)), Timers::default());
    }

    #[test]
    fn never_is_a_value_and_so_is_the_zero_it_replaced() {
        // Both spellings, because power.conf has meant 0 since round 2b and
        // the daemon still takes it (powerd_core.c, allow_never).
        assert_eq!(read_timer("idle_minutes = never\n", "idle_minutes"), Some(Timer::Never));
        assert_eq!(read_timer("idle_minutes = 0\n", "idle_minutes"), Some(Timer::Never));
        assert_eq!(Timer::from_minutes(0), Timer::Never);
        // And the word is the one that goes back, not the zero.
        assert_eq!(Timer::Never.conf_value(), "never");
    }

    #[test]
    fn the_word_and_the_value_are_one_mapping_travelling_both_ways() {
        // Every option on both rows, out to the glass and back. This is the
        // pair the chooser depends on: the .slint hands back the word it drew,
        // and nothing else may be needed to turn it into a setting.
        for row in [Row::Sleep, Row::PowerOff] {
            for option in row.options() {
                let word = option.word();
                assert_eq!(
                    Timer::from_word(&word),
                    Some(*option),
                    "{} does not come back from {word:?}",
                    row.as_str()
                );
            }
        }
        assert_eq!(Timer::from_word("Never"), Some(Timer::Never));
        assert_eq!(Timer::from_word("1 minute"), Some(Timer::After(1)));
        assert_eq!(Timer::from_word("45 minutes"), Some(Timer::After(45)));
        assert_eq!(Timer::from_word("1 hour"), Some(Timer::After(60)));
        assert_eq!(Timer::from_word("2 hours"), Some(Timer::After(120)));
        // A word this never wrote is refused rather than guessed at.
        assert_eq!(Timer::from_word("soon"), None);
        assert_eq!(Timer::from_word("10 fortnights"), None);
        assert_eq!(Timer::from_word(""), None);
    }

    #[test]
    fn an_hour_reads_as_an_hour_on_both_rows() {
        // ONE mapping and not one per row, so nothing has to know which row a
        // number came off. docs/apps.md section 7c writes the same words:
        // "Power off after 1 hour".
        assert_eq!(Timer::After(60).word(), "1 hour");
        assert_eq!(Timer::After(120).word(), "2 hours");
        assert_eq!(Timer::After(5).word(), "5 minutes");
        assert_eq!(Timer::After(90).word(), "90 minutes");
        assert_eq!(Timer::Never.word(), "Never");
    }

    #[test]
    fn the_lists_are_the_ones_the_round_settled_on() {
        // Ours, and the item says why: stock's Energy saving page is named on
        // the Settings root in the reference photographs and was never shot,
        // so there is nothing to copy and nothing is pretending otherwise.
        let words = |row: Row| -> Vec<String> {
            row.options().iter().map(|o| o.word()).collect()
        };
        assert_eq!(
            words(Row::Sleep),
            ["5 minutes", "10 minutes", "15 minutes", "30 minutes", "1 hour", "Never"]
        );
        assert_eq!(
            words(Row::PowerOff),
            ["15 minutes", "30 minutes", "1 hour", "2 hours", "Never"]
        );
        // Every row's own default is on its own list, or the page opens on a
        // value with no tick against it on a device nobody has touched.
        for row in [Row::Sleep, Row::PowerOff] {
            let default = Timer::from_minutes(row.default_minutes());
            assert!(
                row.options().contains(&default),
                "{}'s default is not one of its options",
                row.as_str()
            );
        }
    }

    #[test]
    fn a_value_the_daemon_refuses_leaves_the_row_on_the_default() {
        // The row must agree with the device. powerd keeps its default for a
        // value it cannot read or one outside 0..100000, so the row shows the
        // default rather than the number somebody typed.
        for bad in ["banana", "-5", "100001", "", "10 minutes"] {
            let text = format!("idle_minutes = {bad}\n");
            assert_eq!(read_timer(&text, "idle_minutes"), None, "{bad:?}");
        }
        // And the edges it does take.
        assert_eq!(read_timer("idle_minutes = 100000\n", "idle_minutes"), Some(Timer::After(100000)));
    }

    #[test]
    fn the_last_line_wins_and_a_refused_one_does_not_unseat_a_good_one() {
        // pd_config_load assigns as it reads and BREAKS without assigning on a
        // value it refuses. Two parsers, one answer, including for a file that
        // contradicts itself.
        let text = "idle_minutes = 5\nidle_minutes = 30\n";
        assert_eq!(read_timer(text, "idle_minutes"), Some(Timer::After(30)));
        let text = "idle_minutes = 5\nidle_minutes = banana\n";
        assert_eq!(read_timer(text, "idle_minutes"), Some(Timer::After(5)));
    }

    #[test]
    fn a_commented_line_is_not_the_key_and_neither_is_a_key_that_merely_starts_the_same() {
        assert_eq!(read_timer("#idle_minutes = 5\n", "idle_minutes"), None);
        assert_eq!(read_timer("   # idle_minutes = 5\n", "idle_minutes"), None);
        assert_eq!(read_timer("idle_minutes_extra = 5\n", "idle_minutes"), None);
        // The daemon trims both sides of both halves, so this does read.
        assert_eq!(read_timer("  idle_minutes   =   5  \n", "idle_minutes"), Some(Timer::After(5)));
    }

    #[test]
    fn rewriting_one_line_keeps_every_other_byte_of_the_readers_file() {
        // THE WHOLE OF SECTION 7C'S FIRST STEP. Line by line, because "the
        // file is close enough" is exactly the claim that loses somebody's
        // comments.
        let after = rewrite(READERS, "power_off_minutes", Timer::Never);
        let before: Vec<&str> = READERS.lines().collect();
        let now: Vec<&str> = after.lines().collect();
        assert_eq!(before.len(), now.len(), "a line was added or lost");
        let mut changed = vec![];
        for (i, (b, n)) in before.iter().zip(now.iter()).enumerate() {
            if b != n {
                changed.push((i, *b, *n));
            }
        }
        assert_eq!(changed.len(), 1, "more than one line moved: {changed:?}");
        assert_eq!(changed[0].1, "power_off_minutes=120");
        // The reader's own spacing is theirs: they wrote no spaces, so there
        // are none.
        assert_eq!(changed[0].2, "power_off_minutes=never");
        // And the file still reads back as the thing that was asked for, with
        // the other row untouched.
        let t = Timers::parse(&after);
        assert_eq!(t.power_off, Timer::Never);
        assert_eq!(t.sleep, Timer::After(10));
    }

    #[test]
    fn a_key_that_is_not_in_the_file_is_added_at_the_end() {
        // idle_minutes is only in the fixture as a comment, so this is the
        // first time it has been set on this device.
        let after = rewrite(READERS, "idle_minutes", Timer::After(30));
        assert!(
            after.starts_with(READERS),
            "the file was not left alone in front of the new line"
        );
        assert_eq!(after.strip_prefix(READERS), Some("idle_minutes = 30\n"));
        assert_eq!(Timers::parse(&after).sleep, Timer::After(30));
        // The example's own commented line is still there for the next reader.
        assert!(after.contains("#idle_minutes = 10"));
    }

    #[test]
    fn the_shipped_example_gains_one_line_and_loses_nothing() {
        // A device set for the first time, on a card whose power.conf is a
        // straight copy of the example. Every paragraph in that file survives.
        let example = shipped_example();
        let after = rewrite(&example, "idle_minutes", Timer::Never);
        assert!(after.starts_with(&example));
        assert_eq!(after.strip_prefix(&example), Some("idle_minutes = never\n"));
        assert_eq!(Timers::parse(&after).sleep, Timer::Never);
    }

    #[test]
    fn a_file_a_computer_wrote_keeps_its_line_endings() {
        // power.conf is on a FAT partition and is edited on computers. A
        // rewriter that quietly turned every CRLF into an LF would report
        // itself as having changed every line of the reader's file.
        let text = "# a note\r\npower_off_minutes = 60\r\nssh_inhibits = yes\r\n";
        let after = rewrite(text, "power_off_minutes", Timer::After(15));
        assert_eq!(after, "# a note\r\npower_off_minutes = 15\r\nssh_inhibits = yes\r\n");
        // And a key added to such a file is added the same way.
        let after = rewrite(&after, "idle_minutes", Timer::After(5));
        assert!(after.ends_with("idle_minutes = 5\r\n"), "{after:?}");
    }

    #[test]
    fn a_file_with_no_final_newline_gets_one_before_the_new_line() {
        let after = rewrite("ssh_inhibits = yes", "idle_minutes", Timer::After(5));
        assert_eq!(after, "ssh_inhibits = yes\nidle_minutes = 5\n");
        // And an empty file is just the one line.
        assert_eq!(rewrite("", "idle_minutes", Timer::Never), "idle_minutes = never\n");
    }

    #[test]
    fn a_key_that_is_in_the_file_twice_is_rewritten_twice() {
        // A file that already contradicts itself. Leaving the loser behind is
        // how somebody later reads the wrong line and believes it.
        let after = rewrite(
            "idle_minutes = 5\nssh_inhibits = yes\nidle_minutes = 30\n",
            "idle_minutes",
            Timer::After(15),
        );
        assert_eq!(after, "idle_minutes = 15\nssh_inhibits = yes\nidle_minutes = 15\n");
    }

    #[test]
    fn every_option_written_is_an_option_read_back() {
        // The round trip the reader actually makes: pick a word, write the
        // file, open the page again. Through the real fixture, so each pass
        // also proves the other row survived.
        for row in [Row::Sleep, Row::PowerOff] {
            for option in row.options() {
                let after = rewrite(READERS, row.key(), *option);
                let t = Timers::parse(&after);
                assert_eq!(t.get(row), *option, "{} {:?}", row.as_str(), option);
                assert!(
                    t.current(row) >= 0,
                    "{} shows no tick for one of its own options",
                    row.as_str()
                );
            }
        }
    }

    #[test]
    fn a_value_nobody_offered_is_shown_and_ticks_nothing() {
        // Somebody put idle_minutes = 7 in from a computer. The row says what
        // the device will do; the list has no tick, because none of the five
        // things on offer is what it is doing. That is the truth rather than a
        // nearest match, and picking any option replaces it.
        let t = Timers::parse("idle_minutes = 7\n");
        assert_eq!(t.sleep.word(), "7 minutes");
        assert_eq!(t.current(Row::Sleep), -1);
        assert_eq!(t.current(Row::PowerOff), 2, "the untouched row keeps its own tick");
    }

    #[test]
    fn the_reload_is_the_daemons_own_sentence_with_its_timestamp_taken_off() {
        // What `libra2-powerd reload` prints on today's image, where
        // S45libra2-power is still a stub: say() puts a timestamp and the
        // program's name in front of every line it writes.
        assert_eq!(
            reason("2026-09-02T20:14:03 powerd: no libra2-powerd is running, so there is nothing to ask\n"),
            "No libra2-powerd is running, so there is nothing to ask."
        );
        // A line with no timestamp is left alone apart from the prefix.
        assert_eq!(reason("powerd: could not signal it"), "Could not signal it.");
        // Only the first line: the rest is detail for the log.
        assert_eq!(reason("powerd: first\npowerd: second"), "First.");
        // Nothing said at all is still said out loud, and it says the thing
        // that is true either way.
        assert!(reason("").starts_with("The setting is saved."));
    }

    // --- the power key --------------------------------------------------------

    #[test]
    fn a_short_press_sleeps_and_the_row_says_so_with_no_condition_on_it() {
        // The fault this closes is the one the owner reported on build 294:
        // the row said "Ignored", which had been true when it was typed and
        // was not any more. It is checked against the DAEMON rather than
        // against another string of ours, because the row is a claim about
        // what the device does.
        assert_eq!(SHORT_PRESS, "Sleep");
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../br2-external/package/libra2-powerd/src/powerd_core.c");
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        // The short push comes up as KEY_POWER and the daemon asks to suspend
        // on it. The mid push comes up as KEY_POWER2, which the daemon counts
        // as activity and leaves to S46libra2-powerkey (DEVIATIONS 382).
        assert!(
            src.contains("c->pending_button_suspend = 1;"),
            "a short press no longer asks libra2-powerd for a suspend"
        );
        assert!(
            src.contains("if (ev->code == PD_KEY_POWER2) {"),
            "libra2-powerd no longer knows the mid push from the short one, so the two rows \
             on the Power page are no longer two gestures"
        );
        // And there is no setting that turns it off. The daemon's own table of
        // yes/no keys is four names long and none of them is about the button;
        // if a fifth ever is, this row stops being one word and this test is
        // where that gets noticed.
        let at = src.find("static const char *const pd_bool_names[]").expect("the bool table");
        let end = at + src[at..].find("};").expect("the bool table ends");
        let names = &src[at..end];
        for name in ["suspend_on_power", "ssh_inhibits", "cover_sleeps", "use_state_extended"] {
            assert!(names.contains(name), "libra2-powerd's yes/no keys no longer include {name}");
        }
        assert_eq!(
            names.matches('"').count(),
            8,
            "libra2-powerd has a yes/no key this launcher has not read: {names}"
        );
        // suspend_on_power, the nearest of the four, is about the IDLE timer
        // on a cable and not about the button - which is why the Power page
        // does not draw a row from it.
        assert!(
            src.contains("(for_power_off || !c->cfg.suspend_on_power)"),
            "suspend_on_power is no longer the idle timer's rule about external power"
        );
    }

    #[test]
    fn the_power_key_rows_are_the_ones_the_page_draws() {
        // The two halves held together: the word this module says a gesture
        // does has to be the word on the glass, and the word that was there
        // before must not come back.
        //
        // THE TWO ROWS ARE NOT THE SAME SHAPE ANY MORE. Short press is still
        // typed in the .slint, because it is one word on every board this
        // port runs on. Press and hold is a property with a default, because
        // the reMarkable 2 has no second gesture to describe: its power node
        // offers KEY_POWER alone, where the Kobo's PMIC classifies a mid push
        // as KEY_POWER2 and S46libra2-powerkey switches the device off on it.
        // So the Kobo's answer is the DEFAULT of that property, and this
        // holds the default rather than a literal in the row.
        let screens = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/screens.slint"),
        )
        .expect("ui/screens.slint");
        let at = screens.find("label: \"POWER KEY\";").expect("the band");
        // The dropdown overlays follow the second page's power-key rows.
        let end = at + screens[at..].find("if root.drop").expect("the band's rows end");
        let band = &screens[at..end];
        assert!(
            band.contains(&format!("label: \"Short press\"; value: \"{SHORT_PRESS}\"")),
            "the short press row does not say what src/power.rs says it does: {band}"
        );
        assert!(
            band.contains("label: \"Press and hold\"; value: root.hold-action"),
            "the hold row is not drawn from the board's own property any more: {band}"
        );
        assert!(
            screens.contains(&format!("in property <string> hold-action: \"{LONG_PRESS}\"")),
            "the hold row's default is not what src/power.rs says a hold does"
        );
        let app = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/app.slint"),
        )
        .expect("ui/app.slint");
        assert!(
            app.contains(&format!("in property <string> power-hold-action: \"{LONG_PRESS}\"")),
            "the property the page is fed from has a different default"
        );
        assert!(
            !band.contains("Ignored"),
            "the short press row says Ignored again, and it has slept since build 284"
        );
        // AND THE BAND CLAIMS NO DURATION. The threshold between the two
        // gestures is the PMIC's, it is not settable from userspace and it has
        // not been measured (DEVIATIONS 382), so a number here would be a
        // number nothing on the device is keeping to. "Hold two seconds" was
        // one, from round 9e, and it lasted until round 16d.
        for claim in ["second", "minute", "ms"] {
            assert!(
                !band.contains(claim),
                "the POWER KEY band names a {claim} again, and nothing measures one: {band}"
            );
        }
    }

    #[test]
    fn the_reload_verb_is_the_one_the_daemon_has() {
        // The other half of section 7c: reload and NOT a restart of
        // S45libra2-power, which would drop the idle clock and the resume
        // settle window. Checked against the daemon's own verb table.
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../../br2-external/package/libra2-powerd/src/powerd.c");
        let src = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(
            src.contains("{ \"reload\", SIGHUP,"),
            "libra2-powerd has no reload verb sending SIGHUP any more"
        );
    }

    #[test]
    fn the_names_are_the_ones_layout_conf_publishes() {
        // The trap this closes is the one clock.rs's RTC test closes: two files
        // naming the same thing, agreeing when they were written and drifting
        // afterwards. layout.conf is the one place every path in this project
        // is written down.
        let conf = std::fs::read_to_string(
            // ONE MORE `..` SINCE ROUND 50: the manifest directory is this
            // crate's now, and this crate sits one level under the
            // workspace root.
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../../layout.conf"),
        )
        .expect("layout.conf sits at the top of the tree");
        let value = |key: &str| -> String {
            conf.lines()
                .find_map(|l| l.trim().strip_prefix(key))
                .unwrap_or_else(|| panic!("layout.conf names {key}"))
                .to_string()
        };
        assert_eq!(value("POWER_LOW_BATTERY_NAME="), LOW_BATTERY);
        assert_eq!(value("POWER_SLEEP_CARD_NAME="), SLEEP_CARD);
        assert_eq!(value("POWER_SLEEP_CARD_ACK_NAME="), SLEEP_CARD_ACK);
        assert_eq!(value("POWER_CONF_NAME="), CONF);
        // And the two numbers the rows fall back to. tests/46 holds these same
        // two against the daemon's own pd_config_defaults(); this holds them
        // against the launcher's, so the three cannot drift in a pair.
        assert_eq!(
            value("POWER_SLEEP_AFTER_MINUTES="),
            Row::Sleep.default_minutes().to_string()
        );
        assert_eq!(
            value("POWER_POWEROFF_AFTER_MINUTES="),
            Row::PowerOff.default_minutes().to_string()
        );
        // The directory it sits in, which is prefs.rs's MACHINERY: one name,
        // read by the launcher, the daemon and pm.
        assert_eq!(value("LOG_SUBDIR="), crate::prefs::MACHINERY);
    }

    #[test]
    fn the_card_is_a_screen_the_ui_routes_and_the_bars_stay_off_it() {
        // The same two facts handover.rs holds about its own card, and the
        // second one matters more here: this frame is what the glass carries,
        // with no power behind it, for as long as the device sleeps. A status
        // bar on it would be a clock that is wrong by a fortnight.
        let app = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/app.slint"),
        )
        .expect("ui/app.slint");
        assert!(
            app.contains(&format!("root.screen == \"{SCREEN}\"")),
            "{SCREEN} is not a screen this UI routes"
        );
        let bars = app.matches(&format!("root.screen != \"{SCREEN}\"")).count();
        assert_eq!(
            bars, 2,
            "the status bar and the navigation bar are the two things that must not draw \
             over the sleep card, and {bars} of them exclude it"
        );
    }
}
