//! The Marker's charge, shown for five seconds at the edge it snaps onto.
//!
//! 23 September 2026. Under InkHub the Paper Pure already charges the pen:
//! stock's marker-manager keeps running and switches the ctn730 wireless
//! charger on when the pen is attached (measured: CHARGING_STARTED, 80%). What
//! was missing is the sign stock gives, briefly, where the pen attaches, so
//! owners booted stock to see their pen charge. The attach is the hall
//! sensor's SW_PEN_INSERTED; the level and state are the charger's own
//! power supply, nfc-marker-battery, which fills in a moment after the attach.
use std::{fs::File, io::Read, os::fd::{AsRawFd, RawFd}, path::Path, time::{Duration, Instant}};

const HALL: &str = "/dev/input/by-path/platform-gpio-hall-sensors-event";
const SUPPLY: &str = "/sys/class/power_supply/nfc-marker-battery";
/// The digitiser's view of the pen's battery, reported while the pen is on
/// the glass: the other way the level is learnt.
const DIGITISER: &str = "/sys/class/power_supply/elants-marker-battery";
const EV_SW: u16 = 5;
const SW_PEN_INSERTED: u16 = 15;
/// How long the notice stays up, as asked for.
pub const SHOW: Duration = Duration::from_secs(5);
/// How long the charger has to report the pen after the attach.
const WAIT: Duration = Duration::from_secs(4);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading { pub level: i32, pub charging: bool }

/// What the charger says, or None while it reports no pen.
pub fn read(root: &Path) -> Option<Reading> {
    let get = |name: &str| std::fs::read_to_string(root.join(SUPPLY.trim_start_matches('/')).join(name))
        .map(|s| s.trim().to_owned()).unwrap_or_default();
    if get("present") != "1" { return None; }
    let level = get("capacity").parse::<i32>().ok()?.clamp(0, 100);
    let status = get("status");
    // Present with 0% and no state yet is the charger before it has read
    // the pen (seen on the tablet: an empty gauge for the whole notice), not
    // an empty pen: a flat pen on the charger says Charging.
    if level == 0 && !matches!(status.as_str(), "Charging" | "Full") { return None; }
    Some(Reading { level, charging: status == "Charging" })
}

/// The digitiser's reading of the pen's level, when it has one.
pub fn read_digitiser(root: &Path) -> Option<i32> {
    let get = |name: &str| std::fs::read_to_string(root.join(DIGITISER.trim_start_matches('/')).join(name))
        .map(|s| s.trim().to_owned()).unwrap_or_default();
    if get("present") != "1" { return None; }
    get("capacity").parse::<i32>().ok().filter(|l| (1..=100).contains(l))
}

/// What the notice should be doing: nothing, waiting for the charger to report
/// after an attach, or on the glass until a deadline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State { Idle, Waiting(Instant), Showing(Instant) }

/// One step of the notice, given the time, whether the pen went on (Some(true))
/// or came off (Some(false)) in this pass, and what the charger reports.
///
/// STOCK MAY NOT CHARGE AT ALL (seen 23 September 2026): marker-manager left
/// the charger off for a pen already at its limit, so nothing reported a
/// level. Then `known`, the last level anyone reported, goes up without the
/// bolt, which is the truth: attached, not charging. With nothing known,
/// nothing is shown.
pub fn step(state: State, now: Instant, switched: Option<bool>, reading: Option<Reading>, known: bool) -> State {
    match switched {
        Some(false) => return State::Idle,
        // AT ONCE when anything is known (seen on the tablet: waiting for the
        // charger first was a visible delay from snap to ring). The charger's
        // report, if it comes, updates the ring in place.
        Some(true) => return if reading.is_some() || known { State::Showing(now + SHOW) } else { State::Waiting(now + WAIT) },
        None => {}
    }
    match state {
        State::Waiting(_) if reading.is_some() => State::Showing(now + SHOW),
        State::Waiting(until) if now >= until && known => State::Showing(now + SHOW),
        State::Waiting(until) if now >= until => State::Idle,
        State::Showing(until) if now >= until => State::Idle,
        other => other,
    }
}

