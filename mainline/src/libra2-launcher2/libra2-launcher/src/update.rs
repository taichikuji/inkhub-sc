//! Software update: the page's half of the round 9c contract.
//!
//! # One program does the work and does not draw
//!
//! `/usr/sbin/libra2-update` fetches, verifies and applies a release
//! (docs/apps.md section 13). This module knows how to ask it a question, how
//! to read the `key<TAB>value` lines it answers with, and what those mean for
//! what is on the glass. It writes nothing to the card and it opens no socket.
//!
//! # Nothing waits, and one of these really is slow
//!
//! A check is a small document over TLS; a download is a 50 MB bundle over
//! whatever link the reader has; an install does not return at all, because it
//! stops the launcher and reboots. Every one of them is a child process started
//! by a tap and reaped by the loop with `try_wait`, exactly as `libra2-launcher/src/wifi.rs`
//! runs its helper.
//!
//! # THE PROGRESS LINES ARRIVE WHILE THE CHILD IS STILL RUNNING
//!
//! That is the one thing this module does that no other helper in this launcher
//! needs. `wifi::collect` reads a child's output when it has exited, which is
//! right for a verb that answers in one line and wrong for one that takes a
//! minute and says what it is doing as it goes. So the child's two streams are
//! put into non-blocking mode and drained on every pass of the loop, a line at
//! a time, and the page shows them as they land.
//!
//! THE WORDS ARE THE HELPER'S. docs/apps.md section 13 says to put its stderr
//! in front of the reader rather than a sentence of the launcher's own
//! invention, and that is what `reason` does. Some of those sentences name
//! sectors and device trees, and DEVIATIONS 319 has already recorded what that
//! costs and where the fix belongs: in the helper, where there is one copy of
//! each sentence.
//!
//! # The state file is the protocol
//!
//! `/mnt/onboard/libra2-linux/update/state`, written by the helper and read
//! here, is what carries the download's percentage and the dot on the top bar.
//! It is read at startup as well as after a verb, because `crond` runs a check
//! whether or not the launcher is up.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-update";

/// The state file, on the card rather than on p1: p1 is what an install
/// overwrites, so a state file there could not survive the thing it describes
/// (docs/apps.md section 13).
pub const STATE: &str = "/mnt/onboard/libra2-linux/update/state";

/// The helper the launcher will actually run. Overridable in the field without
/// a rebuild, in the tradition of LIBRA2_WIFI.
pub fn helper() -> String {
    std::env::var("LIBRA2_UPDATE").unwrap_or_else(|_| HELPER.to_string())
}

pub fn state_path() -> PathBuf {
    PathBuf::from(std::env::var("LIBRA2_UPDATE_STATE").unwrap_or_else(|_| STATE.to_string()))
}

// --------------------------------------------------------------- the answers

/// Where this device is in an update, in the helper's own seven words.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    #[default]
    Idle,
    Available,
    Downloading,
    Ready,
    Installing,
    Installed,
    Failed,
}

impl Phase {
    pub fn from_word(word: &str) -> Option<Phase> {
        match word {
            "idle" => Some(Phase::Idle),
            "available" => Some(Phase::Available),
            "downloading" => Some(Phase::Downloading),
            "ready" => Some(Phase::Ready),
            "installing" => Some(Phase::Installing),
            "installed" => Some(Phase::Installed),
            "failed" => Some(Phase::Failed),
            _ => None,
        }
    }
}

/// Everything the state file and `status` carry.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct State {
    pub phase: Phase,
    /// The answer the top bar draws.
    pub available: bool,
    /// When the last check finished, epoch seconds, or 0 for never.
    pub checked: i64,
    pub version: String,
    pub build: String,
    pub size: u64,
    pub downloaded: u64,
    /// 0 to 100. Clamped on the way in: a bar longer than its track is the one
    /// thing the page must never draw.
    pub percent: i32,
    /// Why `available` is no, in a sentence.
    pub reason: String,
    pub installed_version: String,
    pub installed_build: String,
    /// The build this device was on before the install that has just finished
    /// (round 25b). `installed_build` names what it is running NOW, which after
    /// a successful install is the build that was written; this is what it came
    /// from, kept because it is the one thing the old spelling of that key was
    /// good for.
    pub previous_build: String,
    /// The app images this release offers, space separated, and how many of the
    /// ones on this card are out of date (round 25b). Both are written by
    /// `check`, and the second is what the Software update page's Add apps row
    /// counts without running a second program.
    pub apps_offered: String,
    pub apps_updates: i32,
    /// Yes, no, or NOT ASKED YET.
    ///
    /// Three states rather than two, and the third one is load-bearing. Only
    /// `status` answers this key; `check` prints the keys it changed, and the
    /// state file stage 2 leaves behind after an install carries seven keys
    /// and this is not one of them. Read as a plain bool, an absent key would
    /// be a device that had just installed a release being told it cannot
    /// verify one - which is both wrong and the most alarming sentence on the
    /// page. None means nobody has asked, and the page says nothing about it.
    pub can_verify: Option<bool>,
    /// One line, set only when `phase` is failed.
    pub error: String,
}

/// Parse the `key<TAB>value` lines `status` prints and the state file holds.
///
/// A key this build does not know is REPORTED and skipped rather than being an
/// error: a later helper may answer more than this launcher asks about, and a
/// page that refused to read the file at all would be a page that stopped
/// working on an upgrade it is itself meant to deliver.
///
/// A half-written file cannot be seen - the helper writes `<file>.new` and
/// renames - so a line with no tab in it is a fault worth a log line rather
/// than a race to tolerate quietly.
pub fn parse_state(out: &str) -> State {
    let mut s = State::default();
    merge_state(&mut s, out);
    s
}

