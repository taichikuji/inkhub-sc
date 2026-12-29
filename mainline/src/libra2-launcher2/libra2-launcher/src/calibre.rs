//! Calibre wireless: the page's half of the round 30 contract.
//!
//! # One program does the work and does not draw
//!
//! `/usr/sbin/libra2-calibre` starts and stops the daemon that speaks
//! calibre's wireless device protocol, and answers what it is doing
//! (`docs/calibre.md`). The daemon itself is `/usr/bin/libra2-calibred`, a
//! fourth binary out of this crate behind the `calibre` cargo feature. This
//! module knows how to ask the wrapper a question, how to read the answer, and
//! what the answer means for what is on the glass. It opens no socket, speaks
//! no protocol and decides nothing about the connection.
//!
//! It is `libra2-launcher/src/share.rs`'s shape throughout, because it is the same job on the
//! same page: a switch that drives a helper, polls it rather than assuming,
//! and draws the helper's own sentences. Two differences, and both are written
//! down where they happen.
//!
//! # The two differences from the Wi-Fi share
//!
//! **There is no address to draw.** The share puts a server on this device and
//! a reader has to be told where it is. This is the other way round: calibre
//! listens and the DEVICE goes and finds it, so there is nothing for a reader
//! to type anywhere and nothing for a camera to read.
//!
//! **The state changes without anybody pressing anything.** A share is on or
//! off; this is looking, or connected, or looking again because calibre was
//! closed. So the daemon writes one sentence into a file every time that
//! changes and the wrapper reports it as `note`, and the page draws it. That
//! is the same file-is-the-state-and-the-signal-only-says-look-now shape the
//! low-battery card, the orientation file, the weather pair and the residency
//! handshake all have.

use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-calibre";

/// The prefix it puts on every line of its own stderr.
const PREFIX: &str = "libra2-calibre: ";

/// The helper the launcher will actually run. Overridable in the field without
/// a rebuild, in the tradition of every other helper this launcher drives.
pub fn helper() -> String {
    std::env::var("LIBRA2_CALIBRE").unwrap_or_else(|_| HELPER.to_string())
}

/// How often the page asks the helper what is true, while it is on the glass.
///
/// `share::POLL`'s two seconds, and here it is doing more work than it does
/// there: this daemon changes state on its own - it finds calibre, it loses
/// calibre, calibre ejects it - and the sentence under the switch is only ever
/// as fresh as the last poll.
pub const POLL: Duration = Duration::from_secs(2);

// ------------------------------------------------------------------ the verbs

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

pub fn spawn(helper: &str, job: Job) -> std::io::Result<Child> {
    Command::new(helper)
        .arg(job.word())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

pub fn collect(child: Child) -> (bool, String, String) {
    match child.wait_with_output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        Err(e) => {
            say!("libra2-launcher2: calibre: cannot collect the helper: {e}");
            (false, String::new(), String::new())
        }
    }
}

/// The helper's own last line, which is why it refused.
pub fn reason(stderr: &str) -> String {
    crate::update::last_sentence(
        stderr,
        PREFIX,
        "The calibre connection could not be changed, and nothing said why.",
    )
}

/// The helper's own line off stdout, ready to put in front of the reader.
pub fn told(stdout: &str) -> String {
    let first = stdout.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    crate::update::sentence(first)
}

// ---------------------------------------------------------------- the answers

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Daemon {
    Running,
    #[default]
    Stopped,
    /// This image was built with no daemon in it.
    Absent,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Radio {
    Up,
    #[default]
    Down,
}

/// Everything `status` answered.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Status {
    pub daemon: Daemon,
    pub radio: Radio,
    /// The daemon's own sentence about what it is doing, or empty.
    pub note: String,
    /// Where a book calibre sends lands.
    pub dir: String,
}

fn present(value: &str) -> String {
    if value == "-" {
        String::new()
    } else {
        value.to_string()
    }
}

