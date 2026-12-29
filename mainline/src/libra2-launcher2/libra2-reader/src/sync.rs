//! The reader's half of round 30: when to push, when to pull, and what to ask.
//!
//! `libra2-ui/src/kosync.rs` is the protocol and the account, shared with the launcher;
//! `libra2-reader/src/kosidecar.rs` is KOReader's own file for the same book. This is
//! the POLICY between them, and it is a reader's policy rather than a
//! protocol's: a book being opened, a page being turned, a book being parked.
//!
//! # The four moments
//!
//! - **On open**, pull. That is the moment a reader has just picked this
//!   device up, and the only moment where being told "you were further on
//!   somewhere else" is worth interrupting for.
//! - **On a page turn**, push, at most once a minute, and only while there is
//!   a network. A page turn is the cheapest thing this device does and the
//!   most frequent, so the rate limit is what keeps a reading session from
//!   being a stream of HTTP requests.
//! - **On a park and on an exit**, push whatever the clock says. Those are the
//!   two moments the other device is about to be picked up, and a minute's
//!   rate limit standing between a reader closing one reader and opening
//!   another would be the one time this feature has to work and does not.
//! - **When there is no account**, all four of those are the sidecar instead
//!   (`kosidecar`), which is the same exchange with the KOReader on this same
//!   card and no network at all.
//!
//! # Nothing here ever waits for a reader
//!
//! A failed push is not retried in a loop and is not reported on the glass:
//! the next park or the next minute is the retry, and `docs/sync.md` says why
//! the band inside a book never mentions any of this. The only thing a reader
//! is ever interrupted by is the one question, and only when another device
//! really is further on.

use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::kosync::{self, Account, LastSync, Progress, Pulled};

/// The extension of the file that remembers what a reader said about a book.
///
/// Beside the `.pos`, in `LIBRA2_DATA_DIR`, and carried by
/// `store::is_durable_name` so that an update does not throw it away and ask
/// the same question again.
pub const EXT: &str = "sync";

/// The one key in it.
pub const DECLINED_KEY: &str = "declined";

/// What this book's own sync file says.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Book {
    /// The remote position the reader last answered Not now to. Empty when
    /// they never have.
    pub declined: String,
}

impl Book {
    pub fn parse(text: &str) -> Book {
        let mut b = Book::default();
        for (k, v) in kosync::pairs(text) {
            if k == DECLINED_KEY {
                b.declined = v;
            } else {
                say!("libra2-reader: sync: {k}= is not a key this build knows - ignored");
            }
        }
        b
    }

    pub fn render(&self) -> String {
        format!(
            "# libra2-linux reader: what this book's reading progress sync knows.\n\
             # declined is the position on another device that this reader said Not now to.\n\
             {DECLINED_KEY}={}\n",
            self.declined
        )
    }
}

/// Where a book's own sync record goes.
pub fn file_for_in(dir: &Path, book: &Path) -> PathBuf {
    dir.join(format!("{}.{EXT}", crate::store::digest_of(book)))
}

pub fn load_book_in(dir: &Path, book: &Path) -> Book {
    let path = file_for_in(dir, book);
    match std::fs::read_to_string(&path) {
        Ok(text) => Book::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Book::default(),
        Err(e) => {
            say!("libra2-reader: cannot read {}: {e}", path.display());
            Book::default()
        }
    }
}

/// Written and renamed, like every other file this reader keeps. A failure is
/// one line in the log: a reader who said Not now and is asked again next time
/// has been mildly annoyed, which is not worth stopping a book for.
pub fn save_book_in(dir: &Path, book: &Path, b: &Book) {
    if let Err(e) = std::fs::create_dir_all(dir) {
        say!("libra2-reader: cannot make {}: {e}", dir.display());
        return;
    }
    let path = file_for_in(dir, book);
    let temp = path.with_extension(format!("{EXT}.new"));
    if let Err(e) = std::fs::write(&temp, b.render().as_bytes()) {
        say!("libra2-reader: cannot write {}: {e}", temp.display());
        return;
    }
    if let Err(e) = std::fs::rename(&temp, &path) {
        say!("libra2-reader: cannot put {} in place: {e}", path.display());
        let _ = std::fs::remove_file(&temp);
    }
}

