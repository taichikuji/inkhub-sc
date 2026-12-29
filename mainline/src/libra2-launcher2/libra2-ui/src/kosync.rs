//! Reading progress, shared: the account, the protocol, and the words.
//!
//! Round 30, part two. `docs/sync.md` is the round.
//!
//! # One program does the work and does not draw
//!
//! `/usr/sbin/libra2-sync` speaks HTTP to KOReader's sync server: it knows a
//! URL, curl, a trust store and a resolver, and it knows nothing about books,
//! pages or pages of settings. This module knows what an answer MEANS - whose
//! progress it is, whether it is ahead of ours, what to ask the reader and
//! what to write down - and it opens no socket, links no TLS library and
//! composes no HTTP request. That is `libra2-launcher/src/opds.rs`'s division and `libra2-launcher/src/usb.rs`
//! before it.
//!
//! # Why KOReader's server and not one of ours
//!
//! Because of what its progress field IS. koreader-sync stores the client's
//! own position string verbatim, and for a reflowable book KOReader's position
//! string is a crengine xpointer - which is exactly what this reader keeps
//! (`libra2-ui/src/store.rs`). So a position pushed by one program and pulled by
//! the other needs no translation at all, and the KOReader on the same card
//! and this reader can be two clients of one account rather than two islands.
//!
//! The document key is KOReader's `util.partialMD5` for the same reason, and
//! `libra2-ui/src/md5.rs` computes it KOReader's way down to the negative first shift.
//!
//! # This module is shared, and that is deliberate
//!
//! `libra2-launcher/src/lib.rs` declares it and `libra2-reader/src/app.rs` takes it from the shared crate, the
//! way both already share `libra2-ui/src/png.rs`. The launcher owns the account - it is
//! the one with a keyboard on it - and the reader owns the pushing and the
//! pulling, and there is exactly one spelling of the file between them, one
//! spelling of the endpoints and one spelling of every sentence a reader
//! reads. So it imports `crate::md5` and nothing else of the crate's.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

// ---------------------------------------------------------------- the helper

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-sync";

/// The prefix it puts on every line of its own stderr.
pub const PREFIX: &str = "libra2-sync: ";

/// The helper the launcher and the reader will actually run. Overridable in
/// the field without a rebuild, in the tradition of `LIBRA2_WIFI`,
/// `LIBRA2_UPDATE`, `LIBRA2_USB`, `LIBRA2_SHARE` and `LIBRA2_OPDS`.
pub fn helper() -> String {
    std::env::var("LIBRA2_SYNC").unwrap_or_else(|_| HELPER.to_string())
}

/// Where the helper reads the account from, when the caller does not say.
///
/// The launcher points it somewhere else exactly once - while it is TRYING a
/// user name and a key that are not the reader's saved ones yet - and that is
/// what keeps a failed login from overwriting an account that works.
pub const ACCOUNT_VAR: &str = "LIBRA2_SYNC_ACCOUNT";

// ------------------------------------------------------------- the endpoints
//
// Read out of plugins/kosync.koplugin/api.json, which is the client half of
// the protocol as KOReader ships it. Every one of the four is here rather than
// composed at the call site, so that a server that moves a path moves it once.

/// `POST`, and 201 means the account is made. 402 is the name being taken.
pub const PATH_REGISTER: &str = "/users/create";
/// `GET` with the two auth headers. 200 is yes and 401 is no.
pub const PATH_AUTH: &str = "/users/auth";
/// `PUT` with the two auth headers and a JSON body.
pub const PATH_PUT_PROGRESS: &str = "/syncs/progress";
/// `GET` with the two auth headers, with the document key on the end.
pub const PATH_GET_PROGRESS: &str = "/syncs/progress/";

/// The header that carries the user name.
pub const HEADER_USER: &str = "x-auth-user";
/// The header that carries the MD5 of the password. NEVER the password.
pub const HEADER_KEY: &str = "x-auth-key";
/// What KOReader's own client asks for, and therefore what the server is used
/// to being asked for.
pub const HEADER_ACCEPT: &str = "application/vnd.koreader.v1+json";

/// The public server, which is the default and is KOReader's own.
///
/// It is AGPL software anybody may run, and the field on the page takes any
/// address, which is why this is a default and not a constant the code uses.
pub const DEFAULT_SERVER: &str = "https://sync.koreader.rocks:443";

/// A server with any trailing slashes taken off, so that joining a path to it
/// cannot produce a double slash.
pub fn base(server: &str) -> &str {
    server.trim().trim_end_matches('/')
}

/// The address one of the four calls is made to.
pub fn endpoint(server: &str, path: &str) -> String {
    format!("{}{}", base(server), path)
}

// -------------------------------------------------------------- the account

/// Where the launcher keeps its own files on the card.
///
/// Spelled here rather than reached through `crate::prefs`, because the READER
/// reads this file too and `prefs.rs` is the launcher's - it carries the home
/// screen, the weather place and a mount check, none of which a reader has any
/// business linking. `prefs::tests` holds these two constants against
/// `prefs::MACHINERY` and `prefs::SUBDIR`, so the two spellings cannot drift.
pub const MACHINERY: &str = "libra2-linux";
pub const LAUNCHER_SUBDIR: &str = "launcher";

/// The account, beside `home.conf` and the library's own files.
pub const ACCOUNT_FILE: &str = "sync.conf";

/// When the last push or pull happened, and how it went.
///
/// A SECOND FILE, and the reason is that two programs write these two things.
/// The launcher writes the account when a reader logs in; the reader writes
/// this one every time it talks to the server, which is several times a
/// sitting. One file would mean the reader rewriting a reader's credentials
/// on every page turn, and a power cut mid-write would cost them their login
/// to record a timestamp.
pub const STATE_FILE: &str = "sync.state";

/// The launcher's own directory on the card.
pub fn dir(onboard: &Path) -> PathBuf {
    crate::platform::storage::SharedStorage::from_env()
        .sync_dir(&onboard.join(MACHINERY).join(LAUNCHER_SUBDIR))
}

pub fn account_path(onboard: &Path) -> PathBuf {
    dir(onboard).join(ACCOUNT_FILE)
}

pub fn state_path(onboard: &Path) -> PathBuf {
    dir(onboard).join(STATE_FILE)
}