/// Fold what a run printed into what is already known.
///
/// MERGE RATHER THAN REPLACE, because not every verb answers every key.
/// `status` prints the whole state; `check` prints the keys it just changed,
/// and on a device that has never run a status that means no `can_verify` and
/// no `installed_version`. Replacing wholesale would erase both, and the page
/// would answer a successful check by saying this device cannot verify a
/// release.
pub fn merge_state(s: &mut State, out: &str) {
    for line in out.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('\t') else {
            say!("libra2-launcher2: update: state line has no tab in it: {line:?}");
            continue;
        };
        match key {
            "phase" => match Phase::from_word(value) {
                Some(p) => s.phase = p,
                None => say!(
                    "libra2-launcher2: update: {value:?} is not a phase this build knows, \
                     reading it as idle"
                ),
            },
            "available" => s.available = value == "yes",
            "checked" => s.checked = value.parse().unwrap_or(0),
            "version" => s.version = value.to_string(),
            "build" => s.build = value.to_string(),
            "size" => s.size = value.parse().unwrap_or(0),
            "downloaded" => s.downloaded = value.parse().unwrap_or(0),
            "percent" => s.percent = value.parse::<i32>().unwrap_or(0).clamp(0, 100),
            "reason" => s.reason = value.to_string(),
            "installed_version" => s.installed_version = value.to_string(),
            "installed_build" => s.installed_build = value.to_string(),
            "previous_build" => s.previous_build = value.to_string(),
            "apps_offered" => s.apps_offered = value.to_string(),
            "apps_updates" => s.apps_updates = value.parse().unwrap_or(0),
            "can_verify" => {
                s.can_verify = match value {
                    "yes" => Some(true),
                    "no" => Some(false),
                    other => {
                        say!(
                            "libra2-launcher2: update: can_verify says {other:?}, which is \
                             neither yes nor no"
                        );
                        None
                    }
                }
            }
            "error" => s.error = value.to_string(),
            other => {
                say!("libra2-launcher2: update: status says {other:?}, which is not a key")
            }
        }
    }
}

/// Read the state file, if it is there.
///
/// Absent is not an error: a device that has never checked has no state file,
/// and that is the shipping case rather than a fault.
pub fn read_state(path: &Path) -> Option<State> {
    match std::fs::read_to_string(path) {
        Ok(text) => Some(parse_state(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            say!("libra2-launcher2: update: cannot read {}: {e}", path.display());
            None
        }
    }
}

/// A size in bytes, as a reader reads it.
///
/// Composed here rather than in .slint for the reason every derived string in
/// this UI is: it is arithmetic, and .slint has none.
pub fn fmt_size(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{} kB", bytes / 1024)
    } else {
        format!("{bytes} bytes")
    }
}

/// The helper's own sentence, ready to put in front of the reader.
///
/// The same three things `wifi::reason` does and for the same reason: the
/// helper knows why it refused and the launcher does not. The prefix it strips
/// is this helper's own.
pub fn reason(stderr: &str) -> String {
    last_sentence(stderr, PREFIX, "The update could not be done, and nothing said why.")
}

/// The prefix this helper puts on every line of its own stderr.
const PREFIX: &str = "libra2-update: ";

/// The last line a helper printed, stripped of its prefix and given a capital
/// and a stop.
///
/// The LAST line rather than the first, and this is the one place this differs
/// from `wifi::reason`. `libra2-update` narrates as it goes - "Checked that
/// this release is genuine.", "Downloading ..." - and then dies with the
/// reason on the end. The first line of a failed check is usually the one
/// about where it is reading from; the last one is why it failed.
/// `libra2-return-to-kobo` narrates the same way, which is why this is shared
/// rather than copied into libra2-launcher/src/kobo.rs.
pub fn last_sentence(stderr: &str, prefix: &str, fallback: &str) -> String {
    let last = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .next_back()
        .unwrap_or("");
    let last = last.strip_prefix(prefix).unwrap_or(last).trim();
    if last.is_empty() {
        return fallback.to_string();
    }
    sentence(last)
}

/// One progress line, cleaned up the same way.
///
/// The prefix comes off and a capital goes on; nothing else is changed,
/// because these are the helper's sentences and the launcher does not have a
/// second copy of its vocabulary. See DEVIATIONS 324.
pub fn progress_line(raw: &str) -> String {
    narrated(raw, PREFIX)
}

/// One line off a helper's stderr, its prefix off and a capital on.
///
/// Shared with `libra2-launcher/src/kobo.rs` for the reason `last_sentence` is: two helpers,
/// one contract about whose words reach the glass, and only the prefix differs.
pub fn narrated(raw: &str, prefix: &str) -> String {
    let line = raw.trim();
    let line = line.strip_prefix(prefix).unwrap_or(line).trim();
    capitalise(line)
}

// ------------------------------------------------------------ running it

/// What one run of the helper was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    Status,
    Check,
    Notes,
    Download,
    Install,
    Clear,
}

impl Job {
    pub fn word(self) -> &'static str {
        match self {
            Job::Status => "status",
            Job::Check => "check",
            Job::Notes => "notes",
            Job::Download => "download",
            Job::Install => "install",
            Job::Clear => "clear",
        }
    }
}