// --------------------------------------------------------------- the network

/// Where the kernel keeps the routing table.
pub const ROUTE: &str = "/proc/net/route";

/// Is there anywhere to send a packet?
///
/// The same question `/usr/sbin/libra2-opds` and `/usr/sbin/libra2-weather`
/// ask, asked here as well and for a reason of this round's own: the helper
/// would refuse in a sentence, but only after this reader had forked a process
/// and linked curl - on every page turn, on a device that is not on a network,
/// which is most of them most of the time. Reading two lines of a file is
/// microseconds and no fork at all.
pub fn on_a_network(route: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(route) else { return false };
    for line in text.lines().skip(1) {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() >= 8 && f[1] == "00000000" && f[7] == "00000000" {
            return true;
        }
    }
    false
}

/// Where a composed push body is written for curl to read: `kosync`'s own,
/// which is the same directory the helper does its work in, so that a device
/// with a different `/run` has one answer rather than two.
pub use crate::kosync::scratch_dir;

// ------------------------------------------------------------ the whole of it

/// Everything the reader needs to talk to the server about one card's books.
pub struct Sync {
    pub account: Account,
    /// Where the account is, which is what the helper is pointed at.
    pub account_path: PathBuf,
    /// Where the last-sync line is written.
    pub state_path: PathBuf,
    /// The reader's own durable directory, where a book's `.sync` goes.
    pub data: PathBuf,
    /// What this device calls itself, read once at start from the one file the
    /// product is named in.
    pub device: String,
    helper: String,
    route: PathBuf,
    /// Where a composed push body is written before curl reads it. In tmpfs.
    scratch: PathBuf,
    /// When this reader last pushed anything at all, so that a page turn can
    /// be rate limited without a clock read.
    last_push: Option<Instant>,
    /// The push that is out, and the file curl is reading it from.
    ///
    /// A PUSH IS NEVER WAITED FOR, and that is this module's one structural
    /// rule. `kosync::PROGRESS_TIMEOUT` is five seconds, which is KOReader's
    /// own budget and is a bound rather than a duration - but it is five
    /// seconds in which this reader would answer no finger, turn no page and
    /// give the launcher no panel. Reader round 9 exists to make a book open
    /// in milliseconds; a round that put a network in front of a page turn
    /// would be taking that back.
    ///
    /// So the client is started and the loop reaps it, `main.rs`'s own shape
    /// for every helper it drives. One at a time: two pushes racing would be
    /// two answers about one book, and the newer one is the one that matters.
    pending: Option<(std::process::Child, PathBuf)>,
}

// Push replies are not displayed. Piping unread output can fill a pipe and
// leave the helper permanently running, preventing every subsequent push.
fn spawn_push(helper: &str, account: &Path, args: &[String]) -> std::io::Result<std::process::Child> {
    use std::process::{Command, Stdio};
    Command::new(helper).arg(kosync::Job::Push.word()).args(args)
        .env(kosync::ACCOUNT_VAR,account)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
}

impl Sync {
    /// Read the account and settle every path. Nothing here touches a network.
    ///
    /// `onboard` is the card. With no card there is no account, which is the
    /// same answer a card with no account gives, and the reader carries on
    /// with the sidecar half - which is also on the card, so it does nothing
    /// either. A device with no card shares nothing and says so once.
    pub fn open(onboard: &Path, data: &Path, scratch: &Path) -> Sync {
        let account_path = kosync::account_path(onboard);
        let account = Account::load_from(&account_path);
        Sync {
            account,
            account_path,
            state_path: kosync::state_path(onboard),
            data: data.to_path_buf(),
            device: kosync::device_name(),
            helper: kosync::helper(),
            route: PathBuf::from(ROUTE),
            scratch: scratch.to_path_buf(),
            last_push: None,
            pending: None,
        }
    }

