//! Connect to computer: the page's half of the round 13 contract.
//!
//! # One program does the work and does not draw
//!
//! `/usr/sbin/libra2-usb` hands the books partition to a computer and takes it
//! back (docs/apps.md section 15). It unmounts the card, writes the partition
//! into the drive the gadget has carried since boot, moves the log off the card
//! and starts the watcher that notices an eject. This module knows how to ask
//! it a question, how to read the answer, and what the answer means for what is
//! on the glass. It touches nothing on the card and it decides nothing about
//! the gadget.
//!
//! # Which words are the helper's, and which are ours
//!
//! Both, and the line between them is the same line `libra2-launcher/src/wifi.rs` draws.
//!
//! A SENTENCE IS THE HELPER'S. `share` and `unshare` each print one line and it
//! is written for a reader, with the engineering in brackets after it on the
//! same line (DEVIATIONS 325 and 359). Those go in front of the reader as they
//! stand, the way sections 13 and 14 say: "The card is on the computer now.
//! Eject it there when you are done." is a better line than anything this
//! launcher could compose from an exit status, and there is one copy of it, in
//! the program that knows what it did.
//!
//! A STATUS LINE IS NOT A SENTENCE. `status` answers five `key<TAB>value`
//! lines, and `unmounted` and `idle` are words for a program rather than words
//! for a reader. So those are read as data and said in the launcher's own
//! words, exactly as `wifi::state_word` turns eleven of wpa_supplicant's states
//! into the four this UI draws.
//!
//! # What the launcher owes, and where each piece of it is
//!
//! Section 15's last list, item by item:
//!
//!   - *Draw the helper's stdout and stderr unedited.* [`Page::statement`] when
//!     it is shared, and [`Page::notice`] when something was refused.
//!   - *Only offer the row with no app running.* Free: the launcher hands the
//!     panel over and stops drawing while an app runs (`libra2-launcher/src/handover.rs`), so
//!     every screen it draws, this one included, is a screen with no app on the
//!     glass. The row is in Settings and Settings is the launcher.
//!   - *Show a screen while connected and touch nothing on the card from it.*
//!     Nothing in this module opens a file at all.
//!   - *Hold the device awake while the screen is up.* Already true and it
//!     costs nothing: there is no idle timer in this launcher and suspend is
//!     parked (`main.rs::note_sleep`, DEVIATIONS 172).
//!   - *Poll `status`, do not assume.* [`POLL`], and [`Page::began`] is careful
//!     not to let a poll wipe the sentence the reader is reading.
//!   - *Never draw it in grey.* Every state below differs from every other only
//!     in its words (DEVIATIONS 242).
//!
//! # Nothing waits
//!
//! `status` and `share` return at once; `unshare` takes as long as `fsck.vfat`
//! and a mount take, which on a full card is seconds. All three are a child
//! started by a tap and reaped by the main loop with `try_wait`, which is what
//! `libra2-launcher/src/wifi.rs` does with its own. Neither narrates as it goes, so there is no
//! pipe to drain per pass and `update::Feed` is not used here.
//!
//! # There may be no helper at all
//!
//! An image built without it can reach this page, and that is a state with a
//! sentence of its own rather than a blank page, in the shape
//! `update::Page::absent` and `kobo::Page::absent` already give theirs.

use std::io::Write;
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use crate::update;

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-usb";

/// The prefix it puts on every line of its own stderr. Its stdout carries none:
/// `say` prints the sentence bare and `die` is the one that names the program.
const PREFIX: &str = "libra2-usb: ";

/// The helper the launcher will actually run. Overridable in the field without
/// a rebuild, in the tradition of LIBRA2_WIFI, LIBRA2_UPDATE and LIBRA2_RETURN.
pub fn helper() -> String {
    std::env::var("LIBRA2_USB").unwrap_or_else(|_| HELPER.to_string())
}

/// How often the page asks the helper what is true, while it is on the glass.
///
/// SECTION 15 SAYS POLL AND DO NOT ASSUME, and it says why: the reader can
/// eject on the computer or pull the cable at any moment, and `libra2-usb
/// watch` will put the card back without telling the launcher. Two seconds
/// against the watcher's own one, so the page is never more than about three
/// seconds behind the card.
///
/// It costs one fork every two seconds and only while this page is up, and it
/// costs the PANEL nothing at all on the passes where nothing has changed:
/// republishing a property that has not moved marks nothing dirty, so the
/// e-ink is not touched (i-slint-core properties.rs, and the same argument the
/// clock's minute tick rests on in libra2-launcher/src/lib.rs).
pub const POLL: Duration = Duration::from_secs(2);

// ------------------------------------------------------------------ the verbs

/// What one run of the helper was asked for.
///
/// `watch` is deliberately not here. It is started by `share`, it outlives it,
/// and nothing reads its output: the launcher learns the card came back by
/// asking `status` again, which is what [`POLL`] is for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Status,
    Share,
    Unshare,
}

impl Job {
    pub fn word(self) -> &'static str {
        match self {
            Job::Status => "status",
            Job::Share => "share",
            Job::Unshare => "unshare",
        }
    }

    /// Did the reader ask for this, or did the page?
    ///
    /// The difference is what a run is allowed to do to a notice already on the
    /// glass. See [`Page::began`].
    pub fn asked_for(self) -> bool {
        self != Job::Status
    }
}

/// Start one run of the helper.
///
/// Stdin is null: the helper reads none, and a launcher started from a shell
/// must not hand its terminal to a child. Both output streams are piped,
/// because this helper answers on stdout and refuses on stderr and the page
/// draws each of them differently.
pub fn spawn(helper: &str, job: Job) -> std::io::Result<Child> {
    Command::new(helper)
        .arg(job.word())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// Collect an exited child. Returns success, stdout and stderr.
///
/// Called only after `try_wait` has already said the child is gone, so the read
/// to end of file returns what is in the pipes and does not wait.
pub fn collect(child: Child) -> (bool, String, String) {
    match child.wait_with_output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        Err(e) => {
            say!("libra2-launcher2: usb: cannot collect the helper: {e}");
            (false, String::new(), String::new())
        }
    }
}

/// The helper's own last line, which is why it refused.
///
/// THE LAST rather than the first, and this helper is why that shared rule
/// earns its keep twice over: a refusal here can carry a line of the SHELL's
/// above it. When the kernel will not take the eject, the redirection into the
/// drive's own attribute fails and busybox says so in its own words before the
/// helper says anything at all. The reader is owed the helper's sentence, which
/// is the one underneath it.
pub fn reason(stderr: &str) -> String {
    update::last_sentence(
        stderr,
        PREFIX,
        "The card could not be handed over, and nothing said why.",
    )
}

/// Why a Done was refused, with what to do about it when there is something.
///
/// ROUND 68D ITEM 2. The helper's sentence goes in front of the reader as it
/// stands, which is the contract; what is added is one line of the page's own,
/// and only for the refusal that has a next step a reader can take. The
/// computer has not finished ejecting, which clears itself in a few seconds -
/// so the reader is told to eject there and then press the control this page
/// is drawing, by its name. Every other refusal `unshare` can give is a card
/// that would not come back, and "tap Done again" is not the answer to any of
/// them.
pub fn refused_done(stderr: &str) -> String {
    let said = reason(stderr);
    if said.contains(HOST_HOLDING) {
        return format!("{said} {TRY_DONE_AGAIN}");
    }
    said
}

/// The helper's own line off stdout, ready to put in front of the reader.
///
/// No prefix comes off, because `say` does not put one on; it is given a
/// capital and a stop by the shared shaper so it reads the way every other
/// helper's sentence on this device reads.
pub fn told(stdout: &str) -> String {
    let first = stdout.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    update::sentence(first)
}

// ---------------------------------------------------------------- the answers

/// The cable, as the controller reports it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Cable {
    Connected,
    Disconnected,
    /// A controller with no state file. Not the same as a cable that is out,
    /// and the helper is careful about that difference too: `watch` only counts
    /// a cable as gone when the controller says so.
    #[default]
    Unknown,
}

/// The drive in the gadget, which is where the share IS.
///
/// `Absent` is a build with no drive in its gadget: the page can still be
/// opened on one, and the helper refuses with its own sentence.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Storage {
    #[default]
    Idle,
    Shared,
    Absent,
}

/// The card, as this device sees it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Card {
    Mounted,
    /// There, and not mounted here. While the drive is shared that is because
    /// the computer has it.
    Unmounted,
    #[default]
    Missing,
}

/// Everything `status` answered.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Status {
    /// The gadget is bound to a controller. Carried for the log and for the one
    /// reading below rather than drawn: a reader has no use for the word, and
    /// when it matters the helper refuses in a sentence that says so.
    pub gadget: bool,
    pub cable: Cable,
    pub storage: Storage,
    pub card: Card,
    /// The programs holding the card open, by name, or empty. Read while the
    /// card is mounted and always empty while it is not, which is the helper's
    /// own rule and not a guess made here.
    pub holders: Vec<String>,
    /// Daemons of ours the helper stood down for the share, by their program
    /// names, in the order it stopped them (DEVIATIONS 369).
    ///
    /// Read by the helper from its own record file rather than from the
    /// daemons, because the record is what `unshare` acts on. Empty almost
    /// always. A helper that is older than this launcher answers five keys and
    /// not six, and that reads as empty rather than as an error: the key's
    /// absence is a device where nothing was paused.
    pub paused: Vec<String>,
}

/// The five keys, out of `status`.
///
/// A key this cannot read is reported and skipped rather than guessed at, and a
/// value this cannot read takes the safest reading rather than the likeliest: a
/// cable it cannot classify is `Unknown` and not `Connected`, and a drive it
/// cannot classify is `Idle`, because the state that says "the card is safely
/// here" is the one that must be earned rather than assumed.
pub fn parse_status(out: &str) -> Status {
    let mut s = Status::default();
    for line in out.lines() {
        let Some((key, value)) = line.split_once('\t') else {
            if !line.trim().is_empty() {
                say!("libra2-launcher2: usb: status line has no tab in it: {line:?}");
            }
            continue;
        };
        match key {
            "gadget" => s.gadget = value == "ready",
            "cable" => {
                s.cable = match value {
                    "connected" => Cable::Connected,
                    "disconnected" => Cable::Disconnected,
                    _ => Cable::Unknown,
                }
            }
            "storage" => {
                s.storage = match value {
                    "shared" => Storage::Shared,
                    "idle" => Storage::Idle,
                    "absent" => Storage::Absent,
                    other => {
                        say!(
                            "libra2-launcher2: usb: storage says {other:?}, which is not one \
                             of idle, shared, absent - reading it as idle"
                        );
                        Storage::Idle
                    }
                }
            }
            "card" => {
                s.card = match value {
                    "mounted" => Card::Mounted,
                    "unmounted" => Card::Unmounted,
                    "missing" => Card::Missing,
                    other => {
                        say!(
                            "libra2-launcher2: usb: card says {other:?}, which is not one of \
                             mounted, unmounted, missing - reading it as missing"
                        );
                        Card::Missing
                    }
                }
            }
            // "-" is the helper's word for nothing, and the names are separated
            // by spaces because a program name cannot carry one.
            "holders" => {
                s.holders = if value == "-" {
                    Vec::new()
                } else {
                    value.split_whitespace().map(str::to_string).collect()
                }
            }
            // The sixth key, since DEVIATIONS 369. Same shape as holders and
            // read the same way. Before it existed this branch was the `other`
            // arm below, which logged "status says paused, which is not a key"
            // once every two seconds for as long as the page was open - the
            // diagnostic doing its job, and the line item 369 left for whoever
            // picked the crate up.
            "paused" => {
                s.paused = if value == "-" {
                    Vec::new()
                } else {
                    value.split_whitespace().map(str::to_string).collect()
                }
            }
            other => {
                say!("libra2-launcher2: usb: status says {other:?}, which is not a key");
            }
        }
    }
    s
}

// ------------------------------------------------------- the words we do own

/// What the page says before the reader has pressed anything.
///
/// The owner's three sentences: where the card goes, what it means that it is
/// gone, and how to give it back. They are the launcher's own because there is
/// nothing for the helper to have said yet: it has not been asked to do
/// anything, and `status` answers in keys rather than in prose.
pub const BODY: [&str; 3] = [
    "The card leaves this device and turns up on the computer as a drive. Copy your books \
     straight onto it.",
    "While it is over there, nothing on this device can read it: your books, your files and \
     your settings all live on the card.",
    "When you have finished, eject the drive on the computer first, then tap Done.",
];

/// What the shared page says when no line of the helper's is to hand.
///
/// Needed rather than tidy. A reader who leaves this page and comes back, or a
/// launcher that started with the card already on a computer, finds a share
/// that nothing in this process ever printed a line for, and the page still has
/// to say what is true.
pub const ON_THE_COMPUTER: &str =
    "The card is on the computer. Eject the drive there when you have finished, then tap Done.";

/// What the page says while the card is neither here nor on a computer.
///
/// ROUND 68D. The computer's eject empties the drive at once and the card is
/// mounted again afterwards, so there is a stretch - minutes of it on the
/// bench - in which nothing is shared and the card is not back. The page had
/// no words for it and offered Connect, which would have handed the card over
/// a second time. It says what is true instead, and it names the one press
/// that ends it.
pub const NOT_BACK_YET: &str =
    "The card is not back on this device yet. Tap Done to bring it back.";

/// What the page says when the card came back without this launcher asking.
///
/// `libra2-usb watch` mounts the card the moment the computer lets the drive
/// go, and the first the launcher hears of it is a poll that finds the card
/// here (round 68d item 3). The reader is standing in front of a page that
/// said the card was away and may be reading a refusal that is no longer
/// about anything, so the page says what happened, and the button does not
/// swap back to Connect under them: it reads Done and leaves (`Page::home`).
pub const BACK_ON_ITS_OWN: &str = "The card is back on this device.";

/// The helper's own bracket for the one refusal a reader can clear themselves.
///
/// A SECOND COPY OF ONE OF THE HELPER'S STRINGS, taken for `daemon_words`'s
/// reason and held against the original the same way, by a test that reads
/// `/usr/sbin/libra2-usb`. It is matched rather than parsed because the helper
/// answers a refusal in prose and not in a key: `unshare` refuses for several
/// reasons and only this one is cleared by ejecting on the computer, so only
/// this one gets [`TRY_DONE_AGAIN`] after it.
pub const HOST_HOLDING: &str = "the host is holding the medium";