/// Everything this device knows about the account.
///
/// THE PASSWORD IS NOT IN IT AND NEVER WAS. What is kept is `userkey`, the
/// MD5 of the password, because that is what the protocol sends: KOReader's
/// `doLogin` computes `md5(password)` and sends it as `x-auth-key`, and the
/// password itself is never sent at all. So a card read on a computer gives up
/// a key to this one service and not the reader's password.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Account {
    pub server: String,
    pub username: String,
    /// The MD5 of the password, lower case hex, or empty when nobody has
    /// logged in.
    pub userkey: String,
    /// This device, to the server. Made once and kept, so that our own pushes
    /// are recognisable as ours when they come back.
    pub device_id: String,
    /// The switch on the page.
    pub on: bool,
}

impl Default for Account {
    fn default() -> Account {
        Account {
            server: DEFAULT_SERVER.to_string(),
            username: String::new(),
            userkey: String::new(),
            device_id: String::new(),
            on: false,
        }
    }
}

/// The flat `KEY=value` reader this whole tree uses, so a file somebody edited
/// by hand over USB still reads.
pub fn pairs(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            say!("libra2-linux: sync: {line:?} has no = in it - ignored");
            continue;
        };
        out.push((k.trim().to_string(), v.trim().to_string()));
    }
    out
}

const HEADER: &str = "\
# libra2-linux: the reading progress sync account.
#
# Written by Settings, Connect over Wi-Fi, Reading progress sync. The password
# is NOT in this file and never has been: userkey is its MD5, which is what
# the protocol sends as x-auth-key, and the password itself is never sent at
# all.
";

impl Account {
    /// Read one. A missing file is an account nobody has set up, which is not
    /// a failure and is what every device ships with.
    pub fn parse(text: &str) -> Account {
        let mut a = Account::default();
        for (k, v) in pairs(text) {
            match k.as_str() {
                "server" => {
                    if !v.is_empty() {
                        a.server = v;
                    }
                }
                "username" => a.username = v,
                "userkey" => a.userkey = v,
                "device-id" => a.device_id = v,
                "sync" => a.on = v == "on",
                other => {
                    say!(
                        "libra2-linux: sync: {other}= is not a key this build knows - ignored"
                    );
                }
            }
        }
        a
    }

    pub fn render(&self) -> String {
        format!(
            "{HEADER}server={}\nusername={}\nuserkey={}\ndevice-id={}\nsync={}\n",
            self.server,
            self.username,
            self.userkey,
            self.device_id,
            if self.on { "on" } else { "off" },
        )
    }

    pub fn load_from(path: &Path) -> Account {
        match std::fs::read_to_string(path) {
            Ok(text) => Account::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Account::default(),
            Err(e) => {
                say!(
                    "libra2-linux: sync: cannot read {}: {e}. Reading progress is not shared.",
                    path.display()
                );
                Account::default()
            }
        }
    }

    /// Write it whole and rename it into place, which is what every file this
    /// tree keeps on the card does: a reader who pulls the power out finds
    /// either the old account or the new one and never half of either.
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        let Some(parent) = path.parent() else {
            return Err(format!("{} has no directory to write into", path.display()));
        };
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
        if [&self.server, &self.username, &self.userkey, &self.device_id].iter()
            .any(|value| value.chars().any(char::is_control)) {
            return Err("Account fields cannot contain control characters.".into());
        }
        use std::io::Write;
        #[cfg(unix)] use std::os::unix::fs::OpenOptionsExt;
        let temp = path.with_extension(format!("conf.new-{}", std::process::id()));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)] options.mode(0o600);
        let mut file = options.open(&temp)
            .map_err(|e| format!("cannot create {}: {e}", temp.display()))?;
        if let Err(error) = file.write_all(self.render().as_bytes()).and_then(|_| file.sync_all()) {
            let _ = std::fs::remove_file(&temp);
            return Err(format!("cannot write {}: {error}", temp.display()));
        }
        drop(file);
        std::fs::rename(&temp, path).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            format!("cannot put {} in place: {e}", path.display())
        })
    }

    /// Is there an account to talk to the server with?
    pub fn logged_in(&self) -> bool {
        !self.username.is_empty() && !self.userkey.is_empty()
    }

    /// Should this device be pushing and pulling at all?
    pub fn syncing(&self) -> bool {
        self.on && self.logged_in()
    }
}

/// How long a device id is, in hex characters.
///
/// Sixteen bytes, which is what KOReader's own `device_id` is. It is a NAME
/// and not a secret: it exists so that a device can recognise its own pushes
/// coming back and not prompt itself about them.
pub const DEVICE_ID_HEX: usize = 32;

/// Make one, once, out of the kernel's own randomness.
///
/// `/dev/urandom` and not a clock: two devices flashed from the same image and
/// switched on together would otherwise get the same id, and each would then
/// treat the other's progress as its own and never offer it.
///
/// A device with no `/dev/urandom` is a device that cannot make an id, and the
/// caller says so rather than inventing a constant that every unit would
/// share.
pub fn new_device_id() -> Option<String> {
    read_urandom(Path::new(RANDOM), DEVICE_ID_HEX / 2)
}

/// Where the randomness comes from.
pub const RANDOM: &str = "/dev/urandom";

/// The read behind [`new_device_id`], split out so a test can point it at a
/// file it wrote itself.
pub fn read_urandom(path: &Path, want: usize) -> Option<String> {
    use std::io::Read;
    let mut f = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            say!("libra2-linux: sync: cannot open {}: {e}", path.display());
            return None;
        }
    };
    let mut buf = vec![0u8; want];
    let mut got = 0;
    while got < want {
        match f.read(&mut buf[got..]) {
            Ok(0) => break,
            Ok(n) => got += n,
            Err(e) => {
                say!("libra2-linux: sync: cannot read {}: {e}", path.display());
                return None;
            }
        }
    }
    if got < want {
        say!(
            "libra2-linux: sync: {} gave {got} bytes and not {want}, so this device has no id",
            path.display()
        );
        return None;
    }
    Some(crate::md5::to_hex(&buf))
}

// --------------------------------------------------------- the device's name

/// The one file on this image the product is named in.
///
/// THE SAME FILE THE SPLASH, THE USB PRODUCT STRING AND THE mDNS NAME READ,
/// and it is read AT RUN TIME for the same reason all three read it then: the
/// product is named in one place and a rename is that file and a reboot. The
/// name this device gives the sync server, and the name it gives calibre, are
/// both this.
pub const NAME_FILE: &str = "/usr/share/libra2-linux/os-name";

