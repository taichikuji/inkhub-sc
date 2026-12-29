//! The Wi-Fi page's half of the round 9d contract: the helper's answers, and
//! the state machine the four surfaces are drawn from.
//!
//! # Nothing here opens a socket, and nothing here blocks
//!
//! `/usr/sbin/libra2-wifi` holds every verb (docs/apps.md section 11). This
//! module knows how to ask it a question, how to read the answer, and what the
//! answer means for what is on the glass. It never waits for one: a scan takes
//! `WIFI_SCAN_SECONDS` and a join is allowed thirty, and both of those are
//! whole seconds inside a frame. So a tap starts a child, the loop in
//! libra2-launcher/src/lib.rs reaps it with `try_wait`, and `Page::finished` turns the exit
//! status and the two output streams into the next state. That is the same
//! rule the weather fetcher, the app launch and the sysfs writes already
//! follow.
//!
//! # The state machine is here rather than in main.rs
//!
//! Because it is the part that can be wrong in ways a photograph does not
//! show: a wrong password has to leave the sheet open with the typing still in
//! it, a scan that comes back empty is a quiet room rather than a failure, and
//! a network that is remembered has to stop being remembered the moment it is
//! forgotten. Every one of those is a unit test at the bottom of this file,
//! against output recorded from the helper.
//!
//! # What the helper says, verbatim
//!
//! ```text
//!     status   six "key<TAB>value" lines: switch, radio, supplicant, state,
//!              ssid, ip. It always answers; a stopped supplicant is a state
//!              to draw rather than an error.
//!     scan     one line per network, strongest first:
//!              ssid<TAB>signal<TAB>open|wep|wpa|wpa2|wpa3<TAB>known|new
//!              where signal is dBm as the card reported it, a negative
//!              number, because turning that into bars is this page's
//!              decision and not the helper's.
//!     join     "join ok", or non-zero with a plain reason on stderr
//!     forget   "forget ok"
//!     known    one SSID per line, and it works with the radio off
//! ```
//!
//! A non-zero exit means the line on stderr IS the answer, and it goes in
//! front of the reader as it stands. The launcher does not invent a sentence
//! of its own for something the helper has already explained.

use std::process::{Child, Command, Stdio};

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-wifi";

/// The helper the launcher will actually run.
///
/// Overridable in the field without a rebuild, in the tradition of
/// LIBRA2_FB_ROTATE and LIBRA2_DITHER, so a stub can be put in front of the
/// page on a bench with no radio in it. The tests do not go through here:
/// they pass their own path in, because an environment variable set by one
/// test is set for every other test in the binary.
pub fn helper() -> String {
    std::env::var("LIBRA2_WIFI").unwrap_or_else(|_| HELPER.to_string())
}

/// The character a masked password is drawn with, and it is NOT Slint's.
///
/// Slint's own `InputType.password` masks with U+25CF BLACK CIRCLE: the
/// software renderer passes no override, so `password_character_fn.map_or('●',
/// ..)` in i-slint-core-1.17.1/items/text.rs:1390 decides it. None of the
/// three fonts this image ships has a glyph for U+25CF - checked by parsing
/// their cmap tables, the same way DEVIATIONS 281 found the About page's
/// serial rendering as six blank gaps - so a field in Slint's password mode
/// would draw nothing at all while the reader typed.
///
/// U+2022 BULLET is in all three, and ui/app.slint already declares it for
/// the serial mask, so the same character does both jobs.
pub const MASK: char = '\u{2022}';

/// One bullet per character of the password, for the field to draw while it
/// is masked.
///
/// Composed here rather than in the .slint for the reason every other derived
/// string in this UI is composed in Rust: a repeat count is arithmetic, and
/// .slint has no way to say it. Characters rather than bytes, so an accented
/// passphrase does not grow the mask.
pub fn mask(text: &str) -> String {
    std::iter::repeat_n(MASK, text.chars().count()).collect()
}

// --------------------------------------------------------------- the answers

/// What a network's lock is, in the helper's own five words.
///
/// WPA3 is a word of its own rather than folded into "secured" because this
/// image's wpa_supplicant has no SAE: a WPA3-only network cannot be joined at
/// all, so the page can say so instead of walking the reader through a
/// password sheet that was always going to fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Security {
    Open,
    Wep,
    Wpa,
    Wpa2,
    Wpa3,
}

impl Security {
    pub fn from_word(word: &str) -> Option<Security> {
        match word {
            "open" => Some(Security::Open),
            "wep" => Some(Security::Wep),
            "wpa" => Some(Security::Wpa),
            "wpa2" => Some(Security::Wpa2),
            "wpa3" => Some(Security::Wpa3),
            _ => None,
        }
    }

    /// Does joining it need a password? Everything but an open network.
    pub fn secured(self) -> bool {
        self != Security::Open
    }

    /// Can this device join it at all?
    pub fn joinable(self) -> bool {
        self != Security::Wpa3
    }
}

/// One line of `scan`.
#[derive(Clone, PartialEq, Debug)]
pub struct Network {
    pub ssid: String,
    /// dBm as the card reported it, so a negative number. About -50 is a
    /// strong signal and about -80 a weak one.
    pub signal: i32,
    pub security: Security,
    /// Already in the config on the card, so joining it needs no password.
    pub known: bool,
}

/// The strongest fan the list row can draw, and the weakest.
///
/// Four strengths, which is what IcWifi has. The whole fan is always drawn:
/// arcs at or under the reading are inked and the arcs above them are drawn in
/// the faint tone, which is what stock does (fb-121512, and DEVIATIONS 9d).
/// The dot is always ink, so a network in the list can never render as blank
/// paper.
pub const BARS_MAX: i32 = 3;

/// No reading at all, which is a different claim from a weak one.
///
/// It is what the row the panel draws from `status` alone carries, in the
/// seconds between the panel opening and the scan coming back: the device is
/// associated with that network and nothing has measured it. Every arc is
/// faint and the dot is ink, so the row says "this one, strength not known
/// yet" rather than inventing a fan for it. `bars()` never returns it - it is
/// what a row carries when nobody called `bars()` at all.
pub const BARS_UNKNOWN: i32 = -1;

/// dBm to one of four fans.
///
/// The bands are the conventional RSSI ones - about -55 and better is
/// excellent, -67 good, -78 fair - and they are here rather than in the helper
/// because how many arcs to ink is a drawing decision. Anything above the top
/// band clamps to a full fan rather than being refused: a card that reports
/// 0 dBm is a card sitting on the router.
///
/// THE BOTTOM BOUNDARY IS STOCK'S RATHER THAN THE CONVENTION'S. It was -78,
/// and fb-121512 is stock drawing its own panel in the same room on the same
/// afternoon: `Ironside` at -83 dBm has its innermost arc and its dot in full
/// ink and the two arcs above them faint, which is one bar and not none. So
/// the floor is -85, and 0 is what is left for a network the card can see and
/// barely hear.
pub fn bars(dbm: i32) -> i32 {
    if dbm >= -55 {
        BARS_MAX
    } else if dbm >= -67 {
        2
    } else if dbm >= -85 {
        1
    } else {
        0
    }
}

