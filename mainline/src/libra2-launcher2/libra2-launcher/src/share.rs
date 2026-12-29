//! Connect over Wi-Fi: the page's half of the round 28 contract.
//!
//! # One program does the work and does not draw
//!
//! `/usr/sbin/libra2-share-wifi` starts and stops a file server on the books
//! directory and answers what it is doing (docs/wifi-share.md). The server is
//! dufs, pinned in `mainline/tools/sources.lock`. This module knows how to ask
//! the wrapper a question, how to read the answer, and what the answer means
//! for what is on the glass. It opens no socket, binds no address and decides
//! nothing about the server.
//!
//! It is `libra2-launcher/src/usb.rs`'s shape throughout, because it is the same job: a page
//! that drives a helper, polls it rather than assuming, and draws the helper's
//! own sentences when the helper has one. Where the two differ is written
//! down at the difference rather than left to be noticed.
//!
//! # Which words are the helper's, and which are ours
//!
//! The line `libra2-launcher/src/usb.rs` draws, drawn again. A SENTENCE IS THE HELPER'S:
//! `start` and `stop` each print one, written for a reader, and a refusal is
//! the helper's last line off stderr. A STATUS LINE IS NOT A SENTENCE:
//! `status` answers `key<TAB>value`, and `stopped` and `absent` are words for
//! a program, so the page says those in the launcher's own words.
//!
//! # The switch is the server, and there is no third thing
//!
//! There is no state file. Off is a device with no server running, which is
//! how every device boots: nothing in `/etc/init.d` starts this. The switch on
//! the page starts it and stops it, it keeps running when the reader leaves
//! the page, and it is stopped by three things and no others - the switch, a
//! sleep (`/usr/sbin/pm`, which stops it before it takes the radio down), and
//! `libra2-usb share`, which stands it down along with the other daemons that
//! hold the card and starts it again when the card comes back.
//!
//! That is deliberately not a file on the card like the Wi-Fi and Bluetooth
//! switches. Those two are asking for a RADIO, which a reader wants back the
//! way they left it; this is asking for a door into their library to be open,
//! and a door that a reboot leaves open is a door nobody remembers opening.
//!
//! # The rescan
//!
//! A book dropped from a browser has to turn up in My Library without a
//! restart. The server is not asked and its log is not parsed: [`stamp`] walks
//! the directories of the card and takes the newest change, and `main.rs`
//! compares it every [`WATCH`] while the server is on. That is the same fact
//! from the filesystem itself, so it is also true of a book copied in over
//! WebDAV from Finder, which writes no log line this launcher could have read.
//!
//! THE CARD, and not the served directory. The wrapper serves
//! `/mnt/onboard/books`, which is `LIBRA2_BOOKS_DIR` and is where a dropped
//! book lands; My Library lists the whole of `/mnt/onboard` less the machinery
//! directory (`files::walk_books`). The watch is over what the LIBRARY shows,
//! because the library is the thing that has to be right, and the served
//! directory is one directory inside it.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, SystemTime};

use crate::qr;
use crate::update;

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-share-wifi";

/// The prefix it puts on every line of its own stderr.
const PREFIX: &str = "libra2-share-wifi: ";

/// The helper the launcher will actually run. Overridable in the field without
/// a rebuild, in the tradition of LIBRA2_WIFI, LIBRA2_UPDATE and LIBRA2_USB.
pub fn helper() -> String {
    std::env::var("LIBRA2_SHARE").unwrap_or_else(|_| HELPER.to_string())
}

/// How often the page asks the helper what is true, while it is on the glass.
///
/// `usb::POLL`'s two seconds, for a weaker version of its reason: nothing else
/// on this device starts this server, but three other things stop it - a
/// sleep, a USB share and the radio going away - and a page showing a switch
/// that is on for a server that has gone is a page lying about the state of a
/// door into somebody's library.
pub const POLL: Duration = Duration::from_secs(2);

/// How often the card is looked at while the server is on.
///
/// Three seconds. The brief says every few seconds and this is the middle of
/// that: a book arriving over a home network takes longer than this to copy,
/// so a reader who walks from their computer to the device has never beaten
/// it, and a walk of the directories on a class 4 card costs a handful of
/// `readdir` calls rather than a stat of every book.
pub const WATCH: Duration = Duration::from_secs(3);