pub struct PenNotice { hall: Option<File>, pub state: State, last: Option<Reading>, known: Option<i32>, store: Option<std::path::PathBuf> }

impl PenNotice {
    /// `store` is where the last known level is kept across sessions.
    pub fn open(board_has_it: bool, store: Option<std::path::PathBuf>) -> Self {
        let hall = if board_has_it {
            std::fs::OpenOptions::new().read(true)
                .custom_flags_nonblock()
                .open(HALL).map_err(|e| eprintln!("remarkable-session: pen notice: cannot open {HALL}: {e}")).ok()
        } else { None };
        let known = if hall.is_some() {
            store.as_ref().and_then(|p| std::fs::read_to_string(p).ok())
                .and_then(|t| t.trim().parse::<i32>().ok()).filter(|l| (0..=100).contains(l))
        } else { None };
        PenNotice { hall, state: State::Idle, last: None, known, store }
    }
    pub fn fd(&self) -> Option<RawFd> { self.hall.as_ref().map(|f| f.as_raw_fd()) }

    fn remember(&mut self, level: i32) {
        if self.known == Some(level) { return; }
        self.known = Some(level);
        if let Some(path) = &self.store {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, format!("{level}\n")).and_then(|_| std::fs::rename(&tmp, path)).is_err() {
                eprintln!("remarkable-session: pen notice: cannot keep the level in {}", path.display());
            }
        }
    }

    /// The pen's last switch change in whatever the node has queued.
    fn switched(&mut self) -> Option<bool> {
        let hall = self.hall.as_mut()?;
        let mut last = None;
        let mut buf = [0u8; 24 * 16];
        while let Ok(n) = hall.read(&mut buf) {
            if n == 0 { break; }
            for ev in buf[..n].chunks_exact(24) {
                let kind = u16::from_ne_bytes([ev[16], ev[17]]);
                let code = u16::from_ne_bytes([ev[18], ev[19]]);
                let value = i32::from_ne_bytes([ev[20], ev[21], ev[22], ev[23]]);
                if kind == EV_SW && code == SW_PEN_INSERTED { last = Some(value != 0); }
            }
        }
        last
    }

    /// One pass. Returns what the notice shows now (None when hidden) and the
    /// longest the loop may wait before calling again.
    pub fn poll(&mut self, now: Instant) -> (Option<Reading>, Option<Duration>) {
        if self.hall.is_none() { return (None, None); }
        let switched = self.switched();
        let busy = !matches!(self.state, State::Idle) || switched == Some(true);
        let reading = if busy { read(Path::new("/")) } else { None };
        // Learn the level from either source whenever one reports it.
        let learnt = reading.map(|r| r.level).or_else(|| read_digitiser(Path::new("/")));
        if let Some(level) = learnt { self.remember(level); }
        let next = step(self.state, now, switched, reading, self.known.is_some());
        if reading.is_some() { self.last = reading; }
        if matches!(next, State::Showing(_)) && self.last.is_none() {
            self.last = self.known.map(|level| Reading { level, charging: false });
        }
        if matches!(next, State::Idle) { self.last = None; }
        if next != self.state {
            match next {
                State::Waiting(until) | State::Showing(until) => {
                    // Awake until the notice is off the glass again, and a
                    // second on top for the repaint that takes it off.
                    let ms = until.saturating_duration_since(now).as_millis() as u64 + 1500;
                    inkhub_platform_linux::wakelock::awake_for("pen-notice", ms);
                    println!("remarkable-session: pen notice: {:?} ({:?})", next, reading);
                }
                State::Idle => println!("remarkable-session: pen notice: off"),
            }
        }
        self.state = next;
        match self.state {
            State::Idle => (None, None),
            State::Waiting(until) => (None, Some(until.saturating_duration_since(now).min(Duration::from_millis(250)))),
            // The last thing the charger said stays on the notice even if
            // stock switches the charger off inside the five seconds.
            // Read again every half second while up, so a level that
            // arrives late still reaches the glass.
            State::Showing(until) => (self.last, Some(until.saturating_duration_since(now).min(Duration::from_millis(500)))),
        }
    }
}