/// What the page adds to that one refusal.
///
/// The helper's sentence already says to eject on the computer; what it does
/// not say, because it is not the helper's to say, is which control to press
/// afterwards. Done is the word on this page and it is the word here, in the
/// page's own register (round 68d item 2).
pub const TRY_DONE_AGAIN: &str = "Then tap Done again.";

/// What one of our own daemons is called, for a reader.
///
/// A SECOND COPY OF THE HELPER'S OWN TABLE, and taken deliberately rather than
/// by accident. `daemon_words` in `/usr/sbin/libra2-usb` turns
/// `libra2-orientd` into "the orientation sensor" for its own `share` and
/// `unshare` lines; those are sentences and reach the reader as they stand
/// (DEVIATIONS 365). `status` is not a sentence - it answers `key<TAB>value`,
/// and `libra2-orientd` is a word for a program - so this page says it in the
/// launcher's own words, exactly as `unmounted` and `idle` are said in the
/// launcher's own words two functions above.
///
/// The copy is held against the original by a test that reads the helper's
/// `SYSTEM_DAEMONS` list, so a daemon added there with no phrase here fails on
/// a build host rather than reaching a reader as a program name.
///
/// A name this does not know returns `None` and is said plainly rather than
/// printed raw: a reader who is told "libra2-orientd is paused" has been handed
/// something to worry about and nothing to do about it.
pub fn daemon_words(name: &str) -> Option<&'static str> {
    match name {
        "libra2-orientd" => Some("the orientation sensor"),
        // Round 14f put libra2-powerd in the helper's list; the helper's own
        // sentences call it "sleep and battery" and so does this page.
        "libra2-powerd" => Some("sleep and battery"),
        // Round 28 put the file server in it. The NAME is the program's,
        // because that is what /proc says and what the helper's scan finds;
        // the phrase is the reader's, because "dufs is paused" is a sentence
        // about nothing they have ever heard of. It is the same phrase the
        // helper puts in its own sentences.
        "dufs" => Some("sharing books over Wi-Fi"),
        // And round 30 put the calibre daemon beside it, for the same reason
        // and with the same rule about which half of the name is whose: the
        // helper's scan finds "libra2-calibred", and a reader is told what it
        // was doing rather than what it is called.
        "libra2-calibred" => Some("the calibre connection"),
        _ => None,
    }
}

/// Several of them in one phrase: "A", "A and B", "A, B and C".
///
/// A word rather than a comma between the last two, which is what the helper
/// does with the app names in its own refusal, so the two never read as if they
/// came from different programs.
fn joined(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => (*one).to_string(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// What a device with no helper on it says.
pub const NO_HELPER: &str = "This device cannot hand its card to a computer. Books can still \
                             arrive over Wi Fi, from inside the reader app.";

/// Why a tile did nothing while the card is over there.
///
/// # The trap this closes
///
/// Round 13 left it open and said so: nothing stopped an app being LAUNCHED
/// while the card was on a computer (DEVIATIONS 365, "Not this round, and
/// owed"). The card is unmounted for the whole of a share, so `/mnt/onboard` is
/// an ordinary empty directory on p1 - which is the trap docs/apps.md section 4
/// spends a page on, in its most damaging form. A reader app started then comes
/// up with an empty library, and everything it saves goes onto the partition
/// the next flash destroys.
///
/// # Every app, and why
///
/// `app.conf` has five keys - `name`, `blurb`, `icon`, `exec`, `opens`
/// (libra2-ui/src/apps.rs) - and none of them says where an app keeps anything. So there
/// is no app this launcher can know is safe, and the rule is the one that is
/// safe without that knowledge: while the card is on a computer, a launch is
/// refused. It costs a reader nothing they can do anyway, because the thing
/// they would open is on the card too.
///
/// The built-in Terminal is not a launch and is not refused. Nothing is forked,
/// no state directory is created and none of the contract's variables is set
/// (docs/apps.md section 1a and section 4); it is a page of this launcher, and
/// a shell is the one thing a reader might reasonably want while they are
/// looking at what the share did.
///
/// # The sentence
///
/// One sentence, and it names the action rather than describing it: Done is the
/// word on the Connect to computer page and it is the word here, so the reader
/// is told where to go and what to press rather than being told no. It carries
/// the app's own name for the reason the hand-over card carries it (DEVIATIONS
/// 356): the sentence is a function of its argument, so nothing is baked in and
/// a second app installed tomorrow gets its own line for nothing.
pub fn refusal(app_name: &str) -> String {
    let name = app_name.trim();
    if name.is_empty() {
        // Loud, and never silent, exactly as handover::line is: libra2-ui/src/apps.rs
        // takes `name=` at its word, so a manifest with an empty one really
        // does reach here.
        say!(
            "libra2-launcher2: usb: this app's manifest gives it no name, so the refusal \
             cannot say which app it is about"
        );
        return "Your books are on the computer, so tap Done on the Connect to computer page \
                first."
            .to_string();
    }
    format!(
        "Your books are on the computer, so tap Done on the Connect to computer page before \
         you open {name}."
    )
}

// ------------------------------------------- the launcher's own log, let go
//
// # The fault this exists for
//
// Connect to computer had never worked on real hardware, and this was half of
// why (round 68b, from the bench on 7 September 2026). `libra2-usb share`
// unmounts the card, so every process with a descriptor under it has to let go
// first; the helper stands down the four daemons it knows and refuses on
// anything left. libra2-launcher2 was always in that last group, holding
// `/mnt/onboard/libra2-linux/log/launcher.log` open twice - fd 1 and fd 2,
// both put there by `libra2-session`'s own `exec "${launcher}" >>"${log_file}"
// 2>&1`. So the process that runs the handover pinned the very card it was
// trying to give away, and named itself as the reason the reader could not
// have it.
//
// # Why the launcher and not the helper
//
// The helper already skips its own pid while it walks /proc
// (`mainline/rootfs/usr/sbin/libra2-usb`, `[ "${pid}" = "$$" ] && continue`),
// and the obvious cheap fix is to skip the launcher's too. It would be a lie:
// an excused holder still pins the umount, so the share would get further and
// then fail in the kernel with nothing useful to say. The descriptor has to
// actually close.
//
// # The shape, which is syslogd's
//
// The helper MOVES syslogd rather than stopping it, because stopping it would
// lose the log of exactly the minutes worth having: it drops a marker in /run
// and restarts the daemon, which then writes to RAM. The launcher cannot
// restart itself, so it does the same thing from the inside: fd 1 and fd 2 go
// to a spool on tmpfs for the length of the share, and come back to
// launcher.log when the card does.
//
// # And the lines written meanwhile are not lost
//
// They are the ones that matter most: a share that goes wrong explains itself
// in the launcher's own log, and a spool file nobody looks at would be the
// same as no log at all. So `take_back` appends the spool to launcher.log
// before it hands the descriptors back, in order, and empties it. The spool
// path is named in the log either way, so a launcher that died mid-share
// leaves its lines somewhere a person can find them until the next boot.
//
// # The return leg is not the same question as the outward one
//
// ROUND 68c, from the bench on 7 September 2026. The share worked for the
// first time on real hardware, and then the computer ejected the drive. The
// helper's status read `storage idle, card unmounted`: nothing shared, and
// the card not back either, because the watcher that would have mounted it
// was gone and nothing else had been asked to. That state lasted minutes.
//
// Round 68b decided both halves from one reading - away exactly while the
// drive is shared - and that reading is right for LETTING GO and wrong for
// TAKING BACK. The log can only go back on the card once the card is MOUNTED
// again, which is what a successful unshare or the watcher does, and not the
// moment the drive goes idle. So for the whole of that stretch the two-second
// poll tried to put fd 1 and fd 2 on a directory that was not there and said
// so, loudly, on every pass: 19,749 bytes of tmpfs in about a minute.
//
// A take back that cannot happen yet is therefore a WAIT and not a failure.
// The descriptors stay on the spool, it is said once per share rather than
// once per poll, and the error text below is kept for the state it was
// written for: a card that IS mounted and still will not take the descriptor.
//
// # AND EVERY CHILD THIS LAUNCHER FORKED HAS A COPY OF THEM
//
// ROUND 68D, and it is worth writing down because nothing here can see it.
// `Spool` moves THIS PROCESS'S fd 1 and fd 2. A child forked while they were
// still on the card got its own copies of the same open file at fork time, and
// `dup2` here does nothing to those: the child goes on holding launcher.log,
// and so goes on pinning the card, until it exits.
//
// The reader the launcher pre-opens is exactly such a child (round 64b keeps
// one parked after a book), and on the bench on 7 September 2026 it was the
// second share's refusal: "Close Reader first, then try again (reader is still
// using /mnt/onboard)", about a reader with nothing on the glass to close.
// What answers it is not a wider `Spool` - a launcher cannot reach into a
// child's descriptor table - but the launcher standing its own resident down
// before the share, which is `Sharer` in `libra2-launcher/src/lib.rs` and the
// take-down `Resident::stop` has always done. Any future child of this
// launcher that outlives a tap owes the same treatment.

/// Where the lines go while the card is on a computer.
///
/// `/run/libra2-usb` is the helper's own run directory - the syslogd marker
/// and the paused-daemons record are already there - so there is one place on
/// tmpfs that belongs to a share and this is in it.
pub const SPOOL: &str = "/run/libra2-usb/launcher.log";

/// The mount the share takes away, and therefore the one this has to stop
/// holding open. `libra2-ui`'s own constant rather than a second copy of the
/// string.
pub const CARD: &str = libra2_ui::conf::ONBOARD;

/// One descriptor that was pointing at the card, and where it goes back to.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Held {
    fd: i32,
    was: PathBuf,
}

/// Whatever this launcher must let go of before the card can leave.
///
/// It owns no descriptor of its own between shares: what it holds is the
/// BOOKKEEPING - which of this process's fds were on the card, and what file
/// each of them has to be put back on. Empty means the redirect is down, which
/// is what makes both verbs safe to call twice.
pub struct Spool {
    /// The mount that has to come free.
    card: PathBuf,
    /// The tmpfs file the lines go to meanwhile.
    spool: PathBuf,
    /// The descriptors to look at. 1 and 2 on a device; the test drives a pair
    /// of its own so that a `cargo test` does not clobber its own harness.
    fds: Vec<i32>,
    /// The ones that really were on the card, while they are away. Empty
    /// otherwise.
    held: Vec<Held>,
    /// Whether this share has already said the card is not back yet.
    ///
    /// The state lasts as long as it takes somebody to mount the card again,
    /// which on the bench was minutes, and the poll behind this is every two
    /// seconds. So it is said once and then not again until the log has been
    /// somewhere else and come back.
    waited: bool,
    /// How many lines this share has written about a log that cannot come
    /// back.
    ///
    /// ROUND 68c IS THIS NUMBER. It was three every two seconds for as long
    /// as the card was away with nothing shared; it is one per share now. It
    /// is counted rather than merely flagged so that a test can hold the code
    /// to the number rather than to the fact that a flag moved.
    lines: u32,
}

impl Default for Spool {
    fn default() -> Spool {
        Spool::new()
    }
}

impl Spool {
    /// This process's own stdout and stderr, against the real card.
    pub fn new() -> Spool {
        Spool::on(PathBuf::from(CARD), PathBuf::from(SPOOL), vec![1, 2])
    }

    /// The same bookkeeping over paths and descriptors somebody else chose.
    pub fn on(card: PathBuf, spool: PathBuf, fds: Vec<i32>) -> Spool {
        Spool { card, spool, fds, held: Vec::new(), waited: false, lines: 0 }
    }

    /// Is the redirect up?
    pub fn away(&self) -> bool {
        !self.held.is_empty()
    }

    pub fn spool_path(&self) -> &Path {
        &self.spool
    }

    /// Where one of this process's descriptors points, right now.
    ///
    /// A pipe or a socket reads back as `pipe:[1234]`, which is a path that
    /// starts with nothing, so it is not on the card and is left alone. That
    /// is the right answer as well as the easy one: only a real file under the
    /// mount can pin the umount.
    fn target(fd: i32) -> Option<PathBuf> {
        match std::fs::read_link(format!("/proc/self/fd/{fd}")) {
            Ok(p) => Some(p),
            Err(e) => {
                say!("libra2-launcher2: usb: cannot read where fd {fd} points: {e}");
                None
            }
        }
    }

    /// Take this process's own descriptors off the card, before the share.
    ///
    /// Returns whether anything is now redirected. False is an ordinary
    /// answer and not a failure: a launcher started with no log on the card at
    /// all - `libra2-session` execs it bare when p3 is not mounted - is not
    /// holding the card and has nothing to move.
    ///
    /// CALLING IT TWICE IS SAFE AND DOES NOTHING, which is the whole of what
    /// makes two shares without a restart work. A second pass that read fd 1
    /// again would write down the SPOOL as the file to go back to, and
    /// launcher.log would never be seen again.
    pub fn let_go(&mut self) -> bool {
        if self.away() {
            return true;
        }
        let mut want: Vec<Held> = Vec::new();
        for &fd in &self.fds {
            let Some(was) = Spool::target(fd) else { continue };
            if was.starts_with(&self.card) {
                want.push(Held { fd, was });
            }
        }
        if want.is_empty() {
            return false;
        }
        if let Some(dir) = self.spool.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                say!(
                    "libra2-launcher2: usb: cannot make {} for the launcher's own log, so it \
                     stays on the card and the card stays here: {e}",
                    dir.display()
                );
                return false;
            }
        }
        let file = match std::fs::OpenOptions::new().create(true).append(true).open(&self.spool) {
            Ok(f) => f,
            Err(e) => {
                say!(
                    "libra2-launcher2: usb: cannot open {} for the launcher's own log, so it \
                     stays on the card and the card stays here: {e}",
                    self.spool.display()
                );
                return false;
            }
        };
        // Anything sitting in stdout's buffer was written before the share and
        // belongs in launcher.log, not in the spool.
        let _ = std::io::stdout().flush();
        let mut failed = 0;
        for h in want {
            // SAFETY: dup2 onto a descriptor number this process owns, from an
            // open file it owns. It closes what was there, which is the point.
            if unsafe { libc::dup2(file.as_raw_fd(), h.fd) } < 0 {
                failed += 1;
                say!(
                    "libra2-launcher2: usb: fd {} could not be moved off the card: {}",
                    h.fd,
                    std::io::Error::last_os_error()
                );
                continue;
            }
            self.held.push(h);
        }
        if failed > 0 {
            // Half moved is worse than none: the helper is about to refuse
            // anyway, and a descriptor left on the spool with nothing to put it
            // back would lose the log for the rest of the boot.
            self.take_back();
            return false;
        }
        // A fresh share, so what the last one said about the way back is
        // spent: the next stretch with the card away gets its own one line.
        self.waited = false;
        self.lines = 0;
        say!(
            "libra2-launcher2: usb: the launcher's own log goes to {} while the card is away",
            self.spool.display()
        );
        true
    }

    /// The card has not come back yet, so the log stays where it is.
    ///
    /// A WAIT AND NOT A FAILURE (round 68c). Nothing is shared and the card is
    /// not mounted either: the drive went idle when the computer ejected it,
    /// and the card is mounted again by a successful `unshare` or by
    /// `libra2-usb watch`, neither of which has happened yet. There is nothing
    /// wrong and nothing to do about it, so nothing is written except the one
    /// line that says where the launcher's own log is meanwhile.
    ///
    /// ONCE PER SHARE. The poll behind this runs every two seconds and this
    /// state lasted minutes on the bench, so a line per pass is a spool that
    /// fills with the same sentence about itself.
    pub fn not_back_yet(&mut self) {
        if !self.away() || self.waited {
            return;
        }
        self.waited = true;
        self.lines += 1;
        say!(
            "libra2-launcher2: usb: the card is not back yet, so the launcher's own log stays \
             on {} until it is",
            self.spool.display()
        );
    }

    /// Put them back on launcher.log, with what was written meanwhile.
    ///
    /// Returns whether the descriptors are on launcher.log again. Nothing away
    /// is already that, so it answers true and does nothing, which is what
    /// lets the caller reconcile on every pass rather than remember which verb
    /// it ran.
    ///
    /// A CARD THAT IS NOT BACK YET IS FALSE WITHOUT BEING A FAILURE. See
    /// `not_back_yet` and the round 68c note at the head of this section: the
    /// caller asks only with the card mounted, and this is what covers the
    /// reading it asked with having been a moment out of date.
    pub fn take_back(&mut self) -> bool {
        if !self.away() {
            return true;
        }
        // FIRST, and not beside the dup2 below. Anything still in stdout's
        // buffer belongs to the share, so it has to reach the spool before the
        // spool is read; flushed afterwards it would land in a file that is
        // about to be emptied, and be the one line nobody ever sees.
        let _ = std::io::stdout().flush();
        // Read BEFORE anything is put back, so the lines land in the order
        // they were written. Nothing between here and the writes below says
        // anything, so nothing can be written into the gap.
        let spooled = std::fs::read(&self.spool).unwrap_or_default();
        let held = std::mem::take(&mut self.held);
        let mut drained = false;
        let mut not_yet = false;
        for h in held {
            let mut f = match std::fs::OpenOptions::new().create(true).append(true).open(&h.was) {
                Ok(f) => f,
                // THE CARD IS NOT BACK YET. launcher.log's own directory goes
                // with the card: with the mount gone, /mnt/onboard is an
                // ordinary empty directory on p1 and there is no
                // libra2-linux/log under it to append to. That is a wait, not
                // a fault, and it is said once below rather than here, where
                // it would be said once per descriptor per pass.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    self.held.push(h);
                    not_yet = true;
                    continue;
                }
                Err(e) => {
                    // A card that IS mounted and still will not take the
                    // descriptor. Still redirected, so this line goes to the
                    // spool, which is where the reader will be sent to look
                    // for it.
                    self.lines += 1;
                    say!(
                        "libra2-launcher2: usb: cannot put fd {} back on {}: {e} - it is still \
                         writing to {}",
                        h.fd,
                        h.was.display(),
                        self.spool.display()
                    );
                    self.held.push(h);
                    continue;
                }
            };
            if !drained && !spooled.is_empty() {
                let head = format!(
                    "{} libra2-launcher2: usb: what follows was written while the card was on \
                     a computer, from {}\n",
                    crate::log::line(),
                    self.spool.display()
                );
                if let Err(e) = f.write_all(head.as_bytes()).and_then(|()| f.write_all(&spooled)) {
                    say!(
                        "libra2-launcher2: usb: {} could not be appended to {}: {e} - the lines \
                         are still in the spool",
                        self.spool.display(),
                        h.was.display()
                    );
                } else {
                    drained = true;
                }
            }
            // SAFETY: as above, and `f` is dropped after the dup2, which
            // leaves the duplicate on h.fd and closes only the temporary.
            if unsafe { libc::dup2(f.as_raw_fd(), h.fd) } < 0 {
                say!(
                    "libra2-launcher2: usb: fd {} could not be put back on {}: {}",
                    h.fd,
                    h.was.display(),
                    std::io::Error::last_os_error()
                );
                self.held.push(h);
            }
        }
        if drained {
            // Emptied rather than removed: the path stays the same across the
            // next share, and a second take back must not repeat these lines.
            if let Err(e) = std::fs::write(&self.spool, b"") {
                say!(
                    "libra2-launcher2: usb: {} could not be emptied, so its lines may come back \
                     twice: {e}",
                    self.spool.display()
                );
            }
        }
        if not_yet {
            self.not_back_yet();
        }
        if self.away() {
            return false;
        }
        // Home, so the next stretch away is entitled to its own line.
        self.waited = false;
        self.lines = 0;
        say!("libra2-launcher2: usb: the launcher's own log is back on the card");
        true
    }
}

