//! Optional card-resident rclone. The launcher owns scheduling and the page;
//! no daemon, mount or network work exists while the switch is off.
use std::{fs, path::{Component, Path, PathBuf}, process::{Child, Command, Stdio}, time::{Duration, Instant}};
use crate::MainWindow;

pub const BINARY: &str = "/apps-user/cloud/rclone";
pub const IMPORT: &str = "/mnt/onboard/rclone.conf";
pub const STATE: &str = "/var/lib/libra2/cloud";
pub fn online() -> bool { fs::read_to_string("/sys/class/net/wlan0/carrier").is_ok_and(|v| v.trim() == "1") }
const HOUR: Duration = Duration::from_secs(3600);

/// Where this board keeps the Cloud folder's six locations.
///
/// Round 33 wrote the Kobo's into this file as three constants, which was
/// right while one board had a cloud folder. A port with a private tree
/// owns none of those paths: `/apps-user` is the Kobo's optional card
/// image, `/mnt/onboard` is the Kobo's card and `/var/lib/libra2` is the
/// Kobo's system partition, and a reMarkable that wrote to any of them
/// would be writing outside InkHub's own tree.
///
/// So the six are a fact of the board, taken from
/// [`inkhub_platform::storage::port_root`] exactly as LocalSend's own
/// `Paths` are (libra2-localsend/src/platform.rs). On a port:
///
/// * `bin/rclone`, staged by the payload beside every other binary, so
///   the binary's presence is what makes the row appear and there is no
///   second image to mount;
/// * the account file is handed in INSIDE `books/` as `rclone.conf`,
///   because that is the one writable directory a reader reaches over
///   Connect to computer: both transports serve Books and Notes and
///   nothing else (mainline/rootfs/usr/sbin/libra2-share-wifi:139-159,
///   tools/remarkable-share.sh:8), so a file asked for at the tree's
///   root could only be put there over ssh. The working copy is moved
///   into `preferences/` with the rest of what a reader has set;
/// * `data/cloud` holds `settings.conf` and the `owned-<account>`
///   markers, beside every other app's durable data.
///
/// The Kobo's are unchanged, to the letter, and the constants above are
/// still the values it uses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Paths {
    /// The rclone this board runs.
    pub binary: PathBuf,
    /// Where a reader drops the configuration they exported on a computer.
    pub import: PathBuf,
    /// InkHub's own working copy of it, which rclone rewrites when an
    /// OAuth token refreshes. Never the reader's file.
    pub account: PathBuf,
    /// `settings.conf` and the ownership markers.
    pub state: PathBuf,
    /// The library the `Cloud-<account>` folders are claimed under.
    pub books: PathBuf,
    /// The exported notes Upload sends, and nothing else.
    pub notes: PathBuf,
    /// What Import says when there is no file there, naming the place
    /// this board actually has. A reader told to look at the top of a
    /// card on a tablet with no card would be told to do nothing.
    pub import_missing: &'static str,
    /// And what it says when the accounts did arrive: the same place,
    /// named again, because this is the sentence that tells a reader
    /// where the file they can now delete is lying.
    pub import_done: &'static str,
    /// The page's own setup line, which names the same place a third
    /// time. `CloudScreen` has no board of its own, so the one line in
    /// it that is not true everywhere is handed in from here.
    pub import_hint: &'static str,
    /// And what the page says when rclone is not there at all. The Kobo
    /// mounts it as an optional card image from Add apps; a port stages
    /// it in the payload, where the answer is a reinstall and not a
    /// download.
    pub not_installed: &'static str,
    /// What the Account row says when there is no account to switch to.
    ///
    /// IT USED TO SAY NOTHING. The row cycles through the remotes in the
    /// imported rclone.conf, and with none imported the press did
    /// nothing and printed nothing, while Sync now, Import accounts and
    /// Upload exported notes all answered. A row that takes a press and
    /// is silent reads as a dead row, which on this page it is not.
    /// It names the place the file goes, like the three notices above
    /// it, because that place is a fact about the board.
    pub no_account: &'static str,
    pub could_not_start: &'static str,
}
impl Paths {
    /// The board's own, from its storage policy.
    pub fn current() -> Self {
        Self::for_board(libra2_ui::platform::storage::port_root().as_deref())
    }
    /// `None` is the Kobo, which owns its card; `Some(root)` is a port's
    /// private tree.
    pub fn for_board(root: Option<&Path>) -> Self {
        match root {
            Some(root) => Self {
                binary: root.join("bin/rclone"),
                import: root.join("books/rclone.conf"),
                account: root.join("preferences/rclone.conf"),
                state: root.join("data/cloud"),
                books: root.join("books"),
                notes: root.join("notes"),
                import_missing: "Place rclone.conf in the Books folder, then try again.",
                import_done: "Accounts imported. You can remove rclone.conf from the Books folder now.",
                import_hint: "Copy rclone.conf into the Books folder, then Import accounts.",
                not_installed: "Cloud folder is not in this InkHub build.",
                no_account: "Place rclone.conf in the Books folder and Import accounts first.",
                could_not_start: "Could not start Cloud folder. Install InkHub again.",
            },
            None => Self {
                binary: BINARY.into(),
                import: IMPORT.into(),
                account: Path::new(STATE).join("rclone.conf"),
                state: STATE.into(),
                books: "/mnt/onboard/books".into(),
                notes: libra2_ui::annotexport::DIR.into(),
                import_missing: "Place rclone.conf at the top of the card, then try again.",
                import_done: "Accounts imported. You can remove rclone.conf from the card now.",
                import_hint: "Copy rclone.conf to the top of the card, then Import accounts.",
                not_installed: "Install Cloud folder from Add apps first.",
                no_account: "Copy rclone.conf to the top of the card and Import accounts first.",
                could_not_start: "Could not start Cloud folder. Reinstall it from Add apps.",
            },
        }
    }
    /// Is rclone staged on this board? The row and the Settings entry
    /// are drawn from this and from nothing else, exactly as LocalSend's
    /// are drawn from its binary being a file.
    pub fn installed(&self) -> bool { self.binary.is_file() }
}