// ------------------------------------------------------------------ the verbs

/// What one run of the helper was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Status,
    Start,
    Stop,
}

impl Job {
    pub fn word(self) -> &'static str {
        match self {
            Job::Status => "status",
            Job::Start => "start",
            Job::Stop => "stop",
        }
    }

    /// Did the reader ask for this, or did the page?
    pub fn asked_for(self) -> bool {
        self != Job::Status
    }
}

/// Start one run of the helper.
///
/// Stdin is null and both output streams are piped, for `usb::spawn`'s
/// reasons: this helper answers on stdout and refuses on stderr, and the page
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
pub fn collect(child: Child) -> (bool, String, String) {
    match child.wait_with_output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        Err(e) => {
            say!("libra2-launcher2: share: cannot collect the helper: {e}");
            (false, String::new(), String::new())
        }
    }
}

/// The helper's own last line, which is why it refused.
pub fn reason(stderr: &str) -> String {
    update::last_sentence(
        stderr,
        PREFIX,
        "Books could not be shared over Wi-Fi, and nothing said why.",
    )
}

/// The helper's own line off stdout, ready to put in front of the reader.
pub fn told(stdout: &str) -> String {
    let first = stdout.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    update::sentence(first)
}

// ---------------------------------------------------------------- the answers

/// The server, as the helper reports it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Server {
    Running,
    #[default]
    Stopped,
    /// This image was built with no server in it. The page can still be
    /// opened, and it says so in a sentence.
    Absent,
}

/// The radio, as far as this page cares: is there an address to serve on.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Radio {
    Up,
    #[default]
    Down,
}

/// Everything `status` answered.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Status {
    pub server: Server,
    pub radio: Radio,
    /// The Wi-Fi address, or empty. Never the USB link's: the helper reads it
    /// off the Wi-Fi interface and off nothing else.
    pub ip: String,
    /// What a browser is pointed at, the helper's own composition.
    pub url: String,
    /// The directory being served.
    pub dir: String,
}

/// A value the helper writes as "-" when it has nothing to say.
fn present(value: &str) -> String {
    if value == "-" {
        String::new()
    } else {
        value.to_string()
    }
}

/// The five keys, out of `status`.
///
/// A key this cannot read is reported and skipped; a value it cannot read
/// takes the safest reading rather than the likeliest, which is `usb`'s rule
/// and matters here for the same reason: "the server is not running" is the
/// state that costs a reader nothing to be told wrongly, and "it is running"
/// is the one that would have them waiting at a browser.
pub fn parse_status(out: &str) -> Status {
    let mut s = Status::default();
    for line in out.lines() {
        let Some((key, value)) = line.split_once('\t') else {
            if !line.trim().is_empty() {
                say!("libra2-launcher2: share: status line has no tab in it: {line:?}");
            }
            continue;
        };
        match key {
            "server" => {
                s.server = match value {
                    "running" => Server::Running,
                    "stopped" => Server::Stopped,
                    "absent" => Server::Absent,
                    other => {
                        say!(
                            "libra2-launcher2: share: server says {other:?}, which is not one \
                             of running, stopped, absent - reading it as stopped"
                        );
                        Server::Stopped
                    }
                }
            }
            "wifi" => {
                s.radio = match value {
                    "up" => Radio::Up,
                    "down" => Radio::Down,
                    other => {
                        say!(
                            "libra2-launcher2: share: wifi says {other:?}, which is not up or \
                             down - reading it as down"
                        );
                        Radio::Down
                    }
                }
            }
            "ip" => s.ip = present(value),
            "url" => s.url = present(value),
            "dir" => s.dir = present(value),
            other => {
                say!("libra2-launcher2: share: status says {other:?}, which is not a key");
            }
        }
    }
    s
}

// ------------------------------------------------------- the words we do own

/// The two lines of instruction, and they are the whole of what a reader has
/// to be told.
///
/// One line per way in, because they are two different things a person does:
/// one opens a browser and drags a file into a page, and the other adds the
/// device to a file manager and never opens a browser again. The second names
/// both spellings of the same address, because Finder and Windows each ask for
/// it in their own words and neither says WebDAV.
pub const BODY: [&str; 2] = [
    "Open that address in a browser on the same network and drag your books \
     into the page.",
    "Or add it as a network drive: in Finder, Go then Connect to Server; in \
     Windows, Map network drive.",
];

