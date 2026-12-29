//! The Bluetooth switch's half of the round 8c contract: the helper's answers,
//! and the little state machine the switch and the page are drawn from.
//!
//! # What changed, and why this file exists at all
//!
//! Until round 15 this switch was a hole. `apply_radios` in `libra2-launcher/src/lib.rs`
//! sprang it back to off and logged two reasons: BT_DIS rests low in our own
//! device tree, and no Bluetooth stack ships in the rootfs. Both were true when
//! they were written and neither is true now (DEVIATIONS 366). The hog on
//! gpio5 11 is gone and the line belongs to `hci_uart`'s own
//! `enable-gpios`, which takes it low and then high when the module loads;
//! `S47libra2-bluetooth` loads that module, installs the harvested Realtek
//! firmware, and starts `dbus-daemon` and `bluetoothd`. So there is a stack,
//! and turning it off really does put the pin back down, because off means the
//! module is not loaded (docs/apps.md section 9).
//!
//! # Nothing here opens a socket, and nothing here blocks
//!
//! `/usr/sbin/libra2-bt` holds every verb. `power on` writes the switch file on
//! the card AND runs the init script, which is a `modprobe`, a firmware copy
//! and two daemons: whole seconds, and a Slint callback runs inside the event
//! dispatch, which is the middle of a frame. So a tap starts a child, the loop
//! in `libra2-launcher/src/lib.rs` reaps it with `try_wait`, and [`Page::finished`] turns the
//! exit status and the two output streams into the next state. That is
//! `libra2-launcher/src/wifi.rs`'s rule and this is deliberately the same shape: two radios,
//! two helpers, one discipline.
//!
//! # What the helper says, verbatim
//!
//! ```text
//!     power on|off   "on" or "off" on stdout, or non-zero with a plain
//!                    reason on stderr
//!     status         four "key<TAB>value" lines: switch, daemon, adapter,
//!                    powered. It always answers.
//!     scan SECONDS   one line per device: address<TAB>name<TAB>rssi, where
//!                    an unknown name and an unknown rssi both read "-".
//!     paired         one line per paired device:
//!                    address<TAB>name<TAB>connected|disconnected
//!     pair ADDRESS   "pair ok" on stdout, or non-zero with bluetoothctl's
//!                    own refusal on stderr. `connect`, `trust` and `forget`
//!                    answer in the same shape with their own verb in it.
//! ```
//!
//! # The page scans while it is open (round 15c)
//!
//! On the bench: "bluetooth screen lacks a scan button or something, poor UX,
//! and although I have a speaker near it doesn't see it". Both halves of that
//! were one fault. The page was the switch and nothing else, so it never ran
//! `scan` and had nowhere to put a device if it had.
//!
//! Discovery now runs three eight-second cycles, then stops. “Scan again”
//! starts another batch and refreshes paired devices. This gives discovery a
//! visible end and avoids keeping the radio scanning throughout a visit.
//!
//! WHAT THAT COSTS THE PANEL, which is the only reason the cadence is a
//! number rather than "as fast as possible". Each cycle is
//! [`SCAN_SECONDS`] long and ends in one in-page partial: the spinner
//! alternates between two frames and, when the scan found something new, a row
//! arrives. `libra2-ui/src/refresh.rs` classes both as `Reason::InPage`, which is a GL16
//! partial over the damage rect at about 70 ms and no flash. Eight seconds
//! rather than one because names arrive late - the bench scan had most names
//! still "-" at twenty seconds - and a one-second cycle would be a partial
//! every second for a list that had not changed.
//!
//! A NAMED device is KEPT for [`REMEMBER_CYCLES`] cycles after it stops
//! answering. Bluetooth advertising is intermittent and a device that answered
//! one cycle is routinely absent from the next; a list that dropped it would
//! flicker a row in and out under the reader's finger. An UNNAMED address goes
//! the moment it stops answering, which is round 15c-2's change and comes
//! straight off the bench: nine of the ten devices the page found were
//! addresses nobody could act on, and they were between the reader and the one
//! row they wanted (see [`forget_gone`]).
//!
//! # The scan loop yields to a pairing (round 15c-2)
//!
//! On the bench, on a working reader with a speaker in pairing mode: the tapped
//! row said "starting as soon as this scan finishes" and then "Scanning..." for
//! good, and the pair timed out. The page kept a `scan` in the air the whole
//! time - `hci0 type 7 discovering on/off` interleaved with the pairing - and
//! bluetoothd cannot bond over its own discovery reliably.
//!
//! So a job THE READER ASKED FOR pre-empts the loop rather than queueing behind
//! it. [`Page::cut_scan`] marks the scan that is out as killed and `libra2-launcher/src/lib.rs`
//! signals its process group ([`stop`]); the answer that comes back is
//! discarded, because the status of a process we shot says nothing about the
//! radio. [`Page::busy`] is true from the tap until the last step of the chain
//! has answered, and [`Page::scanning`] is false for all of it: no cycle is
//! launched, the footer stops saying "Scanning...", and the row itself carries
//! the word and the spinner instead ([`Doing::word`]).
//!
//! A non-zero exit means the line on stderr IS the answer, and it goes in front
//! of the reader as it stands: "the switch is on but bluetoothd is not
//! answering" names the missing firmware, which is the failure a reader will
//! actually meet, and nothing this launcher could compose from an exit status
//! would be as useful.

use std::process::{Child, Command, Stdio};

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-bt";

/// The helper the launcher will actually run.
///
/// Overridable in the field without a rebuild, in the tradition of LIBRA2_WIFI
/// and LIBRA2_USB, so a stub can be put in front of the page on a bench with no
/// radio in it. The tests do not go through here: they pass their own path in,
/// because an environment variable set by one test is set for every other test
/// in the binary.
pub fn helper() -> String {
    std::env::var("LIBRA2_BT").unwrap_or_else(|_| HELPER.to_string())
}

// --------------------------------------------------------------- the answers

/// What the switch file on the card says, which is the reader's intent rather
/// than the radio's state.
///
/// The helper reads it for us: `switch_state` answers `on`, `off` or `unknown`,
/// and a file with neither word in it is reported and treated as off and NOT
/// rewritten, because a file nobody can explain should stay where somebody can
/// look at it (docs/apps.md section 9).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Switch {
    On,
    #[default]
    Off,
    Unknown,
}

/// Whether `bluetoothctl` answered.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Daemon {
    Running,
    #[default]
    Stopped,
    /// No `bluetoothctl` on this image at all. The helper says so and exits
    /// non-zero, and it is a different fact from a daemon that is not up.
    NoClient,
}

/// Names are passed as one argument, never as shell source.
pub fn valid_alias(name: &str) -> bool {
    !name.trim().is_empty() && name.len() <= 64 && !name.chars().any(char::is_control)
}
fn alias_answer(out: &str) -> Option<String> {
    out.lines().find_map(|line| line.strip_prefix("alias\t"))
        .filter(|name| valid_alias(name)).map(str::to_string)
}

/// Everything `status` answered.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Status {
    pub switch: Switch,
    pub daemon: Daemon,
    /// The controller's address, or empty when there is none. Carried for the
    /// log rather than the glass: a MAC address is not a reader's business, and
    /// stock's own page shows none.
    pub adapter: String,
    /// The adapter's `Powered` property. Carried for the same reason.
    pub powered: bool,
}

/// The four keys, out of `status`.
///
/// A key this cannot read is reported and skipped rather than guessed at, and a
/// value it cannot read takes the safest reading: a daemon it cannot classify
/// is stopped, because the state that says "the radio is up" is the one that
/// has to be earned.
pub fn parse_status(out: &str) -> Status {
    let mut s = Status::default();
    for line in out.lines() {
        let Some((key, value)) = line.split_once('\t') else {
            if !line.trim().is_empty() {
                say!("libra2-launcher2: bluetooth: status line has no tab in it: {line:?}");
            }
            continue;
        };
        match key {
            "alias" => {},
            "switch" => {
                s.switch = match value {
                    "on" => Switch::On,
                    "off" => Switch::Off,
                    _ => Switch::Unknown,
                }
            }
            "daemon" => {
                s.daemon = match value {
                    "running" => Daemon::Running,
                    "no-client" => Daemon::NoClient,
                    "stopped" => Daemon::Stopped,
                    other => {
                        say!(
                            "libra2-launcher2: bluetooth: daemon says {other:?}, which is not \
                             one of running, stopped, no-client - reading it as stopped"
                        );
                        Daemon::Stopped
                    }
                }
            }
            // "none" is the helper's word for no controller.
            "adapter" => s.adapter = if value == "none" { String::new() } else { value.to_string() },
            "powered" => s.powered = value == "yes",
            other => {
                say!("libra2-launcher2: bluetooth: status says {other:?}, which is not a key");
            }
        }
    }
    s
}

/// The sink's level, out of `volume`, as whole percent.
///
/// The helper prints two key/tab/value lines, `volume` and `pcm`, and only the
/// first is any of the page's business: the D-Bus object path is for the log
/// and for somebody at a terminal. A level outside 0 to 100 is refused rather
/// than clamped, because a helper printing 300 is a helper whose arithmetic
/// this page cannot trust to be about volume at all.
pub fn parse_volume(out: &str) -> Option<i32> {
    for line in out.lines() {
        let Some((key, value)) = line.split_once('\t') else { continue };
        if key != "volume" {
            continue;
        }
        match value.trim().parse::<i32>() {
            Ok(v) if (0..=100).contains(&v) => return Some(v),
            Ok(v) => {
                say!(
                    "libra2-launcher2: bluetooth: the helper says the volume is {v}, which is \
                     not a percentage"
                );
                return None;
            }
            Err(e) => {
                say!("libra2-launcher2: bluetooth: cannot read a volume out of {value:?}: {e}");
                return None;
            }
        }
    }
    None
}

/// The helper's own sentence, ready to put in front of the reader.
///
/// `wifi::reason`'s three edits, for `wifi::reason`'s reasons: the prefix comes
/// off, only the first line is kept because the rest is detail for the log, and
/// it gets a capital and a stop so it reads as a sentence on a page of
/// sentences. The helper's own words otherwise: it knows why, and the launcher
/// does not.
pub fn reason(stderr: &str) -> String {
    let first = stderr.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    let first = first.strip_prefix("libra2-bt: ").unwrap_or(first).trim();
    if first.is_empty() {
        // Said out loud rather than papered over: something failed and told us
        // nothing, and the reader is owed that fact rather than silence.
        return "Bluetooth could not do that, and did not say why.".to_string();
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

/// The helper's refusal about one device, as one sentence with the device in
/// it.
///
/// THE NAME IS THE ONLY WORD HERE THAT IS NOT THE HELPER'S, and it is the one
/// word the helper cannot know: it was handed an address, and the row the
/// reader tapped says "WONDERBOOM 2". A page that answered a tap on a named row
/// with "Pair failed: Failed to pair: org.bluez.Error.AuthenticationCanceled."
/// makes the reader match a refusal to a row by themselves.
///
/// The helper writes its refusals as `VERB failed: WHAT BLUETOOTHCTL SAID`, so
/// the verb comes off the front and is said in words instead. What follows the
/// colon is bluetoothctl's own line, whole and unedited: it is the part that
/// says why, and nothing composed here would be as useful.
pub fn refusal(step: &Job, label: &str, stderr: &str) -> String {
    let said = reason(stderr);
    let (verb, phrase) = match step {
        Job::Pair(_) => ("Pair", "did not pair"),
        Job::Trust(_) => ("Trust", "paired, but could not be trusted"),
        Job::Connect(_) => ("Connect", "did not connect"),
        Job::Disconnect(_) => ("Disconnect", "did not disconnect"),
        Job::Forget(_) => ("Forget", "was not forgotten"),
        Job::SetVolume(_, _) => ("Volume", "would not take a new volume"),
        // A reading nobody asked for. Its refusal is a fact for the log and
        // not a sentence for the glass: the row simply has no volume on it,
        // which is what the reader sees. See Page::finished.
        Job::Volume(_) => return said,
        // Nothing else this module runs is about one device, so the helper's
        // own sentence is the whole answer.
        _ => return said,
    };
    if label.is_empty() {
        return said;
    }
    let rest = said.strip_prefix(&format!("{verb} failed: ")).unwrap_or(&said).trim();
    format!("{label} {phrase}: {rest}")
}

// --------------------------------------------------------------- the devices

/// One device, however it was found.
///
/// The same struct for both listings, because they are the same device seen
/// from two sides: `scan` says what is in the air and `paired` says what this
/// device has keys for. A device can be in both, and folding them into one
/// record is what lets the page draw it once.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Device {
    pub addr: String,
    /// The name, or EMPTY while the helper is still saying "-".
    ///
    /// Empty rather than "-" because "-" is the helper's way of writing "not
    /// known" on a line, and carrying that punctuation into the page would
    /// mean every reader of this struct having to know it. What the row draws
    /// when the name is not known is a friendly placeholder: see [`Device::label`].
    pub name: String,
    /// dBm, or `None` while nothing has reported one. About -50 is a device
    /// on the table and about -85 one in the next room.
    pub rssi: Option<i32>,
    /// This device has pairing keys for it, so it belongs in the PAIRED
    /// DEVICES band rather than the available one.
    pub paired: bool,
    pub connected: bool,
    /// Which scan cycle last HEARD this device.
    ///
    /// Zero for a device no scan has ever reported, which is what the `paired`
    /// listing gives: it says what this device holds keys for and nothing at
    /// all about what is in the room. [`forget_gone`] is the only reader.
    pub last_seen: u32,
}

impl Device {
    /// Names are supplied by accessories; transport addresses stay internal.
    pub fn label(&self) -> &str {
        if self.name.is_empty() {
            "Unnamed Bluetooth device"
        } else {
            &self.name
        }
    }

    /// The word under a paired row, or empty on an available one.
    pub fn state(&self) -> &'static str {
        if self.connected {
            "Connected"
        } else if self.paired {
            "Paired"
        } else {
            ""
        }
    }
}