/// A child's output stream, read without ever blocking.
///
/// O_NONBLOCK on the pipe and a read on every pass of the loop. Whole lines go
/// to the caller; a partial line is kept until the rest of it arrives, so a
/// sentence is never shown half drawn.
///
/// WHY NOT `wait_with_output`: it returns when the child has exited, which is
/// exactly the wrong moment for a program that takes a minute and narrates as
/// it goes. Why not a thread: this launcher is unsafe-single-threaded Slint
/// (Cargo.toml), so a second thread touching a property is not something the
/// runtime allows.
pub struct Feed {
    file: std::fs::File,
    partial: String,
}

impl Feed {
    /// Take a pipe off a child and make it non-blocking.
    ///
    /// Returns None when there was no pipe, which cannot happen for a child
    /// this module spawned and is not worth a panic if it ever does.
    pub fn new<T: std::os::unix::io::IntoRawFd>(pipe: Option<T>) -> Option<Feed> {
        use std::os::unix::io::FromRawFd;
        let fd = pipe?.into_raw_fd();
        // SAFETY: fd is a pipe this process owns and has just taken ownership
        // of; F_SETFL with O_NONBLOCK touches nothing but its flags.
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL, 0);
            if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
                say!(
                    "libra2-launcher2: update: cannot make the helper's pipe non-blocking: {}",
                    std::io::Error::last_os_error()
                );
            }
            Some(Feed { file: std::fs::File::from_raw_fd(fd), partial: String::new() })
        }
    }

    /// Every whole line that has arrived since the last call.
    pub fn drain(&mut self) -> Vec<String> {
        let mut out = Vec::new();
        let mut buf = [0u8; 4096];
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => self.partial.push_str(&String::from_utf8_lossy(&buf[..n])),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    say!("libra2-launcher2: update: cannot read the helper: {e}");
                    break;
                }
            }
        }
        while let Some(at) = self.partial.find('\n') {
            let line: String = self.partial.drain(..=at).collect();
            out.push(line.trim_end_matches(['\r', '\n']).to_string());
        }
        out
    }

    /// What is left when the child has gone: the last line, if it had no
    /// newline on the end of it.
    pub fn finish(&mut self) -> Vec<String> {
        let mut out = self.drain();
        if !self.partial.trim().is_empty() {
            out.push(std::mem::take(&mut self.partial));
        }
        out
    }
}

/// Start one run of the helper.
///
/// Stdin is null: the helper reads none, and a launcher started from a shell
/// must not hand its terminal to a child.
pub fn spawn(helper: &str, job: Job) -> std::io::Result<Child> {
    Command::new(helper)
        .arg(job.word())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

// -------------------------------------------------------- the state machine

/// How many of the helper's progress lines the page keeps.
///
/// Enough to fill the space between the bar and the button, and no more: this
/// is a running commentary, not a log. The log is on the card, which is where
/// docs/apps.md section 13 puts it.
pub const LINES: usize = 8;

/// Everything the update page is drawn from.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Page {
    pub state: State,
    /// Is there a helper on this device at all? The Live image has none, and a
    /// page that offered to check for a release it could never install would
    /// be a page telling a lie.
    pub missing: bool,
    pub running: Option<Job>,
    /// What to run when that one finishes. One slot, because the chains are
    /// short and fixed: a check leads to its notes, an install to nothing.
    pub next: Option<Job>,
    /// The release notes, as the author wrote them, one line per line.
    pub notes: Vec<String>,
    /// The helper's own progress, newest last.
    pub lines: Vec<String>,
    /// One line about what went wrong, in the helper's words.
    pub notice: String,
    /// Said once after a reboot into a new release, then cleared.
    pub updated: String,
}

impl Page {
    pub fn new() -> Page {
        Page::default()
    }

    /// Fold in what the state file says, without touching what a running job
    /// is doing.
    pub fn adopt(&mut self, state: State) {
        self.state = state;
    }

    /// Is there a release to fetch?
    pub fn can_download(&self) -> bool {
        !self.missing
            && self.state.can_verify == Some(true)
            && self.state.available
            && matches!(self.state.phase, Phase::Available | Phase::Downloading)
    }

    /// Is there a release on the card, checked and ready to write?
    ///
    /// NEVER RUN INSTALL WITHOUT THIS. The helper refuses anyway; a button that
    /// refuses is a button that should not have been drawn (docs/apps.md
    /// section 13).
    pub fn can_install(&self) -> bool {
        !self.missing && self.state.can_verify == Some(true) && self.state.phase == Phase::Ready
    }

    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Note that a run has started.
    pub fn began(&mut self, job: Job) {
        self.notice.clear();
        if job == Job::Check || job == Job::Download || job == Job::Install {
            self.lines.clear();
            self.updated.clear();
        }
        self.running = Some(job);
    }

    /// One line of the helper's own narration, as it arrives.
    pub fn narrate(&mut self, raw: &str) {
        let line = progress_line(raw);
        if line.is_empty() {
            return;
        }
        self.lines.push(line);
        while self.lines.len() > LINES {
            self.lines.remove(0);
        }
    }