/// The networks in range, out of `scan`.
///
/// Three things happen here that the helper mostly does too, and they are done
/// again because "mostly" is not a contract:
///
///   - A NAMELESS NETWORK IS DROPPED. A hidden SSID comes through as an empty
///     first field and there is nothing to draw for it; it is reached from
///     "Add network" instead, by typing the name.
///   - DUPLICATE NAMES ARE FOLDED to the strongest. Several access points with
///     one name is the ordinary shape of a house with a mesh in it, and two
///     rows saying the same word is two rows the reader has to choose between
///     for no reason.
///   - The list comes back STRONGEST FIRST whatever order it arrived in, so
///     the page's order is the page's own and does not move if the helper's
///     sort ever changes.
///
/// A line this cannot read is logged and skipped rather than guessed at. The
/// one guess made deliberately is an unrecognised security word, which is read
/// as secured: offering to join something without a password because its lock
/// had a name we did not know is the one failure with a consequence.
pub fn parse_scan(out: &str) -> Vec<Network> {
    let mut found: Vec<Network> = Vec::new();
    for line in out.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 4 {
            say!("libra2-launcher2: wi-fi: scan line has {} fields: {line:?}", f.len());
            continue;
        }
        let ssid = f[0];
        if ssid.is_empty() {
            // A hidden network. Not an error and not worth a line in the log:
            // the helper already drops these, and a card that reports one is
            // doing what cards do.
            continue;
        }
        let Ok(signal) = f[1].parse::<i32>() else {
            say!("libra2-launcher2: wi-fi: scan signal is not a number: {line:?}");
            continue;
        };
        let security = match Security::from_word(f[2]) {
            Some(s) => s,
            None => {
                say!(
                    "libra2-launcher2: wi-fi: {:?} is not one of the five security words, \
                     reading {ssid:?} as secured",
                    f[2]
                );
                Security::Wpa
            }
        };
        let known = match f[3] {
            "known" => true,
            "new" => false,
            other => {
                say!(
                    "libra2-launcher2: wi-fi: {other:?} is neither \"known\" nor \"new\" \
                     for {ssid:?}, reading it as new"
                );
                false
            }
        };
        match found.iter_mut().find(|n| n.ssid == ssid) {
            Some(seen) => {
                if signal > seen.signal {
                    seen.signal = signal;
                    seen.security = security;
                }
                // Remembered by either row is remembered.
                seen.known |= known;
            }
            None => found.push(Network {
                ssid: ssid.to_string(),
                signal,
                security,
                known,
            }),
        }
    }
    found.sort_by(|a, b| b.signal.cmp(&a.signal));
    found
}

/// The remembered networks, out of `known`. One name per line, blanks dropped.
pub fn parse_known(out: &str) -> Vec<String> {
    let mut list: Vec<String> = Vec::new();
    for line in out.lines() {
        let name = line.trim_end_matches(['\r', '\n']);
        if name.is_empty() || list.iter().any(|k| k == name) {
            continue;
        }
        list.push(name.to_string());
    }
    list
}

/// What the switch file on the card says, which is the reader's intent rather
/// than the radio's state. Absent is not off: a reader who put a
/// wpa_supplicant.conf on the card from a computer has never heard of the
/// switch, and their radio has come up since round 2a.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Switch {
    On,
    Off,
    #[default]
    Absent,
    Unknown,
}

/// The four states the page draws, which is fewer than wpa_supplicant has.
///
/// The helper passes `wpa_state` through as the supplicant spells it, so the
/// mapping from eleven words to four lives here. `Off` is not one of
/// wpa_supplicant's at all: it is what a stopped supplicant means.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    #[default]
    Off,
    Disconnected,
    Connecting,
    Connected,
}

/// Everything `status` answered.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Status {
    pub switch: Switch,
    /// loaded, present or unloaded. Carried for the log rather than the glass.
    pub radio: String,
    pub supplicant: bool,
    pub state: State,
    /// Empty rather than the helper's "-" when there is nothing associated.
    pub ssid: String,
    pub ip: String,
    pub signal: Option<i32>,
}

/// A value the helper writes as "-" when it has nothing to say.
fn present(value: &str) -> String {
    if value == "-" {
        String::new()
    } else {
        value.to_string()
    }
}

/// wpa_supplicant's word for what it is doing, in the four this page draws.
///
/// The plain words are accepted alongside the supplicant's own, so a helper
/// that normalises them later needs no change here.
fn state_word(value: &str) -> State {
    match value.to_ascii_uppercase().as_str() {
        "COMPLETED" | "CONNECTED" => State::Connected,
        "SCANNING" | "AUTHENTICATING" | "ASSOCIATING" | "ASSOCIATED" | "4WAY_HANDSHAKE"
        | "GROUP_HANDSHAKE" | "CONNECTING" => State::Connecting,
        "OFF" => State::Off,
        // DISCONNECTED, INACTIVE, INTERFACE_DISABLED, UNINITIALIZED, the
        // helper's own "unknown", and its "-" for a supplicant that is not
        // running. Every one of them means the same thing to this page: the
        // radio is up and it is on nothing.
        _ => State::Disconnected,
    }
}

pub fn parse_status(out: &str) -> Status {
    let mut s = Status::default();
    let mut state_seen = State::Disconnected;
    for line in out.lines() {
        let Some((key, value)) = line.split_once('\t') else {
            if !line.trim().is_empty() {
                say!("libra2-launcher2: wi-fi: status line has no tab in it: {line:?}");
            }
            continue;
        };
        match key {
            "switch" => {
                s.switch = match value {
                    "on" => Switch::On,
                    "off" => Switch::Off,
                    "absent" => Switch::Absent,
                    _ => Switch::Unknown,
                }
            }
            "radio" => s.radio = value.to_string(),
            "supplicant" => s.supplicant = value == "running",
            "state" => state_seen = state_word(value),
            "ssid" => s.ssid = present(value),
            "ip" => s.ip = present(value),
            "signal" => s.signal = value.parse::<i32>().ok().filter(|v| (-120..=0).contains(v)),
            other => {
                say!("libra2-launcher2: wi-fi: status says {other:?}, which is not a key");
            }
        }
    }
    // The supplicant is the fact and the state word is only meaningful under
    // it. With nothing answering on the control socket the radio is off,
    // whatever the last state word was.
    s.state = if s.supplicant { state_seen } else { State::Off };
    if s.state != State::Connected {
        s.ssid.clear();
        s.ip.clear();
        s.signal = None;
    }
    s
}