/// The rssi field of a device line, as a number.
///
/// bluetoothctl prints the value twice - `0xffffffc8 (-56)` - and the helper
/// passes its line through whole rather than picking one, which is right: the
/// helper's job is to say what was reported and not to decide which spelling a
/// reader wants. So the decimal in the brackets is taken here, and a field with
/// no brackets is read as a plain number, because that is what a future
/// bluetoothctl printing only `-56` would give.
///
/// "-" is not a failure. It is the helper's word for a device that has been
/// seen but never reported a level, which is most of a short scan.
pub fn rssi(field: &str) -> Option<i32> {
    let field = field.trim();
    if field.is_empty() || field == "-" {
        return None;
    }
    if let Some(open) = field.find('(') {
        let rest = &field[open + 1..];
        if let Some(close) = rest.find(')') {
            if let Ok(v) = rest[..close].trim().parse::<i32>() {
                return Some(v);
            }
        }
    } else if let Ok(v) = field.parse::<i32>() {
        return Some(v);
    }
    // Said out loud. A level this cannot read is drawn as no level, and the
    // log is where somebody finds out that bluetoothctl changed its spelling.
    say!("libra2-launcher2: bluetooth: cannot read an rssi out of {field:?}");
    None
}

/// The strongest fan a device row can draw, and the weakest.
///
/// `libra2-launcher/src/wifi.rs`'s number, because it is the same glyph: `IcWifi` has four
/// strengths and 0 draws the dot alone, so a row can never render as blank
/// paper.
pub const BARS_MAX: i32 = 3;

/// dBm to one of four fans.
///
/// The same conventional RSSI bands `wifi::bars` uses, and they are written
/// out here rather than borrowed because they are answering a different
/// question about a different radio and the two are free to part company. A
/// device that has reported no level at all draws the bare dot: it has been
/// heard from, which is why it is in the list, and nothing more than that is
/// known.
pub fn bars(rssi: Option<i32>) -> i32 {
    let Some(dbm) = rssi else { return 0 };
    if dbm >= -55 {
        BARS_MAX
    } else if dbm >= -67 {
        2
    } else if dbm >= -78 {
        1
    } else {
        0
    }
}

/// One device line, whichever listing it came from.
///
/// `third` is what to do with the third field, which is the only place the two
/// listings differ: an rssi from `scan`, a connection state from `paired`.
fn parse_line(line: &str, verb: &str, third: impl Fn(&str, &mut Device)) -> Option<Device> {
    if line.trim().is_empty() {
        return None;
    }
    let f: Vec<&str> = line.split('\t').collect();
    if f.len() != 3 {
        say!("libra2-launcher2: bluetooth: {verb} line has {} fields: {line:?}", f.len());
        return None;
    }
    if f[0].len() != 17 {
        say!("libra2-launcher2: bluetooth: {verb} line has no address in it: {line:?}");
        return None;
    }
    let mut d = Device {
        addr: f[0].to_string(),
        name: {
            let name = f[1].trim();
            if name == "-" || name.replace('-', ":").eq_ignore_ascii_case(f[0]) {
                String::new()
            } else { name.to_string() }
        },
        ..Device::default()
    };
    third(f[2], &mut d);
    Some(d)
}

/// What one `scan` found, all of it heard in `cycle`.
///
/// The cycle number travels with the device rather than being stamped on by the
/// caller, so that [`merge`] can keep the LATER sighting the same way it keeps
/// the later name: the `paired` listing leaves it at zero, and a listing that
/// is not evidence of what is in the room cannot pretend to be.
pub fn parse_scan(out: &str, cycle: u32) -> Vec<Device> {
    out.lines()
        .filter_map(|l| parse_line(l, "scan", |field, d| d.rssi = rssi(field)))
        .map(|mut d| {
            d.last_seen = cycle;
            d
        })
        .collect()
}

/// What `paired` listed.
///
/// A word that is neither `connected` nor `disconnected` is read as
/// disconnected and said out loud, which is the safe reading: the state that
/// claims a live link is the one that has to be earned.
pub fn parse_paired(out: &str) -> Vec<Device> {
    out.lines()
        .filter_map(|l| {
            parse_line(l, "paired", |field, d| {
                d.paired = true;
                d.connected = match field {
                    "connected" => true,
                    "disconnected" => false,
                    other => {
                        say!(
                            "libra2-launcher2: bluetooth: paired says {other:?}, which is not \
                             connected or disconnected - reading it as disconnected"
                        );
                        false
                    }
                };
            })
        })
        .collect()
}

/// Fold one listing into what the page has seen, by address.
///
/// Three rules, and each of them is a thing a scan does that a naive replace
/// would get wrong:
///
///   - A NAME NEVER GOES BACKWARDS. The helper says "-" for a device whose
///     name has not arrived, and the same device answers the next cycle with a
///     name and the one after that with "-" again. A row that lost its name
///     and showed an address instead would be the page changing its mind about
///     what is in the room.
///   - A LEVEL ONLY MOVES WHEN ONE IS REPORTED, for the same reason.
///   - A SIGHTING ONLY MOVES FORWARD. `last_seen` is what [`forget_gone`]
///     reads, and merging is where a cycle's evidence lands.
///
/// `paired` and `connected` come from the `paired` listing alone, so a `scan`
/// row never clears them: a paired device is in the air like any other, and a
/// scan that folded its own default over the top would move it out of the
/// PAIRED DEVICES band and back again every cycle.
///
/// Returns how many addresses were new, which is what tells the page whether
/// this cycle was worth a paint.
pub fn merge(seen: &mut Vec<Device>, found: Vec<Device>) -> usize {
    let mut fresh = 0;
    for d in found {
        match seen.iter_mut().find(|s| s.addr == d.addr) {
            Some(s) => {
                if !d.name.is_empty() {
                    s.name = d.name;
                }
                if d.rssi.is_some() {
                    s.rssi = d.rssi;
                }
                if d.paired {
                    s.paired = true;
                    s.connected = d.connected;
                }
                if d.last_seen > s.last_seen {
                    s.last_seen = d.last_seen;
                }
            }
            None => {
                seen.push(d);
                fresh += 1;
            }
        }
    }
    fresh
}

/// How many cycles a NAMED device is remembered for after it goes quiet.
///
/// Three, and the number is about advertising rather than about the page. A
/// speaker in pairing mode answers most cycles and misses one now and then; a
/// speaker that has been switched off answers none. Three cycles is
/// [`SCAN_SECONDS`] times three, so a row a reader is reaching for survives
/// nearly half a minute of silence and a room they have walked out of empties
/// itself.
pub const REMEMBER_CYCLES: u32 = 3;

/// Drop what the room no longer has, after the cycle numbered `cycle`.
///
/// THREE RULES, AND THE FIRST ONE IS WHY THIS EXISTS AT ALL.
///
///   - AN UNNAMED ADDRESS GOES THE MOMENT IT STOPS ANSWERING. The bench found
///     ten devices in twelve seconds and nine of them were bare BLE addresses -
///     phones, watches and beacons walking past - with the one named speaker
///     among them. An address nobody can recognise is not a row a reader can
///     use, and a page that keeps every one it ever heard is a page where the
///     device they came for is on page three.
///   - A NAMED DEVICE STAYS for [`REMEMBER_CYCLES`] cycles after its last
///     answer. A name is the thing a reader is reaching for, and a row that
///     vanished under the finger because one advertisement was missed is the
///     worst outcome this list has.
///   - A PAIRED DEVICE IS NEVER DROPPED BY A SCAN. The `paired` listing is
///     about keys and not about the room: a speaker in a bag is still paired,
///     and its row is where Forget lives.
pub fn forget_gone(list: &mut Vec<Device>, cycle: u32) {
    list.retain(|d| {
        d.paired
            || d.last_seen == cycle
            || (!d.name.is_empty() && cycle.saturating_sub(d.last_seen) < REMEMBER_CYCLES)
    });
}

/// Strongest signal first, unknown signals last; ties keep a stable address order.
/// Signal strength is an estimate of proximity, not a distance measurement.
pub fn sort(list: &mut [Device]) {
    list.sort_by(|a, b| {
        b.rssi.unwrap_or(i32::MIN).cmp(&a.rssi.unwrap_or(i32::MIN))
            .then_with(|| a.name.is_empty().cmp(&b.name.is_empty()))
            .then_with(|| a.addr.cmp(&b.addr))
    });
}

// ------------------------------------------------------------- running it

/// How long one scan cycle lasts.
///
/// Eight seconds, and the number is a judgement about names rather than about
/// discovery. A device is usually seen in the first second or two; its name
/// arrives with a later advertisement or with a name request, and the bench
/// scan still had most names as "-" at twenty. Eight is long enough that most
/// rows arrive already named and short enough that a device switched into
/// pairing mode while the reader is looking at the page shows up while they are
/// still looking. It is also the panel cost: one partial per cycle, see the
/// head of this file.
///
/// The helper's own floor is one second (`cmd_scan` refuses zero), so this is
/// a page decision and not a helper limit.
pub const SCAN_SECONDS: u32 = 8;

/// What one run of the helper was asked for.
///
/// NOT `Copy` since round 15c, because four of these carry an address. The
/// runner in `libra2-launcher/src/lib.rs` clones where it used to copy, which is one
/// allocation per child process.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Job {
    SetAlias(String),
    /// `power on` or `power off`.
    Switch(bool),
    Status,
    /// `scan SECONDS`.
    Scan(u32),
    /// `paired`.
    Paired,
    Pair(String),
    Trust(String),
    Connect(String),
    Disconnect(String),
    Forget(String),
    /// `volume ADDRESS`, round 34a: what the connected sink is playing at.
    Volume(String),
    /// `volume ADDRESS PERCENT`. The helper prints the level it reads back
    /// AFTER the write, so the answer to a set is the same shape as the answer
    /// to a read and a sink that clamped the value cannot leave the slider
    /// showing something untrue.
    SetVolume(String, i32),
}

impl Job {
    /// The argument vector.
    ///
    /// `String` rather than `&'static str`, because half of these carry an
    /// address the helper is about to be handed. It costs one allocation at the
    /// moment a process is being forked.
    pub fn argv(&self) -> Vec<String> {
        let two = |verb: &str, arg: &str| vec![verb.to_string(), arg.to_string()];
        match self {
            Job::Switch(true) => two("power", "on"),
            Job::Switch(false) => two("power", "off"),
            Job::SetAlias(name) => two("alias", name),
            Job::Status => vec!["status".to_string()],
            Job::Scan(seconds) => two("scan", &seconds.to_string()),
            Job::Paired => vec!["paired".to_string()],
            Job::Pair(addr) => two("pair", addr),
            Job::Trust(addr) => two("trust", addr),
            Job::Connect(addr) => two("connect", addr),
            Job::Disconnect(addr) => two("disconnect", addr),
            Job::Forget(addr) => two("forget", addr),
            Job::Volume(addr) => two("volume", addr),
            Job::SetVolume(addr, pct) => {
                vec!["volume".to_string(), addr.to_string(), pct.to_string()]
            }
        }
    }

    /// Is this something the reader asked for by touching the page?
    ///
    /// The scan loop and its `paired` refresh are not: they run on their own
    /// and must not wipe the sentence left by the thing the reader DID press.
    /// See [`Page::began`]. It is also what says a job may cut a scan short:
    /// see [`Page::cut_scan`].
    pub fn asked_for(&self) -> bool {
        // Job::Volume is NOT one either. It is the page finding out what the
        // sink is playing at, which nobody pressed anything for, and a reading
        // that wiped the sentence left by a failed Connect would take away the
        // one thing on the glass that said why. Job::SetVolume IS: the reader
        // moved the slider.
        !matches!(self, Job::Scan(_) | Job::Paired | Job::Volume(_))
    }

    /// The device this job is about, for the four that are about one.
    pub fn addr(&self) -> Option<&str> {
        match self {
            Job::Pair(a)
            | Job::Trust(a)
            | Job::Connect(a)
            | Job::Disconnect(a)
            | Job::Forget(a)
            | Job::Volume(a)
            | Job::SetVolume(a, _) => Some(a.as_str()),
            _ => None,
        }
    }
}

/// What the reader is waiting for, on one device.
///
/// Three words rather than a flag, because the row says which of them is
/// happening: a tap on an available device is a pairing, and the sheet's two
/// answers are a connection and a removal.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Doing {
    /// `pair`, and the `trust` that follows it. One word for both, because a
    /// reader who tapped a row asked for one thing and trusting is a step
    /// inside it (see [`Page::tap_available`]).
    Pairing,
    Connecting,
    Disconnecting,
    Forgetting,
}

impl Doing {
    /// The word the row draws under the name while this is out.
    ///
    /// The launcher's own words, and they have to be: the helper has not
    /// answered yet, so it has said nothing to quote. Its sentence takes the
    /// notice line the moment there is one.
    pub fn word(self) -> &'static str {
        match self {
            Doing::Pairing => "Pairing...",
            Doing::Connecting => "Connecting...",
            Doing::Disconnecting => "Disconnecting...",
            Doing::Forgetting => "Forgetting...",
        }
    }
}

/// Start one run of the helper.
///
/// STDIN IS NEVER INHERITED, for `wifi::spawn`'s reason: a launcher started
/// from a shell would hand a child the shell's terminal, and nothing in this
/// helper reads a line, so null is the whole of it.
pub fn spawn(helper: &str, job: &Job) -> std::io::Result<Child> {
    use std::os::unix::process::CommandExt;
    Command::new(helper)
        .args(job.argv())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .stdin(Stdio::null())
        // ITS OWN PROCESS GROUP, which is what makes [`stop`] possible. The
        // helper is a shell and the thing that holds the radio is the
        // bluetoothctl it waits on, so a scan can only be stopped whole.
        .process_group(0)
        .spawn()
}

/// Only the active pairing's address and exactly six digits may reach the UI.
pub fn pairing_message(contents: &str, address: &str) -> Option<String> {
    let mut lines = contents.lines();
    if !lines.next()?.eq_ignore_ascii_case(address) { return None; }
    let code = lines.next()?;
    if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) || lines.next().is_some() { return None; }
    Some(format!("Type {code} on your Bluetooth keyboard, then press Enter."))
}

/// Stop a run of the helper, and everything it started.
///
/// SIGTERM TO THE GROUP, which is why [`spawn`] asks for one. `libra2-bt scan 8`
/// is a shell waiting on `bluetoothctl --timeout 8 scan on`, and killing the
/// shell alone would leave bluetoothctl in the room with a discovery session of
/// its own for the rest of the eight seconds. That session is exactly what has
/// to go: on the bench the discovery went on and off underneath the pairing and
/// the pairing timed out.
///
/// THERE IS NO VERB FOR THIS AND THERE CANNOT BE ONE. A discovery session
/// belongs to the client that started it, so a second `bluetoothctl scan off`
/// would be refused - it never started one - while bluetoothd drops a session
/// by itself the moment its owner's connection goes. Killing the client IS how
/// a scan is stopped.
///
/// Never fatal. A child that has already exited is an `ESRCH` and nothing to
/// do about; the group kill is tried first and the process itself is the
/// fallback.
pub fn stop(child: &mut Child) {
    let pid = child.id() as libc::pid_t;
    // Negated: the group whose leader is this pid, which is the shell and the
    // bluetoothctl under it.
    if unsafe { libc::kill(-pid, libc::SIGTERM) } != 0 {
        let e = std::io::Error::last_os_error();
        say!("libra2-launcher2: bluetooth: cannot stop the scan's process group: {e}");
        let _ = child.kill();
    }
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
            say!("libra2-launcher2: bluetooth: cannot collect the helper: {e}");
            (false, String::new(), String::new())
        }
    }
}