/// Is the Cloud folder installed on this board at all?
pub fn installed() -> bool { Paths::current().installed() }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config { pub remote: String, pub folder: String, pub enabled: bool }
impl Config {
    pub fn parse(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=') {
                match key { "remote" => c.remote = value.into(), "folder" => c.folder = value.into(), "enabled" => c.enabled = value == "yes", _ => {} }
            }
        }
        c
    }
    pub fn encode(&self) -> String { format!("remote={}\nfolder={}\nenabled={}\n", self.remote, self.folder, if self.enabled { "yes" } else { "no" }) }
    pub fn validate(&self) -> Result<(), String> {
        if !valid_remote(&self.remote) { return Err("Choose an account first.".into()); }
        if self.folder.chars().any(char::is_control) || self.folder.contains('\\') || self.folder.contains(':') || self.folder.starts_with('/') || Path::new(&self.folder).components().any(|c| !matches!(c, Component::Normal(_))) && !self.folder.is_empty() {
            return Err("Use a folder relative to your account, without .. or a leading slash.".into());
        }
        Ok(())
    }
}
fn valid_remote(s: &str) -> bool { !s.is_empty() && s.trim() == s && s.len() <= 64 && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' ')) }

/// Read only names and backend types; tokens are never published or logged.
pub fn accounts(text: &str) -> Vec<(String, String)> {
    let mut result = Vec::new();
    let mut current = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            current = Some(line[1..line.len()-1].to_string());
        } else if let Some((key, value)) = line.split_once('=') {
            if key.trim() == "type" {
                if let Some(name) = current.take().filter(|s| valid_remote(s)) {
                    let kind = match value.trim() { "dropbox" => "Dropbox", "drive" => "Google Drive", "onedrive" => "OneDrive", "webdav" => "WebDAV / Nextcloud", "s3" => "S3", "local" => "Local folder", _ => "Cloud storage" };
                    result.push((name, kind.into()));
                }
            }
        }
    }
    result.sort(); result.dedup_by(|a,b| a.0 == b.0); result
}