/// What to call this device when the file cannot be read.
///
/// Not a product name, deliberately: it is the name of the thing the device
/// is, which is true whatever the image is called, and it keeps a name out of
/// a shipping file (`tests/36-splash.sh` holds that line).
pub const UNNAMED_DEVICE: &str = "a reader";

/// The device's name, read now.
pub fn device_name() -> String {
    device_name_from(Path::new(&std::env::var("LIBRA2_NAME_FILE").unwrap_or_else(|_| {
        NAME_FILE.to_string()
    })))
}

pub fn device_name_from(path: &Path) -> String {
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let name = text.trim();
            if name.is_empty() {
                UNNAMED_DEVICE.to_string()
            } else {
                name.to_string()
            }
        }
        Err(_) => UNNAMED_DEVICE.to_string(),
    }
}

// ----------------------------------------------------------- what is pushed

/// One book's position, as the server keeps it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Progress {
    /// KOReader's `util.partialMD5` of the file, which is what names the book.
    pub document: String,
    /// The position. For a reflowable book that is a crengine xpointer, which
    /// is what this reader keeps and what KOReader's rolling mode sends.
    pub progress: String,
    /// How far through, 0 to 1.
    pub percentage: f64,
    /// The device's own name, read from the os-name file at run time.
    pub device: String,
    pub device_id: String,
    /// When the server recorded it. Only ever set by the server: a pull fills
    /// it in and a push leaves it at zero.
    pub timestamp: i64,
}

/// KOReader's `Math.roundPercent`: `math.floor(percent * 10000) / 10000`.
///
/// Held here rather than left to the JSON writer, because the server compares
/// percentages and two clients that rounded differently would disagree about
/// whether a book had moved.
pub fn round_percent(p: f64) -> f64 {
    if !p.is_finite() {
        return 0.0;
    }
    let clamped = p.clamp(0.0, 1.0);
    (clamped * 10_000.0).floor() / 10_000.0
}

/// How far through a book a page number is.
///
/// Page 1 of 100 is 1%, not 0: the reader has read a page. That is
/// `current_page / number_of_pages`, which is KOReader's own
/// `ReaderRolling:getLastPercent` in page mode.
pub fn percent_of(page: usize, pages: usize) -> f64 {
    if pages == 0 {
        return 0.0;
    }
    round_percent(page as f64 / pages as f64)
}

/// The body of a `PUT /syncs/progress`, as JSON.
///
/// Composed HERE and handed to the helper as a file, rather than assembled in
/// the helper: a position string is a path into a document tree with brackets
/// and slashes in it, and quoting that correctly in POSIX sh for curl is
/// exactly the kind of job that works until somebody's book has an apostrophe
/// in a chapter title. serde_json escapes it once, properly.
///
/// `metadata` is deliberately absent: KOReader's own `send_metadata` defaults
/// to off, and it is the book's title and author, which is a reader's library
/// sent to a server that does not need it to file a position.
pub fn push_body(p: &Progress) -> String {
    let value = serde_json::json!({
        "document": p.document,
        "progress": p.progress,
        "percentage": round_percent(p.percentage),
        "device": p.device,
        "device_id": p.device_id,
    });
    value.to_string()
}

/// The body of a `POST /users/create`.
///
/// The `password` field carries the MD5 and not the password, which is
/// KOReader's own `doRegister`: `local userkey = md5(password)` and then
/// `client:register(username, userkey)`. So an account made on this device and
/// an account made in KOReader are the same account with the same key.
pub fn register_body(username: &str, userkey: &str) -> String {
    serde_json::json!({ "username": username, "password": userkey }).to_string()
}

/// What the server said when it was asked for a book's progress.
///
/// `None` for a document it has never heard of, which the server answers with
/// a body carrying no percentage - KOReader reads exactly that case as "No
/// progress found for this document".
pub fn parse_progress(body: &str) -> Option<Progress> {
    let value: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            say!("libra2-linux: sync: the server's answer is not JSON: {e}");
            return None;
        }
    };
    let object = value.as_object()?;
    // The percentage is the field KOReader tests for, because a body for an
    // unknown document has everything else in it and not that.
    let percentage = object.get("percentage")?.as_f64()?;
    Some(Progress {
        document: string_of(object.get("document")),
        progress: string_of(object.get("progress")),
        percentage,
        device: string_of(object.get("device")),
        device_id: string_of(object.get("device_id")),
        timestamp: object.get("timestamp").and_then(|v| v.as_i64()).unwrap_or(0),
    })
}

/// A message the server sent instead of an answer, for the band to draw.
pub fn parse_message(body: &str) -> String {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return String::new();
    };
    value.get("message").and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
}

fn string_of(v: Option<&serde_json::Value>) -> String {
    v.and_then(|v| v.as_str()).unwrap_or("").to_string()
}

// ------------------------------------------------- is the server ahead of us

/// What a pull turned out to mean.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Pulled {
    /// The server has never heard of this book.
    Unknown,
    /// The position on the server is this device's own, come back.
    Ours,
    /// The server agrees with where we are.
    Same,
    /// The server's record is older than this device's. Nothing is asked: a
    /// reader who has read on past what another device knows about does not
    /// want to be offered a page they have already turned.
    Behind,
    /// Somewhere else is further on, and the reader was asked about this exact
    /// position before and said Not now.
    Declined,
    /// Somewhere else is further on. Ask.
    Ahead,
}

/// Which of the six a pull is.
///
/// `here` is the position this device has, `moved_at` is when this device last
/// moved in this book, and `declined` is the remote position the reader last
/// said Not now to (empty when they never have).
///
/// THE COMPARISON IS ON TIME AND NOT ON PERCENTAGE, and that is KOReader's own
/// choice for its own reason: a percentage is a number about a layout, and two
/// readers with different margins disagree about it for the same page. The
/// server stamps every push, so "which of us moved last" is a question with an
/// answer. A server too old to send a timestamp falls back to the percentage,
/// which is what KOReader falls back to in the same place.
pub fn judge(
    remote: &Progress,
    ours: &str,
    our_percent: f64,
    moved_at: i64,
    our_device_id: &str,
    declined: &str,
) -> Pulled {
    if remote.progress.is_empty() {
        return Pulled::Unknown;
    }
    if !our_device_id.is_empty() && remote.device_id == our_device_id {
        return Pulled::Ours;
    }
    if remote.progress == ours {
        return Pulled::Same;
    }
    let ahead = if remote.timestamp > 0 && moved_at > 0 {
        remote.timestamp > moved_at
    } else {
        round_percent(remote.percentage) > round_percent(our_percent)
    };
    if !ahead {
        return Pulled::Behind;
    }
    if !declined.is_empty() && declined == remote.progress {
        return Pulled::Declined;
    }
    Pulled::Ahead
}