// -------------------------------------------------------- the state machine

/// Where the page is.
///
/// Five, and none of them is drawn in grey or left out: they differ from one
/// another in their words and in which action is on the glass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// The page has just been opened and the first `status` is out. There is
    /// nothing to press yet, because the launcher does not yet know whether
    /// this device is already handing its card over.
    Opening,
    /// The card is on the device. This is the page that offers to hand it over.
    Ready,
    /// The card is on the computer.
    Shared,
    /// The card is not on this device, and it is not on a computer either.
    ///
    /// ROUND 68D, AND IT IS THE STATE THE BENCH SAT IN. The share ends the
    /// instant the computer ejects the drive; the card is mounted again
    /// afterwards, by a successful `unshare` or by `libra2-usb watch`. Between
    /// the two there is nothing shared and no card here, and until this round
    /// the page read that as Ready and offered Connect - the one press that
    /// would have handed the card over a second time, with no way to ask for
    /// it back. See [`away`].
    Away,
    /// There is no helper on this device.
    Missing,
}

/// Is the card away from this device, as the helper last answered?
///
/// THE CARD, AND NOT THE DRIVE, which is the whole of round 68d. `storage`
/// says where the SHARE is and it goes idle the moment the computer ejects;
/// `card` says where the CARD is and it stays `unmounted` until something
/// mounts it again. A page keyed on the first offers Connect in the gap
/// between them.
///
/// THE RECORD COUNTS TOO. `paused` is the helper's own list of what it stood
/// down for the share, written before it stopped anything and cleared by the
/// `unshare` that starts them again. A record still on disk is a share that
/// has not been undone, whatever the other two keys say, and Done is what
/// undoes it.
///
/// A card that is MISSING is not away: there is no card in the device at all,
/// which is a reading in a row and not a handover in progress, and the page
/// goes on offering the press exactly as it did (DEVIATIONS 242).
fn away(status: &Status) -> bool {
    status.card == Card::Unmounted || !status.paused.is_empty()
}

/// Everything the page is drawn from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    pub stage: Stage,
    pub status: Status,
    /// The one run of the helper that is out, if any. One at a time: two of
    /// these racing would be two answers about one card.
    pub running: Option<Job>,
    /// The helper's own sentence off stdout, from the run that made this true.
    /// Empty when the page is not showing the result of one.
    pub line: String,
    /// The helper's own last line, when it refused.
    pub notice: String,
    /// The stranded record this page has already said out loud.
    ///
    /// A daemon left stood down with nothing shared is worth a line and is not
    /// worth a line every two seconds, which is what it was: the bench found
    /// that state lasting minutes and the poll saying it about seventy times
    /// (round 68c). It is said again the moment the record changes, and after
    /// it has been clear, so nothing is lost by saying it once.
    stranded: Vec<String>,
    /// The card came back during this visit, whoever brought it.
    ///
    /// ONE BUTTON, ONE PLACE, AND IT MUST NOT SWAP UNDER A FINGER (bench, 7
    /// September 2026). The reader ejects on the computer and reaches for
    /// Done; the watcher has already brought the card home, the poll has
    /// already relabelled the button, and the tap lands on Connect and hands
    /// the card over again. So a card that has come home during a visit ends
    /// the visit: the page says the card is back, the one action is Done and
    /// it leaves the page, and Connect is offered again on the next visit.
    /// Whether the reader's own Done or the computer's eject brought it back
    /// makes no difference to what they want to press next.
    home: bool,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            stage: Stage::Opening,
            status: Status::default(),
            running: None,
            line: String::new(),
            notice: String::new(),
            stranded: Vec::new(),
            home: false,
        }
    }
}

impl Page {
    pub fn new() -> Page {
        Page::default()
    }

    /// The reader has opened the page. Says whether `status` should be run.
    ///
    /// A VISIT DOES NOT START AGAIN, and this is the one place this page is the
    /// opposite of `kobo::Page`. Back there a visit resets the arming, because
    /// what a stale page could do is erase the device. Here the state is not
    /// the launcher's at all: it is where the card physically is, and a page
    /// that forgot it and re-offered to hand over a card that is already on a
    /// computer would be offering something the helper is about to refuse. So
    /// the page keeps what it knows and asks again.
    ///
    /// The one state that asks nothing is a device with no helper on it: there
    /// is nothing to ask and the page already has its sentence.
    ///
    /// What a visit DOES start again is the offer: a card that came home on
    /// the last visit is a card this visit may hand over (see `home`).
    pub fn opened(&mut self) -> bool {
        self.home = false;
        self.stage != Stage::Missing
    }

    /// Note that a run has started.
    ///
    /// A POLL DOES NOT CLEAR THE NOTICE. The reader is told to close what they
    /// are reading and try again; the page then asks `status` two seconds later
    /// because section 15 says to, and a `began` that cleared the notice on
    /// every poll would take the sentence off the glass before they had read
    /// it. A run the READER asked for clears it, because that is a fresh
    /// question and the old answer is no longer the answer.
    pub fn began(&mut self, job: Job) {
        if job.asked_for() {
            self.notice.clear();
        }
        self.running = Some(job);
    }

    /// A run has ended. This is the whole state machine.
    pub fn finished(&mut self, ok: bool, stdout: &str, stderr: &str) {
        let Some(job) = self.running.take() else {
            say!("libra2-launcher2: usb: a helper finished that nothing had started");
            return;
        };
        match job {
            Job::Status => {
                if ok {
                    self.adopt(parse_status(stdout));
                } else {
                    // `status` always answers, so a failure here is the helper
                    // not being able to read the machine at all. Said out loud
                    // rather than papered over, and the page falls back to the
                    // state it can still offer something from.
                    self.notice = reason(stderr);
                    self.status = Status::default();
                    self.stage = Stage::Ready;
                    self.line.clear();
                }
            }
            Job::Share => {
                if ok {
                    self.stage = Stage::Shared;
                    self.line = told(stdout);
                } else {
                    // Nothing moved. Every refusal in the helper puts the card
                    // and the log back where it found them before it says why
                    // (docs/apps.md section 15), so the page stays exactly where
                    // it was and carries the sentence.
                    self.notice = reason(stderr);
                }
            }
            Job::Unshare => {
                if ok {
                    self.stage = Stage::Ready;
                    self.line = told(stdout);
                    self.home = true;
                } else {
                    // The one refusal that is the host's: the computer still has
                    // the drive mounted and the kernel will not eject it. The
                    // card is still over there, so the page is too - and the
                    // stage is not touched here, which is round 68d's second
                    // item: the button that was Done a moment ago is still
                    // Done, and the sentence under it says how to make the
                    // next press work.
                    self.notice = refused_done(stderr);
                }
            }
        }
    }

    /// Take a fresh `status` and let it move the page.
    ///
    /// THE DRIVE IS THE FACT. The helper reads the share out of the kernel
    /// rather than out of a state file of its own, so what comes back here is
    /// where the card really is, whoever put it there. That is what makes an
    /// eject on the computer reach this page at all: `libra2-usb watch` takes
    /// the card back without telling anybody, and the next poll simply finds
    /// the drive idle.
    fn adopt(&mut self, status: Status) {
        let was = self.stage;
        // THREE READINGS AND NOT TWO (round 68d). The drive says where the
        // share is; the card and the helper's record say where the card is.
        // Only a card that is here is a card this page may offer to hand over.
        self.stage = if status.storage == Storage::Shared {
            Stage::Shared
        } else if away(&status) {
            Stage::Away
        } else {
            Stage::Ready
        };
        self.status = status;
        // A DAEMON LEFT STOOD DOWN WITH NOTHING SHARED IS A HELPER THAT DIED.
        //
        // The helper writes its record BEFORE it stops anything, so a name in
        // it while the card is here means either a `share` that was killed
        // between the record and the stop - in which case the daemon is still
        // running and the next `unshare` puts the record right - or one that
        // really was stopped and never started again. Neither is a state this
        // page has words for, and `paused_line` deliberately says nothing off
        // the shared page; this is where it is said instead, once per answer
        // that has it, rather than never (DEVIATIONS 369).
        //
        // ONCE PER STRETCH AND NOT ONCE PER POLL (round 68c). It was written
        // as "once per answer that has it", and the bench found the answer
        // that has it arriving every two seconds for minutes on end, so the
        // diagnostic was most of what filled the spool it was being written
        // into. Remembering the record it named is enough: a record that
        // changes, or that goes away and comes back, says it again.
        if self.stage != Stage::Shared && !self.status.paused.is_empty() {
            if self.stranded != self.status.paused {
                self.stranded.clone_from(&self.status.paused);
                say!(
                    "libra2-launcher2: usb: nothing is shared and the helper's record still \
                     names {:?} as paused - the next successful unshare is what clears it",
                    self.status.paused
                );
            }
        } else {
            self.stranded.clear();
        }
        // The sentence belonged to the state it was printed in. A card that has
        // come back on its own must not carry "The card is on the computer now"
        // under it.
        //
        // AND NEITHER MUST THE REFUSAL (round 68d item 3). A poll does not
        // clear a notice - the reader is being told to close a book and try
        // again, and a page that wiped it two seconds later would take the
        // sentence off the glass before it had been read (see `began`). But a
        // poll that finds the state has MOVED is a different thing: "The
        // computer has not finished with the drive" is about a drive the
        // computer has since let go, and leaving it up over a page that now
        // offers something else is the page lying in the other direction.
        //
        // The one move that is worth a sentence of its own is the card coming
        // home without this launcher asking, which is what `libra2-usb watch`
        // does. Not on the way IN to the page: `Opening` to `Ready` is the
        // first answer arriving, and "the card is back" about a card that
        // never left would be news of nothing. The sentence goes where the
        // share's own report stood, and the visit is over (see `home`): the
        // button under the reader's finger reads Done, and leaves.
        if self.stage != was {
            self.line.clear();
            self.notice.clear();
            if self.stage == Stage::Ready && was != Stage::Opening {
                self.line = BACK_ON_ITS_OWN.to_string();
                self.home = true;
            }
        }
        if self.stage != Stage::Ready {
            self.home = false;
        }
    }