/// The four keys, out of `status`.
///
/// A value this cannot read takes the safest reading rather than the likeliest,
/// which is `usb`'s and `share`'s rule: "it is not running" costs a reader
/// nothing to be told wrongly, and "it is running" would have them waiting at
/// a computer for a device that never turned up.
pub fn parse_status(out: &str) -> Status {
    let mut s = Status::default();
    for line in out.lines() {
        let Some((key, value)) = line.split_once('\t') else {
            if !line.trim().is_empty() {
                say!("libra2-launcher2: calibre: status line has no tab in it: {line:?}");
            }
            continue;
        };
        match key {
            "daemon" => {
                s.daemon = match value {
                    "running" => Daemon::Running,
                    "stopped" => Daemon::Stopped,
                    "absent" => Daemon::Absent,
                    other => {
                        say!(
                            "libra2-launcher2: calibre: daemon says {other:?}, which is not one \
                             of running, stopped, absent - reading it as stopped"
                        );
                        Daemon::Stopped
                    }
                }
            }
            "wifi" => {
                s.radio = match value {
                    "up" => Radio::Up,
                    "down" => Radio::Down,
                    other => {
                        say!(
                            "libra2-launcher2: calibre: wifi says {other:?}, which is not up or \
                             down - reading it as down"
                        );
                        Radio::Down
                    }
                }
            }
            "note" => s.note = present(value),
            "dir" => s.dir = present(value),
            other => {
                say!("libra2-launcher2: calibre: status says {other:?}, which is not a key");
            }
        }
    }
    s
}

// -------------------------------------------------------- the words we do own

// THERE IS NO NO_WIFI SENTENCE HERE, and its absence is the decision. The
// share's own `share::NO_WIFI` is already on this page with the radio off -
// "Wi-Fi is off, so this device has no address to give you" - and it is as
// true of this switch as of the one above it. A second sentence saying the
// same thing in different words would be the page telling a reader twice.
// What a PRESS produces is the helper's own refusal, which names calibre.

/// What a device with no daemon on it says.
pub const NO_HELPER: &str = "This device cannot connect to calibre wirelessly. Books can still \
                             arrive over the cable, from Connect to computer.";

/// Where the page is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Opening,
    NoWifi,
    Ready,
    Running,
    Missing,
}