// ------------------------------------------------------------- the two words

/// The heading of the sheet, which is a label and not the question.
///
/// Stock's own shape for this dialog: `fb-115924` heads its delete
/// confirmation with what the thing is and asks the question underneath
/// (`libra2-reader/src/select.rs`).
pub const ASK_HEADING: &str = "Reading progress";

/// The question, with the page and the device in it.
///
/// A PAGE NUMBER AND NOT A PERCENTAGE. The server keeps a percentage and a
/// position; the position is an xpointer, which this reader can resolve to a
/// page in this reader's own type at this reader's own size, and a page number
/// is the only one of the three a person can act on.
pub fn ask_body(page: usize, device: &str) -> String {
    let who = if device.trim().is_empty() { UNNAMED_DEVICE } else { device.trim() };
    format!("Continue from page {page} on {who}? Not now leaves this book where it is.")
}

// ------------------------------------------------------------ the last sync

/// What happened the last time this device talked to the server.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct LastSync {
    /// Seconds since the epoch, or 0 for a device that never has.
    pub at: i64,
    /// `push` or `pull`.
    pub what: String,
    pub ok: bool,
}

impl LastSync {
    pub fn parse(text: &str) -> LastSync {
        let mut s = LastSync::default();
        for (k, v) in pairs(text) {
            match k.as_str() {
                "at" => s.at = v.parse().unwrap_or(0),
                "what" => s.what = v,
                "ok" => s.ok = v == "yes",
                other => {
                    say!("libra2-linux: sync: {other}= is not a state key - ignored");
                }
            }
        }
        s
    }

    pub fn render(&self) -> String {
        format!(
            "# libra2-linux: when this device last talked to the sync server.\n\
             at={}\nwhat={}\nok={}\n",
            self.at,
            self.what,
            if self.ok { "yes" } else { "no" }
        )
    }

    pub fn load_from(path: &Path) -> LastSync {
        match std::fs::read_to_string(path) {
            Ok(text) => LastSync::parse(&text),
            Err(_) => LastSync::default(),
        }
    }

    /// Written and renamed, like everything else on the card. A failure here
    /// is one line in the log: a reader whose page synced fine should not be
    /// told off because a timestamp would not write.
    pub fn save_to(&self, path: &Path) {
        let Some(parent) = path.parent() else { return };
        if let Err(e) = std::fs::create_dir_all(parent) {
            say!("libra2-linux: sync: cannot make {}: {e}", parent.display());
            return;
        }
        let temp = path.with_extension("state.new");
        if let Err(e) = std::fs::write(&temp, self.render().as_bytes()) {
            say!("libra2-linux: sync: cannot write {}: {e}", temp.display());
            return;
        }
        if let Err(e) = std::fs::rename(&temp, path) {
            say!("libra2-linux: sync: cannot put {} in place: {e}", path.display());
            let _ = std::fs::remove_file(&temp);
        }
    }

    /// The line the page draws under the switch.
    ///
    /// `now` is passed in rather than read, so that the sentence is a function
    /// of two numbers and a test can walk every branch of it.
    pub fn line(&self, now: i64) -> String {
        if self.at == 0 {
            return "This device has not synced yet.".to_string();
        }
        let what = if self.what == "pull" { "checked" } else { "synced" };
        let ago = ago(now.saturating_sub(self.at));
        if self.ok {
            format!("Last {what} {ago}.")
        } else {
            format!("Last tried {ago}, and the server did not answer.")
        }
    }
}

/// How long ago, in the words a person uses.
///
/// The bands are the ones a reader can act on: a sync a moment ago and a sync
/// yesterday are different facts, and a sync 4,271 seconds ago is not a fact
/// anybody wants. A negative number is a clock that moved, which happens on
/// this device every time it gets the time off the network, and it says so
/// rather than printing a time in the future.
pub fn ago(seconds: i64) -> String {
    if seconds < 0 {
        return "at a time this device no longer agrees with".to_string();
    }
    if seconds <= 90 {
        return "a moment ago".to_string();
    }
    // Each band is left as soon as ROUNDING would carry it into the next one,
    // so nothing ever reads "60 minutes ago" or "24 hours ago".
    let minutes = (seconds + 30) / 60;
    if minutes < 60 {
        return format!("{minutes} minute{} ago", plural(minutes));
    }
    let hours = (seconds + 1800) / 3600;
    if hours < 24 {
        return format!("{hours} hour{} ago", plural(hours));
    }
    let days = (seconds + 43_200) / 86_400;
    format!("{days} day{} ago", plural(days))
}

fn plural(n: i64) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

// --------------------------------------------------------------- the page

/// What a value the page has not got yet says.
pub const NOT_SET: &str = "Not set";

/// The three things a reader types on the Reading progress sync page.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Server,
    Username,
    Password,
}

impl Field {
    pub const ALL: [Field; 3] = [Field::Server, Field::Username, Field::Password];

    /// The word the page sends and this reads back, so `.slint` carries no
    /// vocabulary of its own.
    pub fn as_str(self) -> &'static str {
        match self {
            Field::Server => "server",
            Field::Username => "username",
            Field::Password => "password",
        }
    }

    pub fn parse(word: &str) -> Option<Field> {
        Field::ALL.iter().copied().find(|f| f.as_str() == word)
    }

    /// The row's label.
    pub fn label(self) -> &'static str {
        match self {
            Field::Server => "Server:",
            Field::Username => "User name:",
            Field::Password => "Password:",
        }
    }

    /// The question at the top of the sheet.
    pub fn title(self) -> &'static str {
        match self {
            Field::Server => "Which sync server?",
            Field::Username => "What user name?",
            Field::Password => "What password?",
        }
    }

    /// What the sheet opens with in the field.
    ///
    /// THE PASSWORD OPENS EMPTY, and it has to: this device does not have it.
    /// What it keeps is the MD5, which is what the protocol sends, and there
    /// is no way back from that to what somebody typed - which is the whole
    /// point of keeping it rather than the password.
    pub fn opens_with(self, a: &Account) -> String {
        match self {
            Field::Server => a.server.clone(),
            Field::Username => a.username.clone(),
            Field::Password => String::new(),
        }
    }
}