fn atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension("new");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&temp)?;
    f.write_all(bytes)?; f.sync_all()?; fs::rename(temp, path)
}

/// Claim a new dedicated directory; never adopt an existing user directory.
fn destination(books: &Path, state: &Path, remote: &str) -> Result<PathBuf, String> {
    if !valid_remote(remote) { return Err("Choose an account first.".into()); }
    fs::create_dir_all(books).map_err(|_| "The books folder is unavailable.")?;
    if fs::symlink_metadata(books).map_err(|_| "The books folder is unavailable.")?.file_type().is_symlink() {
        return Err("The books folder must not be a symbolic link.".into());
    }
    let books = books.canonicalize().map_err(|_| "The books folder is unavailable.")?;
    let target = books.join(format!("Cloud-{remote}"));
    let marker = state.join(format!("owned-{remote}"));
    if target.exists() || fs::symlink_metadata(&target).is_ok() {
        let actual = target.canonicalize().map_err(|_| "The cloud folder is unavailable.")?;
        if actual != target || !actual.is_dir() || fs::read_to_string(&marker).ok().as_deref() != target.to_str() {
            return Err("That library folder already exists. Rename it before setting up this account.".into());
        }
    } else {
        fs::create_dir(&target).map_err(|_| "Could not create the cloud books folder.")?;
        atomic(&marker, target.to_string_lossy().as_bytes()).map_err(|_| "Could not record the cloud folder.")?;
    }
    Ok(target)
}

#[derive(Default)]
pub struct Schedule { online: bool, last: Option<Instant> }
impl Schedule {
    pub fn due(&mut self, now: Instant, enabled: bool, online: bool, busy: bool) -> bool {
        let connected = online && !self.online;
        self.online = online;
        enabled && online && !busy && (connected || self.last.map_or(true, |last| now.duration_since(last) >= HOUR))
    }
    pub fn started(&mut self, now: Instant) { self.last = Some(now); }
}