/// Everything the switch is drawn from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Page {
    pub stage: Stage,
    pub status: Status,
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

    pub fn opened(&mut self) -> bool {
        self.stage != Stage::Missing
    }

    /// A POLL DOES NOT CLEAR THE NOTICE, `share::Page::began`'s rule: the
    /// refusal a reader most often meets here is "Wi-Fi is not connected", and
    /// a poll two seconds later that wiped it would take the answer away
    /// before they had read it.
    pub fn began(&mut self, job: Job) {
        if job.asked_for() {
            self.notice.clear();
        }
        self.running = Some(job);
    }

    pub fn finished(&mut self, ok: bool, stdout: &str, stderr: &str) {
        let Some(job) = self.running.take() else {
            say!("libra2-launcher2: calibre: a helper finished that nothing had started");
            return;
        };
        match job {
            Job::Status => {
                if ok {
                    self.adopt(parse_status(stdout));
                } else {
                    self.notice = reason(stderr);
                    self.status = Status::default();
                    self.stage = Stage::NoWifi;
                    self.line.clear();
                }
            }
            // The stage is not moved on either of the two, `share`'s rule and
            // for its reason: what the switch says is what the next `status`
            // reports, and main.rs asks for one the moment this lands.
            Job::Start | Job::Stop => {
                if ok {
                    self.line = told(stdout);
                } else {
                    self.notice = reason(stderr);
                }
            }
        }
    }

    fn adopt(&mut self, status: Status) {
        let was = self.stage;
        self.stage = match (status.daemon, status.radio) {
            (Daemon::Absent, _) => Stage::Missing,
            (Daemon::Running, _) => Stage::Running,
            (Daemon::Stopped, Radio::Down) => Stage::NoWifi,
            (Daemon::Stopped, Radio::Up) => Stage::Ready,
        };
        self.status = status;
        if self.stage != was {
            self.line.clear();
        }
    }

    pub fn absent(&mut self) {
        self.stage = Stage::Missing;
        self.running = None;
        self.status = Status::default();
        self.line.clear();
        self.notice.clear();
    }

    /// Is the daemon up? This is the switch.
    pub fn connected(&self) -> bool {
        self.stage == Stage::Running
    }

    pub fn can_start(&self) -> bool {
        !matches!(self.stage, Stage::Missing | Stage::Running) && self.running != Some(Job::Start)
    }

    pub fn can_stop(&self) -> bool {
        self.stage == Stage::Running && self.running != Some(Job::Stop)
    }

    /// The one line this switch is worth, or nothing.
    ///
    /// Three things can want to say something and they are ranked by how
    /// recently a reader could have caused them:
    ///
    /// 1. a refusal, because they pressed something and were told no;
    /// 2. the DAEMON'S OWN sentence while it is running, because that is the
    ///    truth as of the last poll two seconds ago and it changes on its own;
    /// 3. the sentence the last press earned.
    ///
    /// A device with the switch off and nothing pressed says nothing at all,
    /// which leaves the page to the Wi-Fi share it shares.
    pub fn notice(&self) -> String {
        if !self.notice.is_empty() {
            return self.notice.clone();
        }
        match self.stage {
            Stage::Running if !self.status.note.is_empty() => self.status.note.clone(),
            Stage::NoWifi if self.line.is_empty() => String::new(),
            Stage::Missing => NO_HELPER.to_string(),
            _ => self.line.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFF: &str = "daemon\tstopped\nwifi\tup\nnote\t-\ndir\t/mnt/onboard/books\n";
    const NO_RADIO: &str = "daemon\tstopped\nwifi\tdown\nnote\t-\ndir\t/mnt/onboard/books\n";
    const LOOKING: &str = "daemon\trunning\nwifi\tup\nnote\tLooking for calibre on this \
                           network.\ndir\t/mnt/onboard/books\n";
    const JOINED: &str =
        "daemon\trunning\nwifi\tup\nnote\tConnected to calibre on max.\ndir\t/mnt/onboard/books\n";
    const ABSENT: &str = "daemon\tabsent\nwifi\tup\nnote\t-\ndir\t/mnt/onboard/books\n";

    fn answer(page: &mut Page, job: Job, ok: bool, out: &str, err: &str) {
        page.began(job);
        page.finished(ok, out, err);
    }

    #[test]
    fn the_four_keys_are_read() {
        let s = parse_status(JOINED);
        assert_eq!(s.daemon, Daemon::Running);
        assert_eq!(s.radio, Radio::Up);
        assert_eq!(s.note, "Connected to calibre on max.");
        assert_eq!(s.dir, "/mnt/onboard/books");
    }

    #[test]
    fn a_dash_is_nothing_to_say_rather_than_a_sentence() {
        assert_eq!(parse_status(OFF).note, "");
    }

    #[test]
    fn a_value_this_build_does_not_know_takes_the_safest_reading() {
        let s = parse_status("daemon\tsomething\nwifi\tsideways\n");
        assert_eq!(s.daemon, Daemon::Stopped);
        assert_eq!(s.radio, Radio::Down);
    }

    #[test]
    fn a_line_with_no_tab_is_reported_and_skipped() {
        let s = parse_status("nonsense\ndaemon\trunning\n");
        assert_eq!(s.daemon, Daemon::Running);
    }

    #[test]
    fn the_switch_is_what_the_helper_says() {
        let mut p = Page::new();
        answer(&mut p, Job::Status, true, OFF, "");
        assert_eq!(p.stage, Stage::Ready);
        assert!(!p.connected());
        assert!(p.can_start());
        assert!(!p.can_stop());

        answer(&mut p, Job::Status, true, LOOKING, "");
        assert_eq!(p.stage, Stage::Running);
        assert!(p.connected());
        assert!(!p.can_start());
        assert!(p.can_stop());
    }

    #[test]
    fn a_start_does_not_move_the_switch_and_the_next_status_does() {
        let mut p = Page::new();
        answer(&mut p, Job::Status, true, OFF, "");
        answer(&mut p, Job::Start, true, "Looking for calibre.\n", "");
        assert!(!p.connected(), "the helper has not been asked yet");
        assert_eq!(p.notice(), "Looking for calibre.");
        answer(&mut p, Job::Status, true, LOOKING, "");
        assert!(p.connected());
    }

    #[test]
    fn the_daemons_own_sentence_is_what_the_page_draws_while_it_runs() {
        let mut p = Page::new();
        answer(&mut p, Job::Status, true, LOOKING, "");
        assert_eq!(p.notice(), "Looking for calibre on this network.");
        answer(&mut p, Job::Status, true, JOINED, "");
        assert_eq!(p.notice(), "Connected to calibre on max.");
    }

    #[test]
    fn a_refusal_beats_the_daemons_own_sentence() {
        let mut p = Page::new();
        answer(&mut p, Job::Status, true, LOOKING, "");
        answer(&mut p, Job::Stop, false, "", "libra2-calibre: it would not stop\n");
        assert_eq!(p.notice(), "It would not stop.");
    }

    /// DEVIATIONS 242: the switch takes a press with the radio off, and what
    /// comes back is the helper's own refusal rather than a control that
    /// ignored a finger.
    #[test]
    fn the_switch_is_pressable_with_the_radio_off() {
        let mut p = Page::new();
        answer(&mut p, Job::Status, true, NO_RADIO, "");
        assert_eq!(p.stage, Stage::NoWifi);
        assert!(p.can_start());
        assert_eq!(p.notice(), "", "nothing is claimed until something is pressed");
        answer(
            &mut p,
            Job::Start,
            false,
            "",
            "libra2-calibre: Wi-Fi is not connected, so there is nothing to look for calibre on\n",
        );
        assert_eq!(
            p.notice(),
            "Wi-Fi is not connected, so there is nothing to look for calibre on."
        );
    }

    #[test]
    fn an_image_with_no_daemon_says_so_and_is_not_a_blank_page() {
        let mut p = Page::new();
        answer(&mut p, Job::Status, true, ABSENT, "");
        assert_eq!(p.stage, Stage::Missing);
        assert!(!p.can_start());
        assert!(!p.can_stop());
        assert_eq!(p.notice(), NO_HELPER);
        // And the other way in: the helper is not on the device at all.
        let mut q = Page::new();
        q.absent();
        assert_eq!(q.notice(), NO_HELPER);
    }

    #[test]
    fn a_status_that_would_not_run_says_so_and_the_page_still_answers() {
        let mut p = Page::new();
        answer(&mut p, Job::Status, false, "", "libra2-calibre: /proc is not mounted\n");
        assert_eq!(p.stage, Stage::NoWifi);
        assert_eq!(p.notice(), "/proc is not mounted.");
    }

    #[test]
    fn a_poll_does_not_wipe_a_refusal_a_reader_has_not_read_yet() {
        let mut p = Page::new();
        answer(&mut p, Job::Status, true, NO_RADIO, "");
        answer(&mut p, Job::Start, false, "", "libra2-calibre: Wi-Fi is not connected\n");
        answer(&mut p, Job::Status, true, NO_RADIO, "");
        assert_eq!(p.notice(), "Wi-Fi is not connected.");
    }

    #[test]
    fn a_helper_that_finished_without_being_started_is_reported_and_ignored() {
        let mut p = Page::new();
        p.finished(true, LOOKING, "");
        assert_eq!(p.stage, Stage::Opening);
    }
}