/// Where a candidate account and a composed body are written for the helper.
///
/// tmpfs. `/run` where there is one and `/var/run` where there is not, which
/// is the choice `S40libra2-wifi`, `pm` and `/usr/sbin/libra2-share-wifi` all
/// make and for their reason: the stock Kobo rootfs has no `/run`, and these
/// programs are run by hand on one while a build is being tested.
pub fn scratch_dir() -> PathBuf {
    crate::platform::storage::RuntimePaths::from_env().sync
}

/// A server address a reader typed, tidied but not corrected.
///
/// Whitespace off, and a bare host given the scheme the default server uses,
/// because "sync.koreader.rocks" is what somebody types and is not a URL. What
/// it does NOT do is guess a port or a path: a self-hosted koreader-sync is on
/// whatever port its owner put it on, and inventing one would produce a
/// refusal about a machine that was answering perfectly well somewhere else.
pub fn tidy_server(typed: &str) -> String {
    let typed = typed.trim().trim_end_matches('/');
    if typed.is_empty() {
        return DEFAULT_SERVER.to_string();
    }
    if typed.starts_with("http://") || typed.starts_with("https://") {
        return typed.to_string();
    }
    format!("https://{typed}")
}

/// The word on the sheet's own commit key.
///
/// `Save` and not `Go`: what a press does is put a value into the form, and
/// the two rows underneath are what send anything anywhere.
pub const COMMIT_WORD: &str = "Save";

/// The words on the two rows that do something, and the labels beside them.
///
/// BOTH ROWS CHANGE WITH THE STATE, and neither disappears. "Already have an
/// account: Log out" is a row that reads wrongly at the one moment it matters,
/// and the answer to that is a label that says which case this is rather than
/// a row that goes away - a page whose rows come and go is a page a reader has
/// to learn twice.
pub const REGISTER_WORD: &str = "Register";
pub const LOGIN_WORD: &str = "Log in";
pub const LOGOUT_WORD: &str = "Log out";

pub fn register_label(logged_in: bool) -> &'static str {
    if logged_in {
        "Another account:"
    } else {
        "New here:"
    }
}

pub fn login_label(logged_in: bool) -> &'static str {
    if logged_in {
        "Signed in:"
    } else {
        "Already have an account:"
    }
}

/// What the page says when the switch is pressed with nobody logged in.
///
/// The switch takes a press in every state of this page (DEVIATIONS 242): what
/// happens with no account is this sentence, which is a page that answers
/// rather than a control that ignores a finger.
pub const NO_ACCOUNT: &str =
    "There is no account yet, so there is nothing to share progress with. Set a user name and      a password, then Log in or Register.";

/// And when a reader asks to log in with half an account.
pub const HALF_AN_ACCOUNT: &str =
    "A user name and a password are both needed. Set the one that is missing and try again.";

/// What is said after a log out.
pub const LOGGED_OUT: &str =
    "Logged out. This device keeps its own pages and shares nothing until somebody logs in      again.";

// ------------------------------------------------------------ running it

/// What one run of the helper was asked for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Job {
    /// Make an account.
    Register,
    /// Check a user name and a key.
    Auth,
    /// Send this device's position for one book.
    Push,
    /// Ask for one book's position.
    Pull,
}

impl Job {
    pub fn word(self) -> &'static str {
        match self {
            Job::Register => "register",
            Job::Auth => "auth",
            Job::Push => "push",
            Job::Pull => "pull",
        }
    }
}

/// How long the reader waits for one call before giving up on it.
///
/// KOReader's own `PROGRESS_TIMEOUTS` are two seconds to connect and five in
/// total, and the comment above them says why: "Set *very* tight timeouts to
/// avoid blocking for too long". A reader turning a page must not wait on a
/// network, so the helper is given the same budget and the answer, when it
/// comes, is late rather than blocking.
pub const PROGRESS_TIMEOUT: Duration = Duration::from_secs(5);

/// And the longer one for a login, which a person is watching.
pub const AUTH_TIMEOUT: Duration = Duration::from_secs(10);

/// At most one push a minute while a reader is turning pages.
///
/// The brief's number. It is a floor on the interval and not a schedule:
/// nothing is pushed at all unless a page was turned, and a park and an exit
/// push whatever the clock says, because those are the moments the other
/// device is about to be picked up.
pub const PUSH_EVERY: Duration = Duration::from_secs(60);

/// Start one run of the helper.
///
/// Stdin is null and both streams are piped, `share::spawn`'s shape: the
/// helper answers in `key<TAB>value` lines on stdout and refuses in sentences
/// on stderr, and the two are drawn differently.
pub fn spawn(helper: &str, account: &Path, job: Job, args: &[String]) -> std::io::Result<Child> {
    Command::new(helper)
        .arg(job.word())
        .args(args)
        .env(ACCOUNT_VAR, account)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
}