/// What the page says with the radio off.
///
/// It says the one thing that is true and the one thing to do about it, and
/// the row under it is the door. The switch above stays exactly as tappable as
/// it is on every other state of this page: pressing it runs the helper, and
/// the helper's own refusal is what comes back (DEVIATIONS 242).
pub const NO_WIFI: &str =
    "Wi-Fi is off, so this device has no address to give you. Turn Wi-Fi on and join a \
     network first.";

/// What a device with no server on it says.
pub const NO_HELPER: &str = "This device cannot share books over Wi-Fi. Books can still \
                             arrive over the cable, from Connect to computer.";

/// The box the code is drawn in, in device pixels.
///
/// 396, because that is 33 modules of 12 pixels each and 33 is a version 2
/// with its quiet zone - which is every address this page can ever show
/// (`qr::tests::every_address_this_page_can_show_is_a_version_2`). A version
/// with fewer modules is drawn at a larger scale inside the same box, so the
/// picture never changes size on the page.
pub const QR_BOX: u32 = 396;

/// The address as a picture, or nothing when there is no address.
///
/// The encoding can fail - it refuses anything longer than a version 4 - and
/// that is said out loud rather than swallowed, because a page with a blank
/// square where a code should be is a page nobody can debug from a photograph.
pub fn qr_image(url: &str) -> Option<slint::Image> {
    if url.is_empty() {
        return None;
    }
    match qr::encode(url) {
        Ok(code) => {
            let scale = qr::scale_for(&code, QR_BOX);
            Some(qr::image(&code, scale))
        }
        Err(e) => {
            say!("libra2-launcher2: share: cannot draw a code for {url:?}: {e}");
            None
        }
    }
}

// -------------------------------------------------------- the state machine

/// Where the page is.
///
/// Five, and none of them is drawn in grey or left out: they differ from one
/// another in their words and in which rows are on the glass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    /// The page has just been opened and the first `status` is out.
    Opening,
    /// The radio is off. There is no address, so there is nothing to show and
    /// the page offers the Wi-Fi page instead.
    NoWifi,
    /// The radio is up and the server is not running.
    Ready,
    /// The server is running and the address is on the glass.
    Serving,
    /// There is no helper on this device.
    Missing,
}

/// Everything the page is drawn from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    pub stage: Stage,
    pub status: Status,
    /// The one run of the helper that is out, if any. One at a time: two of
    /// these racing would be two answers about one server.
    pub running: Option<Job>,
    /// The helper's own sentence off stdout, from the run that made this true.
    pub line: String,
    /// The helper's own last line, when it refused.
    pub notice: String,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            stage: Stage::Opening,
            status: Status::default(),
            running: None,
            line: String::new(),
            notice: String::new(),
        }
    }
}

impl Page {
    pub fn new() -> Page {
        Page::default()
    }

    /// The reader has opened the page. Says whether `status` should be run.
    pub fn opened(&mut self) -> bool {
        self.stage != Stage::Missing
    }

    /// Note that a run has started.
    ///
    /// A POLL DOES NOT CLEAR THE NOTICE, which is `usb::Page::began`'s rule and
    /// is worth more here: the refusal a reader most often meets on this page
    /// is "Wi-Fi is not connected", and a poll two seconds later that wiped it
    /// would take the answer away before they had read it.
    pub fn began(&mut self, job: Job) {
        if job.asked_for() {
            self.notice.clear();
        }
        self.running = Some(job);
    }