    /// A run has ended. This is the whole state machine.
    pub fn finished(&mut self, ok: bool, stdout: &str, stderr: &str) {
        let Some(job) = self.running.take() else {
            say!("libra2-launcher2: update: a helper finished that nothing had started");
            return;
        };
        match job {
            // `status` always answers. A failure here is the helper not being
            // there at all, which is the Live image and is a state with its own
            // sentence rather than an error.
            Job::Status => {
                if ok {
                    self.state = parse_state(stdout);
                    if self.state.phase == Phase::Installed {
                        // Said once, and then the state is cleared so it is not
                        // said again on the next boot.
                        self.updated = self.state.version.clone();
                        self.next = Some(Job::Clear);
                    }
                } else {
                    self.notice = reason(stderr);
                }
            }
            // A check that COMPLETED exits zero whether or not there is an
            // update: up to date is the ordinary answer and is not an error.
            Job::Check => {
                if ok {
                    // Merged, not replaced: see merge_state.
                    merge_state(&mut self.state, stdout);
                    if self.state.available {
                        self.next = Some(Job::Notes);
                    } else {
                        self.notes.clear();
                    }
                } else {
                    self.notice = reason(stderr);
                }
            }
            Job::Notes => {
                if ok {
                    self.notes = stdout
                        .lines()
                        .map(|l| l.trim_end().to_string())
                        .filter(|l| !l.is_empty())
                        .collect();
                } else {
                    // Not worth a line on the page: the release is still there
                    // and still installable without its notes.
                    say!("libra2-launcher2: update: no notes: {}", stderr.trim_end());
                    self.notes.clear();
                }
            }
            Job::Download => {
                if ok {
                    // The helper has written the state file; ask it what that
                    // now says rather than guessing at ready.
                    self.next = Some(Job::Status);
                } else {
                    self.notice = reason(stderr);
                    self.next = Some(Job::Status);
                }
            }
            // An install that RETURNS has failed: a successful one stops the
            // launcher and reboots, so this process does not live to read it.
            Job::Install => {
                self.notice = if ok {
                    "The update stopped before it finished. Nothing has been changed."
                        .to_string()
                } else {
                    reason(stderr)
                };
                self.next = Some(Job::Status);
            }
            Job::Clear => {
                if ok {
                    self.next = Some(Job::Status);
                } else {
                    self.notice = reason(stderr);
                }
            }
        }
    }

    /// The helper is not on this device. Not an error: the Live image ships
    /// without it, and this is what that page says.
    pub fn absent(&mut self) {
        self.missing = true;
        self.running = None;
        self.next = None;
    }

    // --- the words ----------------------------------------------------------

    /// What this device is running, for the top of the page.
    pub fn installed(&self) -> String {
        if self.state.installed_version.is_empty() {
            return String::new();
        }
        if self.state.installed_build.is_empty() {
            return self.state.installed_version.clone();
        }
        format!("{} (build {})", self.state.installed_version, self.state.installed_build)
    }

    /// The one line that says where this device is, in words.
    ///
    /// Every state this page can be in differs from every other only in its
    /// words, which is the rule the whole UI is built on: nothing here is drawn
    /// in grey and nothing is left out.
    pub fn headline(&self) -> String {
        if self.missing {
            return "This device cannot update itself over the air. The next release \
                    goes on over the cable."
                .to_string();
        }
        if self.state.can_verify == Some(false) {
            return "This device cannot tell whether a release is genuine, so it will \
                    not install one. The next release goes on over the cable."
                .to_string();
        }
        // A just-started job can precede its first state-file update. Never
        // describe the previous installation (or Ready) during that window.
        match self.running {
            Some(Job::Check) => return "Checking for updates.".to_string(),
            Some(Job::Download) => return format!("Downloading version {}.", self.state.version),
            Some(Job::Install) => return "Installing. Do not switch it off.".to_string(),
            _ => {}
        }
        if !self.updated.is_empty()
            && !self.state.available
            && matches!(self.state.phase, Phase::Idle | Phase::Installed)
        {
            return format!("Updated to {}.", self.updated);
        }
        match self.state.phase {
            Phase::Failed if !self.state.error.is_empty() => format!(
                "The last update stopped: {} Plug the device into a computer before \
                 doing anything else.",
                sentence(&self.state.error)
            ),
            Phase::Failed => "The last update stopped. Plug the device into a computer \
                              before doing anything else."
                .to_string(),
            Phase::Installing => "Installing. Do not switch it off.".to_string(),
            Phase::Downloading => format!("Getting version {}.", self.state.version),
            Phase::Ready => format!(
                "Version {} is on this device and ready to install.",
                self.state.version
            ),
            Phase::Available => format!(
                "Version {} is ready to download. It is {}.",
                self.state.version,
                fmt_size(self.state.size)
            ),
            Phase::Installed | Phase::Idle => {
                if self.state.checked == 0 {
                    "This device has not looked for an update yet.".to_string()
                } else if self.state.reason.is_empty() {
                    "This device is up to date.".to_string()
                } else {
                    sentence(&self.state.reason)
                }
            }
        }
    }

    /// The sentence before Install, and it has to say all four of the things
    /// docs/apps.md section 13 lists, because every one of them is something a
    /// reader would be entitled to be angry about afterwards.
    pub fn warning(&self) -> String {
        // Not while something is running: the headline says "Installing. Do
        // not switch it off." at that point, and the same four facts twice on
        // one page is the page arguing with itself. It is also where the
        // helper's own narration is drawn.
        if !self.can_install() || self.busy() {
            return String::new();
        }
        "Installing takes about a minute and then your device restarts. Your books, \
         your settings and your place in a book are kept. Do not switch it off while \
         it is installing."
            .to_string()
    }

    /// When the last check happened, in the reader's own zone.
    ///
    /// Empty when nothing has ever been checked, and empty when the clock
    /// cannot be trusted: a date drawn from a clock that reads 1970 would be a
    /// measurement of nothing.
    pub fn checked(&self, offset: i32, twenty_four: bool, built: Option<i64>) -> String {
        if self.state.checked == 0 || !crate::clock::trusted(self.state.checked, built) {
            return String::new();
        }
        let c = crate::clock::civil(self.state.checked + i64::from(offset));
        format!(
            "Last checked {} at {}.",
            crate::clock::short_date_text(&c),
            crate::clock::time_text(&c, twenty_four)
        )
    }