// -------------------------------------------------------- the state machine

/// Everything the two Bluetooth surfaces are drawn from: the page and the
/// quick-settings card.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Page {
    pub adapter_name: String,
    pub status: Status,
    /// The one run of the helper that is out, if any. One at a time: `power`
    /// runs an init script, and two of those racing would be a modprobe and an
    /// rmmod at once.
    pub running: Option<Job>,
    /// What the reader asked for while the helper has not answered yet. The
    /// switch shows an intention rather than springing back for the seconds a
    /// module load takes, and it is dropped the moment there is a fact.
    pub wanted: Option<bool>,
    /// What the last step of a pairing said, or why the last thing the reader
    /// pressed did not happen - in the helper's own words either way. Empty the
    /// rest of the time, which is the ordinary case.
    pub notice: String,
    /// Every device seen since the page opened, in draw order.
    ///
    /// One list and not two. The band a device belongs to is a fact about the
    /// device (`paired`), and two lists would be two places for the same device
    /// to exist while a `pair` is in flight.
    pub devices: Vec<Device>,
    /// Is the page on the glass? The scan loop runs while it is, and stops the
    /// moment it is not - a launcher scanning for Bluetooth devices while the
    /// reader is in a book is a launcher spending the battery on nothing.
    pub open: bool,
    /// How many scan cycles have come back since the page opened. It is what
    /// dates a sighting: see [`forget_gone`].
    pub cycles: u32,
    /// The spinner's step, which is one per ANSWER rather than one per scan
    /// cycle.
    ///
    /// The two are the same thing for as long as the page is only scanning, and
    /// they part company during a pairing: no cycle runs then, and a row with a
    /// spinner frozen for the thirty seconds a `pair` may take reads as a page
    /// that has stopped. So the chain's own steps turn it too. There is no
    /// timer behind it and there will not be one: a frame is a partial over the
    /// panel, and a partial that says nothing new is a cost with no reader.
    frame: u32,
    /// The device the reader is waiting on, and what is being done to it. Set
    /// by the tap, held for the whole chain, and cleared by the answer that
    /// ends it.
    ///
    /// It is what stops the scan loop ([`Page::scanning`]) and what puts a word
    /// and a spinner on the row ([`Page::working`]).
    work: Option<(String, Doing)>,
    /// The scan that is out was killed on purpose, so whatever comes back from
    /// it is not an answer. See [`Page::cut_scan`].
    scan_cut: bool,
    /// What the last answer decided to run next. ONE SLOT, because the chain
    /// this drives is linear: pair, then trust, then connect.
    pending: Option<Job>,
    /// Has `paired` been read since the page opened?
    paired_read: bool,
    /// A scan came back refused, so the loop is stopped.
    ///
    /// Without this a helper that refuses instantly would be re-run instantly,
    /// for ever: a fork per pass of the event loop, which is a busy loop
    /// wearing the clothes of a feature. The refusal is on the glass instead,
    /// and the loop starts again when the reader leaves and comes back or turns
    /// the radio off and on.
    scan_refused: bool,
    scans_remaining: u8,
    /// The address of the paired device the reader tapped, and the sheet is
    /// open on. `None` when there is no sheet.
    pub sheet: Option<String>,
    /// Is the Bluetooth Help card up?
    pub help: bool,
    /// The sink's level, in whole percent, for the device the sheet is open on.
    ///
    /// ROUND 34a, AND `None` IS THE ORDINARY ANSWER. A page turner has no
    /// volume, a keyboard has none, and a speaker that is paired but not
    /// connected has no stream to have one. It is `None` until a `volume` run
    /// comes back with a number, so a row that has no sound behind it simply
    /// does not draw the control rather than drawing a dead one.
    volume: Option<i32>,
    /// Which device that level is about.
    ///
    /// CARRIED BESIDE THE NUMBER rather than trusted to the sheet, because the
    /// two can disagree for as long as a helper is out: the reader can dismiss
    /// one sheet and open another while a `volume` runs, and a level drawn on
    /// the wrong speaker is a slider that moves the wrong thing.
    volume_addr: Option<String>,
}

impl Page {
    pub fn new() -> Page {
        Page::default()
    }

    /// The page has been walked to.
    ///
    /// Everything the last visit found is dropped: the room may be a different
    /// room, and a list of devices from somewhere else is worse than no list.
    /// `status` goes first, because what the scan loop does next depends on
    /// whether the radio is actually up.
    pub fn opened(&mut self) {
        self.open = true;
        self.devices.clear();
        self.cycles = 0;
        self.frame = 0;
        self.paired_read = false;
        self.scan_refused = false;
        self.scans_remaining = 3;
        self.notice.clear();
        self.sheet = None;
        self.help = false;
        self.work = None;
        self.forget_volume();
        self.pending = Some(Job::Status);
    }

    /// Quick access refreshes saved devices without doing radio discovery.
    pub fn panel_opened(&mut self) {
        self.opened();
        self.scans_remaining = 0;
    }

    /// The page has been walked away from, by whatever route.
    ///
    /// The scan loop stops here. A `scan` that is already out is left to finish
    /// and reaped as usual - killing a child to save eight seconds would leave
    /// a bluetoothctl half way through a discovery session - but nothing
    /// follows it.
    pub fn left(&mut self) {
        self.open = false;
        self.pending = None;
        self.devices.clear();
        self.sheet = None;
        self.help = false;
        self.forget_volume();
        // The row that was carrying the word has gone with the page. What is
        // already out is left to run: a reader who tapped Pair and walked away
        // still asked for a pairing, and the chain finishes on its own.
        self.work = None;
    }

    /// Is the radio actually up, as opposed to asked for?
    ///
    /// [`Page::on`]'s test without the intention: a scan may only be started
    /// against a daemon that is answering with a controller behind it.
    pub fn radio_up(&self) -> bool {
        self.status.daemon == Daemon::Running && !self.status.adapter.is_empty() && self.status.powered
    }

    /// Is the page scanning right now, in the sense the footer's word means?
    ///
    /// NOT WHILE A JOB THE READER ASKED FOR IS OUT. That is round 15c-2's
    /// change and it is one rule doing two jobs: the loop launches nothing
    /// while a pairing is in the air, and the footer stops claiming to be
    /// scanning while it is not. Both halves were wrong on the bench, and the
    /// second half is how the first one looked from the front of the glass.
    pub fn rescan(&mut self) {
        if self.open && self.radio_up() && !self.busy() {
            self.scan_refused = false;
            self.scans_remaining = 3;
            self.notice.clear();
            self.pending = Some(Job::Paired);
        }
    }

    pub fn scanning(&self) -> bool {
        self.open && self.radio_up() && !self.scan_refused && self.scans_remaining > 0 && !self.busy()
    }

    /// Is something the reader asked for in the air, from the tap to the last
    /// answer of the chain?
    pub fn busy(&self) -> bool {
        self.work.is_some()
    }

    /// The device a row must draw a word and a spinner on, and the word.
    pub fn working(&self) -> Option<(&str, &'static str)> {
        self.work.as_ref().map(|(addr, doing)| (addr.as_str(), doing.word()))
    }

    /// Cut short the scan that is out, because the reader asked for something.
    ///
    /// Returns whether there was one, which is what tells `libra2-launcher/src/lib.rs` to
    /// signal the child's process group ([`stop`]). The answer that comes back
    /// from a killed scan is thrown away by [`Page::finished`]: it is the exit
    /// status of a process we shot, and it says nothing about the radio.
    pub fn cut_scan(&mut self) -> bool {
        if matches!(self.running, Some(Job::Scan(_))) {
            self.scan_cut = true;
            return true;
        }
        false
    }

    /// Is the answer still to come from a scan that was killed on purpose?
    /// `libra2-launcher/src/lib.rs` asks so that it does not log a refusal it caused itself.
    pub fn scan_was_cut(&self) -> bool {
        self.scan_cut
    }

    /// The spinner's frame: 0 or 1, one step per answer. See the `frame` field.
    pub fn spinner(&self) -> i32 {
        (self.frame % 2) as i32
    }

    /// The devices to draw under AVAILABLE DEVICES.
    pub fn available(&self) -> Vec<&Device> {
        self.devices.iter().filter(|d| !d.paired).collect()
    }

    /// The devices to draw under PAIRED DEVICES, which is the band above.
    pub fn paired(&self) -> Vec<&Device> {
        self.devices.iter().filter(|d| d.paired).collect()
    }

    /// Is the radio up?
    ///
    /// THE DAEMON ANSWERING IS THE FACT, exactly as the supplicant answering is
    /// the fact for Wi-Fi: the switch file is only what somebody asked for, and
    /// a device with the file set to on and no firmware on it has no Bluetooth.
    /// An adapter is wanted with it, because `bluetoothctl` answers on a device
    /// with no controller and the launcher would then draw a radio that is not
    /// there.
    ///
    /// While a run is out this is what the reader ASKED for. Otherwise the
    /// switch would fall back to off for the whole of a module load and then
    /// jump on, which reads as a control that did not take the press.
    pub fn on(&self) -> bool {
        if let Some(want) = self.wanted {
            return want;
        }
        self.status.daemon == Daemon::Running && !self.status.adapter.is_empty()
    }

    /// Note that a run of the helper has started.
    ///
    /// A question THE READER ASKED clears the last answer's complaint. The scan
    /// loop's own jobs do not: they come round every eight seconds on their
    /// own, and a refusal that vanished eight seconds after a tap would be a
    /// reason the reader never got to read.
    pub fn began(&mut self, job: Job) {
        if let Job::Switch(want) = job {
            self.wanted = Some(want);
        }
        if job.asked_for() {
            self.notice.clear();
        }
        self.running = Some(job);
    }