    /// A run has ended. This is the whole state machine.
    pub fn finished(&mut self, ok: bool, stdout: &str, stderr: &str) {
        let Some(job) = self.running.take() else {
            say!("libra2-launcher2: share: a helper finished that nothing had started");
            return;
        };
        match job {
            Job::Status => {
                if ok {
                    self.adopt(parse_status(stdout));
                } else {
                    // `status` always answers, so a failure is the helper not
                    // being able to read the machine at all. Said out loud and
                    // the page falls back to the state it can offer from.
                    self.notice = reason(stderr);
                    self.status = Status::default();
                    self.stage = Stage::NoWifi;
                    self.line.clear();
                }
            }
            Job::Start => {
                if ok {
                    self.line = told(stdout);
                    // The stage is not moved here. `start` prints where it is
                    // serving and this page draws an ADDRESS, which is the
                    // helper's to report: the next `status` is what puts the
                    // switch on, and main.rs asks for one the moment this
                    // lands. A page that moved itself would be a page showing
                    // an address nothing had confirmed.
                } else {
                    self.notice = reason(stderr);
                }
            }
            Job::Stop => {
                if ok {
                    self.line = told(stdout);
                } else {
                    self.notice = reason(stderr);
                }
            }
        }
    }

    /// Take a fresh `status` and let it move the page.
    ///
    /// THE HELPER IS THE FACT. It reads the running server out of the process
    /// table rather than out of a state file, so what comes back is whether
    /// there really is a door open, whoever opened or closed it. That is what
    /// makes a sleep, a USB share and a dropped radio reach this page at all.
    fn adopt(&mut self, status: Status) {
        let was = self.stage;
        self.stage = match (status.server, status.radio) {
            (Server::Absent, _) => Stage::Missing,
            (Server::Running, _) => Stage::Serving,
            (Server::Stopped, Radio::Down) => Stage::NoWifi,
            (Server::Stopped, Radio::Up) => Stage::Ready,
        };
        self.status = status;
        // The sentence belonged to the state it was printed in.
        if self.stage != was {
            self.line.clear();
        }
    }

    /// The helper is not on this device. Not an error and not a blank page.
    pub fn absent(&mut self) {
        self.stage = Stage::Missing;
        self.running = None;
        self.status = Status::default();
        self.line.clear();
        self.notice.clear();
    }

    /// Is the server up? This is the switch.
    pub fn serving(&self) -> bool {
        self.stage == Stage::Serving
    }

    // --- what may be pressed --------------------------------------------------

    /// May the launcher run `start` on this press?
    ///
    /// Every state but the two that have nothing to start: a device with no
    /// helper, and a server that is already up. The radio being off is NOT one
    /// of them - the press runs the helper and the helper's own refusal is
    /// what the reader is shown, which is the rule the whole of this UI keeps
    /// about controls that cannot do anything just now.
    pub fn can_start(&self) -> bool {
        !matches!(self.stage, Stage::Missing | Stage::Serving) && self.running != Some(Job::Start)
    }

    /// May the launcher run `stop`?
    pub fn can_stop(&self) -> bool {
        self.stage == Stage::Serving && self.running != Some(Job::Stop)
    }

    // --- what is on the glass -------------------------------------------------

    /// The address, in the form a person types into a browser.
    ///
    /// The helper's own composition, and empty on every page that has no
    /// address to show. It is drawn in the body serif rather than in a value
    /// face because it is the one thing on this page a reader has to copy off
    /// the glass by eye when their camera will not do it for them.
    pub fn address(&self) -> String {
        match self.stage {
            Stage::Serving => self.status.url.clone(),
            _ => String::new(),
        }
    }

    /// The code, or nothing.
    pub fn qr(&self) -> Option<slint::Image> {
        qr_image(&self.address())
    }

    /// The lines under the address, or the sentence that stands in for them.
    ///
    /// Two lines of instruction while there is an address to follow them, one
    /// sentence saying why there is not while the radio is off, and one for a
    /// device that cannot do this at all. Opening and Ready say nothing:
    /// Opening does not yet know, and Ready is about to become one of the
    /// other two the moment the reader presses the switch.
    pub fn body(&self) -> Vec<String> {
        match self.stage {
            Stage::Serving => BODY.iter().map(|s| s.to_string()).collect(),
            Stage::NoWifi => vec![NO_WIFI.to_string()],
            Stage::Missing => vec![NO_HELPER.to_string()],
            Stage::Opening | Stage::Ready => Vec::new(),
        }
    }