    /// The helper is not on this device. Not an error and not a blank page.
    pub fn absent(&mut self) {
        self.stage = Stage::Missing;
        self.running = None;
        self.status = Status::default();
        self.line.clear();
        self.notice.clear();
        self.stranded.clear();
    }

    pub fn shared(&self) -> bool {
        self.stage == Stage::Shared
    }

    /// Is the card mounted on this device, as the helper last answered?
    ///
    /// NOT THE OPPOSITE OF `shared`, and round 68c is the whole of why. There
    /// is a third state and the bench sat in it for minutes: the computer has
    /// ejected the drive, so nothing is shared, and the card has not been
    /// mounted again yet, so it is not here either. Anything that has to wait
    /// for the card itself - the launcher's own log, first of all - asks this
    /// rather than asking whether the share is over, because a share being
    /// over is not the card being back.
    ///
    /// A reading and not a stat: it is the last `status` the poll took, which
    /// is at most about two seconds old and can be older after a verb that
    /// moved something. Every caller has to be safe with it a moment out of
    /// date, which is what `Spool::take_back` is careful about.
    pub fn card_is_here(&self) -> bool {
        self.status.card == Card::Mounted
    }

    // --- what may be pressed --------------------------------------------------

    /// May the launcher run `share` on this press?
    ///
    /// The stage, and not a second copy of it in `.slint`. A share while one is
    /// already out would be a second child asking the same question of the same
    /// card; a share while the card is already over there is a question the
    /// helper answers with a refusal the reader did not need to see.
    pub fn can_share(&self) -> bool {
        self.stage == Stage::Ready && !self.home && self.running != Some(Job::Share)
    }

    /// May the launcher run `unshare`?
    ///
    /// FOR AS LONG AS THE CARD IS AWAY, and not only while the drive is shared
    /// (round 68d). `unshare` has a branch for a share that is already over -
    /// it mounts the card and clears the record - and that branch is exactly
    /// what the bench needed and could not reach, because the one button on
    /// offer was the one that hands the card over again.
    pub fn can_take_back(&self) -> bool {
        matches!(self.stage, Stage::Shared | Stage::Away) && self.running != Some(Job::Unshare)
    }

    // --- what is on the glass -------------------------------------------------

    /// The three sentences, and only on the page they belong to.
    ///
    /// They go the moment the card is over there, because what the page is then
    /// is a report of where the card is rather than an explanation of what
    /// pressing something would do. The rule is here rather than in the .slint
    /// so that the body and the shared page's sentence cannot come to be on the
    /// glass together.
    pub fn body(&self) -> &'static [&'static str] {
        match self.stage {
            Stage::Ready if self.home => &[],
            Stage::Opening | Stage::Ready => &BODY,
            Stage::Shared | Stage::Away | Stage::Missing => &[],
        }
    }

    /// The band over the block of prose, or nothing.
    ///
    /// HERE AND NOT IN THE `.slint`, for the reason every other word on this
    /// page is here: the file that draws must not hold a second copy of which
    /// state it is drawing. It was two conditions in `screens.slint` - a band
    /// for the body and a band for the share - and round 68d's third state
    /// belongs to neither of them.
    pub fn heading(&self) -> &'static str {
        match self.stage {
            Stage::Ready if self.home => "Where the Card Is",
            Stage::Opening | Stage::Ready => "What Happens",
            Stage::Shared => "On the Computer",
            Stage::Away => "Where the Card Is",
            Stage::Missing => "",
        }
    }

    /// The one sentence under the body, when the state has one.
    ///
    /// While the card is over there it is THE HELPER'S OWN, unedited but for
    /// the capital and stop the shared shaper puts on, per docs/apps.md
    /// sections 13 to 15. [`ON_THE_COMPUTER`] stands in only when there is no
    /// such line, and [`NO_HELPER`] is the launcher's own for a device that
    /// cannot do this at all.
    pub fn statement(&self) -> String {
        match self.stage {
            Stage::Shared => {
                if self.line.is_empty() {
                    ON_THE_COMPUTER.to_string()
                } else {
                    self.line.clone()
                }
            }
            // The launcher's own, because there is no line of the helper's for
            // this state: nothing has just run, and the run that took the card
            // away said its piece about a share that has since ended. See
            // NOT_BACK_YET.
            Stage::Away => NOT_BACK_YET.to_string(),
            Stage::Missing => NO_HELPER.to_string(),
            // The card is home: the helper's line from the Done that brought
            // it, or the page's own when the computer's eject did.
            Stage::Ready if self.home => self.line.clone(),
            Stage::Opening | Stage::Ready => String::new(),
        }
    }

    /// The cable, in the reader's words.
    ///
    /// Drawn on both pages, and it earns its place on both: before the reader
    /// presses anything it is the answer to "have I plugged it in yet", which
    /// is what the helper's fifth check refuses on; after they have, it is the
    /// half of the state this device can still see once the card has gone.
    pub fn cable(&self) -> &'static str {
        match self.stage {
            Stage::Opening | Stage::Missing => "",
            _ => match self.status.cable {
                Cable::Connected => "Connected",
                Cable::Disconnected => "Not connected",
                Cable::Unknown => "Not known",
            },
        }
    }

    /// Where the card is, in the reader's words.
    ///
    /// The DRIVE first and the card second, because the drive is what the
    /// kernel was asked and the card's own word only qualifies it: a card that
    /// is not mounted here and is not on a computer either is a card that is not
    /// there, whatever it says about the mount.
    pub fn card(&self) -> &'static str {
        match self.stage {
            Stage::Opening | Stage::Missing => "",
            _ => match (self.status.storage, self.status.card) {
                (Storage::Shared, _) => "On the computer",
                (_, Card::Mounted) => "On the device",
                (_, Card::Unmounted) => "Not ready",
                (_, Card::Missing) => "Not there",
            },
        }
    }

    /// The action that hands the card over, or nothing when there is none.
    pub fn offer(&self) -> &'static str {
        match self.stage {
            Stage::Ready if self.home => "",
            Stage::Ready if self.running == Some(Job::Share) => "Connecting",
            Stage::Ready => "Connect",
            _ => "",
        }
    }

    /// The action that takes it back.
    ///
    /// ON BOTH PAGES THE CARD IS AWAY FROM (round 68d). The word does not
    /// change when the computer ejects, because what the reader has to do does
    /// not change: the card is still not on this device and Done is still what
    /// brings it back.
    pub fn done(&self) -> &'static str {
        match self.stage {
            Stage::Shared | Stage::Away if self.running == Some(Job::Unshare) => "Taking it back",
            Stage::Shared | Stage::Away => "Done",
            _ => "",
        }
    }

    /// What of this device's own is off while the card is away, in one
    /// sentence, or nothing.
    ///
    /// A CONSEQUENCE OF THE SHARE AND THEREFORE PART OF WHAT THE SHARED PAGE
    /// REPORTS. `libra2-usb share` stops any daemon of ours that was holding
    /// the card open and starts it again when the card comes back (DEVIATIONS
    /// 369); today that is `libra2-orientd`, whose log lives on the card, so a
    /// reader standing at a computer finds their screen has stopped following
    /// the device. Saying so is the difference between a device that is doing
    /// something deliberate and one that has quietly broken.
    ///
    /// ONLY ON THE SHARED PAGE. The value can be non-empty in any state - the
    /// helper writes its record before it stops anything, so a helper killed in
    /// the middle leaves a name behind - but that is a fault rather than a
    /// state this page has words for, and `Page::finished` says it in the log
    /// instead. A page inventing a sentence for it would be inventing the
    /// remedy with it.
    pub fn paused_line(&self) -> String {
        if self.stage != Stage::Shared {
            return String::new();
        }
        let mut words: Vec<&str> = Vec::new();
        let mut unknown = 0;
        for name in &self.status.paused {
            match daemon_words(name) {
                Some(w) => words.push(w),
                None => unknown += 1,
            }
        }
        if unknown > 0 {
            // Loud, and never printed raw on the glass. The test below holds
            // this module's table against the helper's own list, so reaching
            // here means the helper grew a daemon after this launcher was
            // built.
            say!(
                "libra2-launcher2: usb: the helper paused {unknown} daemon(s) this launcher \
                 has no words for: {:?}",
                self.status.paused
            );
        }
        if words.is_empty() {
            if unknown > 0 {
                return "Some of what this device does by itself is paused while the card is \
                        shared. It all comes back when you tap Done."
                    .to_string();
            }
            return String::new();
        }
        let mut line = joined(&words);
        // The phrases are written lower case because they read that way inside
        // the helper's own sentences too; a sentence has to start somewhere.
        let mut chars = line.chars();
        if let Some(c) = chars.next() {
            line = format!("{}{}", c.to_uppercase(), chars.as_str());
        }
        let verb = if words.len() == 1 { "is" } else { "are" };
        if unknown > 0 {
            return format!(
                "{line} {verb} paused while the card is shared, and so is more of what this \
                 device does by itself. It all comes back when you tap Done."
            );
        }
        format!("{line} {verb} paused while the card is shared, and comes back when you tap Done.")
    }

    /// The way out, drawn as an action rather than left to the chevron in the
    /// two states where there is nothing else on the page to press: no helper,
    /// and a card that has come home this visit. The second is called Done
    /// because Done is the word the reader was reaching for (see `home`).
    pub fn leave(&self) -> &'static str {
        match self.stage {
            Stage::Missing => "Go back",
            Stage::Ready if self.home => "Done",
            _ => "",
        }
    }
}

// --------------------------------------------------------------- the drawing

/// Push the whole of the page at the UI.
///
/// HERE rather than in main.rs, for the reason `wifi::publish` and
/// `kobo::publish` are here: the preview harness and the hit test call this
/// same function, so what the owner is shown is composed by the code the device
/// runs.
pub fn publish(ui: &crate::MainWindow, page: &Page) {
    let body: Vec<slint::SharedString> = page.body().iter().map(|l| (*l).into()).collect();
    ui.set_usb_body(slint::ModelRc::new(slint::VecModel::from(body)));
    ui.set_usb_statement(page.statement().into());
    ui.set_usb_heading(page.heading().into());
    ui.set_usb_notice(page.notice.as_str().into());
    ui.set_usb_cable(page.cable().into());
    ui.set_usb_card(page.card().into());
    ui.set_usb_offer(page.offer().into());
    ui.set_usb_done(page.done().into());
    ui.set_usb_leave(page.leave().into());
    ui.set_usb_paused(page.paused_line().into());
}

#[cfg(test)]
mod tests {
    use super::*;

    // The helper's own output, RECORDED rather than typed out: every fixture
    // below came off mainline/rootfs/usr/sbin/libra2-usb itself, driven the way
    // tests/86-usb-share.sh drives it. The gadget was built by the real
    // /etc/init.d/S05libra2-usbgadget in a configfs tree of ordinary
    // directories, mount, umount, sync, fsck.vfat, fuser and the syslogd init
    // script were stubs, and the holder was a real symlink in a /proc built for
    // the run, so the walk that names koreader is a real readlink.
    //
    // The one thing the recording did differently from tests/86 is the two
    // paths: LIBRA2_USB_PART and LIBRA2_USB_MOUNTPOINT were layout.conf's own
    // /dev/mmcblk0p3 and /mnt/onboard, so the brackets in these sentences carry
    // the strings a reader on a device would see rather than a scratch
    // directory nobody has.
    const STATUS_IDLE: &str = include_str!("../fixtures/usb-status-idle.txt");
    const STATUS_SHARED: &str = include_str!("../fixtures/usb-status-shared.txt");
    const STATUS_HOLDER: &str = include_str!("../fixtures/usb-status-holder.txt");
    // The sixth key, which arrived with DEVIATIONS 369 after the five above
    // were recorded. These two are TRANSCRIBED from cmd_status's own printf
    // calls rather than recorded: re-running the recording rig means the
    // stubbed configfs tree, mount, umount, fsck.vfat, fuser and a /proc built
    // for the run, and that rig lives in tests/ rather than in this crate.
    // Said out loud because every other fixture in this file came off the
    // helper itself. The five-key fixtures above are LEFT AS THEY WERE
    // RECORDED, which also makes them the case for a helper that answers no
    // sixth key at all.
    const STATUS_SHARED_PAUSED: &str =
        include_str!("../fixtures/usb-status-shared-paused.txt");
    const STATUS_PAUSED_STRANDED: &str =
        include_str!("../fixtures/usb-status-paused-stranded.txt");
    // THE STATE THE BENCH SAT IN, 7 September 2026 with build 629 on the
    // device: the computer had ejected the drive and nothing had mounted the
    // card again. Nothing is shared, the card is not here, the record of what
    // was stood down is still on disk, and there are no holders because there
    // is no mount for anything to hold. TRANSCRIBED from cmd_status's own
    // printf calls, for the reason the two above are, and asserted against the
    // real helper in tests/86-usb-share.sh, which drives it into this state
    // and reads the six keys back.
    const STATUS_EJECTED_NOT_BACK: &str =
        include_str!("../fixtures/usb-status-ejected-not-back.txt");
    const SHARE_OK: &str = include_str!("../fixtures/usb-share-ok.txt");
    const SHARE_KOREADER: &str = include_str!("../fixtures/usb-share-koreader.txt");
    const SHARE_NO_CABLE: &str = include_str!("../fixtures/usb-share-no-cable.txt");
    const UNSHARE_OK: &str = include_str!("../fixtures/usb-unshare-ok.txt");
    const UNSHARE_BUSY: &str = include_str!("../fixtures/usb-unshare-busy.txt");