    /// Is this device set up to share progress at all?
    pub fn on(&self) -> bool {
        self.account.syncing()
    }

    /// Is there a network to share it over, right now?
    pub fn networked(&self) -> bool {
        on_a_network(&self.route)
    }

    /// Should a page turn push?
    ///
    /// Three questions and all three have to be yes: there is an account,
    /// there is a network, and it has been a minute. `now` is passed in so the
    /// rule is a function rather than a clock read.
    pub fn due_on_turn(&self, now: Instant) -> bool {
        if !self.on() {
            return false;
        }
        match self.last_push {
            None => true,
            Some(then) => now.duration_since(then) >= kosync::PUSH_EVERY,
        }
    }

    /// The key the server files this book under.
    pub fn document(&self, book: &Path) -> Option<String> {
        crate::md5::partial_of_file(book)
    }

    /// Start sending one book's position, and do not wait for it.
    ///
    /// `false` is "there was nothing to do", which covers a device with no
    /// account, a device off the network and a push that is already out. It is
    /// not a failure, and nothing here is: a reader turning a page must never
    /// be told that a server did not answer.
    pub fn start_push(&mut self, book: &Path, position: &str, page: usize, pages: usize) -> bool {
        if !self.on() || position.is_empty() {
            return false;
        }
        if !self.networked() {
            return false;
        }
        // A push that is still out is reaped first; one that has not finished
        // keeps the slot, and the newer position goes on the next opportunity.
        self.reap_push();
        if self.pending.is_some() {
            return false;
        }
        let Some(document) = self.document(book) else { return false };
        let progress = Progress {
            document,
            progress: position.to_string(),
            percentage: kosync::percent_of(page, pages),
            device: self.device.clone(),
            device_id: self.account.device_id.clone(),
            timestamp: 0,
        };
        let body = kosync::push_body(&progress);
        let Some(file) = self.write_scratch("push.json", &body) else { return false };
        let args = [file.to_string_lossy().to_string()];
        match spawn_push(&self.helper, &self.account_path, &args) {
            Ok(child) => {
                self.last_push = Some(Instant::now());
                self.pending = Some((child, file));
                true
            }
            Err(e) => {
                say!("libra2-reader: sync: cannot run {}: {e}", self.helper);
                let _ = std::fs::remove_file(&file);
                false
            }
        }
    }

    /// Collect the push that is out, if it has finished.
    ///
    /// Called from the reader's loop and from the parked wait, which is where
    /// this reader already looks around every quarter of a second. It is one
    /// `Option` test and one `waitpid` with `WNOHANG` when there is anything
    /// to collect, and one `Option` test when there is not.
    pub fn reap_push(&mut self) -> bool {
        let Some((child, _)) = self.pending.as_mut() else { return false };
        match child.try_wait() {
            Ok(None) => return false,
            Ok(Some(status)) => {
                let (_, file) = self.pending.take().expect("try_wait said it had exited");
                let _ = std::fs::remove_file(&file);
                let ok = status.success();
                if !ok {
                    say!("libra2-reader: sync: the position was not sent; it goes again \
                               at the next park.");
                }
                self.note(ok, "push");
            }
            Err(e) => {
                say!("libra2-reader: sync: cannot collect the sync client: {e}");
                let (_, file) = self.pending.take().expect("there was a child");
                let _ = std::fs::remove_file(&file);
            }
        }
        true
    }

    /// Is a push still out?
    pub fn pushing(&self) -> bool {
        self.pending.is_some()
    }

    /// Ask what the server has for one book.
    ///
    /// `None` when there is nothing to ask or nothing came back, which is
    /// every ordinary case on a device with no account and no network.
    pub fn pull(&self, book: &Path) -> Option<Progress> {
        if !self.on() || !self.networked() {
            return None;
        }
        let document = self.document(book)?;
        let args = [document];
        let (ok, stdout, stderr) =
            match kosync::run(&self.helper, &self.account_path, kosync::Job::Pull, &args) {
                Ok(three) => three,
                Err(e) => {
                    say!("libra2-reader: sync: {e}");
                    self.note(false, "pull");
                    return None;
                }
            };
        if !ok {
            say!("libra2-reader: sync: {}", stderr.trim_end());
            self.note(false, "pull");
            return None;
        }
        self.note(true, "pull");
        let answer = kosync::parse_answer(&stdout);
        kosync::parse_progress(&answer.body)
    }