pub struct Cloud {
    pub config: Config,
    pub accounts: Vec<(String,String)>,
    pub notice: String,
    pub child: Option<Child>,
    pub editing: bool,
    /// This board's six locations, read once when the page is built.
    pub paths: Paths,
    upload: bool,
    dirty: bool,
    schedule: Schedule,
    next_probe: Instant,
}
impl Cloud {
    /// The board's own paths.
    pub fn new() -> Self { Self::new_in(Paths::current()) }
    /// The same, with the locations named: the session on a port passes
    /// its tree, and the tests pass a scratch directory.
    pub fn new_in(paths: Paths) -> Self {
        let mut c = Self { config: Config::default(), accounts: Vec::new(), notice: String::new(), child: None, editing: false, paths, upload: false, dirty: false, schedule: Schedule::default(), next_probe: Instant::now() };
        c.reload(); c
    }
    pub fn installed(&self) -> bool { self.paths.installed() }
    pub fn reload(&mut self) {
        self.config = Config::parse(&fs::read_to_string(self.paths.state.join("settings.conf")).unwrap_or_default());
        self.accounts = accounts(&fs::read_to_string(&self.paths.account).unwrap_or_default());
        if !self.accounts.iter().any(|a| a.0 == self.config.remote) { self.config.enabled = false; }
    }
    pub fn save(&mut self) -> bool {
        if atomic(&self.paths.state.join("settings.conf"), self.config.encode().as_bytes()).is_err() {
            self.config.enabled = false;
            self.notice = "Could not save cloud settings. Automatic sync is off.".into();
            return false;
        }
        true
    }
    /// Step the Account row to the next imported remote, or say why not.
    ///
    /// ONE COPY FOR BOTH BOARDS. This was written out twice, in the Kobo's
    /// own callback and in the reMarkable session's, and both copies did
    /// nothing at all when no account had been imported: the row took the
    /// press and printed nothing, while Sync now, Import accounts and
    /// Upload exported notes all answered. Nothing to switch to is an
    /// answer, and it names the place the file goes, which is the board's
    /// fact and so is [`Paths::no_account`].
    pub fn next_account(&mut self) {
        if self.accounts.is_empty() {
            self.notice = self.paths.no_account.into();
            return;
        }
        let i = self.accounts.iter().position(|a| a.0 == self.config.remote).unwrap_or(0);
        self.config.remote = self.accounts[(i + 1) % self.accounts.len()].0.clone();
        // A changed account is a changed destination, so automatic sync
        // goes off and the folder is cleared.
        self.config.enabled = false;
        self.config.folder.clear();
        self.save();
    }
    pub fn import(&mut self) {
        if self.child.is_some() { return; }
        let result = (|| {
            let meta = fs::symlink_metadata(&self.paths.import).map_err(|_| self.paths.import_missing)?;
            if !meta.is_file() || meta.len() > 1024*1024 { return Err("Choose a plain rclone.conf file smaller than 1 MB."); }
            let text = fs::read_to_string(&self.paths.import).map_err(|_| "Could not read rclone.conf.")?;
            let found = accounts(&text);
            if found.is_empty() { return Err("No accounts found. Export an unencrypted rclone configuration from your computer."); }
            atomic(&self.paths.account, text.as_bytes()).map_err(|_| "Could not save the account configuration.")?;
            self.accounts = found;
            self.config.remote = self.accounts[0].0.clone();
            self.config.enabled = false;
            self.config.folder.clear();
            if !self.save() { return Err("Could not save cloud settings. Automatic sync is off."); }
            Ok(())
        })();
        self.notice = match result { Ok(()) => self.paths.import_done.into(), Err(e) => e.into() };
    }
    pub fn stop(&mut self) {
        self.schedule.started(Instant::now());
        if let Some(mut child) = self.child.take() { self.dirty = true; let _ = child.kill(); let _ = child.wait(); self.notice = "Cloud sync stopped. Downloaded books remain available.".into(); }
    }
    pub fn pause(&mut self) { self.stop(); self.schedule.online = false; }
    /// `ours` is whether the storage this page writes to is the
    /// session's to write to at all. The two boards answer it from
    /// different facts, which is why the parameter is not named after
    /// either: on the Kobo it is the card, which a computer takes away
    /// over Connect to computer; on a port the tree is on /home and
    /// nothing takes it, so the session answers no only while it is
    /// taking the panel for a sleep.
    pub fn start(&mut self, online: bool, ours: bool) { self.run(online, ours, false); }
    pub fn upload_notes(&mut self, online: bool, ours: bool) { self.run(online, ours, true); }
    fn run(&mut self, online: bool, ours: bool, upload: bool) {
        if self.child.is_some() { return; }
        self.schedule.started(Instant::now());
        let result = (|| -> Result<Child, String> {
            if !self.installed() { return Err(self.paths.not_installed.into()); }
            if !online { return Err("Connect to Wi-Fi to sync your cloud folder.".into()); }
            if !ours { return Err("Take the card back from your computer before syncing.".into()); }
            self.config.validate()?;
            if !self.accounts.iter().any(|a| a.0 == self.config.remote) { return Err("Import an account configuration first.".into()); }
            let remote = format!("{}:{}", self.config.remote, self.config.folder);
            let (source, target) = if upload {
                let notes = self.paths.notes.as_path();
                if !notes.is_dir() || fs::symlink_metadata(notes).map_err(|_| "Export your notes from My Library first.")?.file_type().is_symlink() {
                    return Err("Export your notes from My Library first.".into());
                }
                (notes.to_string_lossy().into_owned(), format!("{}/InkHub notes", remote.trim_end_matches('/')))
            } else {
                (remote, destination(&self.paths.books, &self.paths.state, &self.config.remote)?.to_string_lossy().into_owned())
            };
            let account = self.paths.account.to_string_lossy().into_owned();
            let mut cmd = Command::new(&self.paths.binary);
            cmd.args([if upload { "copy" } else { "sync" }, "--config", &account, "--transfers", "1", "--checkers", "2", "--buffer-size", "1M", "--multi-thread-streams", "0", "--bwlimit", "2M", "--timeout", "30s", "--contimeout", "15s", "--retries", "1", "--max-duration", "10m", "--stats", "0"]) ;
            if upload { cmd.args(["--include", "*.md"]); } else { cmd.args(["--delete-after", "--exclude", "/InkHub notes/**"]); }
            cmd.arg("--").arg(source).arg(target)
                .env("GOMEMLIMIT", "80MiB").env("GOGC", "50")
                .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            use std::os::unix::process::CommandExt;
            unsafe { cmd.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 19);
                #[cfg(target_os = "linux")]
                libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
                Ok(())
            }); }
            cmd.spawn().map_err(|_| self.paths.could_not_start.into())
        })();
        match result { Ok(child) => { self.child = Some(child); self.upload = upload; self.notice = if upload { "Uploading exported notes…" } else { "Syncing cloud books…" }.into(); }, Err(e) => self.notice = e }
    }
    /// Returns true after a job ends, including interrupted/failed transfers:
    /// files that completed before an error must still enter the library.
    pub fn due(&self) -> bool { Instant::now() >= self.next_probe }
    pub fn poll(&mut self, online: bool, ours: bool) -> bool {
        self.next_probe = Instant::now() + Duration::from_secs(if self.child.is_some() { 1 } else { 10 });
        let ended = self.child.as_mut().and_then(|p| p.try_wait().ok()).flatten();
        let changed = std::mem::take(&mut self.dirty) || ended.is_some();
        if let Some(status) = ended {
            self.child.take();
            self.notice = if status.success() { if self.upload { "Exported notes uploaded to InkHub notes in your cloud folder." } else { "Cloud books are up to date." } } else { "Sync did not finish. Check Wi-Fi, the folder and account access, then retry." }.into();
        }
        if !ours || !self.installed() { self.pause(); return changed; }
        let now = Instant::now();
        if self.schedule.due(now, self.config.enabled, online, self.child.is_some()) { self.start(online, ours); }
        changed
    }
    pub fn publish(&self, ui: &MainWindow) {
        ui.set_cloud_available(self.installed());
        ui.set_cloud_enabled(self.config.enabled);
        ui.set_cloud_busy(self.child.is_some());
        ui.set_cloud_account(self.accounts.iter().find(|a| a.0 == self.config.remote).map(|a| format!("{} · {}",a.0,a.1)).unwrap_or_else(|| "Not connected".into()).into());
        ui.set_cloud_folder(if self.config.folder.is_empty() { "Account root".into() } else { self.config.folder.clone().into() });
        ui.set_cloud_notice(self.notice.clone().into());
        ui.set_cloud_import_hint(self.paths.import_hint.into());
    }
}
impl Drop for Cloud { fn drop(&mut self) { self.stop(); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn config_rejects_paths_that_escape_or_inject() {
        for folder in ["../books", "/books", "a/../b", "a\nb", "remote:x", "a\\b"] {
            assert!(Config { remote: "dropbox".into(), folder: folder.into(), enabled: false }.validate().is_err());
        }
        for folder in ["", "Books", "Books/Unread books"] {
            let c=Config {remote:"dropbox".into(),folder:folder.into(),enabled:true}; assert!(c.validate().is_ok()); assert_eq!(Config::parse(&c.encode()),c);
        }
    }
    #[test] fn secrets_are_not_account_labels() {
        assert_eq!(accounts("[home]\ntoken=secret\ntype = dropbox\n[bad:remote]\ntype=drive\n"), vec![("home".into(),"Dropbox".into())]);
    }
    #[test] fn scheduler_is_opt_in_hourly_and_reconnects() {
        let now=Instant::now(); let mut s=Schedule::default();
        assert!(!s.due(now,false,true,false)); assert!(s.due(now,true,true,false)); s.started(now);
        assert!(!s.due(now+Duration::from_secs(3599),true,true,false));
        assert!(s.due(now+HOUR,true,true,false)); s.started(now+HOUR);
        assert!(!s.due(now+HOUR,true,false,false)); assert!(s.due(now+HOUR,true,true,false));
        assert!(!s.due(now+HOUR,true,true,true));
    }
    #[test] fn cancellation_reaps_and_requests_a_library_rescan() {
        let mut cloud = Cloud { config: Config::default(), accounts: vec![], notice: String::new(), child: Some(Command::new("/bin/sleep").arg("60").spawn().unwrap()), editing: false, paths: Paths::for_board(None), upload: false, dirty: false, schedule: Schedule::default(), next_probe: Instant::now() };
        let pid = cloud.child.as_ref().unwrap().id() as i32;
        cloud.stop();
        assert!(cloud.child.is_none()); assert!(cloud.dirty);
        assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
        assert_eq!(std::io::Error::last_os_error().raw_os_error(), Some(libc::ESRCH));
    }
    /// The Kobo's six are round 33's, to the letter: this is the check
    /// that making them a board fact moved nothing on the board that
    /// already had them.
    #[test] fn the_kobo_keeps_every_path_round_33_gave_it() {
        let p = Paths::for_board(None);
        assert_eq!(p.binary, Path::new("/apps-user/cloud/rclone"));
        assert_eq!(p.import, Path::new("/mnt/onboard/rclone.conf"));
        assert_eq!(p.account, Path::new("/var/lib/libra2/cloud/rclone.conf"));
        assert_eq!(p.state, Path::new("/var/lib/libra2/cloud"));
        assert_eq!(p.books, Path::new("/mnt/onboard/books"));
        assert_eq!(p.notes, Path::new(libra2_ui::annotexport::DIR));
        assert_eq!((p.binary.as_path(), p.import.as_path(), p.state.as_path()),
            (Path::new(BINARY), Path::new(IMPORT), Path::new(STATE)));
        for sentence in [p.import_missing, p.import_done, p.import_hint] {
            assert!(sentence.contains("card"), "{sentence:?} stopped naming the Kobo's card");
        }
        assert_eq!(p.import_missing, "Place rclone.conf at the top of the card, then try again.");
        assert_eq!(p.import_done, "Accounts imported. You can remove rclone.conf from the card now.");
        assert_eq!(p.import_hint, "Copy rclone.conf to the top of the card, then Import accounts.");
    }

    /// And a port writes inside its own tree and nowhere else: not the
    /// Kobo's card, not the Kobo's optional app image, not the Kobo's
    /// system partition.
    #[test] fn a_port_keeps_the_cloud_folder_inside_its_private_tree() {
        let root = Path::new("/home/root/isolated-port");
        let p = Paths::for_board(Some(root));
        assert_eq!(p.binary, root.join("bin/rclone"));
        // INSIDE books/, because that is what Connect to computer
        // serves: a file asked for at the tree's root could only be put
        // there over ssh, and the page would answer import_missing for
        // ever.
        assert_eq!(p.import, root.join("books/rclone.conf"));
        assert!(p.import.starts_with(&p.books));
        assert_eq!(p.account, root.join("preferences/rclone.conf"));
        assert_eq!(p.state, root.join("data/cloud"));
        assert_eq!(p.books, root.join("books"));
        assert_eq!(p.notes, root.join("notes"));
        for path in [&p.binary, &p.import, &p.account, &p.state, &p.books, &p.notes] {
            assert!(path.starts_with(root), "{} is outside the tree", path.display());
            for kobo in ["/mnt/onboard", "/apps-user", "/var/lib/libra2"] {
                assert!(!path.starts_with(kobo), "{} is the Kobo's", path.display());
            }
        }
        // The reader is never sent to look at a card this board has not
        // got, in any of the three sentences that name the place, and
        // never told to install from a feed it has not got.
        for sentence in [p.import_missing, p.import_done, p.import_hint] {
            assert!(!sentence.contains("card"), "{sentence:?} names a card this board has not got");
            assert!(sentence.contains("Books folder"), "{sentence:?} does not say where the file goes");
        }
        assert!(!p.not_installed.contains("Add apps"));
        assert!(!p.could_not_start.contains("Add apps"));
    }

    /// AND THE FILE IS HANDED IN WHERE THE READER CAN PUT IT. On a port
    /// that is inside `books/`, which is what both share transports
    /// serve; the three sentences the page shows about it are the
    /// board's, so a successful import on a tablet names no card.
    #[test] fn a_port_imports_the_file_from_the_folder_it_can_reach() {
        let root = std::env::temp_dir().join(format!("cloud-import-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("books")).unwrap();
        let paths = Paths::for_board(Some(&root));
        let mut cloud = Cloud::new_in(paths.clone());
        // Nothing handed in yet: the page says where to put it, and the
        // place it names is this board's.
        cloud.import();
        assert_eq!(cloud.notice, paths.import_missing);
        assert!(!cloud.notice.contains("card"));
        // The file the reader dropped over Connect to computer.
        fs::write(&paths.import, "[home]\ntype = dropbox\ntoken = secret\n").unwrap();
        cloud.import();
        assert_eq!(cloud.notice, paths.import_done);
        assert!(!cloud.notice.contains("card"), "{:?} names a card", cloud.notice);
        assert_eq!(cloud.accounts, vec![("home".to_string(), "Dropbox".to_string())]);
        // The working copy is InkHub's own, inside the tree and not the
        // file the reader can still delete.
        assert_eq!(fs::read_to_string(root.join("preferences/rclone.conf")).unwrap(),
            fs::read_to_string(&paths.import).unwrap());
        fs::remove_dir_all(&root).unwrap();
    }

    /// AND THE PAGE ITSELF NAMES NO PLACE OF ITS OWN. `CloudScreen` has
    /// no board, so the setup line that says where the file goes is the
    /// `import_hint` above; a literal there would be the Kobo's card on
    /// a tablet's glass, which is the fault this whole type exists to
    /// stop. Parsed from the page rather than asserted about the Rust,
    /// because the page is where the words are.
    #[test] fn the_cloud_page_takes_its_setup_line_from_the_board() {
        const SCREENS: &str = include_str!("../../libra2-ui/ui/screens.slint");
        let page = SCREENS.split("export component CloudScreen").nth(1)
            .expect("ui/screens.slint has a CloudScreen");
        let page = page.split("\nexport component").next().unwrap();
        assert!(page.contains("in property <string> import-hint;"),
            "CloudScreen must take the line in");
        assert!(page.contains("root.import-hint"), "and must draw it");
        for word in ["card", "rclone.conf"] {
            assert!(!page.contains(word),
                "ui/screens.slint's CloudScreen names {word:?} itself instead of taking the board's line");
        }
    }

    /// The row and the Settings entry are drawn from the binary being a
    /// file, exactly as LocalSend's row is.
    #[test] fn the_row_appears_when_rclone_is_staged_and_not_before() {
        let root = std::env::temp_dir().join(format!("cloud-installed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        let paths = Paths::for_board(Some(&root));
        assert!(!paths.installed(), "nothing is drawn before rclone is staged");
        fs::create_dir_all(&paths.binary).unwrap();
        assert!(!paths.installed(), "a directory of that name is not the binary");
        fs::remove_dir(&paths.binary).unwrap();
        fs::write(&paths.binary, b"#!/bin/sh\n").unwrap();
        assert!(paths.installed());
        assert!(Cloud::new_in(paths).installed());
        fs::remove_dir_all(&root).unwrap();
    }

    /// THE ACCOUNT ROW ANSWERS EVEN WHEN IT HAS NOTHING TO DO.
    ///
    /// With no account imported the row cycled through an empty list, so
    /// the press changed nothing and said nothing, on both boards. Sync
    /// now, Import accounts and Upload exported notes all answer in that
    /// state; this one now does too, and it names the board's own place
    /// for rclone.conf rather than a card a tablet has not got.
    #[test] fn the_account_row_says_so_when_there_is_nothing_to_switch_to() {
        let root = std::env::temp_dir().join(format!("cloud-account-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("bin")).unwrap();
        fs::create_dir_all(root.join("data/cloud")).unwrap();
        let paths = Paths::for_board(Some(&root));
        let no_account = paths.no_account;
        let mut cloud = Cloud::new_in(paths);
        assert!(cloud.accounts.is_empty());
        cloud.next_account();
        assert_eq!(cloud.notice, no_account);
        assert!(cloud.config.remote.is_empty(), "and nothing was chosen");

        // With accounts, the row steps and wraps, and a changed
        // destination turns automatic sync off and clears the folder.
        cloud.notice.clear();
        cloud.accounts = vec![("one".into(), "drive".into()), ("two".into(), "drive".into())];
        cloud.config.remote = "one".into();
        cloud.config.enabled = true;
        cloud.config.folder = "Books".into();
        cloud.next_account();
        assert_eq!(cloud.config.remote, "two");
        assert!(!cloud.config.enabled, "a changed destination is not a synced one");
        assert!(cloud.config.folder.is_empty());
        assert_eq!(cloud.notice, "", "a step that worked says nothing");
        cloud.next_account();
        assert_eq!(cloud.config.remote, "one", "the row wraps");
        fs::remove_dir_all(&root).unwrap();
    }

    /// Each board names its own place for rclone.conf, so the sentence
    /// is the profile's rather than the page's.
    #[test] fn the_no_account_line_names_the_place_this_board_actually_has() {
        let port = Paths::for_board(Some(std::path::Path::new("/home/root/inkhub-dev")));
        assert!(port.no_account.contains("Books folder"), "{}", port.no_account);
        let kobo = Paths::for_board(None);
        assert!(kobo.no_account.contains("card"), "{}", kobo.no_account);
        for paths in [&port, &kobo] {
            assert!(paths.no_account.contains("Import accounts"),
                "the line has to name the step that fixes it: {}", paths.no_account);
        }
        assert_ne!(port.no_account, kobo.no_account);
    }

    #[test] fn never_adopts_an_existing_directory_or_symlink() {
        let base=std::env::temp_dir().join(format!("cloud-test-{}",std::process::id())); let _=fs::remove_dir_all(&base); fs::create_dir_all(base.join("books")).unwrap(); fs::create_dir_all(base.join("state")).unwrap();
        let books=base.join("books");let state=base.join("state");
        fs::create_dir(books.join("Cloud-existing")).unwrap(); assert!(destination(&books,&state,"existing").is_err());
        let dst=destination(&books,&state,"new").unwrap(); assert_eq!(destination(&books,&state,"new").unwrap(),dst);
        fs::remove_dir(&dst).unwrap();std::os::unix::fs::symlink(&state,&dst).unwrap();assert!(destination(&books,&state,"new").is_err()); fs::remove_dir_all(base).unwrap();
    }
}