    /// How far a download has got, as a fraction for the bar.
    pub fn fraction(&self) -> f32 {
        if self.running == Some(Job::Check)
            || (self.running == Some(Job::Download) && self.state.percent >= 100)
        { return 0.0; }
        (self.state.percent.clamp(0, 100) as f32) / 100.0
    }

    pub fn stage_title(&self) -> &'static str {
        match self.running {
            Some(Job::Check) => "CHECKING FOR UPDATES",
            Some(Job::Install) => "INSTALLING INKHUB",
            Some(Job::Download) if self.state.percent >= 100 => "CHECKING THE DOWNLOAD",
            Some(Job::Download) => "DOWNLOADING INKHUB",
            _ => match self.state.phase {
                Phase::Installing => "INSTALLING INKHUB",
                Phase::Downloading => "DOWNLOADING INKHUB",
                Phase::Failed => "UPDATE STOPPED",
                _ => "UPDATE INKHUB",
            }
        }
    }
}

/// A capital on the front, and nothing else touched.
///
/// Public because `libra2-launcher/src/kobo.rs` puts another helper's lines on the glass under
/// the same contract and must not carry a second copy of this. The two differ
/// only in the prefix they strip, which each module owns, so the shaping lives
/// here once.
pub fn capitalise(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 1);
    let mut chars = s.chars();
    if let Some(c) = chars.next() {
        out.extend(c.to_uppercase());
        out.push_str(chars.as_str());
    }
    out
}