    /// Write the last-sync line the Settings page draws.
    fn note(&self, ok: bool, what: &str) {
        let at = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        LastSync { at, what: what.to_string(), ok }.save_to(&self.state_path);
    }

    /// A body for curl to read, in tmpfs.
    fn write_scratch(&self, name: &str, body: &str) -> Option<PathBuf> {
        if let Err(e) = std::fs::create_dir_all(&self.scratch) {
            say!("libra2-reader: sync: cannot make {}: {e}", self.scratch.display());
            return None;
        }
        let path = self.scratch.join(format!("{}.{name}", std::process::id()));
        if let Err(e) = std::fs::write(&path, body.as_bytes()) {
            say!("libra2-reader: sync: cannot write {}: {e}", path.display());
            return None;
        }
        Some(path)
    }

    /// What a pull turned out to mean for this book.
    pub fn judge(&self, book: &Path, remote: &Progress, here: &str, percent: f64) -> Pulled {
        let moved_at = crate::store::modified_in(&self.data, book);
        let declined = load_book_in(&self.data, book).declined;
        kosync::judge(remote, here, percent, moved_at, &self.account.device_id, &declined)
    }

    /// Remember that the reader said Not now to exactly this position.
    pub fn decline(&self, book: &Path, position: &str) {
        save_book_in(&self.data, book, &Book { declined: position.to_string() });
    }

    /// And forget it, because the reader took the offer and this device is now
    /// where that position is.
    pub fn accepted(&self, book: &Path) {
        save_book_in(&self.data, book, &Book::default());
    }
}

// ------------------------------------------------------------- the sidecar

/// What KOReader's sidecar has to say about a book this reader has open, when
/// it is NEWER than this reader's own record.
///
/// `None` covers everything ordinary: no sidecar, a sidecar with neither key
/// in it, and a sidecar older than the `.pos` - which is the usual case,
/// because this reader writes the sidecar itself every time it closes a book.
///
/// THE COMPARISON IS THE TWO FILES' MODIFICATION TIMES, and it is the honest
/// one available: neither file carries a timestamp of its own, both are on the
/// same vfat card written by two programs on one device, and vfat's two second
/// granularity cannot make an older file look newer - it can only make two
/// writes in the same two seconds look simultaneous, in which case this
/// reader's own record wins, which is where it was already.
pub fn sidecar_ahead(book: &Path, data: &Path) -> Option<crate::kosidecar::Sidecar> {
    let sidecar = crate::kosidecar::sidecar_file(book);
    let theirs = crate::kosidecar::modified(&sidecar);
    if theirs == 0 {
        return None;
    }
    let ours = crate::store::modified_in(data, book);
    if theirs <= ours {
        return None;
    }
    let read = crate::kosidecar::read_file(&sidecar)?;
    read.xpointer.as_ref()?;
    Some(read)
}