    /// Fold one answer in.
    pub fn finished(&mut self, ok: bool, stdout: &str, stderr: &str) {
        let job = self.running.take();
        match job {
            Some(Job::SetAlias(_)) => {
                if ok {
                    if let Some(name) = alias_answer(stdout) {
                        self.adapter_name = name;
                        self.notice = "Bluetooth name saved.".into();
                    } else { self.notice = "Could not verify the Bluetooth name.".into(); }
                } else { self.notice = reason(stderr); }
            }
            Some(Job::Status) => {
                if let Some(name) = alias_answer(stdout) { self.adapter_name = name; }
                if ok {
                    self.status = parse_status(stdout);
                    // A status has arrived, so the intention has been answered
                    // by a fact and stops standing in for one.
                    self.wanted = None;
                } else {
                    // status still prints its four lines before it dies on a
                    // missing bluetoothctl, so what it managed to say is worth
                    // reading before the refusal is drawn.
                    self.status = parse_status(stdout);
                    self.wanted = None;
                    self.notice = reason(stderr);
                }
                // A radio that has just come up is a radio whose pairings are
                // worth reading, once per visit. The scan loop takes over from
                // there.
                if self.open && self.radio_up() && !self.paired_read {
                    self.pending = Some(Job::Paired);
                }
            }
            Some(Job::Switch(_)) => {
                if !ok {
                    self.notice = reason(stderr);
                    // The refusal is the answer, so the switch stops showing
                    // the intention and goes back to the fact. main.rs asks for
                    // a status after this, and the fact is what that brings.
                    self.wanted = None;
                }
                // A `power` that WORKED says only that the script ran. What the
                // radio then IS - a daemon answering, a controller behind it -
                // is a second question, and the page must not guess at the
                // answer, so it asks. Both directions, because an rmmod can
                // fail too.
                if ok {
                    self.pending = Some(Job::Status);
                }
                // A switch either way also gives the scan loop another go: a
                // radio that has just been turned on is exactly the case a
                // stopped loop was refusing to scan over.
                self.scan_refused = false;
                self.scans_remaining = 3;
            }
            Some(Job::Scan(_)) => {
                if self.scan_cut {
                    // KILLED ON PURPOSE, so this is not an answer to anything.
                    // The reader tapped a row and the scan was in the way; what
                    // comes back is the exit status of a process we signalled,
                    // and reading it as a refusal would stop the loop for the
                    // rest of the visit and put a sentence on the page about
                    // something the page did to itself.
                    self.scan_cut = false;
                    return;
                }
                if ok {
                    self.scans_remaining = self.scans_remaining.saturating_sub(1);
                    self.cycles += 1;
                    let found = parse_scan(stdout, self.cycles);
                    merge(&mut self.devices, found);
                    // AND WHAT THE ROOM NO LONGER HAS GOES. See `forget_gone`:
                    // an unnamed address that stopped answering is gone, a
                    // named device is remembered for three cycles, and a paired
                    // one is never dropped by a scan.
                    forget_gone(&mut self.devices, self.cycles);
                    sort(&mut self.devices);
                } else {
                    // Loud, and it stops the loop. See `scan_refused`.
                    self.notice = reason(stderr);
                    self.scan_refused = true;
                }
            }
            Some(Job::Paired) => {
                // Asked once per visit either way, so a device with no
                // bluetoothctl on it does not ask again every eight seconds.
                self.paired_read = true;
                if ok {
                    merge(&mut self.devices, parse_paired(stdout));
                    sort(&mut self.devices);
                    // ROUND 34a: A SHEET OPEN ON A DEVICE THAT HAS JUST
                    // BECOME CONNECTED GAINS ITS VOLUME HERE. This listing is
                    // the one that says which devices are up, and it is what
                    // the end of a pairing chain and every `connect` run
                    // through. Asked once, only while the sheet is open on
                    // that device, and only when there is no level for it yet.
                    if let Some(addr) = self.sheet.clone() {
                        let up = self.devices.iter().any(|d| d.addr == addr && d.connected);
                        if up && self.volume_addr.as_deref() != Some(addr.as_str()) {
                            self.pending = Some(Job::Volume(addr));
                        }
                    }
                } else {
                    self.notice = reason(stderr);
                }
            }
            // The pairing chain, and the one rule it keeps: EVERY WORD ON THE
            // GLASS IS THE HELPER'S. On success the helper says "pair ok" and
            // that is what the notice line carries, made into a sentence the
            // way `reason` makes one out of stderr; on a refusal it says
            // "pair failed: Failed to pair: org.bluez.Error..." and `refusal`
            // puts the row's own name in front of that and nothing else. A
            // refusal also ENDS THE CHAIN: trusting and connecting a device
            // that would not pair is three refusals for one tap, and since
            // round 15c-2 a `pair` that did not bond leaves no trust and no
            // entry in the paired list behind it - the helper undoes its own
            // half, this ends the chain, and neither of them has to trust the
            // other to have done it.
            Some(step @ (Job::Pair(_) | Job::Trust(_) | Job::Connect(_) | Job::Disconnect(_) | Job::Forget(_))) => {
                if ok {
                    self.notice = if matches!(step, Job::Connect(_) | Job::Disconnect(_)) {
                        String::new()
                    } else { reason(stdout) };
                    // Into a local first: the Forget arm borrows `self.devices`
                    // and assigning that borrow's result straight into
                    // `self.pending` is a second borrow of the same `self`.
                    let next = match &step {
                        Job::Pair(addr) => Some(Job::Trust(addr.clone())),
                        Job::Trust(addr) => Some(Job::Connect(addr.clone())),
                        // The end of the chain, and of a forget. Either way the
                        // paired listing is now out of date, and it is the
                        // thing that decides which band a row is in.
                        Job::Connect(_) | Job::Disconnect(_) => Some(Job::Paired),
                        Job::Forget(addr) => {
                            // AND THE ROW MOVES NOW. A `paired` listing that no
                            // longer mentions this device would otherwise leave
                            // it sitting in the PAIRED band claiming keys that
                            // have just been destroyed. The keys are gone
                            // because the helper said so, and the page says the
                            // same thing without waiting to be told again.
                            if let Some(d) = self.devices.iter_mut().find(|d| &d.addr == addr) {
                                d.paired = false;
                                d.connected = false;
                            }
                            sort(&mut self.devices);
                            Some(Job::Paired)
                        }
                        _ => None,
                    };
                    // The last step of the chain either way, so the row stops
                    // saying what is being done to it and the scan loop is
                    // free again. A `pair` and a `trust` are the middle of
                    // something and hold the word where it is.
                    if matches!(step, Job::Connect(_) | Job::Disconnect(_) | Job::Forget(_)) {
                        self.work = None;
                    }
                    self.pending = next;
                    self.paired_read = false;
                } else {
                    let label = step.addr().map(|a| self.label_for(a)).unwrap_or_default();
                    self.notice = refusal(&step, &label, stderr);
                    self.work = None;
                    self.pending = None;
                }
            }
            // THE VOLUME, round 34a. Both legs read the level out of what the
            // helper PRINTED rather than out of what was asked for: the helper
            // reads the sink back after a write, so a device that clamped 90
            // to its own nearest step answers with the step and the slider
            // draws the truth.
            Some(step @ (Job::Volume(_) | Job::SetVolume(_, _))) => {
                let addr = step.addr().unwrap_or_default().to_string();
                if ok {
                    match parse_volume(stdout) {
                        Some(pct) => {
                            self.volume = Some(pct);
                            self.volume_addr = Some(addr);
                        }
                        None => {
                            // The run said it worked and printed no level. Not
                            // a sentence for the glass: the row loses its
                            // control, which is what "there is no volume here"
                            // looks like, and the log has the rest.
                            say!(
                                "libra2-launcher2: bluetooth: volume ok and no level in it: \
                                 {stdout:?}"
                            );
                            if self.volume_addr.as_deref() == Some(addr.as_str()) {
                                self.forget_volume();
                            }
                        }
                    }
                } else {
                    // A READING THAT FAILED IS NOT A COMPLAINT. Nobody pressed
                    // anything for it: the reader tapped a paired row, and the
                    // usual reason is that the device has no audio stream at
                    // all, which the sheet already says by having no slider on
                    // it. A SET that failed IS the reader's, and it takes the
                    // notice line in the helper's own words.
                    if self.volume_addr.as_deref() == Some(addr.as_str()) {
                        self.forget_volume();
                    }
                    if matches!(step, Job::SetVolume(_, _)) {
                        let label = self.label_for(&addr);
                        self.notice = refusal(&step, &label, stderr);
                    } else {
                        say!("libra2-launcher2: bluetooth: no volume for {addr}: {stderr:?}");
                    }
                }
            }
            None => {
                say!(
                    "libra2-launcher2: bluetooth: an answer arrived with no question out - \
                     {ok}, {stdout:?}, {stderr:?}"
                );
            }
        }
        // ONE STEP OF THE SPINNER PER ANSWER, and here rather than in the scan
        // arm so that the chain's steps turn it too: no cycle runs during a
        // pairing, and a row whose spinner had frozen for the thirty seconds a
        // `pair` may take would read as a page that had stopped. A scan that
        // was cut short never reaches this line, because nothing happened.
        if self.open {
            self.frame += 1;
        }
    }

    /// The visible accessory label, including while its name is unavailable.
    ///
    /// The page's own knowledge, and the one word in [`refusal`] that is not
    /// the helper's: the helper was handed an address and the row the reader
    /// tapped says "WONDERBOOM 2".
    pub fn label_for(&self, addr: &str) -> String {
        self.devices
            .iter()
            .find(|d| d.addr == addr)
            .map(|d| d.label().to_string())
            .unwrap_or_else(|| "Unnamed Bluetooth device".to_string())
    }

    /// What to run next, with nothing out.
    ///
    /// TWO SOURCES, in this order. A step the last answer asked for - the rest
    /// of a pairing chain, the `status` after a `power`, the `paired` after a
    /// `connect` - comes first, because it is the thing the reader is waiting
    /// on. Otherwise, and only while the page is open with the radio up,
    /// another scan cycle.
    ///
    /// It is a function on the page rather than a branch in the runner for the
    /// reason the rest of this module is here: it is the part that can be wrong
    /// in a way no photograph shows, and every arm of it is a test below.
    pub fn next_job(&mut self) -> Option<Job> {
        if self.running.is_some() {
            return None;
        }
        if let Some(job) = self.pending.take() {
            return Some(job);
        }
        if self.scanning() {
            return Some(Job::Scan(SCAN_SECONDS));
        }
        None
    }

    /// A tap on a row of AVAILABLE DEVICES, by index into [`Page::available`].
    ///
    /// One tap starts the whole chain: pair, then trust, then connect. Trust
    /// because a page-turner remote that has to be reconnected by hand every
    /// time it wakes is a remote nobody uses, and trusting is what lets BlueZ
    /// take its reconnection; connect because the reader who tapped the row
    /// meant "use this", not "know about this".
    ///
    /// The index is into the WHOLE band and not into the page of it that is
    /// showing: the .slint pages the rows and hands back the index it was given
    /// (see `BluetoothScreen`), the same way My Apps does, so this end of it
    /// knows nothing about paging and must not have to.
    ///
    /// AND THE PAGE STOPS SCANNING FROM HERE. `work` is set before the helper
    /// has been asked anything, so [`Page::scanning`] is false from the tap
    /// rather than from the first answer: the scan that is out is cut short by
    /// `libra2-launcher/src/lib.rs` and no other is launched until the chain is done. What
    /// used to be here was a sentence - "Starting as soon as this scan
    /// finishes." - and on the bench that sentence was the whole of what a tap
    /// did for eight seconds and then for thirty more.
    pub fn tap_available(&mut self, i: usize) -> Option<Job> {
        let addr = self.available().get(i)?.addr.clone();
        self.begin_work(&addr, Doing::Pairing);
        Some(Job::Pair(addr))
    }

    /// The reader has asked for something on one device: the row says so, the
    /// scan loop stops, and the last answer's sentence goes.
    ///
    /// The sentence goes HERE and not when the helper starts, because the tap
    /// is when the reader stopped caring about the last one. `began` clears it
    /// again, which is harmless and is what keeps the runner's own rule in one
    /// place.
    fn begin_work(&mut self, addr: &str, doing: Doing) {
        self.work = Some((addr.to_string(), doing));
        self.notice.clear();
    }

    /// A quick-panel action preserves the bond when disconnecting.
    pub fn quick_action(&mut self, i: usize) -> Option<Job> {
        if !self.radio_up() || self.running.is_some() || self.pending.is_some() || self.work.is_some() {
            return None;
        }
        let (addr, connected) = self.paired().get(i).map(|d| (d.addr.clone(), d.connected))?;
        self.begin_work(&addr, if connected { Doing::Disconnecting } else { Doing::Connecting });
        Some(if connected { Job::Disconnect(addr) } else { Job::Connect(addr) })
    }

    /// A tap on a row of PAIRED DEVICES. It opens the sheet rather than doing
    /// anything: there are two things a reader can mean by it.
    ///
    /// ROUND 34a: AND IT ASKS WHAT THE SINK IS PLAYING AT. Only for a device
    /// that is CONNECTED, because a stream is what a volume belongs to and a
    /// speaker in a bag has none; the helper would answer "has no audio
    /// stream" and the page would have run a process to learn what it already
    /// knew. The reading is queued rather than run, like every other job here,
    /// and the sheet is on the glass long before it comes back.
    pub fn tap_paired(&mut self, i: usize) -> bool {
        let Some(d) = self.paired().get(i).map(|d| (d.addr.clone(), d.connected)) else {
            return false;
        };
        let (addr, connected) = d;
        self.forget_volume();
        if connected {
            self.pending = Some(Job::Volume(addr.clone()));
        }
        self.sheet = Some(addr);
        true
    }

    /// The level the sheet draws, for the device the sheet is open on.
    ///
    /// BOTH HALVES HAVE TO AGREE. A level held for one address is not a level
    /// for another, and a sheet dismissed and reopened on a different speaker
    /// while a `volume` was out would otherwise draw the first one's number on
    /// the second one's slider.
    pub fn sheet_volume(&self) -> Option<i32> {
        let addr = self.sheet.as_deref()?;
        if self.volume_addr.as_deref() != Some(addr) {
            return None;
        }
        self.volume
    }

    /// The sheet's slider, in whole percent.
    ///
    /// The value is held here at once rather than waited for: the knob has
    /// already moved under the finger, and a slider that sprang back to where
    /// it was for the second a fork takes would read as a control that did not
    /// take the press. The helper's answer replaces it, so a sink that clamped
    /// the value still gets the last word.
    pub fn sheet_volume_set(&mut self, pct: i32) -> Option<Job> {
        let addr = self.sheet.clone()?;
        let pct = pct.clamp(0, 100);
        self.volume = Some(pct);
        self.volume_addr = Some(addr.clone());
        Some(Job::SetVolume(addr, pct))
    }

    /// There is no level to draw. Said in one place because four call it.
    fn forget_volume(&mut self) {
        self.volume = None;
        self.volume_addr = None;
    }

    /// The name the sheet is about, for its own heading.
    pub fn sheet_label(&self) -> String {
        let Some(addr) = self.sheet.as_deref() else { return String::new() };
        self.devices
            .iter()
            .find(|d| d.addr == addr)
            .map(|d| d.label().to_string())
            .unwrap_or_else(|| "Unnamed Bluetooth device".to_string())
    }

    /// "Connect" on the sheet.
    pub fn sheet_connect(&mut self) -> Option<Job> {
        let addr = self.sheet.take()?;
        self.begin_work(&addr, Doing::Connecting);
        Some(Job::Connect(addr))
    }

    /// "Forget" on the sheet.
    ///
    /// IT WORKS ON A DEVICE WITH NO NAME, which is round 15c-2's fourth
    /// deliverable and came off the bench: a bare BLE address turned up in the
    /// paired list as paired and disconnected, and it is the reader's to
    /// remove. Unknown names use the same placeholder in the row and sheet;
    /// the helper is handed the internal address either way.
    pub fn sheet_forget(&mut self) -> Option<Job> {
        let addr = self.sheet.take()?;
        self.begin_work(&addr, Doing::Forgetting);
        Some(Job::Forget(addr))
    }

    pub fn close_sheet(&mut self) {
        self.sheet = None;
        self.forget_volume();
    }

    /// There is no helper on this device. Not an error and not a silent switch.
    pub fn absent(&mut self, helper: &str) {
        self.running = None;
        self.wanted = None;
        self.status = Status::default();
        // And the scan loop stops asking. There is nothing to ask.
        self.pending = None;
        self.scan_refused = true;
        self.devices.clear();
        self.sheet = None;
        self.work = None;
        self.forget_volume();
        self.notice = format!("There is no {helper} on this device, so Bluetooth cannot be \
                               turned on here.");
    }
}

// --------------------------------------------------------------- the drawing