/// The helper's own sentence, ready to put in front of the reader.
///
/// It is the helper's words rather than ours: "the password was not accepted
/// by guest" is a better line than anything the launcher could guess from an
/// exit status. Only three things are done to it - the "libra2-wifi: " prefix
/// comes off, only the first line is kept because the rest is detail for the
/// log, and it is given a capital and a full stop so it reads as a sentence on
/// a page of sentences.
pub fn reason(stderr: &str) -> String {
    let first = stderr
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let first = first.strip_prefix("libra2-wifi: ").unwrap_or(first).trim();
    if first.is_empty() {
        // Said out loud rather than papered over: something failed and told us
        // nothing, and the reader is owed that fact rather than silence.
        return "Wi Fi could not do that, and did not say why.".to_string();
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

// ------------------------------------------------------------ running it

/// Start one run of the helper.
///
/// STDIN IS NEVER INHERITED. The helper reads a passphrase from stdin when
/// stdin is not a terminal, so a launcher started from a shell would hand it
/// the shell's terminal and `join` would sit waiting for a line nobody was
/// going to type. Null when there is no passphrase, a pipe when there is, and
/// never anything else.
///
/// The passphrase goes down that pipe and nowhere else: not in the argument
/// vector, so it is never in /proc/<pid>/cmdline for another process to read,
/// and never in a log line here.
pub fn spawn(
    helper: &str,
    args: &[&str],
    passphrase: Option<&str>,
) -> std::io::Result<Child> {
    let mut cmd = Command::new(helper);
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(if passphrase.is_some() { Stdio::piped() } else { Stdio::null() });
    let mut child = cmd.spawn()?;
    if let Some(secret) = passphrase {
        use std::io::Write;
        // Taken rather than borrowed, so the pipe is closed the moment the
        // bytes are written: the helper's `cat` waits for end of file, and a
        // handle left open here would be a join that never starts.
        match child.stdin.take() {
            Some(mut pipe) => {
                if let Err(e) = pipe.write_all(secret.as_bytes()) {
                    say!("libra2-launcher2: wi-fi: the passphrase would not go down the pipe: {e}");
                }
            }
            None => say!("libra2-launcher2: wi-fi: no pipe to put the passphrase on"),
        }
    }
    Ok(child)
}

/// Collect an exited child. Returns success, stdout and stderr.
///
/// Called only after `try_wait` has already said the child is gone, so the
/// read to end of file returns what is in the pipes and does not wait.
pub fn collect(child: Child) -> (bool, String, String) {
    match child.wait_with_output() {
        Ok(out) => (
            out.status.success(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ),
        Err(e) => {
            say!("libra2-launcher2: wi-fi: cannot collect the helper: {e}");
            (false, String::new(), String::new())
        }
    }
}

// -------------------------------------------------------- the state machine

/// What one run of the helper was asked for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Job {
    /// `on` or `off`.
    Switch(bool),
    Status,
    Scan,
    Join {
        ssid: String,
        /// Raised from the login sheet, so a refusal belongs on the sheet with
        /// the typing still in it rather than on the page behind it.
        from_login: bool,
    },
    Disconnect,
    Forget(String),
    Known,
}

/// The login surface, while it is up.
#[derive(Clone, PartialEq, Debug)]
pub struct Login {
    /// The network being joined. Editable only while `adding` is true.
    pub ssid: String,
    /// Raised by "Add network" rather than by a row, so the name is a field
    /// the reader fills in: a hidden network is not in any scan.
    pub adding: bool,
    /// "Show password" is ticked, so the field draws the characters.
    pub show: bool,
    /// Why the last attempt was refused, in the helper's words. The sheet
    /// STAYS OPEN when this is set, because the reader is one edit away from a
    /// password that works and closing it would throw away typing on a panel
    /// where every keystroke costs a repaint.
    pub notice: String,
    /// A join is out. The commit is not offered twice.
    pub joining: bool,
}

impl Login {
    fn new(ssid: &str, adding: bool) -> Login {
        Login {
            ssid: ssid.to_string(),
            adding,
            show: false,
            notice: String::new(),
            joining: false,
        }
    }
}

/// Everything the four Wi-Fi surfaces are drawn from.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Page {
    pub status: Status,
    pub nets: Vec<Network>,
    pub known: Vec<String>,
    /// The one run of the helper that is out, if any. One at a time: the
    /// helper takes a lock on the control socket anyway, and two scans racing
    /// would put two lists on the same page.
    pub running: Option<Job>,
    /// One line on the page, in the reader's own words.
    pub notice: String,
    pub login: Option<Login>,
    /// The Edit page's ticks, by NAME rather than by row: the list can be
    /// rebuilt under them by a `known` that came back while the reader was
    /// choosing, and a row index would then be pointing at a different network.
    pub ticked: Vec<String>,
    /// Networks still to forget after the one that is out. `Delete` takes as
    /// many as are ticked and the helper takes one at a time.
    pub queue: Vec<String>,
}

/// What a tap on a row of the network list landed on.
///
/// An enum rather than an `Option<Network>` because "the row the panel drew
/// from `status` before the scan came back" is a real answer and not a
/// failure: it is the network the reader is already on, and a tap on it does
/// nothing. Reporting that as "no network at row 0" would put a fault in the
/// log for an ordinary press.
#[derive(Clone, PartialEq, Debug)]
pub enum Tap {
    /// A network the scan found, with everything the decision needs.
    Net(Network),
    /// The network this device is on, drawn before any scan measured it.
    Joined,
    /// There is no such row.
    Nothing,
}

/// One row of a network list, as the UI draws it.
#[derive(Clone, PartialEq, Debug)]
pub struct Row {
    pub ssid: String,
    pub bars: i32,
    pub secure: bool,
    pub connected: bool,
    pub known: bool,
}

impl Page {
    pub fn new() -> Page {
        Page::default()
    }

    /// Is the radio up? The supplicant answering is the fact; the switch file
    /// is only what somebody asked for.
    pub fn on(&self) -> bool {
        self.status.state != State::Off
    }

    pub fn scanning(&self) -> bool {
        self.running == Some(Job::Scan)
    }

    /// The network a join is currently out for, if one is.
    pub fn joining(&self) -> Option<&str> {
        match &self.running {
            Some(Job::Join { ssid, .. }) => Some(ssid.as_str()),
            _ => None,
        }
    }

    pub fn connected_to(&self) -> &str {
        if self.status.state == State::Connected {
            &self.status.ssid
        } else {
            ""
        }
    }

    /// The list, as rows.
    ///
    /// THE NETWORK THIS DEVICE IS ON IS ALWAYS A ROW, and that is round 9d-2.
    /// The panel used to draw `nets` and nothing else, and `nets` is filled by
    /// a scan; a scan takes `WIFI_SCAN_SECONDS` and nothing started one when
    /// the panel opened. So the panel of a device sitting on a network drew a
    /// switch, a rule and a link, with an empty band between them
    /// (out/shots/20260905-122615-wifi-popup.png). `status` already knew the
    /// name, and it knows it the moment the panel opens.
    ///
    /// So the connected network is put at the head of the list whenever the
    /// scan has not got to it yet. What that row claims is exactly what
    /// `status` said and not one field more:
    ///
    ///   - `bars` is `BARS_UNKNOWN`, because nothing has measured it;
    ///   - `secure` is FALSE, because nothing said it was locked. `parse_scan`
    ///     reads an unknown lock as secured, and that is right there because a
    ///     row offered without a password has a consequence; here there is
    ///     none - the reader is already joined - and a padlock nobody reported
    ///     would be decoration this list invented;
    ///   - `known` is true, which is a fact rather than a guess: wpa_supplicant
    ///     cannot be associated with a network it has no block for.
    ///
    /// The scan lands seconds later, the real row replaces this one with its
    /// fan and its lock, and that is the one partial repaint the arrival costs.
    pub fn rows(&self) -> Vec<Row> {
        let joined = self.connected_to().to_string();
        let mut rows: Vec<Row> = self
            .nets
            .iter()
            .map(|n| Row {
                ssid: n.ssid.clone(),
                bars: bars(n.signal),
                secure: n.security.secured(),
                connected: !joined.is_empty() && joined == n.ssid,
                known: n.known,
            })
            .collect();
        if !joined.is_empty() && !rows.iter().any(|r| r.ssid == joined) {
            rows.insert(
                0,
                Row {
                    ssid: joined,
                    bars: self.status.signal.map(bars).unwrap_or(BARS_UNKNOWN),
                    secure: false,
                    connected: true,
                    known: true,
                },
            );
        }
        rows.sort_by_key(|row| !row.connected);
        rows
    }

    /// What a tap on row `i` of the list is a tap on.
    ///
    /// The list is `rows()` and the scan's results are `nets`, and since the
    /// connected network can be a row that no scan produced those two are not
    /// the same index any more. Everything that acts on a tap comes through
    /// here rather than reading `nets` by row number.
    pub fn tapped(&self, i: i32) -> Tap {
        if i < 0 {
            return Tap::Nothing;
        }
        let Some(row) = self.rows().into_iter().nth(i as usize) else {
            return Tap::Nothing;
        };
        match self.nets.iter().find(|n| n.ssid == row.ssid) {
            Some(net) => Tap::Net(net.clone()),
            // The row `status` put there. The reader is already on it, so
            // there is nothing to join and nothing to say.
            None => Tap::Joined,
        }
    }

    /// What the page says about the radio, in words rather than in a state
    /// name. Empty when there is nothing worth saying, which is the ordinary
    /// case: the list itself is the answer.
    pub fn line(&self) -> String {
        if !self.notice.is_empty() {
            return self.notice.clone();
        }
        if let Some(ssid) = self.joining() {
            return format!("Joining {ssid}...");
        }
        if self.running == Some(Job::Disconnect) {
            return "Disconnecting...".to_string();
        }
        if let Some(Job::Switch(on)) = self.running {
            return if on { "Turning Wi-Fi on..." } else { "Turning Wi-Fi off..." }.to_string();
        }
        if self.scanning() {
            return "Scanning...".to_string();
        }
        match self.status.state {
            State::Off => "Turn Wi Fi on to see the networks around you.".to_string(),
            State::Connecting => "Connecting...".to_string(),
            State::Connected => String::new(),
            State::Disconnected if self.nets.is_empty() => {
                "No networks found. Move closer to your router and try again.".to_string()
            }
            State::Disconnected => String::new(),
        }
    }

    /// Note that a run of the helper has started.
    pub fn began(&mut self, job: Job) {
        if let Job::Join { .. } = job {
            if let Some(l) = self.login.as_mut() {
                l.joining = true;
                l.notice.clear();
            }
        }
        // A fresh question clears the last answer's complaint. Kept for the
        // login sheet's own notice, which is cleared where the join starts.
        self.notice.clear();
        self.running = Some(job);
    }

    /// A run of the helper has ended. This is the whole state machine.
    pub fn finished(&mut self, ok: bool, stdout: &str, stderr: &str) {
        let Some(job) = self.running.take() else {
            say!("libra2-launcher2: wi-fi: a helper finished that nothing had started");
            return;
        };
        match job {
            Job::Switch(want) => {
                if ok {
                    // What the radio is doing is asked for straight after
                    // this, because "on" only means the supplicant started.
                    // Until that answer arrives the page shows the intent,
                    // which is what the reader just pressed.
                    self.status.state = if want { State::Disconnected } else { State::Off };
                    if !want {
                        self.nets.clear();
                        self.status.ssid.clear();
                        self.status.ip.clear();
                    }
                } else {
                    self.notice = reason(stderr);
                }
            }
            Job::Status => {
                if ok {
                    self.status = parse_status(stdout);
                    if !self.on() {
                        self.nets.clear();
                    }
                } else {
                    // status always answers, so a failure here is the helper
                    // not being there at all.
                    self.notice = reason(stderr);
                    self.status = Status::default();
                    self.nets.clear();
                }
            }
            Job::Scan => {
                if ok {
                    self.nets = parse_scan(stdout);
                } else {
                    self.nets.clear();
                    self.notice = reason(stderr);
                }
            }
            Job::Join { ssid, from_login } => {
                if ok {
                    self.login = None;
                    // Remembered from now on, without waiting for the next
                    // `known`: the helper saves the network as part of the
                    // join, so the Edit page must not need a round trip to
                    // agree.
                    if !self.known.iter().any(|k| *k == ssid) {
                        self.known.push(ssid.clone());
                    }
                    if let Some(n) = self.nets.iter_mut().find(|n| n.ssid == ssid) {
                        n.known = true;
                    }
                    self.status.state = State::Connected;
                    self.status.ssid = ssid;
                } else if from_login {
                    if let Some(l) = self.login.as_mut() {
                        l.joining = false;
                        l.notice = reason(stderr);
                    } else {
                        // The sheet went away under the join, which nothing
                        // does today. The answer still belongs on the glass.
                        self.notice = reason(stderr);
                    }
                } else {
                    self.notice = reason(stderr);
                }
            }
            Job::Disconnect => {
                if ok {
                    self.status.state = State::Disconnected;
                    self.status.ssid.clear();
                    self.status.ip.clear();
                    self.status.signal = None;
                } else {
                    self.notice = reason(stderr);
                }
            }
            Job::Forget(ssid) => {
                if ok {
                    self.known.retain(|k| *k != ssid);
                    self.ticked.retain(|p| *p != ssid);
                    if let Some(n) = self.nets.iter_mut().find(|n| n.ssid == ssid) {
                        n.known = false;
                    }
                    if self.connected_to() == ssid {
                        self.status.state = State::Disconnected;
                        self.status.ssid.clear();
                        self.status.ip.clear();
                    }
                } else {
                    // The rest of the queue is dropped: a delete that half
                    // happened and kept going would leave the reader working
                    // out which of five names went.
                    self.queue.clear();
                    self.notice = reason(stderr);
                }
            }
            Job::Known => {
                if ok {
                    self.known = parse_known(stdout);
                    self.ticked.retain(|p| self.known.iter().any(|k| k == p));
                } else {
                    self.notice = reason(stderr);
                }
            }
        }
    }

    /// The next network to forget, taken off the queue.
    pub fn next_forget(&mut self) -> Option<String> {
        if self.queue.is_empty() {
            None
        } else {
            Some(self.queue.remove(0))
        }
    }

    // --- the login surface --------------------------------------------------

    /// Raise the sheet for a network in the list.
    pub fn open_login(&mut self, ssid: &str) {
        self.login = Some(Login::new(ssid, false));
    }

    /// Raise it for a network that is not in any list, which is what a hidden
    /// one is: the name is a field rather than a heading.
    pub fn open_add(&mut self) {
        self.login = Some(Login::new("", true));
    }

    pub fn close_login(&mut self) {
        self.login = None;
    }

    // --- the Edit page's ticks ----------------------------------------------

    pub fn toggle_tick(&mut self, ssid: &str) {
        match self.ticked.iter().position(|p| p == ssid) {
            Some(i) => {
                self.ticked.remove(i);
            }
            None => self.ticked.push(ssid.to_string()),
        }
    }

    pub fn all_ticked(&self) -> bool {
        !self.known.is_empty() && self.ticked.len() == self.known.len()
    }

    /// The Select All band, which is a toggle: all of them, or none.
    pub fn tick_all(&mut self, on: bool) {
        self.ticked = if on { self.known.clone() } else { Vec::new() };
    }

    pub fn is_ticked(&self, ssid: &str) -> bool {
        self.ticked.iter().any(|p| p == ssid)
    }

    /// Arm the delete. Returns the first network to forget, or nothing when
    /// nothing is ticked.
    ///
    /// Nothing ticked is a press that does nothing, and that is deliberate:
    /// stock greys the button out and this build does not grey controls
    /// (DEVIATIONS 242). The safety is in what the press does.
    pub fn begin_delete(&mut self) -> Option<String> {
        if self.ticked.is_empty() {
            return None;
        }
        self.queue = self.ticked.clone();
        self.next_forget()
    }
}

// --------------------------------------------------------------- the drawing

/// Hand a repeater its rows, and hand it a NEW MODEL only when it has to have
/// one.
///
/// ROUND 26B'S RULE, ARRIVING HERE IN ROUND 9D-2 because this round is the
/// first thing that ever republished a Wi-Fi list while one was on the glass.
/// `set_networks(ModelRc::new(VecModel::from(..)))` resets a repeater
/// wholesale however few rows differ, because Slint compares models by
/// identity and a fresh `Rc` is never the one the window is holding. Measured
/// in `libra2-hittest/src/main.rs` with the old publish in place: the scan landing
/// behind an open panel handed the driver `(0, 0, 1680, 1264)`, every pixel
/// the panel has, for three rows appearing inside one card. Held, it is a
/// partial over the card.
///
/// It is not only a repaint, and libra2-files/src/view.rs carries the longer version:
/// a press and a release are two passes of the loop, so a republish between
/// them destroys the item the press landed on and the click never happens.
/// This list is a list of controls.
///
/// A row COUNT that changed is a different list rather than the same one with
/// different words on it, and that does take a new model.
macro_rules! sync {
    ($ui:expr, $get:ident, $set:ident, $fresh:expr) => {{
        use slint::Model;
        let fresh = $fresh;
        let showing = $ui.$get();
        if showing.row_count() != fresh.len() {
            $ui.$set(slint::ModelRc::new(slint::VecModel::from(fresh)));
        } else {
            for (i, row) in fresh.into_iter().enumerate() {
                if showing.row_data(i).as_ref() != Some(&row) {
                    showing.set_row_data(i, row);
                }
            }
        }
    }};
}

/// Push the whole of the Wi-Fi state at the UI.
///
/// HERE rather than in main.rs, for the reason weather::publish is here: the
/// preview harness and the hit test call this same function, so what the owner
/// is shown is composed by the code the device runs. A harness with its own
/// publisher is a harness showing a design rather than a screen.
///
/// Everything a Wi-Fi surface draws comes through this one function, out of
/// one state machine, so the connection page, the list, the Edit page and the
/// top bar's panel cannot come to disagree about what the radio is doing.
///
/// TWO PROPERTIES ARE DELIBERATELY NOT SET HERE: wifi-login-ssid and
/// wifi-password. They are two-way, they belong to the TextInputs on the login
/// page, and republishing them mid-keystroke would take what the reader is
/// typing away from them. They are written exactly where the page is raised
/// and where it is closed.
const IDLE_CONFIG: &str = "/mnt/onboard/libra2-linux/wifi/idle-minutes";
pub fn idle_minutes() -> u32 {
    match std::fs::read_to_string(IDLE_CONFIG).unwrap_or_default().trim().parse() {
        Ok(n @ (0 | 5 | 10 | 15 | 30)) => n, _ => 5,
    }
}
pub fn cycle_idle() -> std::io::Result<()> {
    use std::io::Write;
    let choices = [0, 5, 10, 15, 30];
    let next = choices[(choices.iter().position(|v| *v == idle_minutes()).unwrap_or(1) + 1) % choices.len()];
    let path = std::path::Path::new(IDLE_CONFIG);
    std::fs::create_dir_all(path.parent().unwrap())?;
    let tmp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&tmp)?;
    writeln!(file, "{next}")?;
    file.sync_all()?;
    std::fs::rename(tmp, path)
}