    /// The label on the door to the Wi-Fi page, or nothing when there is no
    /// door to draw.
    ///
    /// Only with the radio off. On every other page it would be a row offering
    /// to fix something that is not broken.
    pub fn wifi_door(&self) -> &'static str {
        match self.stage {
            Stage::NoWifi => "Open",
            _ => "",
        }
    }

    /// The one line under everything, in the helper's own words.
    ///
    /// The refusal takes precedence over the report, because a reader who
    /// pressed something and was refused is owed the refusal and not the
    /// account of what happened before it.
    pub fn notice(&self) -> String {
        if !self.notice.is_empty() {
            return self.notice.clone();
        }
        self.line.clone()
    }
}

// ------------------------------------------------------------------ the watch

/// What the card looked like the last time anybody counted.
///
/// Two numbers and no paths: how many directories there are on it, and the
/// newest modification time among them. A file arriving, leaving or being
/// renamed changes the modification time of the directory it is in, so one
/// comparison of these two answers "has anything moved" for a whole library.
///
/// IT IS DIRECTORIES AND NOT FILES, and that is what makes it cheap enough to
/// run every three seconds on a class 4 card: a three hundred book library on
/// this device is a handful of directories, so this is a handful of `readdir`
/// calls, where a walk of the books themselves would be three hundred stats.
/// It also means a book EDITED in place, with no change to its name, does not
/// show here - which is right, because the index keys a record on size and
/// modification time and the next ordinary rescan picks that up anyway.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stamp {
    pub dirs: usize,
    /// Seconds since the epoch. Zero when nothing could be read, which is a
    /// card that is not there.
    pub newest: u64,
}

/// Walk the directories under `root` and take their newest change.
///
/// `skip` is the machinery directory the library walk skips, passed in for the
/// same reason `files::walk_books` takes it: this module does not get to have
/// its own opinion about which directories are the reader's. Skipping it also
/// keeps the server's own log out of the count, which is written on every
/// request.
pub fn stamp(root: &Path, skip: &str) -> Stamp {
    let mut out = Stamp::default();
    let mut todo: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(meta) = std::fs::metadata(&dir) else {
            continue;
        };
        out.dirs += 1;
        if let Ok(t) = meta.modified() {
            if let Ok(d) = t.duration_since(SystemTime::UNIX_EPOCH) {
                out.newest = out.newest.max(d.as_secs());
            }
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            // Not said out loud: this runs every three seconds, and a
            // directory that cannot be read is reported once and loudly by the
            // library's own walk, which is the thing that has to care.
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if !kind.is_dir() {
                continue;
            }
            if entry.file_name() == skip {
                continue;
            }
            todo.push(entry.path());
        }
    }
    out
}

/// Has the card moved since the stamp `last` was taken? (round 38)
///
/// [`Walked::due`]'s own rule, as a function over two stamps, because round 38
/// has a second caller that wants the question and not the book count: My
/// Library asks it every time it is opened, so that a second open costs no
/// walk of the card at all.
///
/// **A card that is not there, either side, is always "moved".** `None` for
/// `now` is a card that has gone, and `None` for `last` is a caller that has
/// never walked one; in both the answer to "can I use what I have" is no. It
/// is deliberately not "nothing has changed": a card that went away and came
/// back is a card that may have been on a computer in between.
pub fn moved(last: Option<&Stamp>, now: Option<&Stamp>) -> bool {
    match (last, now) {
        (Some(was), Some(now)) => was != now,
        _ => true,
    }
}

/// What the card looked like when it was last WALKED, and what the walk found
/// (round 37).
///
/// [`Stamp`] answers "has anything moved"; this is the one caller of it that
/// has to answer "and if not, what did I find last time". The launcher walks
/// the whole card on the way back from every app - `files::count_books` for
/// the line under Home's stack, and `files::walk_books` for My Library's own
/// index - and on the way back from a BOOK nothing on the card has moved at
/// all: the reader wrote its records into the machinery directory, which this
/// stamp skips by construction.
///
/// So the walk is asked for rather than assumed. What it costs when nothing
/// has moved is a handful of `readdir` calls over the directories, where the
/// walk itself is a stat of every book on the card.
///
/// A card that is NOT MOUNTED is remembered as nothing at all rather than as a
/// count of zero, so the walk happens again the moment it comes back.
#[derive(Clone, Debug, Default)]
pub struct Walked {
    seen: Option<Stamp>,
    books: usize,
    /// How many walks have actually happened.
    ///
    /// It is a counter and not a flag because the caller that needs it is
    /// asking about ONE call: the launcher's way back from an app reads it
    /// either side of `refresh_books` and knows from the difference whether
    /// the card moved, without taking the stamp twice.
    walks: u64,
}