trait NonBlock { fn custom_flags_nonblock(&mut self) -> &mut Self; }
impl NonBlock for std::fs::OpenOptions {
    fn custom_flags_nonblock(&mut self) -> &mut Self {
        use std::os::unix::fs::OpenOptionsExt;
        self.custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const R: Reading = Reading { level: 80, charging: true };

    #[test]
    fn an_attach_waits_for_the_charger_then_shows_for_five_seconds() {
        let t = Instant::now();
        let s = step(State::Idle, t, Some(true), None, false);
        assert_eq!(s, State::Waiting(t + WAIT), "the charger has not reported yet");
        let t1 = t + Duration::from_millis(900);
        let s = step(s, t1, None, Some(R), true);
        assert_eq!(s, State::Showing(t1 + SHOW), "it reported, so the notice goes up");
        assert_eq!(step(s, t1 + SHOW - Duration::from_millis(1), None, Some(R), true), s, "still up");
        assert_eq!(step(s, t1 + SHOW, None, Some(R), true), State::Idle, "and off after five seconds");
    }

    #[test]
    fn a_charger_that_never_reports_shows_nothing_and_a_removal_hides_at_once() {
        let t = Instant::now();
        let s = step(State::Idle, t, Some(true), None, false);
        assert_eq!(step(s, t + WAIT, None, None, false), State::Idle, "no report within the wait");
        let s = step(State::Idle, t, Some(true), Some(R), true);
        assert_eq!(step(s, t + Duration::from_secs(1), Some(false), Some(R), true), State::Idle, "pen off");
        // The charger coming and going on its own, with no attach, shows nothing.
        assert_eq!(step(State::Idle, t, None, Some(R), true), State::Idle);
    }

    #[test]
    fn a_pen_stock_will_not_charge_shows_its_last_known_level() {
        let t = Instant::now();
        assert_eq!(step(State::Idle, t, Some(true), None, true), State::Showing(t + SHOW),
            "a level is known, so the ring goes up at the snap, without the bolt");
        let s = step(State::Idle, t, Some(true), None, false);
        assert_eq!(s, State::Waiting(t + WAIT), "nothing known: wait for the charger");
        assert_eq!(step(s, t + WAIT, None, None, true), State::Showing(t + WAIT + SHOW),
            "a level learnt meanwhile (the digitiser) is shown at the end of the wait");
    }

    #[test]
    fn the_charger_supply_reads_level_and_state() {
        let root = std::env::temp_dir().join(format!("inkhub-pen-{}", std::process::id()));
        let d = root.join(SUPPLY.trim_start_matches('/'));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("present"), "0\n").unwrap();
        assert_eq!(read(&root), None, "no pen reported");
        std::fs::write(d.join("present"), "1\n").unwrap();
        std::fs::write(d.join("capacity"), "0\n").unwrap();
        std::fs::write(d.join("status"), "Unknown\n").unwrap();
        assert_eq!(read(&root), None, "present with 0% and no state is not read yet");
        std::fs::write(d.join("capacity"), "80\n").unwrap();
        std::fs::write(d.join("status"), "Charging\n").unwrap();
        assert_eq!(read(&root), Some(Reading { level: 80, charging: true }));
        std::fs::write(d.join("status"), "Full\n").unwrap();
        assert_eq!(read(&root), Some(Reading { level: 80, charging: false }));
        std::fs::remove_dir_all(&root).unwrap();
    }
}
