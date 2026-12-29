//! Storage and lifecycle paths supplied by the supervising session.
//!
//! Existing environment names remain a compatibility transport. Resolving a
//! path never creates or moves data. Supervised apps receive their own data
//! directory; manually launched games retain their historical local fallback.
use std::{io, path::{Path, PathBuf}};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppStorage {
    pub data: Option<PathBuf>,
    pub state: Option<PathBuf>,
}
impl AppStorage {
    /// Construct a supervised app directory without accepting path traversal.
    pub fn supervised_directory(apps: &Path, identity: &str) -> io::Result<PathBuf> {
        if !apps.is_absolute() || identity.is_empty() || identity.len() > 64 ||
            !identity.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "Invalid app storage identity or root"));
        }
        Ok(apps.join(identity))
    }
    pub fn from_env() -> Self {
        Self::from_values(std::env::var("LIBRA2_DATA_DIR").ok().as_deref(),
            std::env::var("LIBRA2_STATE_DIR").ok().as_deref())
    }
    fn from_values(data: Option<&str>, state: Option<&str>) -> Self {
        let path = |s: Option<&str>| s.filter(|s| !s.trim().is_empty()).map(PathBuf::from);
        Self { data: path(data), state: path(state) }
    }
    /// Retains the existing durable-first, state-second saved-game lookup.
    pub fn save_file(&self, name: &str) -> PathBuf {
        self.data.as_ref().or(self.state.as_ref())
            .map_or_else(|| PathBuf::from(name), |dir| dir.join(name))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LifecyclePaths {
    pub panel_release: Option<PathBuf>,
    pub next_open: Option<PathBuf>,
    pub ready: Option<PathBuf>,
    /// The sleep inhibitor an app holds while it must not be suspended.
    pub inhibit: Option<PathBuf>,
}
/// The inhibitor's name in the runtime directory, `POWER_INHIBIT_NAME` in
/// the Kobo layout.
pub const INHIBIT_NAME: &str = "libra2-nosuspend";
impl LifecyclePaths {
    pub fn from_env() -> Self {
        Self {
            panel_release: std::env::var_os("LIBRA2_PANEL_FILE").map(PathBuf::from),
            next_open: std::env::var_os("LIBRA2_OPEN_FILE").map(PathBuf::from),
            ready: std::env::var_os("LIBRA2_APP_READY_FILE").map(PathBuf::from),
            inhibit: std::env::var_os("LIBRA2_POWER_INHIBIT_FILE").map(PathBuf::from),
        }
    }
    /// The inhibitor file: the session's, or the runtime directory's.
    pub fn inhibit_file(&self, run: &Path) -> PathBuf {
        self.inhibit.clone().unwrap_or_else(|| run.join(INHIBIT_NAME))
    }
    pub fn panel_file(&self, state: &Path) -> PathBuf {
        self.panel_release.clone().unwrap_or_else(|| state.join("panel"))
    }
    pub fn open_file(&self, state: &Path) -> PathBuf {
        self.next_open.clone().unwrap_or_else(|| state.join("open"))
    }
    /// Announce readiness only after the app has installed its signal handlers.
    pub fn acknowledge_ready(&self, handlers_ready: bool) -> io::Result<()> {
        if let Some(path) = &self.ready {
            if !handlers_ready {
                return Err(io::Error::other("Lifecycle signal handlers are not ready"));
            }
            std::fs::write(path, b"ready\n")?;
        }
        Ok(())
    }
}

/// A sleep inhibitor: the file the power daemon honours while an app must
/// not be suspended, stamped with the holder's pid so it is scoped to that
/// process. A holder that dies leaves a file naming a pid that no longer
/// exists; the daemon ignores such a file, the next app takes it over, and
/// the supervisor that reaped the process removes it. Taking never removes
/// a live holder's file, and releasing never removes anyone else's.
#[derive(Debug)]
pub struct Inhibitor {
    path: PathBuf,
    ours: bool,
    transparent_idle: bool,
}

/// The word a holder writes after its pid when it lets the power daemon
/// suspend behind the screen while it holds sleep off: `"<pid> transparent-idle"`.
///
/// Such a holder runs its own sleep and owns the power key, exactly as any
/// other, and the daemon's idle timers and key stand down for it as for any
/// other. The one difference is transparent idle, the suspend behind whatever
/// is on the screen that stock Kobo does between page turns: the daemon does
/// not count this hold against it, and the idle work lock (`idlework::Work`)
/// decides instead, so the holder must take part in that lock. The pid stays
/// the first token, so everything that reads a holder's pid reads it as before.
pub const TRANSPARENT_IDLE_MARK: &str = "transparent-idle";

impl Inhibitor {
    pub fn at(path: PathBuf) -> Self { Inhibitor { path, ours: false, transparent_idle: false } }
    /// The session's inhibitor file, or the runtime directory's.
    pub fn from_env() -> Self {
        Self::at(LifecyclePaths::from_env().inhibit_file(&crate::storage::RuntimePaths::from_env().run))
    }
    /// The same hold, marked [`TRANSPARENT_IDLE_MARK`]: for a holder that
    /// takes part in the idle work lock and is happy for the device to sleep
    /// behind its screen whenever it is quiet. The reader in a book is one.
    pub fn allowing_transparent_idle(mut self) -> Self {
        self.transparent_idle = true;
        self
    }
    /// Whether this hold, once taken, allows a transparent idle.
    pub fn allows_transparent_idle(&self) -> bool { self.transparent_idle }
    /// Whether the hold at `path` says it allows a transparent idle. Only a
    /// file that names a pid can; the power daemon also wants that pid alive.
    pub fn marked_transparent(path: &Path) -> bool {
        let Ok(text) = std::fs::read_to_string(path) else { return false };
        let line = text.lines().next().unwrap_or("");
        let mut words = line.split_whitespace();
        words.next().is_some_and(|pid| pid.parse::<u32>().is_ok())
            && words.next() == Some(TRANSPARENT_IDLE_MARK)
            && words.next().is_none()
    }
    pub fn path(&self) -> &Path { &self.path }
    pub fn ours(&self) -> bool { self.ours }
    /// The pid the file names, if it names one.
    pub fn holder(path: &Path) -> Option<u32> {
        std::fs::read_to_string(path).ok()?.split_whitespace().next()?.parse().ok()
    }
    /// A file naming a pid that is not running. A file with no pid in it is
    /// somebody's by convention (the installer's, KOReader's wrapper's) and
    /// is never stale.
    pub fn is_stale(path: &Path) -> bool {
        Self::holder(path).is_some_and(|pid| !pid_alive(pid))
    }
    /// Take the hold. `Ok(true)` when this process now holds it, `Ok(false)`
    /// when somebody alive holds it, `Err` when the file could not be made.
    /// A stale file is taken over.
    pub fn take(&mut self) -> io::Result<bool> {
        if self.ours { return Ok(true); }
        if self.path.exists() {
            if !Self::is_stale(&self.path) { return Ok(false); }
            match std::fs::remove_file(&self.path) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        use std::io::Write;
        let mut f = match std::fs::OpenOptions::new().write(true).create_new(true).open(&self.path) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Ok(false),
            Err(e) => return Err(e),
        };
        let written = if self.transparent_idle {
            writeln!(f, "{} {}", std::process::id(), TRANSPARENT_IDLE_MARK)
        } else {
            writeln!(f, "{}", std::process::id())
        };
        if let Err(e) = written {
            let _ = std::fs::remove_file(&self.path);
            return Err(e);
        }
        self.ours = true;
        Ok(true)
    }
    /// Give it back if it is ours and still names this process.
    pub fn release(&mut self) -> io::Result<()> {
        if !self.ours { return Ok(()); }
        self.ours = false;
        if Self::holder(&self.path) != Some(std::process::id()) { return Ok(()); }
        match std::fs::remove_file(&self.path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
    /// For a supervisor that has reaped `pid`: remove the hold it left, if
    /// the file names that pid. True when a file was removed.
    pub fn release_if_held_by(path: &Path, pid: u32) -> io::Result<bool> {
        if Self::holder(path) != Some(pid) { return Ok(false); }
        match std::fs::remove_file(path) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e),
        }
    }
}
impl Drop for Inhibitor {
    fn drop(&mut self) { let _ = self.release(); }
}
#[cfg(target_os = "linux")]
fn pid_alive(pid: u32) -> bool { Path::new("/proc").join(pid.to_string()).exists() }
#[cfg(not(target_os = "linux"))]
fn pid_alive(pid: u32) -> bool { unsafe { libc_kill_probe(pid) } }
#[cfg(not(target_os = "linux"))]
unsafe fn libc_kill_probe(pid: u32) -> bool {
    extern "C" { fn kill(pid: i32, sig: i32) -> i32; }
    kill(pid as i32, 0) == 0
}

#[cfg(test)] mod tests {
    use super::*;
    /// A pid no kernel hands out: pid_max never exceeds 4194304.
    const DEAD: u32 = 4194305;
    fn scratch(name: &str) -> PathBuf {
        let dir=std::env::temp_dir().join(format!("inkhub-inhibit-{}-{}", name, std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("libra2-nosuspend")
    }
    #[test] fn a_hold_is_stamped_with_its_holder_and_given_back_by_it() {
        let path=scratch("own");
        let mut h=Inhibitor::at(path.clone());
        assert!(!h.ours());
        assert_eq!(h.take().unwrap(), true);
        assert!(h.ours());
        assert_eq!(Inhibitor::holder(&path), Some(std::process::id()));
        assert_eq!(h.take().unwrap(), true, "taking twice is one hold");
        h.release().unwrap();
        assert!(!path.exists());
        assert!(!h.ours());
        h.release().unwrap();
    }
    #[test] fn a_hold_that_allows_transparent_idle_says_so_after_its_pid() {
        let path=scratch("transparent");
        let mut h=Inhibitor::at(path.clone()).allowing_transparent_idle();
        assert!(h.allows_transparent_idle());
        assert_eq!(h.take().unwrap(), true);
        assert_eq!(std::fs::read_to_string(&path).unwrap(),
            format!("{} transparent-idle\n", std::process::id()));
        // The pid is still the first word, so every reader of the holder
        // reads it exactly as before.
        assert_eq!(Inhibitor::holder(&path), Some(std::process::id()));
        assert!(!Inhibitor::is_stale(&path));
        assert!(Inhibitor::marked_transparent(&path));
        h.release().unwrap();
        assert!(!path.exists(), "a marked hold is given back like any other");
        // An unmarked hold is not marked, and nor is the word with no pid.
        let mut plain=Inhibitor::at(path.clone());
        assert!(!plain.allows_transparent_idle());
        plain.take().unwrap();
        assert!(!Inhibitor::marked_transparent(&path));
        plain.release().unwrap();
        std::fs::write(&path, "transparent-idle\n").unwrap();
        assert!(!Inhibitor::marked_transparent(&path));
        std::fs::write(&path, format!("{} transparent-idle please\n", std::process::id())).unwrap();
        assert!(!Inhibitor::marked_transparent(&path));
        std::fs::remove_file(&path).unwrap();
        assert!(!Inhibitor::marked_transparent(&path), "no file is no mark");
    }
    #[test] fn a_marked_hold_left_by_a_dead_holder_is_stale_and_taken_over() {
        let path=scratch("transparent-stale");
        std::fs::write(&path, format!("{DEAD} transparent-idle\n")).unwrap();
        assert!(Inhibitor::is_stale(&path));
        assert_eq!(Inhibitor::release_if_held_by(&path, DEAD).unwrap(), true,
            "the supervisor that reaped it removes it, pid first as ever");
        std::fs::write(&path, format!("{DEAD} transparent-idle\n")).unwrap();
        let mut h=Inhibitor::at(path.clone());
        assert_eq!(h.take().unwrap(), true);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), format!("{}\n", std::process::id()),
            "and whoever takes it over writes its own kind of hold");
        drop(h);
    }
    #[test] fn a_live_holders_file_is_left_alone_and_never_removed() {
        let path=scratch("live");
        std::fs::write(&path, format!("{}
", std::process::id())).unwrap();
        let mut other=Inhibitor::at(path.clone());
        assert_eq!(other.take().unwrap(), false);
        assert!(!other.ours());
        drop(other);
        assert!(path.exists(), "dropping a hold that was never ours takes nothing away");
        std::fs::write(&path, "").unwrap();
        let mut blank=Inhibitor::at(path.clone());
        assert_eq!(blank.take().unwrap(), false, "a file with no pid is somebody's by convention");
        assert!(!Inhibitor::is_stale(&path));
        std::fs::remove_file(&path).unwrap();
    }
    #[test] fn a_dead_holders_file_is_stale_and_taken_over() {
        let path=scratch("stale");
        std::fs::write(&path, format!("{DEAD}
")).unwrap();
        assert!(Inhibitor::is_stale(&path));
        let mut h=Inhibitor::at(path.clone());
        assert_eq!(h.take().unwrap(), true);
        assert_eq!(Inhibitor::holder(&path), Some(std::process::id()));
        drop(h);
        assert!(!path.exists(), "Drop gives back what Drop's owner took");
    }
    #[test] fn a_supervisor_removes_only_the_hold_of_the_pid_it_reaped() {
        let path=scratch("reaped");
        std::fs::write(&path, format!("{DEAD}
")).unwrap();
        assert_eq!(Inhibitor::release_if_held_by(&path, DEAD - 1).unwrap(), false);
        assert!(path.exists());
        assert_eq!(Inhibitor::release_if_held_by(&path, DEAD).unwrap(), true);
        assert!(!path.exists());
        assert_eq!(Inhibitor::release_if_held_by(&path, DEAD).unwrap(), false, "nothing there is not an error");
    }
    #[test] fn releasing_after_a_takeover_by_another_process_removes_nothing() {
        let path=scratch("taken-over");
        let mut h=Inhibitor::at(path.clone());
        h.take().unwrap();
        std::fs::write(&path, format!("{DEAD}
")).unwrap();
        h.release().unwrap();
        assert!(path.exists(), "the file names another holder now");
        std::fs::remove_file(&path).unwrap();
    }
    #[test] fn supervised_app_paths_cannot_escape_their_root() {
        let root=Path::new("/home/root/inkhub-dev/data/apps");
        assert_eq!(AppStorage::supervised_directory(root, "libra2-chess").unwrap(), root.join("libra2-chess"));
        for id in ["", "../notes", "/notes", "a/b", ".", "..", "a\\b", "Chess"] {
            assert!(AppStorage::supervised_directory(root,id).is_err());
        }
        assert!(AppStorage::supervised_directory(Path::new("relative"),"chess").is_err());
        assert!(AppStorage::supervised_directory(root,&"a".repeat(65)).is_err());
    }
    #[test] fn durable_game_storage_wins_without_moving_existing_files() {
        let paths = AppStorage::from_values(Some("/card/chess"), Some("/cache/chess"));
        assert_eq!(paths.save_file("chess.save"), Path::new("/card/chess/chess.save"));
        let paths = AppStorage::from_values(Some("/home/root/inkhub-dev/data/apps/libra2-chess"), None);
        assert_eq!(paths.save_file("chess.save"), Path::new("/home/root/inkhub-dev/data/apps/libra2-chess/chess.save"));
    }
    #[test] fn blank_overrides_use_state_then_manual_launch_directory() {
        assert_eq!(AppStorage::from_values(Some("  "), Some("/state")).save_file("game"), Path::new("/state/game"));
        assert_eq!(AppStorage::from_values(None, Some("")).save_file("game"), Path::new("game"));
    }
    #[test] fn meaningful_path_whitespace_is_not_rewritten() {
        assert_eq!(AppStorage::from_values(Some("/my games "), None).save_file("game"), Path::new("/my games /game"));
    }
    #[test] fn lifecycle_overrides_and_unsupervised_defaults_stay_distinct() {
        let state=Path::new("/state");
        assert_eq!(LifecyclePaths::default().panel_file(state), state.join("panel"));
        assert_eq!(LifecyclePaths::default().open_file(state), state.join("open"));
        let paths=LifecyclePaths { panel_release:Some("/run/owner/panel".into()), next_open:Some("/run/owner/open".into()), ..Default::default() };
        assert_eq!(paths.panel_file(state), Path::new("/run/owner/panel"));
        assert_eq!(paths.open_file(state), Path::new("/run/owner/open"));
        assert!(paths.acknowledge_ready(false).is_ok());
    }
    #[test] fn the_inhibitor_lives_in_the_runtime_directory_unless_the_session_says() {
        assert_eq!(LifecyclePaths::default().inhibit_file(Path::new("/run")), Path::new("/run/libra2-nosuspend"));
        assert_eq!(LifecyclePaths::default().inhibit_file(Path::new("/var/run")), Path::new("/var/run/libra2-nosuspend"));
        let paths=LifecyclePaths { inhibit:Some("/home/root/inkhub-dev/run/nosuspend".into()), ..Default::default() };
        assert_eq!(paths.inhibit_file(Path::new("/run")), Path::new("/home/root/inkhub-dev/run/nosuspend"));
    }
    #[test] fn failed_handlers_never_announce_readiness() {
        let paths=LifecyclePaths { ready:Some("/unused/ready".into()), ..Default::default() };
        assert!(paths.acknowledge_ready(false).is_err());
    }
    #[test] fn ready_acknowledgement_has_the_existing_wire_format() {
        let dir=std::env::temp_dir().join(format!("inkhub-session-ready-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path=dir.join("ready");
        let paths=LifecyclePaths { ready:Some(path.clone()), ..Default::default() };
        paths.acknowledge_ready(true).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"ready\n");
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_dir(&dir).unwrap();
        assert!(paths.acknowledge_ready(true).is_err());
    }
}