/// Put this reader's position into KOReader's sidecar.
///
/// Loud and never fatal: a book that would not close because a second reader's
/// file could not be written would be this round breaking the reader it is
/// meant to be helping.
pub fn sidecar_write(book: &Path, position: &str, page: usize, pages: usize, dom_version: u32) {
    if position.is_empty() {
        return;
    }
    let percent = kosync::percent_of(page, pages);
    if let Err(e) = crate::kosidecar::write(book, position, percent, dom_version) {
        say!("libra2-reader: sync: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-readersync-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("scratch");
        p
    }

    #[test]
    fn a_books_answer_round_trips() {
        let b = Book { declined: "/body/DocFragment[9]/text()[1].0".to_string() };
        assert_eq!(Book::parse(&b.render()), b);
        assert_eq!(Book::parse(""), Book::default());
    }

    #[test]
    fn the_answer_is_kept_beside_the_position() {
        let dir = Path::new("/data");
        let book = Path::new("/mnt/onboard/books/A.epub");
        let sync = file_for_in(dir, book);
        let pos = crate::store::file_for_in(dir, book);
        assert_eq!(sync.parent(), pos.parent());
        assert_eq!(sync.file_stem(), pos.file_stem(), "the same book's own digest");
        assert_eq!(sync.extension().unwrap(), EXT);
    }

    /// An update must not throw the answer away and ask the same question
    /// again, so `store::is_durable_name` has to carry this extension.
    #[test]
    fn a_books_answer_survives_an_update() {
        assert!(crate::store::is_durable_name("abc123.sync"));
    }

    #[test]
    fn the_answer_is_written_and_read_back() {
        let dir = scratch("answer");
        let book = Path::new("/mnt/onboard/books/A.epub");
        assert_eq!(load_book_in(&dir, book), Book::default());
        save_book_in(&dir, book, &Book { declined: "/x".to_string() });
        assert_eq!(load_book_in(&dir, book).declined, "/x");
        save_book_in(&dir, book, &Book::default());
        assert_eq!(load_book_in(&dir, book).declined, "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_route_table_with_a_default_route_in_it_is_a_network() {
        let dir = scratch("route");
        let path = dir.join("route");
        std::fs::write(
            &path,
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\
             MTU\tWindow\tIRTT\n\
             wlan0\t00000000\t0101A8C0\t0003\t0\t0\t0\t00000000\t0\t0\t0\n",
        )
        .unwrap();
        assert!(on_a_network(&path));

        // A route to one subnet is not a way to the internet.
        std::fs::write(
            &path,
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\
             MTU\tWindow\tIRTT\n\
             usb0\t0002A8C0\t00000000\t0001\t0\t0\t0\t00FFFFFF\t0\t0\t0\n",
        )
        .unwrap();
        assert!(!on_a_network(&path));

        // And a table that is not there at all is not a network.
        assert!(!on_a_network(&dir.join("nothing")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_device_with_no_account_pushes_nothing_and_asks_nothing() {
        let dir = scratch("noaccount");
        let onboard = dir.join("onboard");
        std::fs::create_dir_all(&onboard).unwrap();
        let mut s = Sync::open(&onboard, &dir, &dir.join("run"));
        assert!(!s.on());
        assert!(!s.due_on_turn(Instant::now()));
        assert!(!s.start_push(Path::new("/nothing.epub"), "/x", 1, 10));
        assert!(s.pull(Path::new("/nothing.epub")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_page_turn_pushes_at_most_once_a_minute() {
        let dir = scratch("rate");
        let onboard = dir.join("onboard");
        let account = kosync::account_path(&onboard);
        std::fs::create_dir_all(account.parent().unwrap()).unwrap();
        Account {
            username: "justin".to_string(),
            userkey: "aa".to_string(),
            on: true,
            ..Account::default()
        }
        .save_to(&account)
        .unwrap();

        let mut s = Sync::open(&onboard, &dir, &dir.join("run"));
        assert!(s.on());
        let now = Instant::now();
        assert!(s.due_on_turn(now), "a book just opened has never pushed");
        s.last_push = Some(now);
        assert!(!s.due_on_turn(now), "and not again in the same instant");
        assert!(
            !s.due_on_turn(now + kosync::PUSH_EVERY - std::time::Duration::from_millis(1)),
            "nor a millisecond short of the minute"
        );
        assert!(s.due_on_turn(now + kosync::PUSH_EVERY), "and again on the minute");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// THE ROUND'S OWN STRUCTURAL RULE, as a test: a push is started and
    /// collected, and the call that starts it comes back at once.
    ///
    /// The stub client sleeps for longer than any assertion here waits, so a
    /// `start_push` that waited for it would fail this test on the clock
    /// rather than on the answer.
    #[test]
    fn a_push_is_started_and_collected_rather_than_waited_for() {
        let dir = scratch("push");
        let onboard = dir.join("onboard");
        let account = kosync::account_path(&onboard);
        std::fs::create_dir_all(account.parent().unwrap()).unwrap();
        Account {
            username: "justin".to_string(),
            userkey: "aa".to_string(),
            on: true,
            ..Account::default()
        }
        .save_to(&account)
        .unwrap();

        // A route table with a default route in it, and a client that takes
        // its time.
        let route = dir.join("route");
        std::fs::write(
            &route,
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\
             MTU\tWindow\tIRTT\n\
             wlan0\t00000000\t0101A8C0\t0003\t0\t0\t0\t00000000\t0\t0\t0\n",
        )
        .unwrap();
        let stub = dir.join("client");
        std::fs::write(&stub, "#!/bin/sh\nsleep 0.4\nprintf 'status\\t200\\n'\nexit 0\n")
            .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let book = dir.join("A.epub");
        std::fs::write(&book, b"a book").unwrap();

        let mut s = Sync::open(&onboard, &dir, &dir.join("run"));
        s.helper = stub.to_string_lossy().to_string();
        s.route = route.clone();

        let started = Instant::now();
        assert!(s.start_push(&book, "/body/DocFragment[2]", 3, 100));
        assert!(
            started.elapsed() < std::time::Duration::from_millis(300),
            "start_push waited for the client: {:?}",
            started.elapsed()
        );
        assert!(s.pushing(), "and the client is still out");
        // A second push while one is out keeps the slot rather than racing it.
        assert!(!s.start_push(&book, "/body/DocFragment[3]", 4, 100));

        let mut collected = false;
        for _ in 0..200 {
            if s.reap_push() {
                collected = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(collected, "the client was never collected");
        assert!(!s.pushing());
        // And what happened is written down where the Settings page reads it.
        let last = LastSync::load_from(&s.state_path);
        assert_eq!(last.what, "push");
        assert!(last.ok);
        assert!(last.at > 0);
        // Nothing of the body is left behind.
        let left: Vec<String> = std::fs::read_dir(dir.join("run"))
            .map(|d| {
                d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect()
            })
            .unwrap_or_default();
        assert!(left.is_empty(), "{left:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_sidecar_only_wins_when_it_is_newer() {
        let dir = scratch("sidecar");
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();
        let books = dir.join("books");
        std::fs::create_dir_all(&books).unwrap();
        let book = books.join("A.epub");
        std::fs::write(&book, b"a book").unwrap();

        // No sidecar at all.
        assert!(sidecar_ahead(&book, &data).is_none());

        // A sidecar and no position of ours: theirs is newer than nothing.
        crate::kosidecar::write(&book, "/body/DocFragment[4]", 0.5, 20200824).unwrap();
        let ahead = sidecar_ahead(&book, &data).expect("a sidecar and no record of ours");
        assert_eq!(ahead.xpointer.as_deref(), Some("/body/DocFragment[4]"));

        // And once we have written our own position after it, it does not.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        crate::store::save_in(&data, &book, "/body/DocFragment[9]", true, None);
        assert!(sidecar_ahead(&book, &data).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)] mod push_output_tests {
    use super::*;
    #[test] fn a_large_push_reply_cannot_block_the_next_push() {
        use std::os::unix::fs::PermissionsExt;
        let dir=std::env::temp_dir().join(format!("sync-push-output-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();let helper=dir.join("helper");
        std::fs::write(&helper,"#!/bin/sh\ndd if=/dev/zero bs=1024 count=256 2>/dev/null\ndd if=/dev/zero bs=1024 count=256 1>&2 2>/dev/null\n").unwrap();
        std::fs::set_permissions(&helper,std::fs::Permissions::from_mode(0o700)).unwrap();
        let mut child=spawn_push(helper.to_str().unwrap(),&dir.join("account"),&[]).unwrap();
        let start=Instant::now();
        loop {
            if let Some(status)=child.try_wait().unwrap() {assert!(status.success());break;}
            if start.elapsed()>std::time::Duration::from_secs(3) {
                let _=child.kill();let _=child.wait();panic!("unread output blocked the sync helper");
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