    /// One run, start to finish.
    fn run(p: &mut Page, job: Job, ok: bool, stdout: &str, stderr: &str) {
        p.began(job);
        p.finished(ok, stdout, stderr);
    }

    /// The page as a reader finds it: opened, and the first status in.
    fn ready() -> Page {
        let mut p = Page::new();
        assert!(p.opened(), "opening the page asks the helper what is true");
        run(&mut p, Job::Status, true, STATUS_IDLE, "");
        p
    }

    #[test]
    fn status_reads_the_five_keys() {
        let s = parse_status(STATUS_IDLE);
        assert!(s.gadget);
        assert_eq!(s.cable, Cable::Connected);
        assert_eq!(s.storage, Storage::Idle);
        assert_eq!(s.card, Card::Mounted);
        assert!(s.holders.is_empty(), "the helper writes - for nothing: {:?}", s.holders);

        let s = parse_status(STATUS_SHARED);
        assert_eq!(s.storage, Storage::Shared);
        assert_eq!(s.card, Card::Unmounted);
        assert!(s.holders.is_empty(), "nothing can hold a card that is not mounted");

        let s = parse_status(STATUS_HOLDER);
        assert_eq!(s.holders, vec!["koreader"]);
        assert_eq!(s.card, Card::Mounted);
    }

    #[test]
    fn a_value_this_cannot_read_takes_the_careful_reading() {
        // A drive whose word we do not know is not a drive we may call shared,
        // and a card whose word we do not know is not a card we may call
        // mounted: the state that says "it is safely here" has to be earned.
        let s = parse_status("storage\twibble\ncard\twibble\ncable\twibble\n");
        assert_eq!(s.storage, Storage::Idle);
        assert_eq!(s.card, Card::Missing);
        assert_eq!(s.cable, Cable::Unknown);
        // And a line with no tab in it, or a key we do not know, is skipped
        // rather than taking the rest of the answer with it.
        let s = parse_status("rubbish\ngadget\tready\nwibble\tvalue\ncable\tconnected\n");
        assert!(s.gadget);
        assert_eq!(s.cable, Cable::Connected);
    }

    #[test]
    fn several_holders_come_back_as_several_names() {
        let s = parse_status("holders\tkoreader busybox-term\n");
        assert_eq!(s.holders, vec!["koreader", "busybox-term"]);
    }

    #[test]
    fn the_page_a_reader_finds_is_the_three_sentences_and_one_action() {
        let p = ready();
        assert_eq!(p.stage, Stage::Ready);
        assert_eq!(p.body().len(), 3);
        // The owner's three, in order: where the card goes, what it means that
        // it has gone, and how to give it back.
        assert!(p.body()[0].contains("turns up on the computer"), "{:?}", p.body()[0]);
        assert!(p.body()[1].contains("nothing on this device can read it"), "{:?}", p.body()[1]);
        assert!(p.body()[2].contains("eject the drive on the computer first"), "{:?}", p.body()[2]);
        assert_eq!(p.offer(), "Connect");
        assert!(p.can_share());
        assert_eq!(p.done(), "", "there is nothing to be done with a card that is here");
        assert_eq!(p.leave(), "");
        assert_eq!(p.statement(), "", "the helper has not been asked to do anything yet");
        assert_eq!(p.notice, "");
    }

    #[test]
    fn the_readings_are_the_status_lines_in_the_readers_own_words() {
        let p = ready();
        assert_eq!(p.cable(), "Connected");
        assert_eq!(p.card(), "On the device");
        // "unmounted" and "idle" are words for a program. The line between the
        // helper's words and ours is that a SENTENCE is the helper's and a
        // status key is data, exactly as wifi::state_word treats
        // wpa_supplicant's eleven state words.
        for word in ["unmounted", "mounted", "idle", "shared", "absent"] {
            assert!(!p.cable().to_lowercase().contains(word), "{word}");
            assert!(!p.card().to_lowercase().contains(word), "{word}");
        }
    }

    #[test]
    fn nothing_is_offered_until_the_first_status_answers() {
        // The page cannot know whether this device is already handing its card
        // over until the helper says so, and an invitation drawn before then is
        // an invitation that may be about to be wrong.
        let mut p = Page::new();
        assert_eq!(p.stage, Stage::Opening);
        assert_eq!(p.offer(), "");
        assert_eq!(p.done(), "");
        assert_eq!(p.cable(), "");
        assert_eq!(p.card(), "");
        assert!(!p.can_share());
        assert!(!p.can_take_back());
        // But the body is up, because it is true whatever the answer turns out
        // to be, and a page that arrived blank would flash.
        assert_eq!(p.body().len(), 3);
        p.began(Job::Status);
        assert_eq!(p.running, Some(Job::Status));
        p.finished(true, STATUS_IDLE, "");
        assert_eq!(p.running, None);
        assert_eq!(p.offer(), "Connect");
    }

    #[test]
    fn a_share_that_works_puts_the_helpers_own_sentence_on_the_page() {
        let mut p = ready();
        p.began(Job::Share);
        assert_eq!(p.offer(), "Connecting", "the action says what is happening");
        assert!(!p.can_share(), "and it cannot be started twice");
        p.finished(true, SHARE_OK, "");

        assert_eq!(p.stage, Stage::Shared);
        assert!(p.shared());
        // Word for word what the helper printed, with the capital it already
        // had and the stop the shared shaper puts outside the bracket.
        assert_eq!(
            p.statement(),
            "The card is on the computer now. Eject it there when you are done. \
             (/dev/mmcblk0p3 is the drive, and it can be written to)."
        );
        // And the launcher has no second copy of that sentence.
        assert!(!BODY.iter().any(|b| *b == p.statement()));
        assert_ne!(p.statement(), ON_THE_COMPUTER);
        // The invitation is gone and the way back is up.
        assert_eq!(p.offer(), "");
        assert_eq!(p.done(), "Done");
        assert!(p.can_take_back());
        assert!(!p.can_share());
        assert!(p.body().is_empty(), "the explanation is not on the glass with the report");
    }

    #[test]
    fn the_shared_page_says_what_is_true_even_with_no_line_of_the_helpers() {
        // A reader who walks off this page and comes back, or a launcher that
        // started with the card already on a computer: nothing in this process
        // ever saw the share happen.
        let mut p = Page::new();
        run(&mut p, Job::Status, true, STATUS_SHARED, "");
        assert_eq!(p.stage, Stage::Shared);
        assert_eq!(p.statement(), ON_THE_COMPUTER);
        assert!(p.statement().contains("Eject the drive there"), "it still says what to do");
        assert_eq!(p.done(), "Done");
        assert_eq!(p.cable(), "Connected");
        assert_eq!(p.card(), "On the computer");
    }

    #[test]
    fn a_share_refused_by_an_open_book_is_the_helpers_own_sentence() {
        let mut p = ready();
        run(&mut p, Job::Share, false, "", SHARE_KOREADER);
        // The reader is told what to do, by the program that knows who is
        // holding the card. The launcher has no list of app names and needs
        // none: KO_HOME is on the card, so a running reader app is always a
        // holder by construction (docs/apps.md section 15).
        assert_eq!(
            p.notice,
            "Close what you are reading first, then try again. \
             (koreader is still using /mnt/onboard)."
        );
        assert!(p.notice.starts_with("Close what you are reading first"));
        // Nothing moved: the helper puts the card and the log back before it
        // refuses, so the page is where it was and the action is still there.
        assert_eq!(p.stage, Stage::Ready);
        assert_eq!(p.offer(), "Connect", "a refusal a reader can act on is not a dead end");
        assert!(p.can_share());
        assert_eq!(p.done(), "");
    }

    #[test]
    fn a_share_refused_for_a_cable_that_is_out_says_so_in_the_helpers_words() {
        let mut p = ready();
        run(&mut p, Job::Share, false, "", SHARE_NO_CABLE);
        assert_eq!(
            p.notice,
            "Plug the device into a computer first. (the USB cable is not in one)."
        );
        assert_eq!(p.stage, Stage::Ready);
    }

    #[test]
    fn a_poll_does_not_take_the_sentence_off_the_glass() {
        // Section 15 says poll and do not assume, and this page does, every two
        // seconds. A `began` that cleared the notice on every poll would take
        // "Close what you are reading first" away about a second after the
        // reader was shown it.
        let mut p = ready();
        run(&mut p, Job::Share, false, "", SHARE_KOREADER);
        let said = p.notice.clone();
        assert!(!said.is_empty());
        run(&mut p, Job::Status, true, STATUS_HOLDER, "");
        assert_eq!(p.notice, said, "a poll is not the reader asking a fresh question");
        // The reader pressing again IS a fresh question, so the old answer goes.
        p.began(Job::Share);
        assert_eq!(p.notice, "");
    }

    #[test]
    fn taking_it_back_carries_the_helpers_own_line_too() {
        let mut p = ready();
        run(&mut p, Job::Share, true, SHARE_OK, "");
        p.began(Job::Unshare);
        assert_eq!(p.done(), "Taking it back");
        assert!(!p.can_take_back(), "and it cannot be started twice");
        p.finished(true, UNSHARE_OK, "");

        assert_eq!(p.stage, Stage::Ready);
        assert_eq!(
            p.line,
            "The card is back on the device. \
             (checked, and /dev/mmcblk0p3 is mounted on /mnt/onboard)."
        );
        // The card is home and the visit is over: the helper's report stands
        // where the share's did, the body is not drawn under it, and the one
        // press is the way out. Connect is not re-offered on this visit.
        assert_eq!(p.statement(), p.line);
        assert_eq!(p.heading(), "Where the Card Is");
        assert_eq!(p.body().len(), 0);
        assert_eq!(p.offer(), "");
        assert_eq!(p.done(), "");
        assert_eq!(p.leave(), "Done");
        assert!(!p.can_share());
    }

    #[test]
    fn a_card_that_came_home_ends_the_visit_and_the_next_visit_offers_connect() {
        // THE BENCH, 7 SEPTEMBER 2026. Eject on the computer, reach for Done;
        // the watcher has brought the card home and the poll has relabelled
        // the one button Connect, so the tap that meant Done starts a second
        // share. Neither route home may leave Connect under that finger.
        for by_the_reader in [true, false] {
            let mut p = ready();
            run(&mut p, Job::Share, true, SHARE_OK, "");
            if by_the_reader {
                run(&mut p, Job::Unshare, true, UNSHARE_OK, "");
            } else {
                run(&mut p, Job::Status, true, STATUS_IDLE, "");
            }
            assert_eq!(p.stage, Stage::Ready);
            assert_eq!(p.offer(), "", "by_the_reader={by_the_reader}");
            assert_eq!(p.leave(), "Done", "by_the_reader={by_the_reader}");
            assert!(!p.can_share(), "a stale press cannot share either");
            // The polls that follow do not move it.
            run(&mut p, Job::Status, true, STATUS_IDLE, "");
            assert_eq!(p.leave(), "Done");
            assert_eq!(p.statement(), if by_the_reader { p.line.clone() } else { BACK_ON_ITS_OWN.to_string() });
            // The next visit is a fresh one, and the card is here to hand over.
            assert!(p.opened());
            run(&mut p, Job::Status, true, STATUS_IDLE, "");
            assert_eq!(p.offer(), "Connect");
            assert_eq!(p.leave(), "");
            assert_eq!(p.body().len(), 3);
            assert!(p.can_share());
        }
    }

    #[test]
    fn the_one_refusal_that_is_the_computers_keeps_the_page_where_it_is() {
        let mut p = ready();
        run(&mut p, Job::Share, true, SHARE_OK, "");
        run(&mut p, Job::Unshare, false, "", UNSHARE_BUSY);
        // The helper's own sentence, and after it the one line of the page's
        // own that round 68d adds: the helper says to eject on the computer,
        // and only the page knows what its own control is called.
        assert_eq!(
            p.notice,
            "The computer has not finished with the drive. Eject it there first. \
             (the host is holding the medium). Then tap Done again."
        );
        // The card is still over there, so the page is too, and Done can be
        // pressed again once the reader has ejected it.
        assert_eq!(p.stage, Stage::Shared);
        assert_eq!(p.done(), "Done");
        assert!(p.can_take_back());
    }

    #[test]
    fn the_reason_is_the_last_line_because_a_shell_can_speak_first() {
        // The recorded refusal has TWO lines in it. The first is busybox
        // failing to write the drive's own attribute, which is what the
        // kernel's -EBUSY looks like from inside a shell redirection; the
        // second is the helper's sentence. A reason taken from the first line
        // would put a path and an errno in front of the reader.
        assert_eq!(UNSHARE_BUSY.lines().count(), 2, "{UNSHARE_BUSY:?}");
        assert!(UNSHARE_BUSY.lines().next().unwrap().contains("Permission denied"));
        assert_eq!(
            reason(UNSHARE_BUSY),
            "The computer has not finished with the drive. Eject it there first. \
             (the host is holding the medium)."
        );
        // And nothing at all is said out loud rather than papered over.
        assert_eq!(reason(""), "The card could not be handed over, and nothing said why.");
    }