pub fn publish(ui: &crate::MainWindow, page: &Page) {
    let idle = idle_minutes();
    ui.set_wifi_idle_label(if idle == 0 { "Never".into() } else { format!("{idle} minutes").into() });
    ui.set_wifi_on(page.on());
    ui.set_wifi_ssid(page.connected_to().into());
    ui.set_wifi_busy(page.running.is_some());
    ui.set_wifi_joining_ssid(page.joining().unwrap_or("").into());
    ui.set_wifi_disconnecting(page.running == Some(Job::Disconnect));
    ui.set_wifi_connected(page.status.state == State::Connected);
    ui.set_wifi_connecting(page.status.state == State::Connecting || page.joining().is_some());
    let level = if page.status.state == State::Connected {
        page.status.signal.map(bars).or_else(|| page.nets.iter()
            .find(|n| n.ssid == page.status.ssid).map(|n| bars(n.signal)))
    } else { None };
    ui.set_wifi_bars(level.unwrap_or(BARS_UNKNOWN));
    // TWO LINES, and the difference is which pages carry them.
    //
    // `wifi-notice` is the whole state in words - "Scanning...", "No networks
    // found...", "Turn Wi Fi on..." - and it belongs on the surfaces that show
    // a list, because there it is what stands in for one.
    //
    // `wifi-fault` is ONLY what went wrong. The connection page and the Edit
    // page carry that one, because stock's have no such line at all
    // (IMG_2646, IMG_2647) and a page that always said "Turn Wi Fi on to see
    // the networks around you" under a switch already reading Off would be
    // saying it twice. Something the reader asked for and did not get is the
    // one thing worth breaking parity for.
    ui.set_wifi_notice(page.line().into());
    ui.set_wifi_fault(page.notice.as_str().into());

    sync!(
        ui,
        get_networks,
        set_networks,
        page.rows()
            .into_iter()
            .map(|row| crate::NetEntry {
                name: row.ssid.into(),
                bars: row.bars,
                secure: row.secure,
                connected: row.connected,
                known: row.known,
            })
            .collect::<Vec<_>>()
    );

    sync!(
        ui,
        get_wifi_known,
        set_wifi_known,
        page.known.iter().map(|k| k.as_str().into()).collect::<Vec<slint::SharedString>>()
    );
    sync!(
        ui,
        get_wifi_ticked,
        set_wifi_ticked,
        page.known.iter().map(|k| page.is_ticked(k)).collect::<Vec<bool>>()
    );
    ui.set_wifi_all_ticked(page.all_ticked());
    // Composed here because .slint cannot put a number in a string, and stock
    // writes the count into the words: "Select All (1)" (IMG_2647).
    ui.set_wifi_select_all_label(format!("Select All ({})", page.known.len()).into());

    match page.login.as_ref() {
        Some(l) => {
            ui.set_wifi_adding(l.adding);
            ui.set_wifi_show_password(l.show);
            ui.set_wifi_login_notice(l.notice.as_str().into());
            ui.set_wifi_joining(l.joining);
        }
        None => {
            ui.set_wifi_adding(false);
            ui.set_wifi_show_password(false);
            ui.set_wifi_login_notice("".into());
            ui.set_wifi_joining(false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The helper's own output, recorded from a working unit and checked in
    // under fixtures/ rather than typed into this file.
    //
    // ONE recording, read by three readers: these tests, the preview harness
    // and the hit test. That is the weather round's rule and it is here for the
    // same reason - a harness with its own idea of what a scan looks like is a
    // harness proving nothing about the parser, and a parser test with its own
    // idea is a test proving nothing about the screen.

    /// A scan with everything awkward in it: a mesh (heero twice, at two
    /// strengths), a hidden network (no name at all), an open one, a WEP one,
    /// and four signal levels that come out as four different fans.
    const SCAN: &str = include_str!("../fixtures/wifi-scan.txt");
    /// What `libra2-wifi scan` answered on the working reader on 5 September
    /// 2026, in the room stock's own fb-121512 was captured in, quoted in
    /// docs/plans/round-9d-2-wifi-panel-list.md. Four networks, one of them
    /// the one this device is on, one open, and one at -83 dBm.
    const SCAN_BENCH: &str = include_str!("../fixtures/wifi-scan-bench.txt");
    const STATUS_CONNECTED: &str = include_str!("../fixtures/wifi-status-connected.txt");
    const STATUS_OFF: &str = include_str!("../fixtures/wifi-status-off.txt");
    const STATUS_CONNECTING: &str = include_str!("../fixtures/wifi-status-connecting.txt");
    /// What `join` writes on stderr when the password is wrong. The helper's
    /// own sentence, from cmd_join's join_failed call.
    const WRONG_PASSWORD: &str = include_str!("../fixtures/wifi-join-wrong-password.txt");

    #[test]
    fn a_scan_folds_a_mesh_and_drops_a_hidden_network() {
        let nets = parse_scan(SCAN);
        let names: Vec<&str> = nets.iter().map(|n| n.ssid.as_str()).collect();
        // Five lines with names, one of which is a second sighting of heero,
        // and one line with no name at all.
        assert_eq!(names, vec!["heero", "c2f37b", "oldbox", "guest"]);
        // The mesh folded to its STRONGEST access point, not its last.
        assert_eq!(nets[0].signal, -42);
        assert!(nets[0].known);
        assert_eq!(nets[0].security, Security::Wpa2);
        assert_eq!(nets[1].security, Security::Open);
        assert!(!nets[1].known);
        assert_eq!(nets[2].security, Security::Wep);
    }

    #[test]
    fn the_list_comes_back_strongest_first_whatever_order_it_arrived_in() {
        let nets = parse_scan("weak\t-90\topen\tnew\nstrong\t-30\topen\tnew\n");
        assert_eq!(nets[0].ssid, "strong");
        assert_eq!(nets[1].ssid, "weak");
    }

    #[test]
    fn a_line_this_cannot_read_is_skipped_and_the_rest_of_the_scan_survives() {
        let nets = parse_scan("good\t-50\twpa2\tknown\nrubbish\nalso good\t-60\topen\tnew\n");
        assert_eq!(nets.len(), 2);
        let nets = parse_scan("good\t-50\twpa2\tknown\nbad\tnot a number\topen\tnew\n");
        assert_eq!(nets.len(), 1);
    }

    #[test]
    fn a_security_word_we_do_not_know_is_read_as_secured() {
        let nets = parse_scan("mystery\t-50\twpa4\tnew\n");
        assert!(nets[0].security.secured(), "a lock we cannot name still needs a password");
    }

    #[test]
    fn wpa3_is_named_because_this_device_cannot_join_one() {
        let nets = parse_scan("newrouter\t-40\twpa3\tnew\n");
        assert_eq!(nets[0].security, Security::Wpa3);
        assert!(nets[0].security.secured());
        assert!(!nets[0].security.joinable());
        assert!(Security::Wpa2.joinable());
    }

    #[test]
    fn dbm_becomes_one_of_four_fans() {
        assert_eq!(bars(0), 3);
        assert_eq!(bars(-42), 3);
        assert_eq!(bars(-55), 3);
        assert_eq!(bars(-56), 2);
        assert_eq!(bars(-67), 2);
        assert_eq!(bars(-68), 1);
        assert_eq!(bars(-85), 1);
        assert_eq!(bars(-86), 0);
        assert_eq!(bars(-120), 0);
        // Every fan the icon can draw is reachable, and none is out of range,
        // and no reading ever comes out as the "nothing measured this" value.
        for dbm in -120..=0 {
            let b = bars(dbm);
            assert!((0..=BARS_MAX).contains(&b), "{dbm} dBm gave {b} bars");
            assert_ne!(b, BARS_UNKNOWN, "{dbm} dBm gave the no-reading fan");
        }
    }

    /// The four fans the bench's own room draws, against the picture stock
    /// drew of the same room on the same afternoon.
    ///
    /// fb-121512: heero, guest and c2f37b are black arc to arc, and Ironside
    /// has its inner arc and its dot in ink with the two above them at level
    /// 191. That is 3, 3, 3 and 1, and the last of those is why the bottom
    /// boundary moved from -78 to -85.
    #[test]
    fn the_bench_scan_draws_the_fans_stock_drew() {
        let nets = parse_scan(SCAN_BENCH);
        let fans: Vec<(String, i32)> =
            nets.iter().map(|n| (n.ssid.clone(), bars(n.signal))).collect();
        assert_eq!(
            fans,
            vec![
                ("heero".to_string(), 3),
                ("guest".to_string(), 3),
                ("c2f37b".to_string(), 3),
                ("Ironside".to_string(), 1),
            ]
        );
    }

    // --- round 9d-2: what the panel has to draw the moment it opens ---------
    //
    // The fault these four are about, from the bench on 5 September 2026: the
    // panel drew its switch, its rule and its link with nothing between them
    // on a device that was CONNECTED, because the list was `nets` and `nets`
    // is filled by a scan that nothing had started. `status` knew the name the
    // whole time.

    /// A page that has had one `status` and no scan at all, which is exactly
    /// what the launcher holds when the reader taps the Wi-Fi glyph.
    fn connected_and_nothing_scanned() -> Page {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_CONNECTED, "");
        assert!(p.nets.is_empty(), "no scan has run");
        p
    }

    #[test]
    fn the_connected_network_is_a_row_before_any_scan_has_run() {
        let p = connected_and_nothing_scanned();
        let rows = p.rows();
        assert_eq!(rows.len(), 1, "the panel has something to draw");
        assert_eq!(rows[0].ssid, "heero");
        assert!(rows[0].connected, "ticked and marked CONNECTED");
        assert!(rows[0].known, "wpa_supplicant cannot associate without a block");
        // No reading, and NOT a weak one: nothing has measured this network.
        assert_eq!(rows[0].bars, BARS_UNKNOWN);
        // And no padlock, because nothing said there was one.
        assert!(!rows[0].secure);
    }

    #[test]
    fn the_scan_replaces_the_row_status_put_there_rather_than_doubling_it() {
        let mut p = connected_and_nothing_scanned();
        p.began(Job::Scan);
        p.finished(true, SCAN_BENCH, "");
        let rows = p.rows();
        let names: Vec<&str> = rows.iter().map(|r| r.ssid.as_str()).collect();
        assert_eq!(names, vec!["heero", "guest", "c2f37b", "Ironside"]);
        assert_eq!(rows.iter().filter(|r| r.connected).count(), 1);
        // The row is the scan's now: a measured fan and the lock it reported.
        assert_eq!(rows[0].bars, 3);
        assert!(rows[0].secure);
        assert!(rows[0].known);
        // And the weakest is the weakest, which is what the faint arcs draw.
        assert_eq!(rows[3].bars, 1);
    }

    #[test]
    fn a_tap_on_the_row_status_put_there_is_not_a_fault() {
        let p = connected_and_nothing_scanned();
        // The row exists, there is no Network behind it, and that is an
        // answer rather than "no network at row 0".
        assert_eq!(p.tapped(0), Tap::Joined);
        assert_eq!(p.tapped(1), Tap::Nothing);
        assert_eq!(p.tapped(-1), Tap::Nothing);

        let mut p = p;
        p.began(Job::Scan);
        p.finished(true, SCAN_BENCH, "");
        // Once the scan has landed the same row is a network again, and the
        // indexes the .slint hands back still line up with the list it drew.
        match p.tapped(0) {
            Tap::Net(n) => assert_eq!(n.ssid, "heero"),
            other => panic!("row 0 is heero, not {other:?}"),
        }
        match p.tapped(2) {
            Tap::Net(n) => {
                assert_eq!(n.ssid, "c2f37b");
                assert!(!n.security.secured(), "the open one");
            }
            other => panic!("row 2 is c2f37b, not {other:?}"),
        }
        assert_eq!(p.tapped(4), Tap::Nothing);
    }

    #[test]
    fn a_radio_that_is_off_lists_nothing_at_all() {
        let mut p = connected_and_nothing_scanned();
        assert_eq!(p.rows().len(), 1);
        p.began(Job::Status);
        p.finished(true, STATUS_OFF, "");
        // parse_status clears the ssid when the state is not Connected, so
        // there is no row for the switch to leave behind.
        assert!(p.rows().is_empty());
        assert_eq!(p.tapped(0), Tap::Nothing);
        assert_eq!(p.line(), "Turn Wi Fi on to see the networks around you.");
    }

    #[test]
    fn status_reads_the_six_keys() {
        let s = parse_status(STATUS_CONNECTED);
        assert_eq!(s.switch, Switch::On);
        assert_eq!(s.radio, "loaded");
        assert!(s.supplicant);
        assert_eq!(s.state, State::Connected);
        assert_eq!(s.ssid, "heero");
        assert_eq!(s.ip, "192.168.1.34");
    }

    #[test]
    fn a_stopped_supplicant_is_off_rather_than_an_error() {
        let s = parse_status(STATUS_OFF);
        assert_eq!(s.switch, Switch::Off);
        assert!(!s.supplicant);
        assert_eq!(s.state, State::Off);
        // The helper writes "-" for nothing; the page draws nothing.
        assert_eq!(s.ssid, "");
        assert_eq!(s.ip, "");
    }

    #[test]
    fn the_handshake_states_are_connecting_and_the_rest_are_disconnected() {
        assert_eq!(parse_status(STATUS_CONNECTING).state, State::Connecting);
        for word in ["SCANNING", "ASSOCIATING", "ASSOCIATED", "GROUP_HANDSHAKE", "connecting"] {
            let out = format!("supplicant\trunning\nstate\t{word}\n");
            assert_eq!(parse_status(&out).state, State::Connecting, "{word}");
        }
        for word in ["DISCONNECTED", "INACTIVE", "INTERFACE_DISABLED", "unknown"] {
            let out = format!("supplicant\trunning\nstate\t{word}\n");
            assert_eq!(parse_status(&out).state, State::Disconnected, "{word}");
        }
    }

    #[test]
    fn a_supplicant_that_is_not_running_beats_whatever_the_state_word_said() {
        let s = parse_status("supplicant\tstopped\nstate\tCOMPLETED\nssid\theero\n");
        assert_eq!(s.state, State::Off);
        assert_eq!(s.ssid, "");
    }

    #[test]
    fn known_networks_come_back_one_per_line_without_repeats() {
        assert_eq!(parse_known("heero\nguest\n\nheero\n"), vec!["heero", "guest"]);
        assert!(parse_known("").is_empty());
    }

    #[test]
    fn the_reason_is_the_helpers_own_sentence() {
        assert_eq!(reason(WRONG_PASSWORD), "The password was not accepted by guest.");
        // Only the first line: the rest is detail for the log.
        assert_eq!(
            reason("libra2-wifi: joined heero, but the network could not be saved\nThe file needs update_config=1 in it.\n"),
            "Joined heero, but the network could not be saved."
        );
        // Nothing at all is said out loud rather than papered over.
        assert_eq!(reason(""), "Wi Fi could not do that, and did not say why.");
        assert!(!reason("libra2-wifi: not found").is_empty());
    }

    #[test]
    fn the_mask_is_a_character_the_shipped_fonts_have() {
        assert_eq!(mask("hunter2"), "•••••••");
        assert_eq!(mask(""), "");
        // Accents are one bullet each, not one per byte.
        assert_eq!(mask("café").chars().count(), 4);
        // U+25CF is Slint's own mask and is in none of the three fonts.
        assert!(!mask("x").contains('\u{25cf}'));
        assert_eq!(MASK, '\u{2022}');
    }

    // --- the state machine ---------------------------------------------------

    /// A page with the radio up and a scan already in it.
    fn scanned() -> Page {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_CONNECTED, "");
        p.began(Job::Scan);
        p.finished(true, SCAN, "");
        p
    }

    #[test]
    fn a_scan_that_finishes_fills_the_list_and_stops_saying_scanning() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_CONNECTED, "");
        p.began(Job::Scan);
        assert!(p.scanning());
        assert_eq!(p.line(), "Scanning...");
        p.finished(true, SCAN, "");
        assert!(!p.scanning());
        assert_eq!(p.rows().len(), 4);
        assert_eq!(p.line(), "");
    }

    #[test]
    fn the_joined_network_is_the_row_that_says_connected() {
        let p = scanned();
        let rows = p.rows();
        assert_eq!(rows[0].ssid, "heero");
        assert!(rows[0].connected, "the one status named");
        assert!(rows[0].secure);
        assert_eq!(rows[0].bars, 3);
        assert!(rows[1..].iter().all(|r| !r.connected), "and only that one");
        // The open one draws no lock.
        assert!(!rows[1].secure);
    }

    #[test]
    fn nothing_is_connected_while_the_radio_is_off() {
        let mut p = scanned();
        p.began(Job::Status);
        p.finished(true, STATUS_OFF, "");
        assert!(!p.on());
        assert_eq!(p.connected_to(), "");
        // The list goes with it: those networks were seen by a radio that is
        // no longer listening.
        assert!(p.rows().is_empty());
        assert_eq!(p.line(), "Turn Wi Fi on to see the networks around you.");
    }

    #[test]
    fn an_empty_scan_is_a_quiet_room_rather_than_a_failure() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, "switch\ton\nsupplicant\trunning\nstate\tDISCONNECTED\n", "");
        p.began(Job::Scan);
        p.finished(true, "", "");
        assert!(p.on());
        assert!(p.rows().is_empty());
        assert_eq!(
            p.line(),
            "No networks found. Move closer to your router and try again."
        );
    }

    #[test]
    fn a_wrong_password_keeps_the_sheet_up_with_the_words_on_it() {
        let mut p = scanned();
        p.open_login("guest");
        assert!(p.login.is_some());
        p.began(Job::Join { ssid: "guest".into(), from_login: true });
        assert_eq!(p.joining(), Some("guest"));
        assert_eq!(p.line(), "Joining guest...");
        assert!(p.login.as_ref().unwrap().joining);

        p.finished(false, "", WRONG_PASSWORD);
        let login = p.login.as_ref().expect("the sheet stays open on a wrong password");
        assert_eq!(login.ssid, "guest");
        assert_eq!(login.notice, "The password was not accepted by guest.");
        assert!(!login.joining, "and it can be tried again");
        // The page behind it says nothing: the answer is where the reader is
        // looking.
        assert_eq!(p.notice, "");
        // And the device is still on the network it was on.
        assert_eq!(p.connected_to(), "heero");
    }

    #[test]
    fn a_join_that_works_closes_the_sheet_and_remembers_the_network() {
        let mut p = scanned();
        p.open_login("guest");
        p.began(Job::Join { ssid: "guest".into(), from_login: true });
        p.finished(true, "join ok\n", "");
        assert!(p.login.is_none());
        assert_eq!(p.connected_to(), "guest");
        assert!(p.known.iter().any(|k| k == "guest"), "the helper saved it, so we know it");
        assert!(p.rows().iter().find(|r| r.ssid == "guest").unwrap().known);
        assert!(p.rows().iter().find(|r| r.ssid == "guest").unwrap().connected);
    }

    #[test]
    fn a_failed_join_from_a_row_says_so_on_the_page_because_there_is_no_sheet() {
        let mut p = scanned();
        p.began(Job::Join { ssid: "c2f37b".into(), from_login: false });
        p.finished(false, "", "libra2-wifi: could not join c2f37b within 30s\n");
        assert!(p.login.is_none());
        assert_eq!(p.line(), "Could not join c2f37b within 30s.");
    }

    #[test]
    fn adding_a_network_opens_the_sheet_with_the_name_to_fill_in() {
        let mut p = scanned();
        p.open_add();
        let login = p.login.as_ref().unwrap();
        assert!(login.adding);
        assert_eq!(login.ssid, "");
        assert!(!login.show, "masked until the reader asks");
    }

    #[test]
    fn forgetting_takes_the_ticked_ones_one_at_a_time() {
        let mut p = scanned();
        p.began(Job::Known);
        p.finished(true, "heero\nguest\noldbox\n", "");
        assert_eq!(p.known.len(), 3);

        p.toggle_tick("guest");
        p.toggle_tick("oldbox");
        assert_eq!(p.ticked.len(), 2);
        assert!(!p.all_ticked());

        let first = p.begin_delete().expect("two are ticked");
        assert_eq!(first, "guest");
        p.began(Job::Forget(first));
        p.finished(true, "forget ok\n", "");
        assert_eq!(p.known, vec!["heero", "oldbox"]);
        assert_eq!(p.ticked, vec!["oldbox"]);

        let second = p.next_forget().expect("one to go");
        p.began(Job::Forget(second));
        p.finished(true, "forget ok\n", "");
        assert_eq!(p.known, vec!["heero"]);
        assert!(p.ticked.is_empty());
        assert!(p.next_forget().is_none());
    }

    #[test]
    fn a_delete_with_nothing_ticked_does_nothing_at_all() {
        let mut p = scanned();
        p.began(Job::Known);
        p.finished(true, "heero\n", "");
        assert!(p.begin_delete().is_none());
        assert_eq!(p.known, vec!["heero"]);
        assert!(p.queue.is_empty());
    }

    #[test]
    fn a_forget_that_fails_drops_the_rest_of_the_queue_and_says_why() {
        let mut p = scanned();
        p.began(Job::Known);
        p.finished(true, "heero\nguest\n", "");
        p.tick_all(true);
        assert!(p.all_ticked());
        let first = p.begin_delete().unwrap();
        p.began(Job::Forget(first));
        p.finished(false, "", "libra2-wifi: removed heero, but the change could not be saved\n");
        assert!(p.queue.is_empty(), "the second one is not attempted");
        assert_eq!(p.line(), "Removed heero, but the change could not be saved.");
        assert_eq!(p.known.len(), 2, "nothing was forgotten");
    }

    #[test]
    fn forgetting_the_network_you_are_on_disconnects_it() {
        let mut p = scanned();
        p.began(Job::Forget("heero".into()));
        p.finished(true, "forget ok\n", "");
        assert_eq!(p.connected_to(), "");
        assert!(p.on(), "the radio is still up");
    }

    #[test]
    fn select_all_is_a_toggle_and_a_fresh_known_list_drops_ticks_that_went() {
        let mut p = Page::new();
        p.began(Job::Known);
        p.finished(true, "a\nb\nc\n", "");
        p.tick_all(true);
        assert_eq!(p.ticked.len(), 3);
        p.tick_all(false);
        assert!(p.ticked.is_empty());

        p.toggle_tick("c");
        p.began(Job::Known);
        p.finished(true, "a\nb\n", "");
        assert!(p.ticked.is_empty(), "c is gone, so the tick on it is too");
    }

    #[test]
    fn the_switch_shows_the_intent_until_status_answers() {
        let mut p = Page::new();
        assert!(!p.on());
        p.began(Job::Switch(true));
        p.finished(true, "on\n", "");
        assert!(p.on(), "the reader pressed it and the helper agreed");
        assert_eq!(p.status.state, State::Disconnected);

        p.began(Job::Switch(false));
        p.finished(true, "off\n", "");
        assert!(!p.on());
    }

    #[test]
    fn a_switch_the_helper_refuses_says_why_and_leaves_the_radio_where_it_was() {
        let mut p = Page::new();
        p.began(Job::Switch(true));
        p.finished(
            false,
            "",
            "libra2-wifi: the switch is on but wpa_supplicant is not answering\n",
        );
        assert!(!p.on());
        assert_eq!(p.line(), "The switch is on but wpa_supplicant is not answering.");
    }

    #[test]
    fn a_helper_that_is_not_there_leaves_the_page_off_and_says_so() {
        let mut p = scanned();
        p.began(Job::Status);
        p.finished(false, "", "libra2-wifi: no such file\n");
        assert!(!p.on());
        assert!(p.rows().is_empty());
        assert_eq!(p.line(), "No such file.");
    }

    #[test]
    fn asking_a_new_question_clears_the_last_answers_complaint() {
        let mut p = Page::new();
        p.began(Job::Scan);
        p.finished(false, "", "libra2-wifi: the radio refused to scan\n");
        assert!(!p.notice.is_empty());
        p.began(Job::Scan);
        assert_eq!(p.notice, "");
    }

    // --- the plumbing, against a real stub -----------------------------------

    /// A stub helper on disk, so the spawn path is exercised rather than
    /// described: the argument vector, the passphrase on stdin, the two output
    /// streams and the exit status.
    struct Stub(std::path::PathBuf);

    impl Stub {
        fn new(name: &str, script: &str) -> Stub {
            let dir = std::env::temp_dir()
                .join(format!("libra2-launcher2-wifi-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("stub dir");
            let path = dir.join("libra2-wifi");
            write_the_stub(&path, script);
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

    /// Put the script on disk and give it its execute bit, WITHOUT this process
    /// ever holding a descriptor open for writing on it.
    ///
    /// That restriction is the whole of the function, so here is why it is
    /// there. A program cannot be executed while anything, anywhere, holds it
    /// open for writing: the kernel refuses the exec with ETXTBSY, "Text file
    /// busy". `std::fs::write` looks safe, because it closes its descriptor
    /// long before the spawn. It is not. These tests run on threads of one
    /// process, and every `Command::spawn` on any of those threads forks a
    /// child that begins life with a copy of every descriptor the process held
    /// at that instant. The copy goes when that child reaches its own exec, but
    /// until then the kernel counts a writer on our script, and a spawn of the
    /// script inside that gap is refused. It is a narrow gap and a loaded
    /// machine widens it: on two cores this module lost it 27 times in 1000
    /// runs, most often in the scan test, which is why that one looked like the
    /// flaky test rather than the four of them looking equally unlucky.
    ///
    /// So a child process writes the file instead. Its descriptor lives in its
    /// own table and never in ours, so no fork of ours can copy it, and once
    /// the shell has exited there is no writer left anywhere to find. The
    /// script goes down as an argument rather than inside the shell text, so
    /// the quotes and backslashes in it stay nobody's business but printf's.
    ///
    /// The launcher itself never meets this, because it never writes the
    /// program it runs: the helper arrives with the image.
    fn write_the_stub(path: &std::path::Path, script: &str) {
        let status = Command::new("/bin/sh")
            .arg("-c")
            .arg(r#"printf '%s' "$1" > "$2" && chmod 755 "$2""#)
            .arg("sh")
            .arg(script)
            .arg(path)
            .stdin(Stdio::null())
            .status()
            .expect("write the stub");
        assert!(status.success(), "the stub was not written to {}", path.display());
    }

    #[test]
    fn the_passphrase_goes_on_stdin_and_never_into_the_argument_vector() {
        // The stub prints what it was given on each channel, so the test can
        // see both. On the device the passphrase reaches wpa_passphrase's own
        // stdin and never a command line at all.
        let stub = Stub::new(
            "stdin",
            "#!/bin/sh\nprintf 'args:%s\\n' \"$*\"\nprintf 'stdin:'\ncat\nprintf '\\n'\n",
        );
        let child = spawn(stub.path(), &["join", "guest"], Some("hunter2")).expect("spawn");
        let (ok, out, _) = collect(child);
        assert!(ok);
        assert!(out.contains("args:join guest"), "{out:?}");
        assert!(out.contains("stdin:hunter2"), "{out:?}");
        assert!(!out.contains("args:join guest hunter2"), "the words are not in argv");
    }

    #[test]
    fn no_passphrase_means_stdin_is_closed_rather_than_inherited() {
        // The helper reads stdin whenever it is not a terminal, so an open
        // join must find end of file at once rather than waiting on whatever
        // the launcher was started from.
        let stub = Stub::new("null", "#!/bin/sh\nprintf 'stdin:'\ncat\nprintf '.\\n'\n");
        let child = spawn(stub.path(), &["join", "cafe"], None).expect("spawn");
        let (ok, out, _) = collect(child);
        assert!(ok);
        assert_eq!(out, "stdin:.\n");
    }

    #[test]
    fn a_non_zero_exit_carries_its_reason_through_to_the_page() {
        let stub = Stub::new(
            "fail",
            "#!/bin/sh\necho 'libra2-wifi: the password was not accepted by guest' >&2\nexit 1\n",
        );
        let child = spawn(stub.path(), &["join", "guest"], Some("wrong")).expect("spawn");
        let (ok, stdout, stderr) = collect(child);
        assert!(!ok);
        assert_eq!(stdout, "");

        let mut p = Page::new();
        p.open_login("guest");
        p.began(Job::Join { ssid: "guest".into(), from_login: true });
        p.finished(ok, &stdout, &stderr);
        assert_eq!(
            p.login.as_ref().expect("still open").notice,
            "The password was not accepted by guest."
        );
    }

    #[test]
    fn a_scan_from_a_stub_reaches_the_rows() {
        let stub = Stub::new(
            "scan",
            "#!/bin/sh\nprintf 'heero\\t-42\\twpa2\\tknown\\nguest\\t-83\\twpa2\\tnew\\n'\n",
        );
        let child = spawn(stub.path(), &["scan"], None).expect("spawn");
        let (ok, stdout, stderr) = collect(child);
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_CONNECTED, "");
        p.began(Job::Scan);
        p.finished(ok, &stdout, &stderr);
        let rows = p.rows();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].bars, 3);
        assert_eq!(rows[1].bars, 1);
        assert!(rows[0].connected);
    }

    /// The bench's own fault, reproduced end to end with a stub helper that
    /// answers exactly what `/usr/sbin/libra2-wifi` answered on the working
    /// reader, and then the fix.
    ///
    /// Two runs, in the order the launcher makes them when the panel opens:
    /// `status` first, which is what puts a row on the glass in the frame the
    /// panel comes down, and `scan` after it, which is four seconds later on
    /// the device and fills the rest. Nothing here reads a fixture through
    /// include_str: the strings go through a child process, its two pipes and
    /// both parsers, because that is the path the fault was on.
    #[test]
    fn the_panel_fills_from_a_stub_that_answers_what_the_bench_answered() {
        let helper = Stub::new(
            "panel",
            "#!/bin/sh\n\
             case \"$1\" in\n\
             status) printf 'switch\\ton\\nradio\\tloaded\\nsupplicant\\trunning\\n\
             state\\tCOMPLETED\\nssid\\theero\\nip\\t192.168.1.34\\n' ;;\n\
             scan) printf 'heero\\t-33\\twpa2\\tknown\\nguest\\t-38\\twpa2\\tnew\\n\
             c2f37b\\t-53\\topen\\tnew\\nIronside\\t-83\\twpa2\\tnew\\n' ;;\n\
             *) echo \"libra2-wifi: no such command: $1\" >&2; exit 2 ;;\n\
             esac\n",
        );
        let run = |page: &mut Page, job: Job, args: &[&str]| {
            let child = spawn(helper.path(), args, None).expect("spawn");
            let (ok, stdout, stderr) = collect(child);
            page.began(job);
            page.finished(ok, &stdout, &stderr);
        };

        let mut p = Page::new();
        run(&mut p, Job::Status, &["status"]);
        // THE PANEL OPENS HERE. One row, and it is the right one.
        let opened = p.rows();
        assert_eq!(opened.len(), 1);
        assert_eq!(opened[0].ssid, "heero");
        assert!(opened[0].connected);
        assert_eq!(opened[0].bars, BARS_UNKNOWN);
        assert_eq!(p.line(), "", "nothing to apologise for");

        run(&mut p, Job::Scan, &["scan"]);
        // AND THE SCAN LANDS. Four rows, strongest first, the connected one
        // still first and still ticked, and the weakest at one arc.
        let filled = p.rows();
        assert_eq!(
            filled.iter().map(|r| (r.ssid.as_str(), r.bars, r.secure, r.connected)).collect::<Vec<_>>(),
            vec![
                ("heero", 3, true, true),
                ("guest", 3, true, false),
                ("c2f37b", 3, false, false),
                ("Ironside", 1, true, false),
            ]
        );
    }

    #[test]
    fn a_helper_that_is_not_on_this_system_is_an_error_rather_than_a_hang() {
        let e = spawn("/nonexistent/libra2-wifi", &["status"], None)
            .expect_err("there is no such program");
        assert_eq!(e.kind(), std::io::ErrorKind::NotFound);
    }
    #[test]
    fn disconnect_preserves_saved_network_and_can_reconnect() {
        let mut p = Page::new();
        p.began(Job::Status); p.finished(true, STATUS_CONNECTED, "");
        p.began(Job::Known); p.finished(true, "heero\n", "");
        let known = p.known.clone();
        p.began(Job::Disconnect);
        assert_eq!(p.line(), "Disconnecting...");
        p.finished(false, "", "libra2-wifi: Could not disconnect");
        assert_eq!(p.status.state, State::Connected);
        p.began(Job::Disconnect); p.finished(true, "disconnect ok", "");
        assert_eq!(p.status.state, State::Disconnected);
        assert_eq!(p.known, known);
        assert!(p.status.ssid.is_empty());
        p.began(Job::Status); p.finished(true, STATUS_CONNECTED, "");
        assert_eq!(p.status.state, State::Connected);
    }
    #[test]
    fn signal_is_optional_validated_and_cleared_when_disconnected() {
        for (raw, expected) in [("-42", Some(-42)), ("-120", Some(-120)),
            ("0", Some(0)), ("-121", None), ("1", None), ("-", None), ("FAIL", None)] {
            let status = parse_status(&format!("{STATUS_CONNECTED}\nsignal\t{raw}\n"));
            assert_eq!(status.signal, expected);
        }
        assert_eq!(parse_status("supplicant\trunning\nstate\tDISCONNECTED\nsignal\t-42\n").signal, None);
    }

}