/// Push the whole of the Bluetooth state at the UI.
///
/// HERE rather than in main.rs, for `wifi::publish`'s reason: the preview
/// harness and the hit test call this same function, so what the owner is shown
/// is composed by the code the device runs.
///
/// ONE LINE AND NOT TWO, which is where this differs from Wi-Fi. Wi-Fi carries
/// a state line as well as a fault, because its list pages need something in
/// place of a list. This page's "in place of a list" is stock's own spinner and
/// its two sentences, which are drawn from `bt-scanning` and not from a string,
/// so the one line here stays what it always was: something the reader asked
/// for and did not get, or what the helper said about the step it just took.
///
/// EVERY ROW IS COMPOSED HERE, for `wifi::publish`'s reason: the preview
/// harness and the hit test call this same function, so what the owner is shown
/// is composed by the code the device runs. `label` decides between a name and
/// an address, `bars` turns a dBm into a fan, and `state` picks the word under
/// a paired row - all three in Rust, because a .slint that did any of them
/// would be a second authority on what a weak signal looks like.
///
/// THE ROW THE READER IS WAITING ON CARRIES THE WORD, in the same slot the
/// paired band's "Connected" uses and with a spinner of its own beside it: what
/// is happening is happening to that device, and the footer has stopped saying
/// "Scanning..." because the loop has yielded to it. One row at a time, because
/// the runner is one child at a time.
const IDLE_CONFIG: &str = "/mnt/onboard/libra2-linux/bluetooth/idle-minutes";
pub fn idle_minutes() -> u32 {
    match std::fs::read_to_string(IDLE_CONFIG).unwrap_or_default().trim().parse() {
        Ok(n @ (0 | 5 | 10 | 15 | 30)) => n, _ => 10,
    }
}
pub fn cycle_idle() -> std::io::Result<()> {
    use std::io::Write;
    let choices = [0, 5, 10, 15, 30];
    let next = choices[(choices.iter().position(|v| *v == idle_minutes()).unwrap_or(2) + 1) % choices.len()];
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
    ui.set_bt_idle_label(if idle == 0 { "Never".into() } else { format!("{idle} minutes").into() });
    ui.set_bt_adapter_name(page.adapter_name.clone().into());
    let working = page.working();
    let entries = |list: Vec<&Device>| {
        let rows: Vec<crate::BtEntry> = list
            .into_iter()
            .map(|d| {
                // The word for the one row the reader is waiting on, if this is
                // it. It takes the slot the paired band's "Connected" uses,
                // because a row can only be one thing at a time.
                let doing = match working {
                    Some((addr, word)) if addr == d.addr => Some(word),
                    _ => None,
                };
                crate::BtEntry {
                    name: d.label().into(),
                    bars: bars(d.rssi),
                    state: doing.unwrap_or_else(|| d.state()).into(),
                    working: doing.is_some(),
                }
            })
            .collect();
        slint::ModelRc::new(slint::VecModel::from(rows))
    };
    ui.set_bt_on(page.on());
    let connected = std::fs::read_to_string("/run/libra2-bt-state")
        .map(|state| state.trim() == "connected")
        .unwrap_or_else(|_| page.paired().iter().any(|device| device.connected));
    ui.set_bt_connected(page.on() && connected);
    ui.set_bt_busy(page.running.is_some() || page.pending.is_some() || page.work.is_some());
    ui.set_bt_loading(!page.paired_read && page.open);
    ui.set_bt_fault(page.notice.as_str().into());
    ui.set_bt_found(entries(page.available()));
    ui.set_bt_paired(entries(page.paired()));
    ui.set_bt_scanning(page.scanning());
    ui.set_bt_spin(page.spinner());
    ui.set_bt_sheet(page.sheet_label().as_str().into());
    ui.set_bt_sheet_open(page.sheet.is_some());
    // THE VOLUME ROW IS ABSENT OR IT IS TRUE, and there is no third state. The
    // .slint draws the control only on `bt-volume-known`, so a device with no
    // stream behind it has no slider rather than a dead one, which is the
    // design ruling this page has followed since round 15.
    let volume = page.sheet_volume();
    ui.set_bt_volume_known(volume.is_some());
    ui.set_bt_volume(volume.unwrap_or(0) as f32 / 100.0);
    ui.set_bt_help(page.help);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_code_is_bound_to_the_active_device() {
        let address = "11:22:33:44:55:66";
        assert_eq!(pairing_message("11:22:33:44:55:66\n001234\n", address),
            Some("Type 001234 on your Bluetooth keyboard, then press Enter.".into()));
        for text in ["different\n001234", "11:22:33:44:55:66\n12345", "11:22:33:44:55:66\n1234567",
            "11:22:33:44:55:66\nabcdef", "11:22:33:44:55:66\n123456\nextra"] {
            assert!(pairing_message(text, address).is_none());
        }
    }

    #[test]
    fn alias_is_one_argument_and_only_verified_success_updates_the_name() {
        let name = "Justin's InkHub; $(touch nope)";
        assert!(valid_alias(name));
        assert_eq!(Job::SetAlias(name.into()).argv(), vec!["alias", name]);
        for bad in ["", "   ", "a\nb", "a\tb"] { assert!(!valid_alias(bad)); }
        assert!(!valid_alias(&"x".repeat(65)));
        let mut p = Page::default();
        p.adapter_name = "InkHub".into();
        p.began(Job::SetAlias("New name".into()));
        p.finished(false, "", "refused");
        assert_eq!(p.adapter_name, "InkHub");
        p.began(Job::SetAlias("New name".into()));
        p.finished(true, "alias\tNew name\n", "");
        assert_eq!(p.adapter_name, "New name");
        p.began(Job::Status);
        p.finished(true, "daemon\trunning\nalias\tSaved name\n", "");
        assert_eq!(p.adapter_name, "Saved name");
    }

    #[test]
    fn address_aliases_are_not_presented_as_device_names() {
        for name in ["ac:bf:71:e4:cb:ea", "AC-BF-71-E4-CB-EA", "-", ""] {
            let rows = parse_paired(&format!("AC:BF:71:E4:CB:EA\t{name}\tconnected\n"));
            assert_eq!(rows[0].label(), "Unnamed Bluetooth device");
            assert_eq!(rows[0].addr, "AC:BF:71:E4:CB:EA");
        }
    }

    #[test]
    fn quick_panel_refreshes_pairings_without_scanning() {
        let mut p = Page::new();
        p.panel_opened();
        assert_eq!(p.next_job(), Some(Job::Status));
        run(&mut p, Job::Status, true, STATUS_ON, "");
        assert_eq!(p.next_job(), Some(Job::Paired));
        run(&mut p, Job::Paired, true, PAIRED, "");
        assert_eq!(p.paired().len(), 2);
        assert!(!p.scanning());
        assert_eq!(p.next_job(), None);
        p.opened();
        assert_eq!(p.scans_remaining, 3, "the full page still discovers new accessories");
    }

    #[test]
    fn quick_disconnect_preserves_pairing_and_refreshes_connection_state() {
        let mut p = watching();
        p.scans_remaining = 0;
        let addr = "AC:BF:71:E4:CB:EA";
        run(&mut p, Job::Paired, true, &format!("{addr}\tZen Zone\tconnected\n"), "");
        let job = p.quick_action(0).unwrap();
        assert_eq!(job, Job::Disconnect(addr.into()));
        assert_eq!(job.argv(), vec!["disconnect", addr]);
        assert!(p.quick_action(0).is_none(), "duplicate taps do not queue another action");
        run(&mut p, job, true, "disconnect ok\n", "");
        assert_eq!(p.next_job(), Some(Job::Paired));
        run(&mut p, Job::Paired, true, &format!("{addr}\tZen Zone\tdisconnected\n"), "");
        assert_eq!(p.paired().len(), 1);
        assert!(!p.paired()[0].connected);
        assert_eq!(p.quick_action(0), Some(Job::Connect(addr.into())));
    }

    #[test]
    fn quick_disconnect_failure_keeps_connected_device_and_explains_failure() {
        let mut p = watching();
        run(&mut p, Job::Paired, true, "AC:BF:71:E4:CB:EA\tZen Zone\tconnected\n", "");
        let job = p.quick_action(0).unwrap();
        run(&mut p, job, false, "", "disconnect failed: Failed to disconnect");
        assert!(p.paired()[0].connected);
        assert!(p.notice.contains("Zen Zone did not disconnect"));
        assert!(!p.busy());
    }

    // The helper's own output, TRANSCRIBED from mainline/rootfs/usr/sbin/
    // libra2-bt's own printf calls rather than typed from the documentation:
    // cmd_status prints switch, daemon, adapter and powered in that order, and
    // the three refusal legs each print their four lines before `die` speaks.
    // The fixtures carry those four lines exactly as the shell emits them, tabs
    // and all. They are transcribed rather than recorded because running the
    // real helper needs bluetoothctl, a system bus and a controller, none of
    // which is on a build host - and that is written here rather than left for
    // somebody to assume, since every other fixture in this crate was recorded
    // off a running program.
    //
    // The one value in them that is not the helper's own is the controller
    // address, which no source in this tree has: it is a locally administered
    // 02:.. address, so it cannot be mistaken for a measurement off a device.
    const STATUS_ON: &str = include_str!("../fixtures/bt-status-on.txt");
    const STATUS_OFF: &str = include_str!("../fixtures/bt-status-off.txt");
    const STATUS_NO_FIRMWARE: &str = include_str!("../fixtures/bt-status-no-firmware.txt");
    const STATUS_NO_CLIENT: &str = include_str!("../fixtures/bt-status-no-client.txt");
    const NO_CLIENT_STDERR: &str = include_str!("../fixtures/bt-power-no-client.txt");
    const NO_DAEMON_STDERR: &str = include_str!("../fixtures/bt-power-no-daemon.txt");

    #[test]
    fn a_radio_that_is_up_reads_as_up() {
        let s = parse_status(STATUS_ON);
        assert_eq!(s.switch, Switch::On);
        assert_eq!(s.daemon, Daemon::Running);
        assert_eq!(s.adapter, "02:00:00:00:00:01");
        assert!(s.powered);
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_ON, "");
        assert!(p.on());
        assert_eq!(p.notice, "");
    }

    #[test]
    fn a_fresh_device_ships_with_the_switch_off_and_says_nothing_about_it() {
        let s = parse_status(STATUS_OFF);
        assert_eq!(s.switch, Switch::Off);
        assert_eq!(s.daemon, Daemon::Stopped);
        assert_eq!(s.adapter, "");
        assert!(!s.powered);
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_OFF, "");
        assert!(!p.on());
        // Off is not a complaint. Stock's page has no line here and neither has
        // ours: the switch reading off IS the answer.
        assert_eq!(p.notice, "");
    }

    #[test]
    fn the_switch_file_saying_on_is_not_a_radio_that_is_on() {
        // The case a reader will actually meet: the Realtek pair is not in
        // linux-firmware and is harvested off a stock rootfs, so a device
        // installed without that step has the switch persisted on and no hci0.
        let s = parse_status(STATUS_NO_FIRMWARE);
        assert_eq!(s.switch, Switch::On, "the file says what somebody asked for");
        assert_eq!(s.daemon, Daemon::Stopped, "and the daemon says what is true");
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(true, STATUS_NO_FIRMWARE, "");
        assert!(!p.on(), "the switch draws the radio and not the file");
    }

    #[test]
    fn an_image_with_no_bluetoothctl_says_so_in_the_helpers_words() {
        let mut p = Page::new();
        p.began(Job::Status);
        p.finished(false, STATUS_NO_CLIENT, NO_CLIENT_STDERR);
        assert!(!p.on());
        assert_eq!(
            p.notice,
            "No bluetoothctl on this system (looked for \"bluetoothctl\")."
        );
    }

    #[test]
    fn a_power_on_that_is_refused_is_the_helpers_own_sentence() {
        let mut p = Page::new();
        p.began(Job::Switch(true));
        // The switch shows the intention while the helper is out: a module
        // load takes whole seconds and a control that springs back for them
        // reads as a control that did not take the press.
        assert!(p.on(), "the reader asked for on and the page shows it");
        p.finished(false, "", NO_DAEMON_STDERR);
        assert!(!p.on(), "and the refusal puts it back");
        assert_eq!(
            p.notice,
            "The switch is on but bluetoothd is not answering."
        );
        // Only the first line. The rest of the helper's message names the
        // firmware and belongs in the log.
        assert!(!p.notice.contains("Realtek"), "{}", p.notice);
    }

    #[test]
    fn a_power_on_that_worked_says_nothing_and_waits_for_the_status() {
        let mut p = Page::new();
        p.began(Job::Switch(true));
        p.finished(true, "on\n", "");
        assert_eq!(p.notice, "", "nothing went wrong, so there is nothing to say");
        // `on` means the init script ran. What the radio IS, is the next
        // question, and until it is answered the switch holds the intention.
        assert!(p.on());
        p.began(Job::Status);
        p.finished(true, STATUS_ON, "");
        assert!(p.on());
    }

    #[test]
    fn turning_it_off_is_the_safe_word_and_works_with_no_client() {
        // cmd_power checks for bluetoothctl only for "on": off must work
        // anywhere, because off is what somebody reaches for when something is
        // wrong.
        let mut p = Page::new();
        p.began(Job::Switch(false));
        assert!(!p.on());
        p.finished(true, "off\n", "");
        p.began(Job::Status);
        p.finished(true, STATUS_OFF, "");
        assert!(!p.on());
        assert_eq!(p.notice, "");
    }

    #[test]
    fn a_new_question_clears_the_last_answers_complaint() {
        let mut p = Page::new();
        p.began(Job::Switch(true));
        p.finished(false, "", NO_DAEMON_STDERR);
        assert!(!p.notice.is_empty());
        p.began(Job::Switch(false));
        assert_eq!(p.notice, "");
    }

    #[test]
    fn a_status_line_this_cannot_read_is_reported_and_skipped() {
        let s = parse_status("switch\ton\ndaemon\thalfway\nkettle\tboiling\nadapter\tnone\n");
        assert_eq!(s.switch, Switch::On);
        assert_eq!(s.daemon, Daemon::Stopped, "an unknown word takes the safe reading");
        assert_eq!(s.adapter, "");
    }

    #[test]
    fn the_verbs_are_the_ones_the_helper_has() {
        // Read out of the helper itself, so a verb renamed there fails here
        // rather than on a device.
        let helper = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../rootfs/usr/sbin/libra2-bt"),
        )
        .expect("mainline/rootfs/usr/sbin/libra2-bt");
        let addr = "11:22:33:44:55:66".to_string();
        for job in [
            Job::Switch(true),
            Job::Switch(false),
            Job::Status,
            Job::Scan(SCAN_SECONDS),
            Job::Paired,
            Job::Pair(addr.clone()),
            Job::Trust(addr.clone()),
            Job::Connect(addr.clone()),
            Job::Disconnect(addr.clone()),
            Job::Forget(addr.clone()),
            Job::Volume(addr.clone()),
            Job::SetVolume(addr.clone(), 50),
        ] {
            let argv = job.argv();
            let verb = &argv[0];
            assert!(
                helper.contains(&format!("\n{verb})")),
                "{verb} is not a verb libra2-bt dispatches"
            );
        }
        // And the one number in the argument vector is one the helper accepts:
        // cmd_scan refuses zero and anything that is not all digits.
        assert_eq!(Job::Scan(SCAN_SECONDS).argv(), vec!["scan", "8"]);
        assert!(SCAN_SECONDS > 0, "cmd_scan needs at least one second");
    }

    #[test]
    fn there_is_no_sentence_of_our_own_where_the_helper_has_one() {
        // The round 7e word list over the one sentence this module composes,
        // which is the no-helper case: no dashes, and nothing about modules,
        // pins or daemons.
        let mut p = Page::new();
        p.absent(HELPER);
        assert!(!p.notice.contains('-') || p.notice.contains("libra2-bt"), "{}", p.notice);
        for word in ["BT_DIS", "modprobe", "stack", "gpio", "reset"] {
            assert!(!p.notice.contains(word), "{word} is engineering: {}", p.notice);
        }
        assert!(p.notice.ends_with('.'));
    }


    // --- the device list (round 15c) -----------------------------------------
    //
    // TWO OF THESE ROWS ARE REAL. `libra2-bt scan 20` on the working unit on
    // 2026-09-03 returned twelve lines, of which
    //
    //     08:C7:F5:E8:B8:20\t-\t-
    //     4F:13:A5:11:85:EA\t-\t0xffffffc8 (-56)
    //
    // are the first two, verbatim, and they are the two shapes that matter: a
    // device with neither a name nor a level yet, and one with a level in
    // bluetoothctl's doubled spelling. The rest of the fixture is made up in
    // the same shape, with names, because the bench room had none named at
    // twenty seconds and the page has to be proved against a named one too.
    // The paired listing is transcribed from cmd_paired's own printf.
    const SCAN: &str = include_str!("../fixtures/bt-scan.txt");
    const SCAN_AGAIN: &str = include_str!("../fixtures/bt-scan-again.txt");
    const PAIRED: &str = include_str!("../fixtures/bt-paired.txt");
    /// One line per process: the helper answers `pair`, then `trust`, then
    /// `connect`, each on its own stdout, and the chain runs them in that order.
    const PAIR_OK: &str = include_str!("../fixtures/bt-pair-ok.txt");
    const PAIR_REFUSED: &str = include_str!("../fixtures/bt-pair-refused.txt");
    /// ROUND 15c-2, AND IT IS THE BENCH'S OWN FAILURE. `libra2-bt pair` used
    /// to call a pairing that never bonded a success, because bluetoothctl
    /// printed no "Failed" line and the helper read no further; the page went
    /// on to trust a device it had not paired with, which is how the unit ended
    /// up with `Paired: no, Trusted: yes`. The helper reads the bond itself now
    /// (`bluetoothctl info`), undoes what it started, and refuses in these
    /// words - which is what this fixture holds, first line and all.
    const PAIR_TIMEOUT: &str = include_str!("../fixtures/bt-pair-timeout.txt");
    /// The stray the bench found in the paired list: a bare BLE address,
    /// paired and disconnected, that nobody had paired. Its own file because
    /// a paired device with no name is a shape the rest of the page has to
    /// handle and `bt-paired.txt` has two named ones in it.
    const STRAY: &str = include_str!("../fixtures/bt-paired-stray.txt");

    /// The three answers of a successful chain, in the order they arrive.
    fn pair_steps() -> Vec<&'static str> {
        PAIR_OK.lines().collect()
    }

    /// A page open on a radio that is up, with nothing found and nothing
    /// paired: the state a visit reaches after its first two questions.
    fn watching() -> Page {
        let mut p = Page::new();
        p.opened();
        assert_eq!(p.next_job(), Some(Job::Status), "a visit asks what is true first");
        p.began(Job::Status);
        p.finished(true, STATUS_ON, "");
        // A radio that is up is a radio whose pairings are worth reading, and
        // that is the second question of a visit. Nothing is paired here; the
        // tests that care about the band bring their own listing.
        assert_eq!(p.next_job(), Some(Job::Paired));
        p.began(Job::Paired);
        p.finished(true, "", "");
        p
    }

    /// Run one job to its answer, the way the runner does.
    fn run(p: &mut Page, job: Job, ok: bool, stdout: &str, stderr: &str) {
        p.began(job);
        p.finished(ok, stdout, stderr);
    }

    #[test]
    fn an_rssi_is_read_out_of_the_brackets() {
        // bluetoothctl prints the value twice and the helper passes the line
        // through whole. The decimal is the one a reader means.
        assert_eq!(rssi("0xffffffc8 (-56)"), Some(-56));
        // "-" is the helper's word for "never reported", which is most of a
        // short scan and is not a failure.
        assert_eq!(rssi("-"), None);
        assert_eq!(rssi(""), None);
        // And a plainer spelling, in case bluetoothctl ever stops doubling it.
        assert_eq!(rssi("-72"), Some(-72));
        // Anything else is no level at all, said out loud rather than guessed.
        assert_eq!(rssi("loud"), None);
    }

    #[test]
    fn a_scan_becomes_a_list_of_devices() {
        let found = parse_scan(SCAN, 1);
        assert_eq!(found.len(), 5);
        // The two real rows, exactly as the unit gave them.
        assert_eq!(found[0].addr, "08:C7:F5:E8:B8:20");
        assert_eq!(found[0].name, "", "\"-\" is not a name, it is the absence of one");
        assert_eq!(found[0].rssi, None);
        assert_eq!(found[1].addr, "4F:13:A5:11:85:EA");
        assert_eq!(found[1].rssi, Some(-56));
        // A row with no name uses a friendly placeholder
        // to put on the glass while the name is still on its way.
        assert_eq!(found[0].label(), "Unnamed Bluetooth device");
        assert_eq!(found[2].label(), "Jus's iPhone");
        // Nothing out of a scan is paired: that is the other listing's fact.
        assert!(found.iter().all(|d| !d.paired && d.state() == ""));
    }

    #[test]
    fn a_line_this_cannot_read_is_skipped_and_the_rest_of_the_scan_survives() {
        let found = parse_scan(
            "AA:BB:CC:DD:EE:FF\tGood\t-50\nrubbish\nnot an address\t-\t-\n\
             11:22:33:44:55:66\t-\t-\n",
            1,
        );
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "Good");
        assert_eq!(found[1].addr, "11:22:33:44:55:66");
    }

    #[test]
    fn a_name_arrives_and_replaces_the_dash_and_never_goes_back() {
        // Cycle one has 08:C7 with neither a name nor a level. Cycle two has
        // it named, and has 4F:13 missing entirely.
        let mut seen = Vec::new();
        merge(&mut seen, parse_scan(SCAN, 1));
        assert_eq!(seen.iter().find(|d| d.addr == "08:C7:F5:E8:B8:20").unwrap().name, "");
        let fresh = merge(&mut seen, parse_scan(SCAN_AGAIN, 2));
        let one = seen.iter().find(|d| d.addr == "08:C7:F5:E8:B8:20").unwrap();
        assert_eq!(one.name, "Kobo Remote");
        assert_eq!(one.rssi, Some(-50));
        // One address in the second cycle was not in the first.
        assert_eq!(fresh, 1);

        // And a third cycle that has forgotten the name again does not take it
        // away. Advertising is intermittent; a row that lost its name and went
        // back to an address would be the page changing its mind.
        merge(&mut seen, parse_scan("08:C7:F5:E8:B8:20\t-\t-\n", 3));
        let one = seen.iter().find(|d| d.addr == "08:C7:F5:E8:B8:20").unwrap();
        assert_eq!(one.name, "Kobo Remote");
        assert_eq!(one.rssi, Some(-50), "and it does not lose its level either");
    }

    #[test]
    fn an_unnamed_address_goes_when_it_stops_answering_and_a_named_one_waits() {
        // ROUND 15c-2, AND THE FAULT IT COMES FROM: the bench page found ten
        // devices in twelve seconds, nine of them bare BLE addresses, and the
        // one named speaker was among them with "more devices are in the range
        // than fit here" underneath.
        //
        // 4F:13 answered cycle one and not cycle two. It has no name, so
        // nobody can act on the row and nothing is lost by dropping it.
        let mut seen = Vec::new();
        merge(&mut seen, parse_scan(SCAN, 1));
        merge(&mut seen, parse_scan(SCAN_AGAIN, 2));
        assert_eq!(seen.len(), 6, "five from the first cycle and one new one");
        forget_gone(&mut seen, 2);
        assert_eq!(seen.len(), 5);
        assert!(
            !seen.iter().any(|d| d.addr == "4F:13:A5:11:85:EA"),
            "an address that stopped answering is not a row a reader can use"
        );

        // A NAMED one waits three cycles, because a name is what the reader is
        // reaching for and advertising is intermittent. 08:C7 is "Kobo Remote"
        // as of cycle two; it answers nothing after that.
        for cycle in 3..=4 {
            forget_gone(&mut seen, cycle);
            assert!(
                seen.iter().any(|d| d.name == "Kobo Remote"),
                "gone after {cycle}, which is one advertisement missed"
            );
        }
        forget_gone(&mut seen, 5);
        assert!(
            !seen.iter().any(|d| d.name == "Kobo Remote"),
            "three cycles of silence is a device that has been switched off"
        );
        assert_eq!(REMEMBER_CYCLES, 3);
    }

    #[test]
    fn a_paired_device_is_never_dropped_by_a_scan_it_did_not_answer() {
        // The `paired` listing is about keys and not about the room: a speaker
        // in a bag is still paired, and its row is where Forget lives. It also
        // has no sighting at all - `parse_paired` leaves `last_seen` at zero -
        // so this is the rule that stops the first cycle after a visit's
        // `paired` from wiping the band.
        let mut p = watching();
        run(&mut p, Job::Paired, true, PAIRED, "");
        assert_eq!(p.paired().len(), 2);
        assert!(p.devices.iter().all(|d| d.last_seen == 0));
        for _ in 0..3 {
            let job = p.next_job().expect("a cycle");
            // A room with nothing in it at all, which is the hardest case.
            run(&mut p, job, true, "", "");
        }
        assert_eq!(p.paired().len(), 2, "keys are not a signal strength");
        assert_eq!(p.available().len(), 0);
    }

    #[test]
    fn devices_are_sorted_by_signal_before_name() {
        let mut seen = Vec::new();
        merge(&mut seen, parse_scan(SCAN, 1));
        merge(&mut seen, parse_scan(SCAN_AGAIN, 2));
        sort(&mut seen);
        let order: Vec<&str> = seen.iter().map(|d| d.label()).collect();
        assert_eq!(
            order,
            vec![
                // Strongest first, including devices still awaiting a name.
                "Anker SoundCore",
                "Kobo Remote",
                "Unnamed Bluetooth device",
                "Jus's iPhone",
                "Unnamed Bluetooth device",
                "Unnamed Bluetooth device",
            ]
        );
        // The fan the row draws, out of the level: -44 is a full one, -87 is
        // the bare dot, and a device with no level reported draws the dot too.
        assert_eq!(bars(Some(-44)), BARS_MAX);
        assert_eq!(bars(Some(-66)), 2);
        assert_eq!(bars(Some(-70)), 1);
        assert_eq!(bars(Some(-87)), 0);
        assert_eq!(bars(None), 0);
    }

    #[test]
    fn the_paired_listing_is_a_band_of_its_own_above_the_available_ones() {
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        assert_eq!(p.available().len(), 5);
        assert_eq!(p.paired().len(), 0);

        run(&mut p, Job::Paired, true, PAIRED, "");
        // Both were already in the scan, so nothing is duplicated: one device,
        // one row, and which band it is in is a fact about the device.
        assert_eq!(p.devices.len(), 5);
        let paired: Vec<&str> = p.paired().iter().map(|d| d.label()).collect();
        assert_eq!(paired, vec!["Anker SoundCore", "Jus's iPhone"]);
        assert_eq!(p.paired()[0].state(), "Connected");
        assert_eq!(p.paired()[1].state(), "Paired");
        let available: Vec<&str> = p.available().iter().map(|d| d.label()).collect();
        assert_eq!(available.len(), 3);
        assert!(available.iter().all(|l| *l == "Unnamed Bluetooth device"), "{available:?}");

        // A later scan does not move a paired device back down: `scan` says
        // nothing about keys, so its default must not fold over the top of the
        // listing that does.
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN_AGAIN, "");
        assert_eq!(p.paired().len(), 2);
    }

    #[test]
    fn one_tap_pairs_then_trusts_then_connects_and_every_word_is_the_helpers() {
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        // The speaker the owner had beside the unit: named, strongest, first.
        assert_eq!(p.available()[0].label(), "Anker SoundCore");
        let job = p.tap_available(0).expect("a row that is there");
        assert_eq!(job, Job::Pair("A0:8C:FD:32:19:07".to_string()));

        // AND THE SCAN LOOP HAS STOPPED, from the tap and not from the first
        // answer. This is round 15c-2's whole first deliverable: on the bench
        // the page went on relaunching `scan 8` underneath the pairing, so
        // discovery toggled on and off throughout it and the pair timed out.
        assert!(p.busy());
        assert!(!p.scanning(), "the footer stops claiming to scan as well");

        let steps = pair_steps();
        p.began(job);
        p.finished(true, steps[0], "");
        assert_eq!(p.notice, "Pair ok.", "the helper's own word, made a sentence");
        let next = p.next_job().expect("the chain goes on");
        assert_eq!(next, Job::Trust("A0:8C:FD:32:19:07".to_string()));

        p.began(next);
        p.finished(true, steps[1], "");
        assert_eq!(p.notice, "Trust ok.");
        // Still nothing but the chain, between its steps.
        assert!(p.busy());
        let next = p.next_job().expect("and on");
        assert_eq!(next, Job::Connect("A0:8C:FD:32:19:07".to_string()));

        p.began(next);
        p.finished(true, steps[2], "");
        assert!(p.notice.is_empty(), "the connected row conveys success");
        // The end of the chain re-reads the listing that decides which band the
        // row is in, because it has just changed - and the loop is free again.
        assert!(!p.busy());
        assert_eq!(p.next_job(), Some(Job::Paired));
        run(&mut p, Job::Paired, true, PAIRED, "");
        assert!(p.scanning());
        assert_eq!(p.next_job(), Some(Job::Scan(SCAN_SECONDS)));
    }

    #[test]
    fn a_tap_cuts_the_scan_that_is_out_and_its_answer_belongs_to_nobody() {
        // The bench: the tap landed while a cycle was in the air, said
        // "starting as soon as this scan finishes", and the pairing that
        // followed ran with a discovery session still toggling underneath it.
        // Now the scan is stopped. libra2-launcher/src/lib.rs signals the process group; this
        // is the half that decides what the dead child's answer means.
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        let cycles = p.cycles;

        // A cycle goes out, and the reader taps the speaker while it is out.
        p.began(Job::Scan(SCAN_SECONDS));
        let job = p.tap_available(0).expect("a row");
        assert!(p.cut_scan(), "there is a scan to stop");
        assert!(p.scan_was_cut());
        assert_eq!(p.notice, "", "and no sentence about waiting for it");

        // What comes back is the status of a process we shot: not a refusal,
        // not a cycle, and it must not stop the loop for the rest of the visit.
        p.finished(false, "", "");
        assert_eq!(p.notice, "");
        assert_eq!(p.cycles, cycles, "a killed scan found nothing and counted nothing");
        assert!(!p.scan_was_cut(), "and the mark is spent");

        // The pair the tap asked for is what runs next, and nothing else.
        p.began(job);
        assert_eq!(p.next_job(), None, "one child at a time, and it is the pair's");
        p.finished(true, pair_steps()[0], "");
        assert_eq!(p.notice, "Pair ok.");
    }

    #[test]
    fn no_cycle_is_launched_while_something_the_reader_asked_for_is_in_the_air() {
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        assert_eq!(p.next_job(), Some(Job::Scan(SCAN_SECONDS)), "until the tap");

        p.tap_available(0).expect("a row");
        // Nothing out at all, and still no cycle: `next_job` is what the runner
        // asks on every pass, and a page that answered "another scan" here
        // would have one in the air within the second.
        assert_eq!(p.next_job(), None);
        assert!(!p.scanning());
    }

    #[test]
    fn the_row_the_reader_tapped_says_what_is_being_done_to_it() {
        // Not the footer's spinner: the footer has stopped saying "Scanning..."
        // because the loop has yielded, and what is happening is happening to
        // one device.
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        assert_eq!(p.working(), None);
        p.tap_available(0).expect("a row");
        assert_eq!(p.working(), Some(("A0:8C:FD:32:19:07", "Pairing...")));

        // The word holds through the trust, because a reader who tapped a row
        // asked for one thing and trusting is a step inside it.
        p.began(Job::Pair("A0:8C:FD:32:19:07".to_string()));
        p.finished(true, pair_steps()[0], "");
        assert_eq!(p.working(), Some(("A0:8C:FD:32:19:07", "Pairing...")));
        let next = p.next_job().expect("the trust");
        p.began(next);
        p.finished(true, pair_steps()[1], "");
        assert_eq!(p.working(), Some(("A0:8C:FD:32:19:07", "Pairing...")));

        // And it goes when the last step of the chain has answered.
        let next = p.next_job().expect("the connect");
        p.began(next);
        p.finished(true, pair_steps()[2], "");
        assert_eq!(p.working(), None);

        // The spinner beside that word turns on every answer and not once a
        // cycle, because no cycle runs during a pairing and a frozen spinner
        // reads as a page that has stopped.
        let mut q = watching();
        run(&mut q, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        // The first step comes from the tap, and every one after it from the
        // answer before, which is how the runner gets them too.
        let mut job = q.tap_available(0).expect("a row");
        let mut frames = Vec::new();
        for step in pair_steps() {
            run(&mut q, job, true, step, "");
            frames.push(q.spinner());
            job = q.next_job().expect("the next step, and then the paired listing");
        }
        assert_eq!(frames, vec![0, 1, 0], "three steps, three frames, two values");
    }

    #[test]
    fn a_refused_pairing_stops_the_chain_and_names_the_device_it_was_about() {
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        let job = p.tap_available(0).expect("a row that is there");
        p.began(job);
        p.finished(false, "", PAIR_REFUSED);
        // ONE SENTENCE, WITH THE ROW'S OWN NAME IN IT and bluetoothctl's reason
        // whole. The helper writes "pair failed: <reason>" because it was
        // handed an address; the row says "Anker SoundCore", and a page that
        // made the reader match a refusal to a row by themselves is the page
        // the bench had.
        assert_eq!(
            p.notice,
            "Anker SoundCore did not pair: Failed to pair: \
             org.bluez.Error.AuthenticationCanceled."
        );
        // AND NOTHING FOLLOWS IT. Trusting and connecting a device that would
        // not pair is three refusals for one tap - and since round 15c-2 there
        // is nothing left behind either: `libra2-bt pair` undoes its own half.
        assert_eq!(p.working(), None);
        assert_eq!(
            p.next_job(),
            Some(Job::Scan(SCAN_SECONDS)),
            "the scan loop carries on, and the chain does not"
        );
    }

    #[test]
    fn a_pair_that_timed_out_says_so_in_one_plain_sentence() {
        // The bench's own failure, and the fixture is the helper's stderr for
        // it: thirty seconds went by, bluetoothd never bonded, and
        // bluetoothctl said nothing about why beyond "Attempting to pair".
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        let job = p.tap_available(0).expect("a row");
        p.began(job);
        p.finished(false, "", PAIR_TIMEOUT);
        assert_eq!(
            p.notice,
            "Anker SoundCore did not pair: the pairing did not finish within 30 \
             seconds, and bluetoothctl said nothing about why."
        );
        // The round 7e word list over it: it is a sentence a reader can act on
        // and it has no engineering in it.
        for word in ["D-Bus", "org.bluez", "exit", "SIGTERM", "profile"] {
            assert!(!p.notice.contains(word), "{word} is engineering: {}", p.notice);
        }
        assert!(!p.notice.contains('\u{2014}'), "no em-dashes on the glass");
    }

    #[test]
    fn a_refusal_on_an_unnamed_row_uses_its_visible_label() {
        // Diagnostics identify the same friendly label as the row.
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        let last = p.available().len() - 1;
        assert_eq!(p.available()[last].name, "", "an address and no name");
        let job = p.tap_available(last).expect("a row");
        p.began(job);
        p.finished(false, "", PAIR_REFUSED);
        assert!(p.notice.starts_with("Unnamed Bluetooth device did not pair: "), "{}", p.notice);
    }

    #[test]
    fn the_sheet_asks_which_of_the_two_things_a_paired_row_means() {
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        run(&mut p, Job::Paired, true, PAIRED, "");
        assert!(p.tap_paired(1), "the second paired row");
        assert_eq!(p.sheet_label(), "Jus's iPhone");
        assert_eq!(
            p.sheet_connect(),
            Some(Job::Connect("5C:F3:70:1A:2B:44".to_string()))
        );
        assert_eq!(p.sheet, None, "the sheet goes when it has been answered");

        assert!(p.tap_paired(0));
        assert_eq!(
            p.sheet_forget(),
            Some(Job::Forget("A0:8C:FD:32:19:07".to_string()))
        );
        // And a tap outside it simply closes it.
        assert!(p.tap_paired(0));
        p.close_sheet();
        assert_eq!(p.sheet, None);
    }

    #[test]
    fn the_sheets_two_answers_each_put_their_own_word_on_the_row() {
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        run(&mut p, Job::Paired, true, PAIRED, "");

        assert!(p.tap_paired(1));
        assert_eq!(p.working(), None, "opening the sheet does nothing yet");
        p.sheet_connect().expect("a device to connect to");
        assert_eq!(p.working(), Some(("5C:F3:70:1A:2B:44", "Connecting...")));
        assert!(!p.scanning(), "and the loop yields to it, as it does to a pairing");
        run(&mut p, Job::Connect("5C:F3:70:1A:2B:44".to_string()), true, "connect ok\n", "");
        assert_eq!(p.working(), None);

        assert!(p.tap_paired(0));
        p.sheet_forget().expect("a device to forget");
        assert_eq!(p.working(), Some(("A0:8C:FD:32:19:07", "Forgetting...")));
        assert!(!p.scanning());
    }

    #[test]
    fn a_stray_pairing_with_no_name_can_be_forgotten() {
        // THE BENCH'S OWN ROW: 7D:06:FC:9F:68:B5 turned up in the paired list
        // as paired and disconnected, and nobody had paired it. Whatever put it
        // there, it is the reader's to remove, and every step of removing it
        // has to work on a device that has never had a name: the row, the
        // sheet's heading and the address the helper is handed.
        let mut p = watching();
        run(&mut p, Job::Paired, true, STRAY, "");
        assert_eq!(p.paired().len(), 1);
        let row = p.paired()[0];
        assert_eq!(row.name, "");
        assert_eq!(row.label(), "Unnamed Bluetooth device");
        assert_eq!(row.state(), "Paired");

        assert!(p.tap_paired(0), "a row with no name still raises the sheet");
        assert_eq!(p.sheet_label(), "Unnamed Bluetooth device");
        let job = p.sheet_forget().expect("a device to forget");
        assert_eq!(job, Job::Forget("7D:06:FC:9F:68:B5".to_string()));
        assert_eq!(p.working(), Some(("7D:06:FC:9F:68:B5", "Forgetting...")));

        run(&mut p, job, true, "forget ok\n", "");
        assert_eq!(p.notice, "Forget ok.");
        assert_eq!(p.paired().len(), 0, "the keys are gone, so the band is empty");
        // And the row itself goes with the next cycle, because it is an unnamed
        // address that nothing in the room is answering for.
        let job = p.next_job().expect("the paired listing, first");
        run(&mut p, job, true, "", "");
        let job = p.next_job().expect("and then a cycle");
        run(&mut p, job, true, SCAN, "");
        assert!(
            !p.devices.iter().any(|d| d.addr == "7D:06:FC:9F:68:B5"),
            "a forgotten address that answers nothing is not a row"
        );
    }

    #[test]
    fn a_forget_takes_the_row_out_of_the_paired_band_at_once() {
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        run(&mut p, Job::Paired, true, PAIRED, "");
        assert!(p.tap_paired(0));
        let job = p.sheet_forget().expect("a device to forget");
        run(&mut p, job, true, "forget ok\n", "");
        assert_eq!(p.notice, "Forget ok.");
        // The keys are gone because the helper said so, and `merge` never
        // removes anything, so the page has to move the row itself rather than
        // wait for a listing that will no longer mention it.
        let paired: Vec<&str> = p.paired().iter().map(|d| d.label()).collect();
        assert_eq!(paired, vec!["Jus's iPhone"]);
        assert!(p.available().iter().any(|d| d.label() == "Anker SoundCore"));
        assert_eq!(p.next_job(), Some(Job::Paired), "and it asks again anyway");
    }

    #[test]
    fn the_scan_loop_runs_while_the_page_is_open_and_stops_when_it_is_left() {
        let mut p = watching();
        assert!(p.scanning());
        // Cycle after cycle, back to back, with nothing else asked for.
        for _ in 0..3 {
            let job = p.next_job().expect("another cycle");
            assert_eq!(job, Job::Scan(SCAN_SECONDS));
            run(&mut p, job, true, SCAN, "");
        }
        assert_eq!(p.cycles, 3);
        assert!(!p.scanning());
        assert_eq!(p.next_job(), None);
        p.rescan();
        assert!(p.scanning());
        assert_eq!(p.next_job(), Some(Job::Paired));
        run(&mut p, Job::Paired, true, PAIRED, "");
        assert_eq!(p.next_job(), Some(Job::Scan(SCAN_SECONDS)));

        // The reader walks off the page.
        p.left();
        assert!(!p.scanning());
        assert_eq!(p.next_job(), None, "nothing follows the reader out of the page");
        assert!(p.devices.is_empty(), "and the room is not remembered");

        // And a page open over a radio that is DOWN does not scan either:
        // there is nothing to scan with.
        let mut off = Page::new();
        off.opened();
        let job = off.next_job().expect("a visit asks what is true first");
        run(&mut off, job, true, STATUS_OFF, "");
        assert!(!off.scanning());
        assert_eq!(off.next_job(), None);
    }

    #[test]
    fn the_switch_going_off_under_the_reader_stops_the_loop() {
        let mut p = watching();
        assert_eq!(p.next_job(), Some(Job::Scan(SCAN_SECONDS)));
        run(&mut p, Job::Switch(false), true, "off\n", "");
        // A power always asks what the radio then IS, and the answer stops the
        // loop rather than the press doing it.
        assert_eq!(p.next_job(), Some(Job::Status));
        run(&mut p, Job::Status, true, STATUS_OFF, "");
        assert!(!p.scanning());
        assert_eq!(p.next_job(), None);
    }

    #[test]
    fn a_scan_that_is_refused_stops_the_loop_rather_than_forking_for_ever() {
        // A helper that refuses instantly would otherwise be re-run instantly,
        // once per pass of the event loop: a busy loop wearing the clothes of a
        // feature.
        let mut p = watching();
        let job = p.next_job().expect("a cycle");
        run(&mut p, job, false, "", "libra2-bt: no bluetoothctl on this system.\n");
        assert_eq!(p.notice, "No bluetoothctl on this system.");
        assert!(!p.scanning());
        assert_eq!(p.next_job(), None);

        // Turning the radio off and on again gives it another go, which is the
        // one thing that cleared it on the bench.
        run(&mut p, Job::Switch(true), true, "on\n", "");
        assert_eq!(p.next_job(), Some(Job::Status));
        run(&mut p, Job::Status, true, STATUS_ON, "");
        assert!(p.scanning());
    }

    #[test]
    fn the_paired_listing_is_read_once_a_visit_and_not_once_a_cycle() {
        let mut p = Page::new();
        p.opened();
        let job = p.next_job().expect("a visit asks what is true first");
        run(&mut p, job, true, STATUS_ON, "");
        // The status that opened the page asked for it.
        assert_eq!(p.next_job(), Some(Job::Paired));
        run(&mut p, Job::Paired, true, PAIRED, "");
        // And from there it is scan cycles and nothing else, however many
        // statuses go by.
        assert_eq!(p.next_job(), Some(Job::Scan(SCAN_SECONDS)));
        run(&mut p, Job::Status, true, STATUS_ON, "");
        assert_eq!(p.next_job(), Some(Job::Scan(SCAN_SECONDS)));
    }

    #[test]
    fn the_spinner_turns_once_an_answer_and_has_exactly_two_frames() {
        let mut p = watching();
        assert_eq!(p.spinner(), 0);
        let mut seen = Vec::new();
        for _ in 0..3 {
            let job = p.next_job().expect("a cycle");
            run(&mut p, job, true, SCAN, "");
            seen.push(p.spinner());
        }
        // One step per cycle, and only ever two values: every frame costs a
        // partial over the panel, and two of them read as movement.
        assert_eq!(seen, vec![1, 0, 1]);
    }

    #[test]
    fn the_background_scan_never_wipes_the_sentence_a_tap_left() {
        // The fault this guards: a refusal that vanished eight seconds after
        // the tap that earned it, because the next cycle cleared the line.
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        let job = p.tap_available(0).expect("a row");
        run(&mut p, job, false, "", PAIR_REFUSED);
        let said = p.notice.clone();
        assert!(!said.is_empty());
        for _ in 0..2 {
            let job = p.next_job().expect("a cycle");
            run(&mut p, job, true, SCAN_AGAIN, "");
            assert_eq!(p.notice, said, "the reason is still there to be read");
        }
        // What DOES replace it is the next thing the reader asks for.
        let job = p.tap_available(0).expect("a row");
        p.began(job);
        assert_eq!(p.notice, "");
    }

    #[test]
    fn a_tap_that_lands_mid_cycle_says_nothing_about_waiting_for_it() {
        // WHAT THIS TEST USED TO ASSERT WAS THE FAULT. Round 15c put
        // "Starting as soon as this scan finishes." on the page, because the
        // runner is one child at a time and a cycle is eight seconds long. On
        // the bench that sentence was the whole of what a tap did for eight
        // seconds, and then the pairing it started ran with a discovery session
        // toggling underneath it and timed out. The scan is cut short now, so
        // there is nothing to wait for and nothing to say about waiting: the
        // row carries the word, and the helper's sentence follows.
        let mut p = watching();
        run(&mut p, Job::Scan(SCAN_SECONDS), true, SCAN, "");
        p.began(Job::Scan(SCAN_SECONDS));
        let job = p.tap_available(0).expect("a row");
        assert_eq!(p.notice, "");
        assert_eq!(p.working(), Some(("A0:8C:FD:32:19:07", "Pairing...")));
        assert!(p.cut_scan());

        p.finished(false, "", "");
        p.began(job);
        assert_eq!(p.notice, "");
        p.finished(true, pair_steps()[0], "");
        assert_eq!(p.notice, "Pair ok.");
    }

    #[test]
    fn a_row_arriving_is_a_partial_and_never_a_flash() {
        // The refresh table is untouched by this round and this is the assertion
        // that says so: a device turning up while the reader is on the page is a
        // change INSIDE a page, which is an AUTO partial over the damage rect at
        // about 70 ms. A flash for every device that walked past would be the
        // regression the whole refresh line of work exists to avoid.
        let mut t = crate::refresh::Tracker::new();
        t.paint("settings", crate::refresh::Trigger::Damage);
        assert!(
            crate::refresh::for_reason(t.paint("bluetooth", crate::refresh::Trigger::Damage))
                .flashes(),
            "arriving at the page is a screen change and is owed its clean"
        );
        // And every cycle after that is not.
        for _ in 0..4 {
            let reason = t.paint("bluetooth", crate::refresh::Trigger::Damage);
            assert_eq!(reason, crate::refresh::Reason::InPage);
            let r = crate::refresh::for_reason(reason);
            assert!(!r.flashes());
            assert_eq!(r.region, crate::refresh::Region::Painted);
        }
    }

    #[test]
    fn there_is_no_helper_and_the_page_stops_asking() {
        // absent() is the no-helper case, and the loop has to stop with it:
        // a scan loop against a program that is not there is a fork per pass.
        let mut p = Page::new();
        p.opened();
        p.absent("/nonexistent/libra2-bt");
        assert!(!p.scanning());
        assert_eq!(p.next_job(), None);
        assert!(p.devices.is_empty());
    }

    // --- the plumbing, against a real stub -----------------------------------

    /// A stub helper on disk, so the spawn path is exercised rather than
    /// described: the argument vector, the two output streams and the exit
    /// status.
    struct Stub(std::path::PathBuf);

    impl Stub {
        fn new(name: &str, script: &str) -> Stub {
            let dir = std::env::temp_dir()
                .join(format!("libra2-launcher2-bt-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).expect("stub dir");
            let path = dir.join("libra2-bt");
            // Written and closed BEFORE the execute bit goes on, and never held
            // open across a spawn: a program cannot be executed while anything
            // holds it open for writing, and these tests run on threads of one
            // process where a fork copies every descriptor. libra2-launcher/src/wifi.rs's own
            // Stub carries the whole argument.
            {
                use std::io::Write;
                let mut f = std::fs::File::create(&path).expect("stub");
                f.write_all(script.as_bytes()).expect("stub body");
                f.flush().expect("stub flush");
            }
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755))
                .expect("stub mode");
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
    fn the_helper_is_run_with_the_verb_and_its_answer_is_read() {
        let stub = Stub::new(
            "status",
            "#!/bin/sh\nprintf 'ran %s\\n' \"$*\"\nprintf 'switch\\ton\\n'\n\
             printf 'daemon\\trunning\\n'\nprintf 'adapter\\t43:29:B1:55:19:C2\\n'\n\
             printf 'powered\\tyes\\n'\nexit 0\n",
        );
        let child = spawn(stub.path(), &Job::Status).expect("the stub runs");
        let (ok, stdout, stderr) = collect(child);
        assert!(ok, "{stderr}");
        assert!(stdout.starts_with("ran status\n"), "{stdout:?}");
        let s = parse_status(&stdout);
        assert_eq!(s.daemon, Daemon::Running);
    }

    #[test]
    fn power_on_is_two_words_and_a_refusal_comes_back_whole() {
        let stub = Stub::new(
            "power",
            "#!/bin/sh\nprintf 'libra2-bt: ran %s\\n' \"$*\" >&2\nexit 1\n",
        );
        let child = spawn(stub.path(), &Job::Switch(true)).expect("the stub runs");
        let (ok, _, stderr) = collect(child);
        assert!(!ok);
        assert_eq!(reason(&stderr), "Ran power on.");
    }

    #[test]
    fn a_device_with_no_helper_says_so_rather_than_failing_silently() {
        let missing = "/nonexistent/libra2-bt";
        assert!(spawn(missing, &Job::Status).is_err());
        let mut p = Page::new();
        p.absent(missing);
        assert!(!p.on());
        assert!(p.notice.contains(missing), "{}", p.notice);
    }

    // ------------------------------------------------ the volume, round 34a
    //
    // The helper's own two lines, transcribed from cmd_volume's printf calls
    // the way the status fixtures are transcribed: "volume<TAB>N" and
    // "pcm<TAB>PATH", in that order. The object path is a real one in shape -
    // adapter, device, transport type, PCM mode - with the same locally
    // administered controller address the status fixtures use, so it cannot be
    // mistaken for a measurement off a device.
    const VOLUME_OUT: &str =
        "volume\t42\npcm\t/org/bluealsa/hci0/dev_11_22_33_44_55_66/a2dpsrc/sink\n";

    /// A device with keys, a connection, and a name.
    fn connected_speaker(p: &mut Page, addr: &str) {
        p.opened();
        p.began(Job::Status);
        p.finished(true, STATUS_ON, "");
        p.began(Job::Paired);
        p.finished(true, &format!("{addr}\tWONDERBOOM 2\tconnected\n"), "");
    }

    #[test]
    fn the_level_is_the_first_line_and_the_object_path_is_not_the_pages_business() {
        assert_eq!(parse_volume(VOLUME_OUT), Some(42));
        assert_eq!(parse_volume("volume\t0\n"), Some(0));
        assert_eq!(parse_volume("volume\t100\n"), Some(100));
        // Nothing to read is not a level, and neither is a number that is not
        // a percentage: a helper printing 300 is one whose arithmetic this
        // page cannot trust to be about volume at all.
        assert_eq!(parse_volume(""), None);
        assert_eq!(parse_volume("pcm\t/org/bluealsa/hci0\n"), None);
        assert_eq!(parse_volume("volume\t101\n"), None);
        assert_eq!(parse_volume("volume\t-1\n"), None);
        assert_eq!(parse_volume("volume\tloud\n"), None);
    }

    #[test]
    fn a_tap_on_a_connected_speaker_asks_what_it_is_playing_at() {
        let addr = "11:22:33:44:55:66";
        let mut p = Page::new();
        connected_speaker(&mut p, addr);
        assert!(p.tap_paired(0));
        assert_eq!(
            p.next_job(),
            Some(Job::Volume(addr.to_string())),
            "the sheet asks for the level it is going to draw"
        );
        // Nothing to draw until the answer arrives, which is what keeps a
        // slider off a sheet that has no number for it yet.
        assert_eq!(p.sheet_volume(), None);
        p.began(Job::Volume(addr.to_string()));
        p.finished(true, VOLUME_OUT, "");
        assert_eq!(p.sheet_volume(), Some(42));
        // And it did not take the notice line: nobody pressed anything for it.
        assert_eq!(p.notice, "");
    }

    #[test]
    fn a_paired_device_that_is_not_connected_is_never_asked_for_a_volume() {
        // A speaker in a bag, a page turner, a keyboard: three things with no
        // stream, and running a helper to be told so would be a fork for an
        // answer the paired listing already gave.
        let addr = "11:22:33:44:55:66";
        let mut p = Page::new();
        p.opened();
        p.began(Job::Status);
        p.finished(true, STATUS_ON, "");
        p.began(Job::Paired);
        p.finished(true, &format!("{addr}\tA PAGE TURNER\tdisconnected\n"), "");
        assert!(p.tap_paired(0));
        assert_ne!(p.next_job(), Some(Job::Volume(addr.to_string())));
        assert_eq!(p.sheet_volume(), None, "and the sheet draws no volume row");
    }

    #[test]
    fn the_level_belongs_to_one_device_and_is_not_drawn_on_another() {
        // The sequence: a sheet opens on one speaker, the reader dismisses it
        // and opens another, and the first one's answer arrives afterwards. A
        // slider showing the first speaker's level on the second speaker's
        // sheet would move the wrong thing.
        let one = "11:22:33:44:55:66";
        let two = "22:33:44:55:66:77";
        let mut p = Page::new();
        p.opened();
        p.began(Job::Status);
        p.finished(true, STATUS_ON, "");
        p.began(Job::Paired);
        p.finished(
            true,
            &format!("{one}\tWONDERBOOM 2\tconnected\n{two}\tANOTHER SPEAKER\tconnected\n"),
            "",
        );
        assert!(p.tap_paired(0));
        let first = p.sheet.clone().expect("a sheet");
        p.began(Job::Volume(first.clone()));
        p.close_sheet();
        // The other one, by whichever index it landed at after the sort.
        let other = if p.paired()[0].addr == first { 1 } else { 0 };
        assert!(p.tap_paired(other));
        p.finished(true, VOLUME_OUT, "");
        assert_eq!(
            p.sheet_volume(),
            None,
            "the answer was about the sheet that has been dismissed"
        );
    }

    #[test]
    fn moving_the_slider_sets_the_level_at_once_and_the_sink_has_the_last_word() {
        let addr = "11:22:33:44:55:66";
        let mut p = Page::new();
        connected_speaker(&mut p, addr);
        assert!(p.tap_paired(0));
        let job = p.sheet_volume_set(90).expect("a sheet is open");
        assert_eq!(job, Job::SetVolume(addr.to_string(), 90));
        assert_eq!(
            p.sheet_volume(),
            Some(90),
            "the knob has already moved under the finger, so the number moves with it"
        );
        // The helper reads the sink back after the write, and THAT is what the
        // slider ends on: a sink that clamped 90 to its own nearest step is
        // drawn where it actually is.
        p.began(job);
        p.finished(true, "volume\t88\npcm\t/org/bluealsa/hci0/x/a2dpsrc/sink\n", "");
        assert_eq!(p.sheet_volume(), Some(88));
        assert_eq!(p.notice, "");
    }

    #[test]
    fn a_volume_the_sink_refuses_is_said_in_the_helpers_own_words() {
        let addr = "11:22:33:44:55:66";
        let mut p = Page::new();
        connected_speaker(&mut p, addr);
        assert!(p.tap_paired(0));
        let job = p.sheet_volume_set(60).expect("a sheet is open");
        p.began(job);
        p.finished(
            false,
            "",
            "libra2-bt: volume failed: bluealsa is not answering.\nno reply from org.bluealsa\n",
        );
        assert_eq!(
            p.notice,
            "WONDERBOOM 2 would not take a new volume: bluealsa is not answering."
        );
        assert_eq!(p.sheet_volume(), None, "and the row goes rather than lying");
    }

    #[test]
    fn a_reading_that_fails_takes_the_row_away_and_says_nothing_on_the_glass() {
        // The ordinary case behind this: the device connected as something
        // other than an audio sink. The sheet says so by having no slider on
        // it, and a sentence about a question the reader never asked would be
        // noise over the page.
        let addr = "11:22:33:44:55:66";
        let mut p = Page::new();
        connected_speaker(&mut p, addr);
        assert!(p.tap_paired(0));
        p.began(Job::Volume(addr.to_string()));
        p.finished(false, "", "libra2-bt: volume failed: 11:22:33:44:55:66 has no audio stream.\n");
        assert_eq!(p.sheet_volume(), None);
        assert_eq!(p.notice, "");
    }

    #[test]
    fn the_end_of_a_pairing_chain_gives_an_open_sheet_its_volume() {
        // The round's own sentence: after a successful pair of an audio sink,
        // connect the profile and show a volume. The paired listing is what
        // says a device has become connected, and it is the last step of the
        // chain and of every Connect.
        let addr = "11:22:33:44:55:66";
        let mut p = Page::new();
        p.opened();
        p.began(Job::Status);
        p.finished(true, STATUS_ON, "");
        p.began(Job::Paired);
        p.finished(true, &format!("{addr}\tWONDERBOOM 2\tdisconnected\n"), "");
        assert!(p.tap_paired(0));
        // Not asked for a disconnected device, which is where this began.
        assert_ne!(p.next_job(), Some(Job::Volume(addr.to_string())));

        let job = p.sheet_connect().expect("a sheet is open");
        assert_eq!(job, Job::Connect(addr.to_string()));
        // sheet_connect closes the sheet, and the reader opens it again to
        // reach the volume; what matters here is that the listing which says
        // "connected" is what asks.
        p.began(job);
        p.finished(true, "connect ok\n", "");
        p.sheet = Some(addr.to_string());
        let next = p.next_job();
        assert_eq!(next, Some(Job::Paired));
        p.began(next.unwrap());
        p.finished(true, &format!("{addr}\tWONDERBOOM 2\tconnected\n"), "");
        assert_eq!(p.next_job(), Some(Job::Volume(addr.to_string())));
    }

    #[test]
    fn leaving_the_page_forgets_the_level_with_everything_else() {
        let addr = "11:22:33:44:55:66";
        let mut p = Page::new();
        connected_speaker(&mut p, addr);
        assert!(p.tap_paired(0));
        p.began(Job::Volume(addr.to_string()));
        p.finished(true, VOLUME_OUT, "");
        assert_eq!(p.sheet_volume(), Some(42));
        p.left();
        assert_eq!(p.sheet_volume(), None);
        // And a fresh visit starts with nothing held: the room may be a
        // different room and the speaker may be a different speaker.
        p.opened();
        assert_eq!(p.sheet_volume(), None);
    }
}