/// A capital and a full stop, for a fragment the helper wrote as one.
pub fn sentence(s: &str) -> String {
    let s = s.trim();
    if s.is_empty() {
        return String::new();
    }
    let mut out = capitalise(s);
    if !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

// --------------------------------------------------------------- the drawing

/// Push the whole of the update state at the UI.
///
/// HERE rather than in main.rs, for the reason `wifi::publish` is here: the
/// preview harness and the hit test call this same function, so what the owner
/// is shown is composed by the code the device runs. The top bar's dot comes
/// through this too, so the bar and the page cannot come to disagree about
/// whether there is a release waiting.
pub fn publish(
    ui: &crate::MainWindow,
    page: &Page,
    offset: i32,
    twenty_four: bool,
    built: Option<i64>,
) {
    ui.set_update_available(page.state.available && !page.missing);
    // What this device is running. The HELPER'S answer when there is one, and
    // the launcher's own build label when there is not: a Live image has no
    // updater to ask, and a page whose first row is blank reads as a page that
    // failed to load rather than as a device that cannot update itself. Both
    // strings name the same image; `version` is the one About already shows.
    let installed = page.installed();
    if installed.is_empty() {
        ui.set_update_version(ui.get_version());
    } else {
        ui.set_update_version(installed.into());
    }
    ui.set_update_headline(page.headline().into());
    ui.set_update_stage(page.stage_title().into());
    ui.set_update_checked(page.checked(offset, twenty_four, built).into());
    ui.set_update_warning(page.warning().into());
    ui.set_update_notice(page.notice.as_str().into());
    ui.set_update_can_download(page.can_download());
    ui.set_update_can_install(page.can_install());
    ui.set_update_busy(page.busy());
    ui.set_update_progress(page.fraction());
    // The bar is drawn for BOTH of the two things that take time. The helper
    // writes `percent` from stage 2 as well as from the download - 5 before
    // the rootfs write, 60 after it, 80, 95, 100 - so an install has a real
    // number to show and not showing it would be a minute of a page that says
    // nothing is happening.
    ui.set_update_percent(
        if page.running != Some(Job::Check)
            && !(page.running == Some(Job::Download) && page.state.percent >= 100)
            && matches!(page.state.phase, Phase::Downloading | Phase::Installing)
        {
            format!("{}%", page.state.percent)
        } else {
            String::new()
        }
        .into(),
    );

    let notes: Vec<slint::SharedString> =
        page.notes.iter().map(|l| l.as_str().into()).collect();
    ui.set_update_notes(slint::ModelRc::new(slint::VecModel::from(notes)));
    let lines: Vec<slint::SharedString> =
        page.lines.iter().map(|l| l.as_str().into()).collect();
    ui.set_update_lines(slint::ModelRc::new(slint::VecModel::from(lines)));
}

#[cfg(test)]
mod tests {
    use super::*;

    // The helper's own output, recorded by driving
    // mainline/rootfs/usr/sbin/libra2-update against a fake release directory
    // the way tests/79-libra2-update.sh drives it: a signing key made on the
    // spot, a bundle built and signed with it, and every one of these captured
    // from a real run. Nothing in this file is typed out by hand.
    const STATUS_IDLE: &str = include_str!("../fixtures/update-status-idle.txt");
    const CHECK_AVAILABLE: &str = include_str!("../fixtures/update-check-available.txt");
    const CHECK_UP_TO_DATE: &str = include_str!("../fixtures/update-check-up-to-date.txt");
    const CHECK_UP_TO_DATE_ERR: &str =
        include_str!("../fixtures/update-check-up-to-date-stderr.txt");
    const BAD_SIGNATURE: &str = include_str!("../fixtures/update-check-bad-signature.txt");
    const DOWNLOAD_PROGRESS: &str = include_str!("../fixtures/update-download-progress.txt");
    const STATUS_READY: &str = include_str!("../fixtures/update-status-ready.txt");
    const INSTALL_PROGRESS: &str = include_str!("../fixtures/update-install-done.txt");
    const INSTALL_FAILED: &str = include_str!("../fixtures/update-install-failed.txt");
    const STATE_INSTALLED: &str = include_str!("../fixtures/update-state-installed.txt");
    const STATE_FAILED: &str = include_str!("../fixtures/update-state-failed.txt");

    const BUILT: i64 = 1_788_220_800; // 2026-09-01T00:00:00Z

    #[test]
    fn a_device_that_has_never_checked_says_so() {
        let s = parse_state(STATUS_IDLE);
        assert_eq!(s.phase, Phase::Idle);
        assert!(!s.available);
        assert_eq!(s.checked, 0);
        assert_eq!(s.can_verify, Some(true), "the recording was made with keys in place");
        assert_eq!(s.installed_version, "0.7.0");
        assert_eq!(s.installed_build, "200");

        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_IDLE, "");
        assert_eq!(p.headline(), "This device has not looked for an update yet.");
        assert_eq!(p.installed(), "0.7.0 (build 200)");
        assert!(!p.can_download());
        assert!(!p.can_install());
        assert_eq!(p.warning(), "");
    }

    #[test]
    fn a_check_that_finds_one_names_it_and_asks_for_its_notes() {
        let mut p = Page::new();
        // As the page reaches a check: a status has already answered, which is
        // what the Check verb's own output does not carry.
        p.began(Job::Status);
        p.finished(true, STATUS_IDLE, "");
        p.began(Job::Check);
        p.finished(true, CHECK_AVAILABLE, "");
        assert_eq!(p.state.phase, Phase::Available);
        assert!(p.state.available);
        assert_eq!(p.state.version, "0.8.0");
        assert_eq!(p.state.build, "201");
        assert_eq!(p.next, Some(Job::Notes), "the notes follow a check that found one");
        assert!(p.can_download());
        assert!(!p.can_install(), "there is nothing on the card yet");
        assert_eq!(
            p.headline(),
            "Version 0.8.0 is ready to download. It is 2.1 MB."
        );
    }

    #[test]
    fn up_to_date_is_the_ordinary_answer_and_not_an_error() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_IDLE, "");
        p.began(Job::Check);
        // Exit zero, with the reason in the state and on stderr.
        p.finished(true, CHECK_UP_TO_DATE, CHECK_UP_TO_DATE_ERR);
        assert!(!p.state.available);
        assert_eq!(p.state.phase, Phase::Idle);
        assert_eq!(p.next, None, "no notes are asked for");
        assert_eq!(p.notice, "", "nothing went wrong");
        // The helper's own sentence about why, given a capital and a stop.
        // Round 9c-2: the sentence is for the reader and the two build
        // numbers follow it in brackets.
        assert_eq!(
            p.headline(),
            "This device is up to date. (it is on build 300 and the release is build 201)."
        );
    }

    #[test]
    fn a_signature_that_did_not_verify_is_the_helpers_own_sentence() {
        let mut p = Page::new();
        p.began(Job::Check);
        p.finished(false, "", BAD_SIGNATURE);
        assert!(
            p.notice.starts_with("This release is not genuine"),
            "{:?}",
            p.notice
        );
        assert!(p.notice.contains("nothing has been kept."), "{:?}", p.notice);
        // And the page still says what this device is running.
        assert!(!p.can_download());
    }

    #[test]
    fn the_reason_is_the_last_line_because_the_helper_narrates_first() {
        // The whole of a failed check's stderr: a line of narration and then
        // why it failed. wifi::reason takes the FIRST line, which for this
        // helper would be "Reading a release from a folder...".
        assert_eq!(
            reason("libra2-update: Reading a release from a folder rather than asking the network. (/tmp/x)\nlibra2-update: There is no network, so there is nothing to ask. Connect to Wi-Fi and try again.\n"),
            "There is no network, so there is nothing to ask. Connect to Wi-Fi and try again."
        );
        assert_eq!(reason(""), "The update could not be done, and nothing said why.");
    }

    #[test]
    fn a_download_that_finished_asks_what_the_card_now_holds() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_IDLE, "");
        p.began(Job::Check);
        p.finished(true, CHECK_AVAILABLE, "");
        p.next = None;
        p.began(Job::Download);
        // The helper's narration, exactly as it came off the pipe.
        for line in DOWNLOAD_PROGRESS.lines() {
            p.narrate(line);
        }
        assert!(p.lines.iter().any(|l| l.starts_with("Downloading build 201, 2.1 MB.")));
        assert!(p.lines.iter().any(|l| l.starts_with("Checked the system.")));
        p.finished(true, "", "");
        assert_eq!(p.next, Some(Job::Status), "the state file is the answer");

        p.began(Job::Status);
        p.finished(true, STATUS_READY, "");
        assert_eq!(p.state.phase, Phase::Ready);
        assert!(p.can_install());
        assert_eq!(
            p.headline(),
            "Version 0.8.0 is on this device and ready to install."
        );
    }

    #[test]
    fn the_sentence_before_install_says_all_four_things() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_READY, "");
        let w = p.warning();
        assert!(w.contains("restarts"), "the reader restarts: {w:?}");
        assert!(w.contains("about a minute"), "how long: {w:?}");
        assert!(w.contains("books"), "what is kept: {w:?}");
        assert!(w.contains("Do not switch it off"), "the honest one: {w:?}");
        // And it is not there when there is nothing to install, so it cannot
        // be read as a warning about something else.
        let mut idle = Page::new();
        idle.began(Job::Status);
        idle.finished(true, STATUS_IDLE, "");
        assert_eq!(idle.warning(), "");
    }

    #[test]
    fn the_install_narrates_and_a_return_means_it_did_not_finish() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_READY, "");
        p.next = None;
        p.began(Job::Install);
        for line in INSTALL_PROGRESS.lines() {
            p.narrate(line);
        }
        // Only the last LINES are kept: this is a commentary, not a log.
        assert_eq!(p.lines.len(), LINES);
        assert!(p.lines.iter().any(|l| l.starts_with("Installed build 201")));
        // A real install does not return at all - it stops the launcher and
        // reboots - so a return is a failure whatever the status says.
        p.finished(true, "", "");
        assert_eq!(
            p.notice,
            "The update stopped before it finished. Nothing has been changed."
        );
    }

    #[test]
    fn an_install_that_failed_carries_the_helpers_own_last_word() {
        let mut p = Page::new();
        p.began(Job::Install);
        p.finished(false, "", INSTALL_FAILED);
        assert!(p.notice.starts_with("Writing the kernel did not finish"), "{:?}", p.notice);
        // And the state file a device would boot into after that.
        let s = parse_state(STATE_FAILED);
        assert_eq!(s.phase, Phase::Failed);
        assert_eq!(s.error, "the kernel write did not verify");
        assert_eq!(s.percent, 70);
        let mut boot = Page::new();
        boot.adopt(s);
        assert!(boot.headline().starts_with("The last update stopped:"));
        assert!(boot.headline().contains("Plug the device into a computer"));
    }

    #[test]
    fn a_device_that_booted_into_a_new_release_says_so_once() {
        let s = parse_state(STATE_INSTALLED);
        assert_eq!(s.phase, Phase::Installed);
        assert_eq!(s.version, "0.8.0");
        assert_eq!(s.installed_build, "200", "the build it came from");

        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATE_INSTALLED, "");
        assert_eq!(p.headline(), "Updated to 0.8.0.");
        assert_eq!(p.next, Some(Job::Clear), "and then the state is forgotten");
    }

    #[test]
    fn a_new_operation_replaces_the_previous_success_immediately() {
        for (job, expected) in [
            (Job::Check, "Checking for updates."),
            (Job::Download, "Downloading version 0.8.0."),
            (Job::Install, "Installing. Do not switch it off."),
        ] {
            let mut p = Page::new();
            p.updated = "0.7.0".into();
            p.state = parse_state(STATUS_READY);
            p.began(job);
            assert!(p.updated.is_empty());
            assert_eq!(p.headline(), expected);
        }
    }

    #[test]
    fn a_previous_success_cannot_hide_new_state() {
        for phase in [Phase::Available, Phase::Downloading, Phase::Ready,
                      Phase::Installing, Phase::Failed] {
            let mut p = Page::new();
            p.updated = "0.7.0".into();
            let mut state = parse_state(STATUS_READY);
            state.phase = phase;
            p.adopt(state);
            assert!(!p.headline().starts_with("Updated to"), "{phase:?}");
        }
    }

    #[test]
    fn an_image_with_no_signing_key_says_so_rather_than_offering_a_button() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(
            true,
            "phase\tidle\navailable\tyes\nversion\t0.8.0\ncan_verify\tno\n\
             installed_version\t0.7.0\ninstalled_build\t200\n",
            "",
        );
        assert!(!p.can_download());
        assert!(!p.can_install());
        assert!(p.headline().contains("cannot tell whether a release is genuine"));
    }

    #[test]
    fn a_device_with_no_updater_on_it_says_that_plainly() {
        let mut p = Page::new();
        p.absent();
        assert!(!p.can_download());
        assert!(!p.can_install());
        assert!(!p.busy());
        assert_eq!(
            p.headline(),
            "This device cannot update itself over the air. The next release goes on \
             over the cable."
        );
    }

    #[test]
    fn a_verb_that_answers_half_the_keys_does_not_erase_the_other_half() {
        // The real shape of this: a status, and then a check whose own output
        // carries neither can_verify nor installed_version. Both survive.
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_IDLE, "");
        assert_eq!(p.state.can_verify, Some(true));
        p.began(Job::Check);
        p.finished(true, CHECK_AVAILABLE, "");
        assert_eq!(p.state.can_verify, Some(true), "the check did not erase it");
        assert_eq!(p.state.installed_version, "0.7.0");
        assert!(p.can_download());
        // And a state file that never carried the key at all leaves it unknown
        // rather than false, so the page says nothing about signing.
        let boot = parse_state(STATE_INSTALLED);
        assert_eq!(boot.can_verify, None);
    }

    #[test]
    fn a_key_this_build_does_not_know_is_skipped_and_the_rest_survives() {
        let s = parse_state(
            "phase\tready\nsomething_new\tyes\nversion\t0.9.0\nnonsense\n\
             percent\t250\n",
        );
        assert_eq!(s.phase, Phase::Ready);
        assert_eq!(s.version, "0.9.0");
        assert_eq!(s.percent, 100, "a percentage out of range is clamped, not drawn");
        let s = parse_state("phase\tsideways\n");
        assert_eq!(s.phase, Phase::Idle, "a phase we do not know reads as idle");
    }

    /// Round 25b's three keys, and the reason each of them is read here rather
    /// than reported as "not a key": the state file is the protocol, and a page
    /// that logged a line per unknown key on every poll would be a log full of
    /// the launcher complaining about its own helper.
    #[test]
    fn the_record_says_what_this_device_runs_and_what_it_came_from() {
        let s = parse_state(
            "phase\tinstalled\ninstalled_version\t0.8.0\ninstalled_build\t413\n\
             build\t413\nprevious_build\t397\napps_offered\tkoreader\n\
             apps_updates\t1\n",
        );
        assert_eq!(s.installed_build, "413", "what it is running now");
        assert_eq!(s.previous_build, "397", "and what it came from");
        assert_eq!(s.apps_offered, "koreader");
        assert_eq!(s.apps_updates, 1);
    }

    #[test]
    fn the_bar_and_the_percentage_only_appear_while_something_is_coming_down() {
        let mut p = Page::new();
        p.adopt(parse_state("phase\tdownloading\npercent\t42\nversion\t0.8.0\n"));
        assert!((p.fraction() - 0.42).abs() < 0.001);
        assert_eq!(p.headline(), "Getting version 0.8.0.");
        p.adopt(parse_state("phase\tready\npercent\t100\n"));
        assert!((p.fraction() - 1.0).abs() < 0.001);
    }

    #[test]
    fn sizes_are_written_the_way_a_reader_reads_them() {
        assert_eq!(fmt_size(2_201_600), "2.1 MB");
        assert_eq!(fmt_size(51_083_264), "48.7 MB");
        assert_eq!(fmt_size(4096), "4 kB");
        assert_eq!(fmt_size(12), "12 bytes");
    }

    #[test]
    fn the_last_check_is_dated_in_the_readers_own_zone_or_not_at_all() {
        let mut p = Page::new();
        p.adopt(parse_state("checked\t1788342060\n"));
        // 2026-09-02T09:41:00Z, which in London in September is 10:41.
        assert_eq!(
            p.checked(3_600, true, Some(BUILT)),
            "Last checked 2 September 2026 at 10:41."
        );
        assert_eq!(
            p.checked(0, false, Some(BUILT)),
            "Last checked 2 September 2026 at 9:41 am."
        );
        // Never checked, and a clock that cannot be trusted, both say nothing
        // rather than dating something from 1970.
        let none = Page::new();
        assert_eq!(none.checked(0, true, Some(BUILT)), "");
        let mut old = Page::new();
        old.adopt(parse_state("checked\t3600\n"));
        assert_eq!(old.checked(0, true, Some(BUILT)), "");
    }

    /// The plumbing, against a real child rather than a description of one.
    ///
    /// What is proved here is the thing this module has that no other helper
    /// needs: lines arriving from a child that has NOT exited.
    #[test]
    fn the_progress_lines_arrive_while_the_child_is_still_running() {
        // Ten seconds, not three, and the wait below is eight: what is being
        // proved is that a line arrives BEFORE the child exits, so the gap has
        // to be wide enough that a loaded build machine cannot close it. The
        // test itself finishes as soon as the line lands, which is a
        // millisecond.
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg("printf 'libra2-update: one\\n' >&2; sleep 10; printf 'libra2-update: two\\n' >&2")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn");
        let mut feed = Feed::new(child.stderr.take()).expect("a pipe");

        // The child is asleep for three seconds. Drain until the first line
        // shows up, which must be long before it exits.
        let started = std::time::Instant::now();
        let mut got: Vec<String> = Vec::new();
        let mut alive = false;
        while got.is_empty() && started.elapsed() < std::time::Duration::from_secs(8) {
            // Asked BEFORE the read, so "still running" is a fact about the
            // moment the line was available rather than about the moment
            // afterwards.
            alive = child.try_wait().expect("try_wait").is_none();
            got = feed.drain();
            if got.is_empty() {
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
        }
        assert_eq!(got, vec!["libra2-update: one"]);
        assert!(alive, "the line arrived while the child was still running");

        let mut p = Page::new();
        p.began(Job::Install);
        for line in got {
            p.narrate(&line);
        }
        assert_eq!(p.lines, vec!["One"], "the prefix comes off and a capital goes on");
        let _ = child.kill();
        let _ = child.wait();
    }

    #[test]
    fn a_partial_line_is_held_until_the_rest_of_it_arrives() {
        let mut child = Command::new("/bin/sh")
            .arg("-c")
            .arg("printf 'half'; sleep 0.5; printf ' a line\\nand another\\n'")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn");
        let mut feed = Feed::new(child.stdout.take()).expect("a pipe");
        let mut got: Vec<String> = Vec::new();
        let started = std::time::Instant::now();
        while got.len() < 2 && started.elapsed() < std::time::Duration::from_secs(8) {
            got.extend(feed.drain());
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(got, vec!["half a line", "and another"]);
        let _ = child.wait();
    }

    #[test]
    fn a_helper_that_is_not_on_this_system_is_an_error_rather_than_a_hang() {
        let e = spawn("/nonexistent/libra2-update", Job::Status)
            .expect_err("there is no such program");
        assert_eq!(e.kind(), std::io::ErrorKind::NotFound);
    }

    #[test]
    fn the_state_file_is_read_from_the_card_and_absent_is_not_an_error() {
        let dir = std::env::temp_dir()
            .join(format!("libra2-launcher2-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        let path = dir.join("state");
        assert_eq!(read_state(&path), None, "a device that has never checked");
        std::fs::write(&path, STATUS_READY).expect("state");
        let s = read_state(&path).expect("it is there now");
        assert_eq!(s.phase, Phase::Ready);
        assert!(s.available);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