impl Walked {
    pub fn new() -> Walked {
        Walked::default()
    }

    /// Does the card have to be walked again?
    ///
    /// `None` for `now` is a card that is not there. The FIRST look is always
    /// a walk: nothing has been counted yet, and a launcher that started
    /// believing it had already counted would draw `0 BOOKS` under the stack.
    pub fn due(&self, now: Option<&Stamp>) -> bool {
        moved(self.seen.as_ref(), now)
    }

    /// What the last walk found, or none if there has not been one.
    pub fn books(&self) -> Option<usize> {
        self.seen.as_ref().map(|_| self.books)
    }

    /// Remember a walk. `None` is a card that is not there, which is
    /// remembered as nothing.
    pub fn walked(&mut self, now: Option<Stamp>, books: usize) {
        self.walks += 1;
        match now {
            Some(stamp) => {
                self.seen = Some(stamp);
                self.books = books;
            }
            None => {
                self.seen = None;
                self.books = 0;
            }
        }
    }

    /// How many walks have happened, for a caller asking whether one just did.
    pub fn walks(&self) -> u64 {
        self.walks
    }
}

// ------------------------------------------------------------------- publish

/// Put the page on the glass.
pub fn publish(ui: &crate::MainWindow, page: &Page) {
    ui.set_share_on(page.serving());
    ui.set_share_address(page.address().into());
    let rows: Vec<slint::SharedString> = page.body().into_iter().map(Into::into).collect();
    ui.set_share_body(slint::ModelRc::new(slint::VecModel::from(rows)));
    ui.set_share_notice(page.notice().into());
    ui.set_share_wifi_door(page.wifi_door().into());
    match page.qr() {
        Some(img) => {
            ui.set_share_qr(img);
            ui.set_share_has_qr(true);
        }
        None => {
            ui.set_share_has_qr(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ROUND 38: the stamp comparison, on its own, because two callers use it
    /// now and one of them keeps no book count.
    #[test]
    fn a_card_that_went_away_counts_as_moved_whatever_it_looked_like_before() {
        let a = Stamp { dirs: 3, newest: 100 };
        let b = Stamp { dirs: 3, newest: 101 };
        assert!(!moved(Some(&a), Some(&a)), "an unmoved card is not moved");
        assert!(moved(Some(&a), Some(&b)), "a directory's time moved");
        assert!(moved(Some(&Stamp { dirs: 4, newest: 100 }), Some(&a)), "a directory went");
        // A card that has gone, and a caller that has never walked one. Both
        // are "moved", and the first deliberately so: a card that went away
        // and came back may have been on a computer in between.
        assert!(moved(Some(&a), None));
        assert!(moved(None, Some(&a)));
        assert!(moved(None, None));
        // And Walked delegates, so the two cannot come to disagree.
        let mut w = Walked::new();
        w.walked(Some(a), 12);
        assert!(!w.due(Some(&a)));
        assert!(w.due(Some(&b)));
        assert!(w.due(None));
    }

    const IDLE: &str = "server\tstopped\nwifi\tup\nip\t192.168.1.34\nurl\t-\ndir\t/mnt/onboard/books\n";
    const SERVING: &str =
        "server\trunning\nwifi\tup\nip\t192.168.1.34\nurl\thttp://192.168.1.34/\ndir\t/mnt/onboard/books\n";
    const NO_RADIO: &str = "server\tstopped\nwifi\tdown\nip\t-\nurl\t-\ndir\t/mnt/onboard/books\n";

    fn answer(page: &mut Page, job: Job, ok: bool, out: &str, err: &str) {
        page.began(job);
        page.finished(ok, out, err);
    }

    #[test]
    fn a_status_is_five_keys_and_an_unknown_one_is_reported_not_guessed() {
        let s = parse_status(SERVING);
        assert_eq!(s.server, Server::Running);
        assert_eq!(s.radio, Radio::Up);
        assert_eq!(s.ip, "192.168.1.34");
        assert_eq!(s.url, "http://192.168.1.34/");
        assert_eq!(s.dir, "/mnt/onboard/books");
    }

    #[test]
    fn a_dash_is_nothing_rather_than_a_dash_on_the_glass() {
        let s = parse_status(NO_RADIO);
        assert_eq!(s.ip, "");
        assert_eq!(s.url, "");
        assert_eq!(s.dir, "/mnt/onboard/books");
    }

    #[test]
    fn a_word_neither_side_knows_takes_the_safe_reading() {
        let s = parse_status("server\thumming\nwifi\tsideways\n");
        assert_eq!(s.server, Server::Stopped, "not running");
        assert_eq!(s.radio, Radio::Down, "not up");
    }

    #[test]
    fn the_page_opens_asking_and_says_nothing_until_it_is_answered() {
        let mut page = Page::new();
        assert_eq!(page.stage, Stage::Opening);
        assert!(page.opened(), "a status is worth running");
        assert_eq!(page.address(), "");
        assert!(page.body().is_empty());
        assert_eq!(page.wifi_door(), "");
        assert!(!page.serving());
    }

    #[test]
    fn with_the_radio_off_the_page_says_so_and_offers_the_door() {
        let mut page = Page::new();
        answer(&mut page, Job::Status, true, NO_RADIO, "");
        assert_eq!(page.stage, Stage::NoWifi);
        assert_eq!(page.body(), vec![NO_WIFI.to_string()]);
        assert_eq!(page.wifi_door(), "Open");
        assert_eq!(page.address(), "");
        assert!(page.qr().is_none(), "there is no address to draw");
        // And the switch still takes a press, because nothing here is inert.
        assert!(page.can_start());
    }

    #[test]
    fn the_switch_follows_the_helper_and_not_the_press() {
        let mut page = Page::new();
        answer(&mut page, Job::Status, true, IDLE, "");
        assert_eq!(page.stage, Stage::Ready);
        assert!(!page.serving(), "nothing is running yet");

        // A start that worked does not move the switch on its own: the status
        // that follows it is what does.
        answer(&mut page, Job::Start, true, "Books are being shared at http://192.168.1.34/\n", "");
        assert_eq!(page.stage, Stage::Ready);
        assert_eq!(page.notice(), "Books are being shared at http://192.168.1.34/.");

        answer(&mut page, Job::Status, true, SERVING, "");
        assert!(page.serving());
        assert_eq!(page.address(), "http://192.168.1.34/");
        assert_eq!(page.body().len(), 2);
        assert_eq!(page.wifi_door(), "", "there is no door to draw with the radio up");
        assert!(page.qr().is_some());
    }

    #[test]
    fn a_refusal_is_the_helpers_own_last_line() {
        let mut page = Page::new();
        answer(&mut page, Job::Status, true, NO_RADIO, "");
        answer(
            &mut page,
            Job::Start,
            false,
            "",
            "sh: bad number\nlibra2-share-wifi: Wi-Fi is not connected, so there is no \
             address to serve on\n",
        );
        assert_eq!(
            page.notice(),
            "Wi-Fi is not connected, so there is no address to serve on."
        );
        assert_eq!(page.stage, Stage::NoWifi, "nothing moved");
    }

    #[test]
    fn a_poll_does_not_wipe_the_sentence_a_reader_is_reading() {
        let mut page = Page::new();
        answer(&mut page, Job::Start, false, "", "libra2-share-wifi: port 80 is taken\n");
        assert_eq!(page.notice(), "Port 80 is taken.");
        page.began(Job::Status);
        assert_eq!(page.notice(), "Port 80 is taken.", "a poll is the page looking");
        page.began(Job::Start);
        assert_eq!(page.notice(), "", "a press is a fresh question");
    }

    #[test]
    fn a_server_that_went_away_takes_the_switch_with_it() {
        // The three things that stop this server all stop it behind the
        // launcher's back, and the poll is how the page finds out.
        let mut page = Page::new();
        answer(&mut page, Job::Status, true, SERVING, "");
        assert!(page.serving());
        answer(&mut page, Job::Status, true, IDLE, "");
        assert!(!page.serving());
        assert_eq!(page.address(), "");
        assert_eq!(page.notice(), "", "the old sentence belonged to the old state");
    }

    #[test]
    fn a_device_with_no_helper_has_a_sentence_rather_than_a_blank_page() {
        let mut page = Page::new();
        page.absent();
        assert_eq!(page.stage, Stage::Missing);
        assert_eq!(page.body(), vec![NO_HELPER.to_string()]);
        assert!(!page.can_start(), "there is nothing to start");
        assert!(!page.can_stop());
        assert!(!page.opened(), "and nothing to ask");
    }

    #[test]
    fn one_run_at_a_time_of_the_verb_that_is_out() {
        let mut page = Page::new();
        answer(&mut page, Job::Status, true, IDLE, "");
        page.began(Job::Start);
        assert!(!page.can_start(), "a start is already out");
        page.finished(true, "Books are being shared\n", "");
        answer(&mut page, Job::Status, true, SERVING, "");
        page.began(Job::Stop);
        assert!(!page.can_stop());
    }

    #[test]
    fn the_stamp_moves_when_a_book_arrives_and_not_otherwise() {
        let dir = std::env::temp_dir().join(format!("libra2-share-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Fiction")).expect("a books directory");
        std::fs::create_dir_all(dir.join(crate::prefs::MACHINERY)).expect("the machinery");

        let first = stamp(&dir, crate::prefs::MACHINERY);
        assert_eq!(first.dirs, 2, "the root and Fiction, and never the machinery");
        assert_eq!(stamp(&dir, crate::prefs::MACHINERY), first, "nothing moved");

        // A directory that appears is a change even when its stamp is old.
        std::fs::create_dir_all(dir.join("Fiction/Verne")).expect("a shelf");
        let second = stamp(&dir, crate::prefs::MACHINERY);
        assert_ne!(second, first);
        assert_eq!(second.dirs, 3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_card_is_walked_once_and_then_only_when_it_has_moved() {
        let dir = std::env::temp_dir().join(format!("libra2-walked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("books")).expect("scratch");

        let mut w = Walked::new();
        // THE FIRST LOOK IS ALWAYS A WALK: nothing has been counted yet.
        let first = stamp(&dir, crate::prefs::MACHINERY);
        assert!(w.due(Some(&first)));
        assert_eq!(w.books(), None);
        w.walked(Some(first), 29);
        assert_eq!(w.books(), Some(29));

        // THE CASE THE ROUND EXISTS FOR: back from a book, and the card has
        // not moved. No walk, and the count under the stack is the one the
        // last walk found.
        let again = stamp(&dir, crate::prefs::MACHINERY);
        assert!(!w.due(Some(&again)), "the card was walked for nothing");
        assert_eq!(w.books(), Some(29));

        // A book arrives, down whichever pipe: the directory it landed in
        // moved, so the walk happens.
        std::fs::create_dir_all(dir.join("books").join("new")).expect("a folder");
        let moved = stamp(&dir, crate::prefs::MACHINERY);
        assert!(w.due(Some(&moved)));
        w.walked(Some(moved), 30);
        assert_eq!(w.books(), Some(30));

        // And the counter says whether a walk just happened, which is how the
        // way back from an app knows whether to walk My Library's index too.
        let before = w.walks();
        assert_eq!(before, 2, "two walks so far");
        w.walked(Some(stamp(&dir, crate::prefs::MACHINERY)), 30);
        assert_eq!(w.walks(), before + 1);

        // The card goes to a computer: the reading is thrown away rather than
        // kept as a zero, so the walk happens again when it comes back.
        w.walked(None, 0);
        assert_eq!(w.books(), None);
        assert!(w.due(None));
        assert!(w.due(Some(&stamp(&dir, crate::prefs::MACHINERY))));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_books_directory_that_is_not_there_stamps_as_nothing() {
        let s = stamp(Path::new("/no/such/books/directory"), crate::prefs::MACHINERY);
        assert_eq!(s, Stamp::default());
    }

    #[test]
    fn the_code_is_drawn_from_the_address_and_from_nothing_else() {
        assert!(qr_image("").is_none());
        let img = qr_image("http://192.168.1.34/").expect("an address encodes");
        assert_eq!(img.size().width, QR_BOX, "the box on the page");
        assert_eq!(img.size().height, QR_BOX);
    }
}