    #[test]
    fn a_computer_that_ejects_puts_the_page_back_without_being_told() {
        // There is no signal for an eject: `libra2-usb watch` sees the drive go
        // empty, takes the card back and logs it, and the launcher finds out by
        // asking again. That is the whole reason this page polls.
        let mut p = ready();
        run(&mut p, Job::Share, true, SHARE_OK, "");
        assert!(p.shared());
        run(&mut p, Job::Status, true, STATUS_IDLE, "");
        assert_eq!(p.stage, Stage::Ready);
        assert_eq!(p.card(), "On the device");
        // The sentence that belonged to the share goes with it, rather than
        // sitting under a page that now says the opposite.
        // AND THE PAGE SAYS SO (round 68d item 3), in the launcher's own words
        // because nothing of the helper's ran, and the button does not swap
        // back to Connect under the reader: the visit ends on Done.
        assert_eq!(p.statement(), BACK_ON_ITS_OWN);
        assert_eq!(p.notice, "");
        assert_eq!(p.offer(), "");
        assert_eq!(p.leave(), "Done");
    }

    #[test]
    fn a_visit_keeps_what_the_card_is_doing_rather_than_starting_again() {
        // The opposite of kobo::Page::opened, deliberately. What is remembered
        // here is not an arming the launcher owns: it is where the card
        // physically is, and forgetting it would re-offer a card that is
        // already on somebody's desktop.
        let mut p = ready();
        run(&mut p, Job::Share, true, SHARE_OK, "");
        assert!(p.opened(), "and it asks the helper again on the way in");
        assert_eq!(p.stage, Stage::Shared);
        assert_eq!(p.done(), "Done");
    }

    #[test]
    fn a_cable_that_is_out_is_a_reading_rather_than_a_dead_button() {
        // Nothing is greyed and nothing is withheld (DEVIATIONS 242). The
        // cable's row says what is true, the action is drawn exactly as it is
        // when the cable is in, and the safety is that the helper refuses with
        // a sentence that says what to do.
        let mut p = Page::new();
        run(
            &mut p,
            Job::Status,
            true,
            "gadget\tready\ncable\tdisconnected\nstorage\tidle\ncard\tmounted\nholders\t-\n",
            "",
        );
        assert_eq!(p.cable(), "Not connected");
        assert_eq!(p.offer(), "Connect");
        assert!(p.can_share());
    }

    #[test]
    fn a_device_with_no_card_in_it_says_so_and_still_offers_the_press() {
        let mut p = Page::new();
        run(
            &mut p,
            Job::Status,
            true,
            "gadget\tready\ncable\tconnected\nstorage\tidle\ncard\tmissing\nholders\t-\n",
            "",
        );
        assert_eq!(p.card(), "Not there");
        assert_eq!(p.offer(), "Connect", "the row is not withheld and the button is not grey");
    }

    #[test]
    fn a_status_that_fails_is_the_helpers_sentence_and_not_a_blank_page() {
        let mut p = ready();
        run(&mut p, Job::Status, false, "", "libra2-usb: This device is not set up to connect to a computer. (no /etc/libra2-linux/layout.conf)\n");
        assert_eq!(
            p.notice,
            "This device is not set up to connect to a computer. \
             (no /etc/libra2-linux/layout.conf)."
        );
        assert_eq!(p.stage, Stage::Ready);
        assert_eq!(p.card(), "Not there", "nothing is claimed that was not read");
    }

    #[test]
    fn a_device_with_no_helper_on_it_says_that_plainly() {
        let mut p = Page::new();
        p.absent();
        assert_eq!(p.stage, Stage::Missing);
        let s = p.statement();
        assert!(s.contains("cannot hand its card to a computer"), "{s:?}");
        assert!(s.contains("Wi Fi"), "and what a reader can do instead: {s:?}");
        assert_eq!(p.offer(), "", "nothing is offered that cannot be done");
        assert_eq!(p.done(), "");
        assert_eq!(p.cable(), "", "and nothing is reported that was never read");
        assert_eq!(p.card(), "");
        assert!(p.body().is_empty(), "there is nothing to explain");
        assert!(!p.can_share());
        assert!(!p.can_take_back());
        assert_eq!(p.leave(), "Go back");
        // And a second visit does not go looking for it again, which would be a
        // page that flickered between two sentences.
        assert!(!p.opened());
        assert_eq!(p.stage, Stage::Missing);
    }

    #[test]
    fn nothing_the_launcher_says_here_talks_like_an_engineer() {
        // The round 7e rule, over the sentences and labels this module owns.
        // The helper's own lines are exempt by contract and are not checked:
        // where they talk like an engineer the fix is in the helper, which is
        // the whole of DEVIATIONS 319 and 325.
        let mut ours: Vec<String> = BODY.iter().map(|s| (*s).to_string()).collect();
        ours.push(ON_THE_COMPUTER.to_string());
        ours.push(NO_HELPER.to_string());
        ours.push(NOT_BACK_YET.to_string());
        ours.push(BACK_ON_ITS_OWN.to_string());
        ours.push(TRY_DONE_AGAIN.to_string());
        ours.push(refusal("KOReader"));
        {
            let mut paused = Page::new();
            paused.began(Job::Status);
            paused.finished(true, STATUS_SHARED_PAUSED, "");
            ours.push(paused.paused_line());
        }
        let mut p = Page::new();
        for stage in [Stage::Ready, Stage::Shared, Stage::Away, Stage::Missing] {
            p.stage = stage;
            ours.push(p.offer().to_string());
            ours.push(p.done().to_string());
            ours.push(p.leave().to_string());
            ours.push(p.cable().to_string());
            ours.push(p.card().to_string());
            // The band is the launcher's own too, and it is drawn in the same
            // capitals the rest of this page's bands are.
            ours.push(p.heading().to_string());
        }
        for word in [
            "kernel", "gadget", "configfs", "lun", "mmcblk", "partition", "unmount", "umount",
            "mount", "syslogd", "sysfs", "usb", "driver", "medium", "filesystem", "fat",
        ] {
            for s in &ours {
                assert!(
                    !s.to_lowercase()
                        .split(|c: char| !c.is_ascii_alphanumeric())
                        .any(|t| t == word),
                    "{word:?} reaches the glass in the launcher's own words: {s:?}"
                );
            }
        }
        assert!(ours.iter().filter(|s| !s.is_empty()).count() >= 10, "{ours:?}");
    }