/// Run it and wait. The reader uses this: it has no event loop to hang a child
/// off and the timeouts above are what keep the wait short.
pub fn run(
    helper: &str,
    account: &Path,
    job: Job,
    args: &[String],
) -> Result<(bool, String, String), String> {
    let child = spawn(helper, account, job, args)
        .map_err(|e| format!("cannot run {helper} {}: {e}", job.word()))?;
    let out = child
        .wait_with_output()
        .map_err(|e| format!("cannot collect {helper} {}: {e}", job.word()))?;
    Ok((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// The two lines the helper answers with.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Answer {
    /// The HTTP status, or 0 when the request never got that far.
    pub status: u16,
    /// The server's own body, whole and unread.
    pub body: String,
}

pub fn parse_answer(stdout: &str) -> Answer {
    let mut a = Answer::default();
    for line in stdout.lines() {
        let Some((key, value)) = line.split_once('\t') else {
            if !line.trim().is_empty() {
                say!("libra2-linux: sync: answer line has no tab in it: {line:?}");
            }
            continue;
        };
        match key {
            "status" => match value.trim().parse::<u16>() {
                Ok(n) => a.status = n,
                Err(_) => say!("libra2-linux: sync: status {value:?} is not a number"),
            },
            "body" => a.body = value.to_string(),
            other => say!("libra2-linux: sync: {other:?} is not an answer key"),
        }
    }
    a
}

/// The helper's own last sentence, which is why it refused.
///
/// `update::last_sentence`'s job, written out here rather than reached for,
/// because this module is pulled into the reader and `libra2-launcher/src/update.rs` is the
/// launcher's whole updater.
pub fn reason(stderr: &str, fallback: &str) -> String {
    let last = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter_map(|l| l.strip_prefix(PREFIX).or(Some(l)))
        .next_back();
    match last {
        Some(line) if !line.is_empty() => sentence(line),
        _ => fallback.to_string(),
    }
}

/// A line with a capital at the front and a full stop at the end.
pub fn sentence(line: &str) -> String {
    let line = line.trim();
    if line.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(line.len() + 1);
    let mut chars = line.chars();
    if let Some(first) = chars.next() {
        out.extend(first.to_uppercase());
        out.push_str(chars.as_str());
    }
    if !out.ends_with('.') && !out.ends_with('!') && !out.ends_with('?') {
        out.push('.');
    }
    out
}

// ------------------------------------------------------- what a status means

/// The sentence a status code is worth to a reader.
///
/// The server's own `message` is preferred wherever it sent one - it is
/// written for a person and it is more specific than a number - and these are
/// what stands in when it did not.
pub fn status_sentence(job: Job, status: u16) -> String {
    match (job, status) {
        (Job::Register, 201) => "That account is ready to use.".to_string(),
        (Job::Register, 402) => {
            "That user name is taken. Try another one, or log in with the password you \
             already have."
                .to_string()
        }
        (Job::Auth, 200) => "Logged in.".to_string(),
        (_, 401) => {
            "That user name and password were not accepted. Check them and try again."
                .to_string()
        }
        (Job::Push, 200) | (Job::Push, 202) => "Progress sent.".to_string(),
        (Job::Pull, 200) => "Progress checked.".to_string(),
        (_, 0) => "The sync server could not be reached. Check the connection and try again."
            .to_string(),
        (_, code) => format!("The sync server answered {code}, which this device cannot use."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_joins_a_path_exactly_once() {
        assert_eq!(
            endpoint("https://sync.koreader.rocks:443", PATH_AUTH),
            "https://sync.koreader.rocks:443/users/auth"
        );
        assert_eq!(
            endpoint("https://sync.koreader.rocks:443/", PATH_AUTH),
            "https://sync.koreader.rocks:443/users/auth"
        );
        assert_eq!(endpoint("  http://max.local:8080///  ", PATH_AUTH), "http://max.local:8080/users/auth");
        assert_eq!(
            endpoint(DEFAULT_SERVER, PATH_GET_PROGRESS) + "abc",
            "https://sync.koreader.rocks:443/syncs/progress/abc"
        );
    }

    #[test]
    fn the_four_paths_are_the_ones_koreaders_api_json_names() {
        // plugins/kosync.koplugin/api.json, read on 5 September 2026.
        assert_eq!(PATH_REGISTER, "/users/create");
        assert_eq!(PATH_AUTH, "/users/auth");
        assert_eq!(PATH_PUT_PROGRESS, "/syncs/progress");
        assert_eq!(PATH_GET_PROGRESS, "/syncs/progress/");
        assert_eq!(HEADER_USER, "x-auth-user");
        assert_eq!(HEADER_KEY, "x-auth-key");
        assert_eq!(HEADER_ACCEPT, "application/vnd.koreader.v1+json");
        assert_eq!(DEFAULT_SERVER, "https://sync.koreader.rocks:443");
    }

    #[test]
    fn an_account_round_trips() {
        let a = Account {
            server: "http://max.local:7200".to_string(),
            username: "justin".to_string(),
            userkey: crate::md5::hex(b"hunter2"),
            device_id: "0123456789abcdef0123456789abcdef".to_string(),
            on: true,
        };
        assert_eq!(Account::parse(&a.render()), a);
    }

    #[test]
    fn a_missing_account_is_the_public_server_and_nobody_logged_in() {
        let a = Account::parse("");
        assert_eq!(a.server, DEFAULT_SERVER);
        assert!(!a.logged_in());
        assert!(!a.syncing());
        assert!(!a.on);
    }

    #[test]
    fn an_account_with_no_key_is_not_logged_in() {
        let a = Account::parse("username=justin\nsync=on\n");
        assert!(!a.logged_in());
        assert!(!a.syncing(), "the switch alone is not an account");
    }

    #[test]
    fn the_switch_alone_stops_a_logged_in_device_syncing() {
        let a = Account::parse("username=justin\nuserkey=aa\nsync=off\n");
        assert!(a.logged_in());
        assert!(!a.syncing());
    }

    #[test]
    fn an_empty_server_line_is_the_default_and_not_an_empty_address() {
        assert_eq!(Account::parse("server=\n").server, DEFAULT_SERVER);
    }

    #[test]
    fn the_password_never_reaches_the_file() {
        let a = Account {
            userkey: crate::md5::hex(b"hunter2"),
            username: "justin".to_string(),
            ..Account::default()
        };
        let text = a.render();
        assert!(!text.contains("hunter2"), "{text}");
        assert!(text.contains(&crate::md5::hex(b"hunter2")));
    }

    #[test]
    fn a_registration_body_carries_the_key_and_not_the_password() {
        let key = crate::md5::hex(b"hunter2");
        let body = register_body("justin", &key);
        assert!(!body.contains("hunter2"));
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["username"], "justin");
        assert_eq!(v["password"], key);
    }

    #[test]
    fn a_name_with_a_quote_in_it_survives_being_composed() {
        let body = register_body("o\"brien\\", "aa");
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["username"], "o\"brien\\");
    }

    #[test]
    fn a_push_body_is_the_five_fields_the_protocol_asks_for() {
        let p = Progress {
            document: "8c6e1c5eb3e0159034eea8c5b32daf2e".to_string(),
            progress: "/body/DocFragment[2]/body/p[17]/text()[1].104".to_string(),
            percentage: 0.123456789,
            device: "a reader".to_string(),
            device_id: "ab".to_string(),
            timestamp: 99,
        };
        let v: serde_json::Value = serde_json::from_str(&push_body(&p)).unwrap();
        assert_eq!(v["document"], p.document);
        assert_eq!(v["progress"], p.progress);
        assert_eq!(v["percentage"], 0.1234);
        assert_eq!(v["device"], "a reader");
        assert_eq!(v["device_id"], "ab");
        // The server stamps it, so it is never sent.
        assert!(v.get("timestamp").is_none());
        // KOReader's own send_metadata is off by default, and a position needs
        // none of it.
        assert!(v.get("metadata").is_none());
    }

    #[test]
    fn a_position_with_brackets_in_it_survives_being_composed() {
        let p = Progress {
            progress: "/body/DocFragment[2]/body/\"p\"[17]\\/text()".to_string(),
            document: "d".to_string(),
            ..Progress::default()
        };
        let v: serde_json::Value = serde_json::from_str(&push_body(&p)).unwrap();
        assert_eq!(v["progress"], p.progress);
    }

    #[test]
    fn the_percentage_is_truncated_the_way_koreader_truncates_it() {
        // Math.roundPercent: math.floor(percent * 10000) / 10000.
        assert_eq!(round_percent(0.123456789), 0.1234);
        assert_eq!(round_percent(0.99999), 0.9999);
        assert_eq!(round_percent(1.0), 1.0);
        assert_eq!(round_percent(0.0), 0.0);
        // Out of range and not a number are answers rather than panics.
        assert_eq!(round_percent(-1.0), 0.0);
        assert_eq!(round_percent(2.0), 1.0);
        assert_eq!(round_percent(f64::NAN), 0.0);
    }

    #[test]
    fn the_first_page_of_a_hundred_is_one_per_cent_and_not_none() {
        assert_eq!(percent_of(1, 100), 0.01);
        assert_eq!(percent_of(100, 100), 1.0);
        assert_eq!(percent_of(0, 100), 0.0);
        // A book the engine has not laid out yet cannot be a division.
        assert_eq!(percent_of(5, 0), 0.0);
    }

    #[test]
    fn the_servers_answer_is_read() {
        let body = r#"{"document":"abc","progress":"/body/DocFragment[3]",
            "percentage":0.42,"device":"Kobo_io","device_id":"zz","timestamp":1757030000}"#;
        let p = parse_progress(body).unwrap();
        assert_eq!(p.document, "abc");
        assert_eq!(p.progress, "/body/DocFragment[3]");
        assert_eq!(p.percentage, 0.42);
        assert_eq!(p.device, "Kobo_io");
        assert_eq!(p.device_id, "zz");
        assert_eq!(p.timestamp, 1_757_030_000);
    }

    #[test]
    fn a_book_the_server_has_never_heard_of_is_no_answer_and_not_a_failure() {
        assert_eq!(parse_progress(r#"{"document":"abc"}"#), None);
        assert_eq!(parse_progress(""), None);
        assert_eq!(parse_progress("not json at all"), None);
        assert_eq!(parse_progress("[]"), None);
    }

    #[test]
    fn a_server_too_old_to_stamp_still_answers() {
        let p = parse_progress(r#"{"document":"a","progress":"x","percentage":0.5}"#).unwrap();
        assert_eq!(p.timestamp, 0);
    }

    #[test]
    fn the_servers_own_message_is_preferred_to_ours() {
        assert_eq!(parse_message(r#"{"message":"Username is taken."}"#), "Username is taken.");
        assert_eq!(parse_message("{}"), "");
        assert_eq!(parse_message("nonsense"), "");
    }

    fn remote(progress: &str, percent: f64, stamp: i64, id: &str) -> Progress {
        Progress {
            document: "d".to_string(),
            progress: progress.to_string(),
            percentage: percent,
            device: "Kobo_io".to_string(),
            device_id: id.to_string(),
            timestamp: stamp,
        }
    }

    #[test]
    fn our_own_push_coming_back_is_never_a_question() {
        let r = remote("/x", 0.9, 2000, "us");
        assert_eq!(judge(&r, "/here", 0.1, 1000, "us", ""), Pulled::Ours);
    }

    #[test]
    fn a_server_that_agrees_with_us_asks_nothing() {
        let r = remote("/here", 0.9, 2000, "them");
        assert_eq!(judge(&r, "/here", 0.1, 1000, "us", ""), Pulled::Same);
    }

    #[test]
    fn a_server_that_is_behind_us_asks_nothing() {
        let r = remote("/x", 0.2, 1000, "them");
        assert_eq!(judge(&r, "/here", 0.9, 2000, "us", ""), Pulled::Behind);
    }

    #[test]
    fn a_server_that_is_ahead_of_us_is_a_question() {
        let r = remote("/x", 0.9, 2000, "them");
        assert_eq!(judge(&r, "/here", 0.1, 1000, "us", ""), Pulled::Ahead);
    }

    #[test]
    fn the_same_offer_is_not_made_twice() {
        let r = remote("/x", 0.9, 2000, "them");
        assert_eq!(judge(&r, "/here", 0.1, 1000, "us", "/x"), Pulled::Declined);
        // And a DIFFERENT position from the same device is asked about again,
        // which is what "until the next remote change" means.
        let moved = remote("/y", 0.95, 3000, "them");
        assert_eq!(judge(&moved, "/here", 0.1, 1000, "us", "/x"), Pulled::Ahead);
    }

    #[test]
    fn with_no_timestamps_the_percentage_decides() {
        let r = remote("/x", 0.9, 0, "them");
        assert_eq!(judge(&r, "/here", 0.1, 0, "us", ""), Pulled::Ahead);
        let behind = remote("/x", 0.1, 0, "them");
        assert_eq!(judge(&behind, "/here", 0.9, 0, "us", ""), Pulled::Behind);
    }

    #[test]
    fn a_book_the_server_has_no_position_for_is_unknown() {
        let r = remote("", 0.0, 0, "them");
        assert_eq!(judge(&r, "/here", 0.1, 0, "us", ""), Pulled::Unknown);
    }

    #[test]
    fn a_device_with_no_id_yet_still_gets_an_answer() {
        // An id that has not been made cannot match, so nothing is ever
        // mistaken for our own.
        let r = remote("/x", 0.9, 2000, "");
        assert_eq!(judge(&r, "/here", 0.1, 1000, "", ""), Pulled::Ahead);
    }

    #[test]
    fn the_question_names_the_page_and_the_device() {
        assert_eq!(
            ask_body(128, "Kobo_io"),
            "Continue from page 128 on Kobo_io? Not now leaves this book where it is."
        );
        // A device that never named itself is still a device.
        assert_eq!(
            ask_body(3, "  "),
            "Continue from page 3 on a reader? Not now leaves this book where it is."
        );
    }

    #[test]
    fn the_answer_lines_are_read() {
        let a = parse_answer("status\t200\nbody\t{\"a\":1}\n");
        assert_eq!(a.status, 200);
        assert_eq!(a.body, "{\"a\":1}");
    }

    #[test]
    fn an_answer_with_nothing_in_it_is_a_zero_status() {
        assert_eq!(parse_answer(""), Answer::default());
        assert_eq!(parse_answer("rubbish\n"), Answer::default());
        assert_eq!(parse_answer("status\tnope\n"), Answer::default());
    }

    #[test]
    fn a_refusal_is_the_helpers_own_last_sentence() {
        let stderr = "libra2-sync: asking the server\nlibra2-sync: the server did not answer\n";
        assert_eq!(reason(stderr, "fallback"), "The server did not answer.");
        assert_eq!(reason("", "Nothing said why."), "Nothing said why.");
        assert_eq!(reason("   \n", "Nothing said why."), "Nothing said why.");
    }

    #[test]
    fn a_sentence_gets_its_capital_and_its_stop_once() {
        assert_eq!(sentence("logged in"), "Logged in.");
        assert_eq!(sentence("Logged in."), "Logged in.");
        assert_eq!(sentence("really?"), "Really?");
        assert_eq!(sentence(""), "");
    }

    #[test]
    fn every_status_a_call_can_answer_with_has_words() {
        for job in [Job::Register, Job::Auth, Job::Push, Job::Pull] {
            for code in [0u16, 200, 201, 202, 401, 402, 500] {
                let s = status_sentence(job, code);
                assert!(!s.is_empty(), "{job:?} {code}");
                assert!(s.ends_with('.'), "{job:?} {code}: {s}");
            }
        }
    }

    #[test]
    fn the_last_sync_line_says_when_and_whether() {
        let never = LastSync::default();
        assert_eq!(never.line(1_000_000), "This device has not synced yet.");
        let ok = LastSync { at: 1_000_000, what: "push".to_string(), ok: true };
        assert_eq!(ok.line(1_000_030), "Last synced a moment ago.");
        assert_eq!(ok.line(1_000_600), "Last synced 10 minutes ago.");
        let pull = LastSync { at: 1_000_000, what: "pull".to_string(), ok: true };
        assert_eq!(pull.line(1_000_060), "Last checked a moment ago.");
        let bad = LastSync { at: 1_000_000, what: "push".to_string(), ok: false };
        assert_eq!(bad.line(1_003_600), "Last tried 1 hour ago, and the server did not answer.");
    }

    #[test]
    fn the_last_sync_round_trips() {
        let s = LastSync { at: 1_757_000_000, what: "pull".to_string(), ok: false };
        assert_eq!(LastSync::parse(&s.render()), s);
    }

    #[test]
    fn how_long_ago_is_said_in_words_a_person_uses() {
        assert_eq!(ago(0), "a moment ago");
        assert_eq!(ago(90), "a moment ago");
        assert_eq!(ago(91), "2 minutes ago");
        assert_eq!(ago(60), "a moment ago");
        assert_eq!(ago(120), "2 minutes ago");
        assert_eq!(ago(3540), "59 minutes ago");
        // The bands hand over before rounding can print a number nobody says.
        assert_eq!(ago(3570), "1 hour ago");
        assert_eq!(ago(3600), "1 hour ago");
        assert_eq!(ago(5400), "2 hours ago");
        assert_eq!(ago(86_399), "1 day ago");
        assert_eq!(ago(86_400), "1 day ago");
        assert_eq!(ago(86_400 * 3), "3 days ago");
        assert_eq!(ago(-5), "at a time this device no longer agrees with");
        for s in 0..90_000 {
            let line = ago(s);
            assert!(!line.starts_with("60 minute"), "{s}: {line}");
            assert!(!line.starts_with("24 hour"), "{s}: {line}");
        }
    }

    #[test]
    fn a_device_id_is_thirty_two_hex_characters_of_the_kernels_own_randomness() {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-sync-id-{}", std::process::id()));
        std::fs::write(&p, [0xab, 0xcd, 0xefu8, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0])
            .unwrap();
        let id = read_urandom(&p, DEVICE_ID_HEX / 2).unwrap();
        assert_eq!(id.len(), DEVICE_ID_HEX);
        assert_eq!(&id[..8], "abcdef01");
        // A source that cannot fill the buffer is no id at all rather than a
        // short one every device would share.
        std::fs::write(&p, b"tiny").unwrap();
        assert_eq!(read_urandom(&p, DEVICE_ID_HEX / 2), None);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn the_device_name_is_read_from_the_one_file_the_product_is_named_in() {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-sync-name-{}", std::process::id()));
        std::fs::write(&p, "Something\n").unwrap();
        assert_eq!(device_name_from(&p), "Something");
        std::fs::write(&p, "  \n").unwrap();
        assert_eq!(device_name_from(&p), UNNAMED_DEVICE);
        let _ = std::fs::remove_file(&p);
        assert_eq!(device_name_from(&p), UNNAMED_DEVICE);
    }

    /// NO PRODUCT NAME IN THIS FILE. `tests/36-splash.sh` holds the rule for
    /// the image; this holds it for the one module that has to name a device
    /// to two different servers.
    #[test]
    fn the_fallback_name_is_not_a_product_name() {
        assert_eq!(UNNAMED_DEVICE, "a reader");
        assert!(!UNNAMED_DEVICE.to_lowercase().contains("ink"));
        assert_eq!(NAME_FILE, "/usr/share/libra2-linux/os-name");
    }

    #[test]
    fn a_file_written_by_hand_over_usb_still_reads() {
        let a = Account::parse(
            "# somebody's own note\n\n  server = http://max.local:7200  \n\
             username =justin\nnonsense\nwhat=ever\n",
        );
        assert_eq!(a.server, "http://max.local:7200");
        assert_eq!(a.username, "justin");
    }
}

#[cfg(test)] mod account_storage_tests {
    use super::*;
    #[test] fn private_account_replaces_atomically_and_rejects_line_injection() {
        use std::os::unix::fs::PermissionsExt;
        let dir=std::env::temp_dir().join(format!("sync-private-{}",std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path=dir.join("sync.conf");
        let mut a=Account::default();a.username="test".into();a.userkey="test-key".into();
        a.save_to(&path).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,0o600);
        let saved=std::fs::read(&path).unwrap();
        a.username="test\nsync=on".into();assert!(a.save_to(&path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(),saved);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