    #[test]
    fn the_sixth_key_is_read_and_said_in_the_readers_own_words() {
        // Before this, `paused` fell through to the unknown-key arm and the
        // launcher logged "status says paused, which is not a key" once every
        // two seconds for as long as the page was open (DEVIATIONS 369's last
        // paragraph).
        let s = parse_status(STATUS_SHARED_PAUSED);
        assert_eq!(s.paused, vec!["libra2-orientd".to_string()]);
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_SHARED_PAUSED, "");
        assert!(p.shared());
        assert_eq!(
            p.paused_line(),
            "The orientation sensor is paused while the card is shared, and comes back when \
             you tap Done."
        );
        // The program's name is never on the glass: it is a word for a program,
        // which is the whole reason status lines are said in our words and
        // sentences are not.
        assert!(!p.paused_line().contains("libra2-orientd"), "{}", p.paused_line());
        // And it names the same control the page draws to bring it back.
        assert!(p.paused_line().contains(p.done()), "{}", p.paused_line());
    }

    #[test]
    fn nothing_paused_is_no_line_at_all() {
        // The ordinary share. `holders` was empty, so the helper stopped
        // nothing and there is nothing to report.
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_SHARED, "");
        assert!(p.shared());
        assert_eq!(p.status.paused, Vec::<String>::new(), "five keys is not an error");
        assert_eq!(p.paused_line(), "");
    }

    #[test]
    fn the_line_belongs_to_the_shared_page_and_to_no_other() {
        // A record left behind with nothing shared is a helper that died in the
        // middle. It is a fault rather than a state this page has words for, so
        // it is said in the log by `adopt` and nowhere on the glass: a page
        // that invented a sentence for it would be inventing the remedy too.
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_PAUSED_STRANDED, "");
        assert!(!p.shared(), "the card is here");
        assert_eq!(p.status.paused, vec!["libra2-orientd".to_string()]);
        assert_eq!(p.paused_line(), "");
    }

    #[test]
    fn the_card_can_be_neither_shared_nor_here_and_that_is_a_third_state() {
        // ROUND 68c, AND IT IS THE STATE THE BENCH SAT IN FOR MINUTES. The
        // computer ejected the drive, so the share is over the instant the
        // gadget's medium goes; the card is mounted again afterwards, by a
        // successful unshare or by the watcher, and neither had happened. A
        // launcher that reads "not shared" as "the card is back" acts on it
        // and is wrong for the whole of the gap.
        let mut p = Page::new();
        run(&mut p, Job::Status, true, STATUS_EJECTED_NOT_BACK, "");
        assert!(!p.shared(), "the drive is idle, so the share is over");
        assert!(!p.card_is_here(), "and the card is not mounted, so it is not back either");
        assert_eq!(p.status.storage, Storage::Idle);
        assert_eq!(p.status.card, Card::Unmounted);
        assert_eq!(p.status.paused, vec!["libra2-orientd", "libra2-powerd"]);
        assert!(p.status.holders.is_empty(), "nothing can hold a card that is not mounted");
        // The page says what is true and offers the one press there is.
        //
        // ROUND 68D INVERTED THE LAST TWO OF THESE, and that inversion is this
        // round's first item. Until it, a page in this state offered Connect -
        // the one press that would have handed a card that was already away
        // over a second time - and offered nothing at all that could ask for
        // it back. That is what the bench met on 7 September 2026, and the
        // card had to be recovered by running `libra2-usb unshare` over ssh.
        assert_eq!(p.stage, Stage::Away);
        assert_eq!(p.card(), "Not ready");
        assert_eq!(p.offer(), "", "Connect is offered only when the card is on the device");
        assert_eq!(p.done(), "Done");
        assert!(p.can_take_back());
        assert!(!p.can_share());
        assert_eq!(p.paused_line(), "", "and it invents no sentence for a record left behind");

        // The other two answers, held against it: a card that is here is here,
        // and a card on a computer is neither.
        let mut here = Page::new();
        run(&mut here, Job::Status, true, STATUS_IDLE, "");
        assert!(here.card_is_here());
        assert!(!here.shared());
        let mut over_there = Page::new();
        run(&mut over_there, Job::Status, true, STATUS_SHARED, "");
        assert!(over_there.shared());
        assert!(!over_there.card_is_here(), "it is on the computer, not on this device");
    }

    #[test]
    fn the_button_is_done_for_as_long_as_the_card_is_away_whatever_the_drive_says() {
        // ROUND 68D ITEM 1, AS A TABLE. Three answers the helper can give and
        // one rule over them: the button is DONE while the card is away from
        // this device, and CONNECT only while it is on it. What `storage` says
        // decides which words go above the button and nothing else, because
        // the drive going idle is the SHARE ending and the share ending is not
        // the card being back.
        //
        // Each row is the whole page: the word on the control, the band, and
        // the sentence under the band, so a change to any one of the three has
        // to be argued for here.
        let table: [(&str, &str, &str, &str, &str); 3] = [
            // shared: the card is on a computer.
            (
                STATUS_SHARED,
                "",
                "Done",
                "On the Computer",
                "The card is on the computer. Eject the drive there when you have finished, \
                 then tap Done.",
            ),
            // idle, and the card still away: the computer has ejected and
            // nothing has mounted the card again.
            (
                STATUS_EJECTED_NOT_BACK,
                "",
                "Done",
                "Where the Card Is",
                "The card is not back on this device yet. Tap Done to bring it back.",
            ),
            // mounted: the card is here, and this is the only row that offers
            // to hand it over.
            (STATUS_IDLE, "Connect", "", "What Happens", ""),
        ];
        for (status, offer, done, heading, statement) in table {
            let mut p = Page::new();
            run(&mut p, Job::Status, true, status, "");
            assert_eq!(p.offer(), offer, "offer, for {status:?}");
            assert_eq!(p.done(), done, "done, for {status:?}");
            assert_eq!(p.heading(), heading, "heading, for {status:?}");
            assert_eq!(p.statement(), statement, "statement, for {status:?}");
            // One action at a time, always: the two are drawn in the same
            // place on the glass and a state with both would put one over the
            // other.
            assert!(
                p.offer().is_empty() || p.done().is_empty(),
                "two actions in one state, for {status:?}"
            );
            // And the explanation of what Connect does is on the one page that
            // offers it.
            assert_eq!(p.body().is_empty(), offer.is_empty(), "body, for {status:?}");
        }
    }

    #[test]
    fn the_record_of_a_share_still_on_disk_is_a_card_that_is_away() {
        // The other half of round 68d's gate, and the belt to the card key's
        // brace. `paused` is written by the helper BEFORE it stops anything
        // and cleared by the unshare that starts them again, so a record still
        // on disk is a share nobody has undone - and Done is what undoes it,
        // whatever the other two keys have to say.
        let mut p = Page::new();
        run(&mut p, Job::Status, true, STATUS_PAUSED_STRANDED, "");
        assert_eq!(p.status.card, Card::Mounted, "the card is mounted in this answer");
        assert_eq!(p.status.storage, Storage::Idle, "and nothing is shared");
        assert_eq!(p.status.paused, vec!["libra2-orientd"]);
        assert_eq!(p.stage, Stage::Away);
        assert_eq!(p.done(), "Done");
        assert_eq!(p.offer(), "");
        // A CARD THAT IS MISSING IS NOT A CARD THAT IS AWAY. There is no card
        // in the device at all, which is a reading in a row rather than a
        // handover half done, and the press is drawn exactly as it always was
        // (DEVIATIONS 242).
        let mut none = Page::new();
        run(
            &mut none,
            Job::Status,
            true,
            "gadget\tready\ncable\tconnected\nstorage\tidle\ncard\tmissing\nholders\t-\n",
            "",
        );
        assert_eq!(none.stage, Stage::Ready);
        assert_eq!(none.card(), "Not there");
        assert_eq!(none.offer(), "Connect");
        assert_eq!(none.done(), "");
    }

    #[test]
    fn a_done_the_computer_refuses_says_why_and_stays_done() {
        // ROUND 68D ITEM 2, AND IT IS THE BENCH'S OWN SEQUENCE. The computer
        // had not finished ejecting, the kernel would not take the eject, and
        // the page then swapped its button back to Connect - so the one thing
        // on offer was the thing that hands the card over again.
        let mut p = ready();
        run(&mut p, Job::Share, true, SHARE_OK, "");
        // The status the launcher asks for the moment a share lands, because
        // the readings under it are stale the instant something moved.
        run(&mut p, Job::Status, true, STATUS_SHARED, "");
        assert_eq!(p.done(), "Done");
        p.began(Job::Unshare);
        assert_eq!(p.done(), "Taking it back");
        assert_eq!(p.notice, "", "the reader asking again clears the last answer");
        p.finished(false, "", UNSHARE_BUSY);

        // Nothing moved: the helper refuses before it changes anything, so the
        // status the page is drawn from is exactly what it was.
        assert_eq!(p.stage, Stage::Shared);
        assert_eq!(p.status.storage, Storage::Shared);
        assert_eq!(p.card(), "On the computer");
        // The button did not change, so the reader can eject and press it
        // again.
        assert_eq!(p.done(), "Done");
        assert!(p.can_take_back());
        assert_eq!(p.offer(), "", "and Connect is not what a card on a computer needs");
        // The helper's own sentence, word for word, with one line of the
        // page's own after it naming the control to press next.
        assert_eq!(
            p.notice,
            "The computer has not finished with the drive. Eject it there first. \
             (the host is holding the medium). Then tap Done again."
        );
        assert!(p.notice.contains(p.done()), "{}", p.notice);
        // A POLL DOES NOT TAKE IT OFF THE GLASS while the state has not moved,
        // which is the state a reader is in for the few seconds a Finder eject
        // takes.
        let said = p.notice.clone();
        for _ in 0..5 {
            run(&mut p, Job::Status, true, STATUS_SHARED, "");
            assert_eq!(p.notice, said, "a poll is not the reader asking a fresh question");
            assert_eq!(p.done(), "Done");
        }
    }

    #[test]
    fn only_the_refusal_a_reader_can_clear_is_told_to_press_done_again() {
        // The helper refuses an unshare for several reasons and this line is
        // the answer to exactly one of them. A card that would not come back
        // is not fixed by pressing the same control a second time, and telling
        // somebody it is would be the page inventing a remedy.
        assert!(refused_done(UNSHARE_BUSY).ends_with(TRY_DONE_AGAIN), "{UNSHARE_BUSY:?}");
        // The helper's other refusal on this verb, transcribed from
        // cmd_unshare's own `die`: the card came away from the computer and
        // would not mount here. Pressing Done again does nothing for it, and
        // the helper's own sentence already says what would.
        let wont_mount = "libra2-usb: The card would not come back. Connect to a computer and \
                          check the card there. (checked, and mounting /dev/mmcblk0p3 on \
                          /mnt/onboard did not work)\n";
        let said = refused_done(wont_mount);
        assert!(said.starts_with("The card would not come back."), "{said}");
        assert!(!said.contains(TRY_DONE_AGAIN), "{said}");
        // And the marker is the helper's own string, held against the helper
        // itself the way `daemon_words` is: a bracket reworded there without
        // this being changed would take the line off the one refusal that
        // needs it, silently.
        let helper = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../rootfs/usr/sbin/libra2-usb"),
        )
        .expect("mainline/rootfs/usr/sbin/libra2-usb");
        assert!(
            helper.contains(HOST_HOLDING),
            "the helper no longer says {HOST_HOLDING:?}, so a refused Done says nothing about \
             what to do next"
        );
    }

    #[test]
    fn a_late_eject_moves_the_page_on_by_itself_and_the_stale_refusal_goes() {
        // ROUND 68D ITEM 3. The reader taps Done, the computer has not
        // finished, and the refusal goes up. A few seconds later the host
        // finishes its own eject: the drive goes idle and the card is still
        // not back. Nothing pressed anything, so the only thing that can
        // notice is the poll.
        let mut p = ready();
        run(&mut p, Job::Share, true, SHARE_OK, "");
        run(&mut p, Job::Unshare, false, "", UNSHARE_BUSY);
        assert!(p.notice.starts_with("The computer has not finished"));

        run(&mut p, Job::Status, true, STATUS_EJECTED_NOT_BACK, "");
        assert_eq!(p.stage, Stage::Away);
        // The rows moved, which is what the reader is standing there watching.
        assert_eq!(p.card(), "Not ready");
        // The refusal was about a drive the computer has since let go, so it
        // is not left sitting over a page that now says something else.
        assert_eq!(p.notice, "", "a state that has moved takes its old sentence with it");
        assert_eq!(p.statement(), NOT_BACK_YET);
        assert_eq!(p.done(), "Done", "and the press that ends it is still there");

        // AND THE WATCHER GETS THERE FIRST. `libra2-usb watch` mounts the card
        // the moment the drive empties and tells nobody, so the page finds out
        // by asking - and says so, rather than silently swapping the button
        // back under the reader's finger.
        run(&mut p, Job::Status, true, STATUS_IDLE, "");
        assert_eq!(p.stage, Stage::Ready);
        assert_eq!(p.statement(), BACK_ON_ITS_OWN);
        assert_eq!(p.offer(), "", "Connect is not put under the finger that meant Done");
        assert_eq!(p.done(), "");
        assert_eq!(p.leave(), "Done");
        assert_eq!(p.card(), "On the device");
        assert_eq!(p.body().len(), 0, "and the page is the report, not the invitation");
    }

    #[test]
    fn the_first_answer_of_all_is_not_news_that_the_card_is_back() {
        // The guard on the sentence above. Opening to Ready is the first
        // `status` landing on a page that has never claimed anything, and "The
        // card is back on this device" there would be news of nothing.
        let mut p = Page::new();
        assert_eq!(p.stage, Stage::Opening);
        run(&mut p, Job::Status, true, STATUS_IDLE, "");
        assert_eq!(p.stage, Stage::Ready);
        assert_eq!(p.notice, "");
    }

    #[test]
    fn the_record_left_behind_is_said_once_and_not_once_every_two_seconds() {
        // The other line the bench watched fill the spool. DEVIATIONS 369 put
        // it in as "once per answer that has it, rather than never", and in
        // this state every answer has it: the poll is every two seconds and
        // the state lasted minutes. Remembering the record it named is the
        // whole of the fix, and the record is what the say is guarded on, so
        // this holds the count to one without capturing stderr.
        let mut p = Page::new();
        assert!(p.stranded.is_empty());
        for _ in 0..30 {
            run(&mut p, Job::Status, true, STATUS_EJECTED_NOT_BACK, "");
        }
        assert_eq!(
            p.stranded,
            vec!["libra2-orientd", "libra2-powerd"],
            "said once, and remembered so that thirty polls are not thirty lines"
        );
        // A record that CHANGES is a different thing to say, so it is said
        // again.
        run(&mut p, Job::Status, true, STATUS_PAUSED_STRANDED, "");
        assert_eq!(p.stranded, vec!["libra2-orientd"]);
        // And a record that is gone leaves nothing remembered, so the next one
        // to appear is said in its turn.
        run(&mut p, Job::Status, true, STATUS_IDLE, "");
        assert!(p.stranded.is_empty(), "{:?}", p.stranded);
        run(&mut p, Job::Status, true, STATUS_PAUSED_STRANDED, "");
        assert_eq!(p.stranded, vec!["libra2-orientd"]);
        // Nothing about this reaches the glass, which is where DEVIATIONS 369
        // put the line in the first place.
        assert_eq!(p.paused_line(), "");
    }

    #[test]
    fn a_daemon_this_launcher_has_no_words_for_is_not_printed_raw() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(
            true,
            "gadget\tready\ncable\tconnected\nstorage\tshared\ncard\tunmounted\n\
             holders\t-\npaused\tlibra2-somethingd\n",
            "",
        );
        let line = p.paused_line();
        assert!(!line.is_empty(), "silence would be the worst of the three");
        assert!(!line.contains("libra2-somethingd"), "{line}");
        assert!(line.contains("Done"), "{line}");
        // And one known beside one unknown says both, without naming either
        // program.
        p.began(Job::Status);
        p.finished(
            true,
            "gadget\tready\ncable\tconnected\nstorage\tshared\ncard\tunmounted\n\
             holders\t-\npaused\tlibra2-orientd libra2-somethingd\n",
            "",
        );
        let line = p.paused_line();
        assert!(line.starts_with("The orientation sensor is paused"), "{line}");
        assert!(!line.contains("libra2-"), "{line}");
    }

    #[test]
    fn several_of_them_are_joined_with_a_word_rather_than_a_comma() {
        assert_eq!(joined(&[]), "");
        assert_eq!(joined(&["one"]), "one");
        assert_eq!(joined(&["one", "two"]), "one and two");
        assert_eq!(joined(&["one", "two", "three"]), "one, two and three");
    }

    #[test]
    fn every_daemon_the_helper_can_pause_has_words_here() {
        // THE COPY, HELD AGAINST THE ORIGINAL. usb::daemon_words is a second
        // copy of the helper's own table, and a daemon added there with no
        // phrase here would reach a reader as a program name. Read out of the
        // helper itself, so that fails on a build host instead.
        let helper = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../rootfs/usr/sbin/libra2-usb"),
        )
        .expect("mainline/rootfs/usr/sbin/libra2-usb");
        let list = helper
            .lines()
            .find_map(|l| l.trim().strip_prefix("SYSTEM_DAEMONS="))
            .expect("libra2-usb names the daemons it may pause")
            .trim()
            .trim_matches('"');
        assert!(!list.is_empty(), "the helper's list is empty");
        for name in list.split_whitespace() {
            assert!(
                daemon_words(name).is_some(),
                "the helper can pause {name:?} and this launcher has no words for it"
            );
        }
    }

    #[test]
    fn a_launch_while_the_card_is_away_is_refused_by_name_and_sent_to_done() {
        // The one sentence, and the two things it has to carry: which app the
        // reader tapped, and the word on the control that gives the card back.
        let line = refusal("KOReader");
        assert!(line.contains("KOReader"), "{line}");
        assert!(line.contains("Done"), "{line}");
        assert!(line.contains("Connect to computer"), "{line}");
        assert_eq!(line.matches('.').count(), 1, "one sentence: {line}");
        // Done is the word the shared page actually draws, so the refusal
        // cannot come to name a control that has been renamed.
        let mut p = Page::new();
        p.stage = Stage::Shared;
        assert!(line.contains(p.done()), "{line} does not name {:?}", p.done());
        // And the page it names is the one the Settings root walks to.
        let screens = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("ui/screens.slint"),
        )
        .expect("ui/screens.slint");
        assert!(
            screens.contains("\"Connect to computer\""),
            "the refusal names a page this UI does not have a row for"
        );
    }

    #[test]
    fn the_refusal_carries_no_apps_name_of_its_own() {
        // handover::line's rule, and for handover::line's reason: the sentence
        // is a function of its argument, so nothing baked in can leak into
        // another app's refusal.
        let other = refusal("Notes");
        assert!(!other.contains("KOReader"), "{other}");
        assert!(other.contains("Notes"), "{other}");
        // A manifest with no name is said out loud rather than invented, and
        // the sentence still tells the reader where to go.
        let none = refusal("   ");
        assert!(none.contains("Done"), "{none}");
        assert!(none.contains("Connect to computer"), "{none}");
    }

    #[test]
    fn the_verbs_are_the_three_the_helper_has_for_a_caller_that_draws() {
        assert_eq!(Job::Status.word(), "status");
        assert_eq!(Job::Share.word(), "share");
        assert_eq!(Job::Unshare.word(), "unshare");
        // `watch` is the helper's own and nothing here starts it: `share` does,
        // it outlives the process that started it, and its only reader is the
        // log.
        for job in [Job::Status, Job::Share, Job::Unshare] {
            assert_ne!(job.word(), "watch");
        }
        // Two of the three are the reader asking and one is the page looking,
        // which is what decides whether a run may clear a notice.
        assert!(Job::Share.asked_for());
        assert!(Job::Unshare.asked_for());
        assert!(!Job::Status.asked_for());
        // And the poll is close to the watcher's own second-by-second loop, so
        // the page is never far behind the card.
        assert!(POLL <= Duration::from_secs(3), "{POLL:?}");
    }

    // --- the plumbing, against a real stub -----------------------------------

    /// A stub helper on disk, so the spawn path is exercised rather than
    /// described: the argument, the two output streams and the exit status.
    ///
    /// Written by a CHILD PROCESS and never by this one, for the reason
    /// `wifi::tests::write_the_stub` gives at length: a descriptor this process
    /// holds open for writing is copied into every fork any other test makes,
    /// and an exec of the script inside that window is refused with ETXTBSY.
    struct Stub(std::path::PathBuf);

    impl Stub {
        fn new(name: &str, script: &str) -> Stub {
            let dir = std::env::temp_dir()
                .join(format!("libra2-launcher2-usb-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("stub dir");
            let path = dir.join("libra2-usb");
            let status = Command::new("/bin/sh")
                .arg("-c")
                .arg(r#"printf '%s' "$1" > "$2" && chmod 755 "$2""#)
                .arg("sh")
                .arg(script)
                .arg(&path)
                .stdin(Stdio::null())
                .status()
                .expect("write the stub");
            assert!(status.success(), "the stub was not written to {}", path.display());
            Stub(path)
        }
        fn path(&self) -> &str {
            self.0.to_str().expect("utf-8 scratch path")
        }
    }

    impl Drop for Stub {
        fn drop(&mut self) {
            if let Some(dir) = self.0.parent() {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    #[test]
    fn the_verb_is_the_only_argument_and_stdin_is_closed() {
        let stub = Stub::new(
            "argv",
            "#!/bin/sh\nprintf 'args:%s\\n' \"$*\"\nprintf 'stdin:'\ncat\nprintf '.\\n'\n",
        );
        let child = spawn(stub.path(), Job::Status).expect("spawn");
        let (ok, out, _) = collect(child);
        assert!(ok);
        assert_eq!(out, "args:status\nstdin:.\n");
    }

    #[test]
    fn a_refusal_from_a_real_child_reaches_the_page() {
        let stub = Stub::new(
            "refuse",
            "#!/bin/sh\necho 'libra2-usb: Plug the device into a computer first. \
             (the USB cable is not in one)' >&2\nexit 1\n",
        );
        let child = spawn(stub.path(), Job::Share).expect("spawn");
        let (ok, stdout, stderr) = collect(child);
        assert!(!ok);
        assert_eq!(stdout, "");

        let mut p = ready();
        p.began(Job::Share);
        p.finished(ok, &stdout, &stderr);
        assert!(p.notice.starts_with("Plug the device into a computer first."), "{:?}", p.notice);
        assert_eq!(p.stage, Stage::Ready);
    }

    #[test]
    fn a_helper_that_is_not_on_this_system_is_an_error_rather_than_a_hang() {
        let e = spawn("/nonexistent/libra2-usb", Job::Status).expect_err("there is no such program");
        assert_eq!(e.kind(), std::io::ErrorKind::NotFound);
    }

    // --- the launcher's own log, let go and taken back ------------------------
    //
    // ROUND 68b, AND THE BOOKKEEPING IS THE WHOLE OF IT. What can be wrong here
    // is not the dup2: it is remembering the wrong file to go back to, which a
    // second share would do if `let_go` read fd 1 again while it was already
    // pointing at the spool, and losing the lines that explain a share that
    // went wrong, which is exactly the log a person needs.
    //
    // These drive a pair of descriptors of the test's own rather than fd 1 and
    // fd 2. Not a weaker test - it is the same `Spool` over the same syscalls -
    // and it is the only honest one available, because a `cargo test` that
    // dup2'd over its own stdout would be redirecting the harness reporting
    // the result.

    /// A directory of its own, with a card in it and a place for the spool.
    struct Tree(std::path::PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let dir = std::env::temp_dir()
                .join(format!("libra2-launcher2-spool-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("mnt/onboard/libra2-linux/log")).expect("card");
            std::fs::create_dir_all(dir.join("run")).expect("run");
            Tree(dir)
        }
        fn mountpoint(&self) -> std::path::PathBuf {
            self.0.join("mnt/onboard")
        }
        /// Where libra2-session puts the launcher's output.
        fn log(&self) -> std::path::PathBuf {
            self.mountpoint().join("libra2-linux/log/launcher.log")
        }
        /// Under /run, and one directory down, so the parent has to be made:
        /// the real one is `/run/libra2-usb`, which exists only once a share
        /// has been asked for.
        fn spool(&self) -> std::path::PathBuf {
            self.0.join("run/libra2-usb/launcher.log")
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Two descriptors on one file, which is what `>>launcher.log 2>&1` leaves
    /// behind, at numbers this process is free to move.
    fn two_fds_on(path: &std::path::Path) -> (i32, i32) {
        let f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("open the stand-in for launcher.log");
        let raw = f.as_raw_fd();
        // SAFETY: F_DUPFD on a descriptor this process owns. It returns the
        // lowest free number at or above 20, which nothing else here uses.
        let a = unsafe { libc::fcntl(raw, libc::F_DUPFD, 20) };
        let b = unsafe { libc::fcntl(raw, libc::F_DUPFD, 20) };
        assert!(a >= 20 && b >= 20, "could not get a pair of scratch descriptors: {a}, {b}");
        (a, b)
    }

    fn where_it_points(fd: i32) -> std::path::PathBuf {
        std::fs::read_link(format!("/proc/self/fd/{fd}"))
            .unwrap_or_else(|e| panic!("fd {fd} points nowhere readable: {e}"))
    }

    fn write_to(fd: i32, line: &str) {
        let b = line.as_bytes();
        // SAFETY: a write of a slice this function owns to a descriptor the
        // caller opened.
        let n = unsafe { libc::write(fd, b.as_ptr() as *const libc::c_void, b.len()) };
        assert_eq!(n, b.len() as isize, "the write to fd {fd} did not land");
    }

    fn close(fd: i32) {
        // SAFETY: closing a descriptor this test opened.
        unsafe { libc::close(fd) };
    }

    #[test]
    fn the_launcher_lets_go_of_its_own_log_and_takes_it_back_with_the_lines() {
        let card = Tree::new("roundtrip");
        std::fs::write(card.log(), "before the share\n").expect("launcher.log");
        let (a, b) = two_fds_on(&card.log());
        let mut s = Spool::on(card.mountpoint(), card.spool(), vec![a, b]);

        // Before: both descriptors are on the card, which is the whole reason
        // the handover refused.
        assert!(!s.away());
        assert!(where_it_points(a).starts_with(card.mountpoint()));
        assert!(where_it_points(b).starts_with(card.mountpoint()));

        assert!(s.let_go(), "there was something on the card to move");
        assert!(s.away());
        assert_eq!(where_it_points(a), card.spool());
        assert_eq!(where_it_points(b), card.spool());
        assert!(
            !where_it_points(a).starts_with(card.mountpoint()),
            "the card is still pinned by the launcher"
        );

        // A share that went wrong explains itself here, and this is the line
        // that must not be lost.
        write_to(b, "the helper refused and this is why\n");

        // ASKED TWICE WITH NO RESTART BETWEEN. A second let_go that read the
        // descriptors again would write down the spool as the file to go back
        // to, and launcher.log would never be seen again.
        assert!(s.let_go(), "a second share is not a second redirect");
        assert_eq!(where_it_points(a), card.spool());

        assert!(s.take_back());
        assert!(!s.away());
        assert_eq!(where_it_points(a), card.log(), "fd 1 is back on the card");
        assert_eq!(where_it_points(b), card.log(), "and so is fd 2");

        let body = std::fs::read_to_string(card.log()).expect("launcher.log");
        assert!(body.contains("before the share"), "{body}");
        assert!(
            body.contains("the helper refused and this is why"),
            "the lines that explain a share that went wrong were lost: {body}"
        );
        assert!(
            body.contains("while the card was on a computer"),
            "and they arrive without a word about where they came from: {body}"
        );
        // Emptied, or the next share would append them a second time.
        assert_eq!(std::fs::read(card.spool()).expect("the spool").len(), 0);

        close(a);
        close(b);
    }

    #[test]
    fn two_shares_without_a_restart_between_them() {
        let card = Tree::new("twice");
        let (a, b) = two_fds_on(&card.log());
        let mut s = Spool::on(card.mountpoint(), card.spool(), vec![a, b]);

        for pass in ["first", "second"] {
            assert!(s.let_go(), "{pass}: the log did not move off the card");
            assert_eq!(where_it_points(a), card.spool(), "{pass}");
            write_to(b, &format!("{pass} share\n"));
            assert!(s.take_back(), "{pass}: the log did not come back");
            assert_eq!(where_it_points(a), card.log(), "{pass}");
            assert_eq!(where_it_points(b), card.log(), "{pass}");
        }

        let body = std::fs::read_to_string(card.log()).expect("launcher.log");
        assert!(body.contains("first share"), "{body}");
        assert!(body.contains("second share"), "{body}");
        // One copy each: the spool is emptied on the way back, so nothing the
        // first share wrote comes round again with the second.
        assert_eq!(body.matches("first share").count(), 1, "{body}");
        assert_eq!(body.matches("second share").count(), 1, "{body}");

        close(a);
        close(b);
    }

    #[test]
    fn a_launcher_whose_output_is_not_on_the_card_is_left_alone() {
        // libra2-session's own fallback: with p3 unmounted it execs the
        // launcher bare, so stdout and stderr are the console. Nothing there
        // pins the card, and a redirect would take the console away from
        // whoever is reading it for no gain at all.
        let card = Tree::new("elsewhere");
        let elsewhere = card.0.join("console.log");
        let (a, b) = two_fds_on(&elsewhere);
        let mut s = Spool::on(card.mountpoint(), card.spool(), vec![a, b]);

        assert!(!s.let_go(), "nothing was on the card, so nothing had to move");
        assert!(!s.away());
        assert_eq!(where_it_points(a), elsewhere);
        assert_eq!(where_it_points(b), elsewhere);
        // And no spool was made for a share that needs none.
        assert!(!card.spool().exists(), "a spool was made for nothing");
        // Taking back what never went is not an error: the caller reconciles
        // on every pass rather than remembering which verb it ran.
        assert!(s.take_back());
        assert_eq!(where_it_points(a), elsewhere);

        close(a);
        close(b);
    }

    #[test]
    fn only_the_descriptors_that_are_on_the_card_move() {
        // A mixture: one on the card, one not. The one that pins the card has
        // to go; the one that does not must be left exactly where it is, and
        // each has to come back to its OWN file rather than to a shared guess.
        let card = Tree::new("mixed");
        let elsewhere = card.0.join("console.log");
        let (a, spare_a) = two_fds_on(&card.log());
        let (c, spare_c) = two_fds_on(&elsewhere);
        close(spare_a);
        close(spare_c);
        let mut s = Spool::on(card.mountpoint(), card.spool(), vec![a, c]);

        assert!(s.let_go());
        assert_eq!(where_it_points(a), card.spool(), "the one on the card moved");
        assert_eq!(where_it_points(c), elsewhere, "and the one that was not did not");
        write_to(a, "said while the card was away\n");
        assert!(s.take_back());
        assert_eq!(where_it_points(a), card.log());
        assert_eq!(where_it_points(c), elsewhere);
        let body = std::fs::read_to_string(card.log()).expect("launcher.log");
        assert!(body.contains("said while the card was away"), "{body}");
        let other = std::fs::read_to_string(&elsewhere).expect("console.log");
        assert_eq!(other, "", "a line went to the wrong file: {other:?}");

        close(a);
        close(c);
    }

    #[test]
    fn the_card_is_ejected_and_not_back_yet_so_the_log_waits_for_it() {
        // ROUND 68c, AND THE WHOLE OF IT IS THAT THIS IS A WAIT. The computer
        // ejects the drive, so the share is over at once; the card is mounted
        // again afterwards, and on the bench nothing was left to do it. The
        // mount point is an ordinary empty directory on p1 meanwhile, so the
        // log's own directory is not there at all - which is what the launcher
        // was trying to append to, three loud lines every two seconds, into a
        // spool on tmpfs.
        let card = Tree::new("ejected");
        std::fs::write(card.log(), "before the share\n").expect("launcher.log");
        let (a, b) = two_fds_on(&card.log());
        let mut s = Spool::on(card.mountpoint(), card.spool(), vec![a, b]);
        assert!(s.let_go());
        write_to(b, "the share happened\n");

        // The eject. The card goes and takes the log's directory with it.
        std::fs::remove_dir_all(card.mountpoint().join("libra2-linux"))
            .expect("the card leaves the mount point behind it");

        for pass in 0..30 {
            assert!(!s.take_back(), "pass {pass}: it cannot come back and must not claim to");
            assert!(s.away(), "pass {pass}");
            assert_eq!(where_it_points(a), card.spool(), "pass {pass}: fd 1 left the spool");
            assert_eq!(where_it_points(b), card.spool(), "pass {pass}: fd 2 left the spool");
            // And the same again from the caller's other door, which is the
            // one the poll goes through while nothing is running.
            s.not_back_yet();
        }
        // ONE LINE FOR SIXTY ASKS. The count is every line this share has
        // written about a log that cannot come back, so it is both halves of
        // the assertion: exactly one said, and none of them the error text.
        assert_eq!(s.lines, 1, "the wait is said once per share, not once per poll");
        assert!(s.waited);
        // Nothing was made under the mount point either, which is the trap
        // docs/apps.md section 4 is about: a log written there is written to
        // p1 and hidden the moment the card comes back.
        assert!(!card.log().exists(), "a log was written underneath the mount point");
        assert!(!card.mountpoint().join("libra2-linux").exists());

        // AND THE CARD COMES BACK. This is the only thing that lets the log
        // back onto it, and it is what a successful unshare or the watcher
        // does.
        std::fs::create_dir_all(card.mountpoint().join("libra2-linux/log")).expect("the card");
        assert!(s.take_back(), "with the card mounted the log goes back on it");
        assert!(!s.away());
        assert_eq!(where_it_points(a), card.log());
        assert_eq!(where_it_points(b), card.log());
        assert_eq!(s.lines, 0, "and the next share starts with its own line to spend");
        assert!(!s.waited);

        let body = std::fs::read_to_string(card.log()).expect("launcher.log");
        assert!(body.contains("the share happened"), "the spool was not appended: {body}");
        assert!(body.contains("while the card was on a computer"), "{body}");
        assert_eq!(std::fs::read(card.spool()).expect("the spool").len(), 0);

        close(a);
        close(b);
    }

    #[test]
    fn a_card_that_is_mounted_and_still_refuses_the_descriptor_is_said_every_time() {
        // The other side of the same coin: the error text is kept, and it is
        // kept for the state it was written for. Here the log's directory is
        // there and the log itself cannot be opened, which is a device with
        // something really wrong with it rather than a card on its way back.
        let card = Tree::new("refuses");
        let (a, spare) = two_fds_on(&card.log());
        close(spare);
        let mut s = Spool::on(card.mountpoint(), card.spool(), vec![a]);
        assert!(s.let_go());
        // A directory where the log file was: the open refuses with something
        // that is not "no such file", so it is not a card that has gone.
        std::fs::remove_file(card.log()).expect("launcher.log");
        std::fs::create_dir(card.log()).expect("something in the way");

        for pass in 1..=3 {
            assert!(!s.take_back(), "pass {pass}");
            assert_eq!(where_it_points(a), card.spool(), "pass {pass}");
            assert_eq!(s.lines, pass, "a card that is here and refuses is said every time");
        }
        assert!(!s.waited, "and it is not called a wait, because nothing is coming");

        close(a);
    }

    #[test]
    fn the_spool_is_on_tmpfs_beside_the_helpers_own_markers() {
        // Not on the card, which would be the one place it cannot be, and in
        // the directory libra2-usb already keeps the syslogd marker and the
        // paused-daemons record in.
        assert!(!Path::new(SPOOL).starts_with(CARD), "{SPOOL}");
        assert!(SPOOL.starts_with("/run/libra2-usb/"), "{SPOOL}");
        assert_eq!(CARD, "/mnt/onboard");
        // The default is this process's own stdout and stderr, which is what
        // libra2-session puts on launcher.log.
        let s = Spool::new();
        assert_eq!(s.fds, vec![1, 2]);
        assert_eq!(s.spool_path(), Path::new(SPOOL));
        assert!(!s.away(), "a fresh one holds nothing");
    }
}
