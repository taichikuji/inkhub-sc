//! `libra2-calibred` - calibre's wireless device connection, on this device.
//!
//! Round 30, part one. `docs/calibre.md` is the round; `libra2-calibred/src/proto.rs`
//! is the protocol and `libra2-calibred/src/library.rs` is what this device tells
//! calibre it has.
//!
//! # What it is, and what it is not
//!
//! It is a small daemon that finds a calibre on the local network, connects to
//! it, and answers its requests until one of them goes away. It draws nothing,
//! it has no opinion about a page, and it never touches the panel: the SWITCH
//! that starts and stops it is on the Connect over Wi-Fi page and is driven
//! through `/usr/sbin/libra2-calibre`, which is what the launcher runs.
//!
//! **It opens no listening socket.** calibre listens and the device connects,
//! which is the opposite of round 28's file server and is why this file has no
//! equivalent of `docs/wifi-share.md`'s bind rule for a server. What it does
//! have is the same rule for the BROADCAST: the discovery socket is bound to
//! the Wi-Fi address, so nothing goes down the USB gadget link, which is up
//! whenever the cable is plugged in to charge.
//!
//! # Why it is Rust and not shell
//!
//! Every other helper in `mainline/rootfs/usr/sbin` is POSIX sh, and that is
//! the right shape for a program that runs one thing and reads its answer.
//! This is not that: it is a length-prefixed JSON stream over a TCP socket
//! with a UDP handshake in front of it and a raw file transfer in the middle
//! of it, held open for as long as somebody is copying books. busybox ash has
//! no sockets at all, so a shell version would be `nc` plus a framer plus a
//! JSON writer plus a JSON reader written in `sed`, and the one thing this
//! device must not have a bug of its own in is the code reading bytes that
//! arrived over a network. So: a fourth binary out of the launcher's crate,
//! behind the `calibre` cargo feature exactly as the reader and the Files app
//! are behind theirs, sharing the card walk, the book metadata and the
//! reader's own records with the launcher rather than reimplementing them.
//!
//! The WRAPPER is still shell, and it still owns everything a wrapper owns:
//! the layout, the pidfile, the log, the refusals, and the three verbs the
//! page drives.
//!
//! # One sentence on stderr, always
//!
//! The wrapper appends this program's stderr to `calibre.log` on the card. The
//! page draws the STATE FILE instead, which is one sentence rewritten every
//! time this daemon's situation changes - looking, connected, refused - and is
//! the file-is-the-state shape the low-battery card, the orientation file and
//! the residency handshake all have.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// The shared crate's, under the names this file has always used them by.
// NOTHING HERE DRAWS: not one of these modules
// names Slint, a framebuffer or an input node, which is the property that lets
// a daemon share the launcher's card walk and the reader's records rather than
// carrying a second opinion about either.
//
// The long tail of them - bands, geom, settings, zones and the rest - is what
// `libra2-ui/src/store.rs` needs to type-check, and it is exactly the set
// `libra2-reader/tests/reader-pure.rs` already pulls for the same reason. A module is
// type-checked whole, so the names have to resolve, and link-time dead code
// elimination takes back everything this daemon does not call.

// ROUND 37: THE STAMP ON THE FRONT OF EVERY LINE THIS PROGRAM WRITES.
//
// FIRST, and it has to be: `#[macro_use]` puts `say!` in front of every module
// declared after it and of nothing declared before it. `libra2-ui/src/log.rs` says what
// the stamp is and why it is CLOCK_MONOTONIC.
// The shared crate's macros, `say!` above all: `#[macro_use]` on the
// extern crate is what puts it in front of every module of this one,
// exactly as `#[macro_use] mod log;` did when there was one crate.
#[macro_use]
extern crate libra2_ui;
pub use libra2_ui::log;

pub use libra2_ui::files;
pub use libra2_ui::bookmeta;
pub use libra2_ui::md5;
pub use libra2_ui::kosync;
pub use libra2_ui::sha256;
pub use libra2_ui::zones;
pub use libra2_ui::geom;
pub use libra2_ui::speed;
pub use libra2_ui::bands;
pub use libra2_ui::settings;
pub use libra2_ui::typography;
pub use libra2_ui::notes;
pub use libra2_ui::readerface as face;
pub use libra2_ui::conf;
pub use libra2_ui::store;

// And this daemon's own three.
#[allow(dead_code)]
pub mod proto;
#[allow(dead_code)]
pub mod library;
#[allow(dead_code)]
pub mod sha1;

use proto::{Op, Taken};

/// What this device calls itself to calibre.
///
/// `appName` in the initialisation reply and half of `deviceName`. calibre
/// shows it in its own status line, so it has to be a name and not a
/// description.
const APP_NAME: &str = "libra2-linux";

/// What calibre calls the driver, which is a version number of its own.
///
/// `ccVersionNumber` and `version`. calibre compares it against its own
/// `CURRENT_CC_VERSION` only to decide whether the client is too old to talk
/// to; 1 is what a first version is.
const CC_VERSION: i64 = 1;

/// The cover height calibre renders thumbnails at for this device.
///
/// 240, KOReader's own number. This device does not ask calibre for a
/// thumbnail at all - `metadata_json` sends a null one and nothing here reads
/// one back - so it is a shape calibre is told rather than a picture anybody
/// looks at. It is sent because leaving it out makes calibre use its own
/// default of 320 and render bigger pictures for nothing.
const COVER_HEIGHT: i64 = 240;

/// The path length calibre may use for a file name, per extension.
///
/// 37, and the number is calibre's rather than ours: KOReader's plugin carries
/// it with a comment calling it a magic number from calibre. It is what stops
/// calibre composing a name a vfat card cannot store.
const EXTENSION_PATH_LENGTH: i64 = 37;

/// The two exit codes.
const EXIT_FAILED: i32 = 1;

/// Set by SIGTERM and SIGINT. Read at the top of every wait.
static STOPPING: AtomicBool = AtomicBool::new(false);

extern "C" fn on_stop(_sig: libc::c_int) {
    STOPPING.store(true, Ordering::SeqCst);
}

fn stopping() -> bool {
    STOPPING.load(Ordering::SeqCst)
}

/// Install the two handlers WITHOUT `SA_RESTART`.
///
/// The reader's own rule (`libra2-reader/src/app.rs`), and it matters here for the
/// same reason: a blocking read interrupted by a signal has to come back with
/// EINTR rather than being resumed, or a stop would wait for calibre to say
/// something first.
fn install_stop_signals() {
    for sig in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: a zeroed sigaction with a handler and no flags is what the
        // manual page describes, and this runs once before any thread exists.
        unsafe {
            let mut act: libc::sigaction = std::mem::zeroed();
            act.sa_sigaction = on_stop as *const () as usize;
            act.sa_flags = 0;
            libc::sigemptyset(&mut act.sa_mask);
            libc::sigaction(sig, &act, std::ptr::null_mut());
        }
    }
}

// ---------------------------------------------------------------------------
// what this daemon was told

/// Everything the wrapper hands over.
///
/// EVERY PATH COMES FROM THE WRAPPER and none is compiled in, which is
/// `layout.conf`'s rule: the one place a path is written down is that file,
/// `/usr/sbin/libra2-calibre` reads it, and this program is told. It also
/// makes the whole daemon drivable from a test with a tree it built itself.
struct Options {
    /// The books directory, which is both what calibre is shown and where a
    /// book calibre sends lands.
    books: PathBuf,
    /// The launcher's own index, for what a book is called.
    index: PathBuf,
    /// The reader's durable directory, for what has been read.
    data: PathBuf,
    /// One sentence, rewritten whenever this daemon's situation changes.
    state: PathBuf,
    /// Where calibre's own `driveinfo` is kept between connections.
    drive: PathBuf,
    /// The optional file naming a password and the two sync columns.
    conf: PathBuf,
    /// The one file the product is named in.
    name_file: PathBuf,
    /// The address to broadcast from, which is the Wi-Fi interface's.
    bind: Ipv4Addr,
    discovery: Duration,
    retry: Duration,
    packet: usize,
    /// One look and one session, then exit. For the bench and for tests.
    once: bool,
}

const USAGE: &str = "\
usage: libra2-calibred --books DIR --index FILE --data DIR --state FILE
                       --drive FILE --conf FILE --name FILE --bind ADDRESS
                       [--discovery SECONDS] [--retry SECONDS]
                       [--packet BYTES] [--once]

Finds a calibre library on the local network, connects to it, and answers it
until one of them goes away. Writes one sentence into the state file every time
that changes. Every path is given rather than compiled in: /etc/libra2-linux/
layout.conf is the one place they are written down and
/usr/sbin/libra2-calibre is what reads it.
";

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut books = None;
    let mut index = None;
    let mut data = None;
    let mut state = None;
    let mut drive = None;
    let mut conf = None;
    let mut name_file = None;
    let mut bind = None;
    let mut discovery = 3u64;
    let mut retry = 10u64;
    let mut packet = 4096usize;
    let mut once = false;

    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next().cloned().ok_or_else(|| format!("{arg} needs a value after it"))
        };
        match arg.as_str() {
            "--books" => books = Some(PathBuf::from(value()?)),
            "--index" => index = Some(PathBuf::from(value()?)),
            "--data" => data = Some(PathBuf::from(value()?)),
            "--state" => state = Some(PathBuf::from(value()?)),
            "--drive" => drive = Some(PathBuf::from(value()?)),
            "--conf" => conf = Some(PathBuf::from(value()?)),
            "--name" => name_file = Some(PathBuf::from(value()?)),
            "--bind" => {
                let text = value()?;
                bind = Some(
                    text.parse::<Ipv4Addr>()
                        .map_err(|e| format!("--bind {text:?} is not an IPv4 address: {e}"))?,
                );
            }
            "--discovery" => {
                let text = value()?;
                discovery = text.parse().map_err(|e| format!("--discovery {text:?}: {e}"))?;
            }
            "--retry" => {
                let text = value()?;
                retry = text.parse().map_err(|e| format!("--retry {text:?}: {e}"))?;
            }
            "--packet" => {
                let text = value()?;
                packet = text.parse().map_err(|e| format!("--packet {text:?}: {e}"))?;
            }
            "--once" => once = true,
            "-h" | "--help" => return Err(USAGE.to_string()),
            other => return Err(format!("{other:?} is not an option this daemon takes")),
        }
    }
    Ok(Options {
        books: books.ok_or("--books is required")?,
        index: index.ok_or("--index is required")?,
        data: data.ok_or("--data is required")?,
        state: state.ok_or("--state is required")?,
        drive: drive.ok_or("--drive is required")?,
        conf: conf.unwrap_or_default(),
        name_file: name_file.ok_or("--name is required")?,
        bind: bind.ok_or("--bind is required")?,
        discovery: Duration::from_secs(discovery.max(1)),
        retry: Duration::from_secs(retry.max(1)),
        packet: packet.clamp(512, 65_536),
        once,
    })
}

/// The optional file on the card that says the two things this daemon cannot
/// work out for itself.
///
/// ABSENT BY DEFAULT, and that is the point of both keys.
#[derive(Clone, Debug, Default)]
struct Conf {
    /// calibre's own wireless password, when its owner set one.
    password: String,
    /// The calibre column a finished book is recorded in, when the reader has
    /// one. Naming a column their library has not got puts a message box in
    /// front of them, so this device names none until it is told.
    read_column: String,
    read_date_column: String,
}

impl Conf {
    fn load(path: &Path) -> Conf {
        let mut c = Conf::default();
        if path.as_os_str().is_empty() {
            return c;
        }
        let text = match std::fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return c,
            Err(e) => {
                say!("libra2-calibred: cannot read {}: {e}", path.display());
                return c;
            }
        };
        for (k, v) in kosync::pairs(&text) {
            match k.as_str() {
                "password" => c.password = v,
                "read-column" => c.read_column = v,
                "read-date-column" => c.read_date_column = v,
                other => {
                    say!("libra2-calibred: {other}= is not a key this build knows - ignored")
                }
            }
        }
        c
    }
}

// ---------------------------------------------------------------------------
// the sentence the page draws

/// Write one sentence, whole and renamed into place.
///
/// Renamed because the launcher reads this every two seconds while the page is
/// on the glass, and half a sentence on the glass would be worse than a stale
/// one. A failure is one line in the log: a connection that is working must
/// not be brought down because a status line would not write.
fn say(options: &Options, sentence: &str) {
    say!("libra2-calibred: {sentence}");
    let path = &options.state;
    let Some(parent) = path.parent() else { return };
    if let Err(e) = std::fs::create_dir_all(parent) {
        say!("libra2-calibred: cannot make {}: {e}", parent.display());
        return;
    }
    let temp = path.with_extension("state.new");
    if let Err(e) = std::fs::write(&temp, format!("{sentence}\n").as_bytes()) {
        say!("libra2-calibred: cannot write {}: {e}", temp.display());
        return;
    }
    if let Err(e) = std::fs::rename(&temp, path) {
        say!("libra2-calibred: cannot put {} in place: {e}", path.display());
        let _ = std::fs::remove_file(&temp);
    }
}

/// The sentences, all four of them in one place.
const LOOKING: &str = "Looking for calibre on this network.";
const NOT_THERE: &str = "No calibre is answering. In calibre, open Connect/share and press \
                         Start wireless device connection.";
const REFUSED: &str = "calibre would not let this device in. Check the wireless device \
                       password in calibre's own settings.";

fn connected_to(host: &str) -> String {
    if host.trim().is_empty() {
        "Connected to calibre.".to_string()
    } else {
        format!("Connected to calibre on {}.", host.trim())
    }
}

// ---------------------------------------------------------------------------
// finding calibre

/// Broadcast on the five ports and wait for an answer.
///
/// THE SOCKET IS BOUND TO THE Wi-Fi ADDRESS, which is `docs/wifi-share.md`'s
/// bind rule in the only form it can take here. There is no server to bind, so
/// what has to be pinned down is where the BROADCAST leaves from: the USB
/// gadget link is up whenever the cable is plugged in to charge, and a device
/// announcing itself down a charging cable is not something anybody asked for.
///
/// Port 0 and not calibre companion's 8134: this socket sends and then listens
/// for the reply to its own datagram, so the port it is on is whatever the
/// kernel gives it. KOReader binds 8134 because its Lua socket library wants a
/// name; nothing here does.
fn discover(options: &Options) -> Option<(SocketAddr, proto::Found)> {
    let socket = match UdpSocket::bind(SocketAddrV4::new(options.bind, 0)) {
        Ok(s) => s,
        Err(e) => {
            say!(
                "libra2-calibred: cannot open a socket on {}: {e}. Is Wi-Fi still up?",
                options.bind
            );
            return None;
        }
    };
    if let Err(e) = socket.set_broadcast(true) {
        say!("libra2-calibred: this socket will not broadcast: {e}");
        return None;
    }
    // A tenth of a second at a time, so that a stop is acted on promptly and
    // a whole discovery is still bounded by `discovery`.
    if let Err(e) = socket.set_read_timeout(Some(Duration::from_millis(100))) {
        say!("libra2-calibred: cannot bound a read on this socket: {e}");
        return None;
    }

    for port in proto::BROADCAST_PORTS {
        let to = SocketAddrV4::new(Ipv4Addr::BROADCAST, port);
        if let Err(e) = socket.send_to(proto::HELLO, to) {
            // Not fatal: one of the five may be blocked and the others may
            // not, and calibre answers on whichever it is listening on.
            say!("libra2-calibred: cannot ask on port {port}: {e}");
        }
    }

    let until = Instant::now() + options.discovery;
    let mut buf = [0u8; 256];
    while Instant::now() < until {
        if stopping() {
            return None;
        }
        let (n, from) = match socket.recv_from(&mut buf) {
            Ok(pair) => pair,
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                continue
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                say!("libra2-calibred: cannot listen for an answer: {e}");
                return None;
            }
        };
        let line = String::from_utf8_lossy(&buf[..n]).into_owned();
        let Some(found) = proto::parse_hello(&line) else {
            // Somebody else's broadcast. Not worth a word.
            continue;
        };
        let IpAddr::V4(address) = from.ip() else {
            say!("libra2-calibred: an answer arrived over IPv6, which this device has not");
            continue;
        };
        return Some((SocketAddr::from(SocketAddrV4::new(address, found.port)), found));
    }
    None
}

// ---------------------------------------------------------------------------
// the connection

/// Everything one connection holds.
struct Session<'a> {
    options: &'a Options,
    conf: &'a Conf,
    stream: TcpStream,
    /// What has arrived and has not been read as a message yet.
    buf: Vec<u8>,
    /// The library, read once at the start of a connection and again whenever
    /// a book arrives or leaves.
    books: Vec<library::Book>,
    /// How many books calibre still wants full metadata for, and which one is
    /// next. calibre asks for them one at a time through NOOP.
    device_name: String,
    /// True once calibre has said it does not want us any more.
    ejected: bool,
    /// True when calibre refused the password.
    refused: bool,
}

impl Session<'_> {
    fn send(&mut self, op: Op, arg: &serde_json::Value) -> std::io::Result<()> {
        self.stream.write_all(&proto::encode(op, arg))
    }

    fn ok(&mut self, arg: &serde_json::Value) -> std::io::Result<()> {
        self.send(Op::Ok, arg)
    }

    /// Read until there is a whole message, or until this daemon is stopped.
    fn next_message(&mut self) -> Option<Result<proto::Message, proto::Bad>> {
        loop {
            match proto::take(&mut self.buf) {
                Taken::One(m) => return Some(Ok(m)),
                Taken::Bad(bad) => return Some(Err(bad)),
                Taken::More => {}
            }
            if stopping() {
                return None;
            }
            let mut chunk = vec![0u8; self.options.packet];
            match self.stream.read(&mut chunk) {
                Ok(0) => return None,
                Ok(n) => self.buf.extend_from_slice(&chunk[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => {
                    say!("libra2-calibred: the connection to calibre broke: {e}");
                    return None;
                }
            }
        }
    }

    /// Read exactly `want` raw bytes off the wire, buffer first.
    ///
    /// Used by `SEND_BOOK`, which switches the socket out of message mode for
    /// the length of one book. Returns what it managed to read, so a
    /// connection that dies halfway leaves a `.part` this function's caller
    /// removes rather than half a book on the card.
    fn read_raw(&mut self, want: u64, into: &mut std::fs::File) -> std::io::Result<u64> {
        let mut left = want;
        // Whatever the last read over-read is the first of the book's bytes.
        let take = (self.buf.len() as u64).min(left) as usize;
        if take > 0 {
            into.write_all(&self.buf[..take])?;
            self.buf.drain(..take);
            left -= take as u64;
        }
        let mut chunk = vec![0u8; self.options.packet];
        while left > 0 {
            if stopping() {
                break;
            }
            let n = (chunk.len() as u64).min(left) as usize;
            match self.stream.read(&mut chunk[..n]) {
                Ok(0) => break,
                Ok(got) => {
                    into.write_all(&chunk[..got])?;
                    left -= got as u64;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock
                            | std::io::ErrorKind::TimedOut
                            | std::io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(want - left)
    }

    fn rescan(&mut self) {
        self.books = library::scan(&self.options.books, &self.options.index, &self.options.data);
    }
}

/// The initialisation reply, which is where every capability of this device is
/// declared.
///
/// Every field is one calibre reads and acts on, and the value of each is a
/// statement about what this daemon really does rather than a copy of
/// KOReader's table:
///
/// - `canStreamBooks` and `canStreamMetadata`: yes, which is what lets a book
///   list arrive as a stream of messages rather than one enormous one.
/// - `canReceiveBookBinary`: yes, and `read_raw` is it.
/// - `canUseCachedMetadata` and `cacheUsesLpaths`: yes, which is what makes a
///   second connection to the same library cheap.
/// - `canDeleteMultipleBooks`: yes, and `DELETE_BOOK` answers one `OK` per
///   book.
/// - `useUuidFileNames`: NO. calibre would then name files by uuid, and a
///   reader who plugs this card into a computer would find a library of
///   hexadecimal. The name a book lands under is the one calibre's own save
///   template composed, which is what every other device driver does.
/// - `isReadSyncCol` / `isReadDateSyncCol`: only when `calibre.conf` names
///   them. See `Conf`.
fn init_info(options: &Options, conf: &Conf, arg: &serde_json::Value) -> serde_json::Value {
    let device = kosync::device_name_from(&options.name_file);
    let challenge = arg.get("passwordChallenge").and_then(|v| v.as_str()).unwrap_or("");
    let mut extensions = serde_json::Map::new();
    for ext in files::BOOK_EXTS {
        extensions.insert(ext.to_string(), serde_json::Value::from(EXTENSION_PATH_LENGTH));
    }
    let mut info = serde_json::json!({
        "appName": APP_NAME,
        "acceptedExtensions": files::BOOK_EXTS,
        "extensionPathLengths": extensions,
        "cacheUsesLpaths": true,
        "canAcceptLibraryInfo": true,
        "canDeleteMultipleBooks": true,
        "canReceiveBookBinary": true,
        "canSendOkToSendbook": true,
        "canStreamBooks": true,
        "canStreamMetadata": true,
        "canUseCachedMetadata": true,
        "ccVersionNumber": CC_VERSION,
        "coverHeight": COVER_HEIGHT,
        "deviceKind": device,
        "deviceName": device,
        "maxBookContentPacketLen": options.packet,
        "passwordHash": sha1::password_hash(&conf.password, challenge),
        "useUuidFileNames": false,
        "versionOK": true,
    });
    if !conf.read_column.is_empty() {
        info["isReadSyncCol"] = serde_json::Value::from(conf.read_column.as_str());
    }
    if !conf.read_date_column.is_empty() {
        info["isReadDateSyncCol"] = serde_json::Value::from(conf.read_date_column.as_str());
    }
    info
}

/// How many bytes there are on the card, and how many are free.
///
/// `statvfs`, which is the same call `libra2-usb` and the Device information
/// page get their figures from. A filesystem that will not answer reports zero
/// free, which makes calibre refuse to send a book - the safe direction, and
/// the same one `docs/wifi-share.md` takes for every unreadable answer.
fn space(dir: &Path) -> (u64, u64) {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c_path) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else {
        return (0, 0);
    };
    // SAFETY: statvfs fills a struct we own from a path we own.
    let mut out: libc::statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { libc::statvfs(c_path.as_ptr(), &mut out) };
    if rc != 0 {
        say!("libra2-calibred: cannot measure {}", dir.display());
        return (0, 0);
    }
    let unit = if out.f_frsize > 0 { out.f_frsize as u64 } else { out.f_bsize as u64 };
    (out.f_blocks as u64 * unit, out.f_bavail as u64 * unit)
}

/// calibre's own record of which library this device belongs to.
///
/// It sends one with `SET_CALIBRE_DEVICE_INFO` and expects it back in
/// `GET_DEVICE_INFORMATION`, which is how it tells "this is the device I sent
/// those books to" from "this is a device that happens to be on the network".
/// So it is kept on the CARD, beside the launcher's own files, and it survives
/// a p1 flash because it is calibre's record of a reader's library rather than
/// a cache of ours.
fn load_drive(path: &Path) -> serde_json::Value {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
            say!("libra2-calibred: {} is not the record calibre wrote: {e}", path.display());
            serde_json::json!({})
        }),
        Err(_) => serde_json::json!({}),
    }
}

fn save_drive(path: &Path, value: &serde_json::Value) {
    let Some(parent) = path.parent() else { return };
    if let Err(e) = std::fs::create_dir_all(parent) {
        say!("libra2-calibred: cannot make {}: {e}", parent.display());
        return;
    }
    let temp = path.with_extension("json.new");
    if std::fs::write(&temp, value.to_string().as_bytes()).is_err() {
        say!("libra2-calibred: cannot write {}", temp.display());
        return;
    }
    if std::fs::rename(&temp, path).is_err() {
        say!("libra2-calibred: cannot put {} in place", path.display());
        let _ = std::fs::remove_file(&temp);
    }
}

/// Answer calibre until one of us goes away.
fn serve(options: &Options, conf: &Conf, stream: TcpStream, host: &str) -> bool {
    // A second at a time, so that a stop is acted on within a second even
    // while calibre is thinking.
    if let Err(e) = stream.set_read_timeout(Some(Duration::from_secs(1))) {
        say!("libra2-calibred: cannot bound a read on this connection: {e}");
        return false;
    }
    let _ = stream.set_nodelay(true);

    let device = kosync::device_name_from(&options.name_file);
    let mut s = Session {
        options,
        conf,
        stream,
        buf: Vec::new(),
        books: Vec::new(),
        device_name: device,
        ejected: false,
        refused: false,
    };
    s.rescan();
    say!("libra2-calibred: {} book(s) to offer calibre on {host}", s.books.len());

    while let Some(next) = s.next_message() {
        let message = match next {
            Ok(m) => m,
            Err(bad) => {
                say!("libra2-calibred: {bad}, so this connection is closed");
                return false;
            }
        };
        if let Err(e) = handle(&mut s, &message) {
            say!("libra2-calibred: {} could not be answered: {e}", message.op);
            return false;
        }
        if s.ejected || s.refused {
            break;
        }
    }
    s.refused
}

fn handle(s: &mut Session<'_>, m: &proto::Message) -> std::io::Result<()> {
    match m.op {
        Op::GetInitializationInfo => {
            let info = init_info(s.options, s.conf, &m.arg);
            s.ok(&info)
        }
        Op::GetDeviceInformation => {
            let drive = load_drive(&s.options.drive);
            let uuid = drive
                .get("device_store_uuid")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let name = s.device_name.clone();
            s.ok(&serde_json::json!({
                "device_info": {
                    "device_store_uuid": uuid,
                    "device_name": name,
                },
                "version": CC_VERSION,
                "device_version": CC_VERSION,
            }))
        }
        Op::SetCalibreDeviceInfo => {
            save_drive(&s.options.drive, &m.arg);
            s.ok(&serde_json::json!({}))
        }
        Op::SetCalibreDeviceName | Op::SetLibraryInfo => s.ok(&serde_json::json!({})),
        Op::TotalSpace => {
            let (total, _) = space(&s.options.books);
            s.ok(&serde_json::json!({ "total_space_on_device": total }))
        }
        Op::FreeSpace => {
            let (_, free) = space(&s.options.books);
            s.ok(&serde_json::json!({ "free_space_on_device": free }))
        }
        Op::GetBookCount => {
            s.rescan();
            let count = s.books.len();
            s.ok(&serde_json::json!({
                "willStream": true,
                "willScan": true,
                "count": count,
            }))?;
            // ONE MESSAGE A BOOK, which is what `willStream` promised. The
            // priKey is the index in this list and it is what calibre uses to
            // ask for a book's whole metadata a moment later, so it has to
            // stay meaningful for the rest of this connection - which is why
            // `rescan` happens HERE and not on every request.
            for i in 0..count {
                let id = library::id_json(&s.books[i], i);
                s.ok(&id)?;
            }
            Ok(())
        }
        Op::Noop => {
            // Three different messages wear this opcode, and calibre tells
            // them apart by which key is in the argument.
            if m.arg.get("ejecting").and_then(|v| v.as_bool()).unwrap_or(false) {
                s.ejected = true;
                return s.ok(&serde_json::json!({}));
            }
            if let Some(count) = m.arg.get("count").and_then(|v| v.as_i64()) {
                // How many books calibre is about to ask for. Nothing to do
                // but expect them.
                say!("libra2-calibred: calibre wants metadata for {count} book(s)");
                return Ok(());
            }
            if let Some(key) = m.arg.get("priKey").and_then(|v| v.as_i64()) {
                let Some(book) = usize::try_from(key).ok().and_then(|i| s.books.get(i)) else {
                    say!(
                        "libra2-calibred: calibre asked for book {key}, which is not one of \
                         the {} this device offered",
                        s.books.len()
                    );
                    return s.ok(&serde_json::json!({}));
                };
                let meta = library::metadata_json(book);
                return s.ok(&meta);
            }
            // A keep-alive.
            s.ok(&serde_json::json!({}))
        }
        Op::SendBook => send_book(s, &m.arg),
        Op::SendBookMetadata => {
            // calibre telling this device what it thinks a book's metadata is.
            // Nothing is written: what this device shows a reader comes from
            // the book file itself through the launcher's own index, and a
            // second opinion stored beside it would be a second thing that can
            // be wrong. Acknowledged by NOT answering, which is what calibre
            // expects here - it sends these without waiting for a reply.
            Ok(())
        }
        Op::DeleteBook => delete_books(s, &m.arg),
        Op::GetBookFileSegment => send_to_calibre(s, &m.arg),
        Op::DisplayMessage => {
            let kind = m.arg.get("messageKind").and_then(|v| v.as_i64()).unwrap_or(0);
            let said = m.arg.get("message").and_then(|v| v.as_str()).unwrap_or("");
            // 1 is MESSAGE_PASSWORD_ERROR, and it is the one this daemon acts
            // on rather than logs: everything after it would fail, so the
            // connection ends with a sentence a reader can act on.
            if kind == 1 {
                s.refused = true;
                say!("libra2-calibred: calibre refused the password");
            } else if !said.is_empty() {
                say!("libra2-calibred: calibre says: {said}");
            }
            Ok(())
        }
        Op::CalibreBusy => {
            let other = m.arg.get("otherDevice").and_then(|v| v.as_str()).unwrap_or("");
            say!("libra2-calibred: calibre is busy with {other:?}");
            s.ejected = true;
            Ok(())
        }
        // Sent BY a device rather than to one. Reaching here means calibre is
        // speaking a dialect this build does not know, which is worth a line
        // and is not worth closing a working connection over.
        Op::Ok
        | Op::Error
        | Op::BookDone
        | Op::SendBooklists
        | Op::GetBookMetadata => {
            say!("libra2-calibred: calibre sent {}, which a device sends", m.op);
            Ok(())
        }
    }
}

/// Take one book.
///
/// The bytes follow this message immediately and are NOT a message, so the
/// socket leaves message mode for exactly `length` bytes. Written to a
/// neighbour and renamed, which is this tree's rule everywhere: a reader must
/// never be able to catch half a file, and half a book on the card is a book
/// My Library would list and could not open.
fn send_book(s: &mut Session<'_>, arg: &serde_json::Value) -> std::io::Result<()> {
    let lpath = arg.get("lpath").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let length = arg.get("length").and_then(|v| v.as_u64()).unwrap_or(0);
    let this = arg.get("thisBook").and_then(|v| v.as_i64()).unwrap_or(0) + 1;
    let total = arg.get("totalBooks").and_then(|v| v.as_i64()).unwrap_or(1);

    let Some(dest) = library::landing(&s.options.books, &lpath) else {
        say!("libra2-calibred: calibre offered a book at {lpath:?}, which is not a place \
                   on this device");
        return s.send(
            Op::Error,
            &serde_json::json!({
                "message": format!("{lpath} is not a name this device can store a book under"),
            }),
        );
    };

    let (_, free) = space(&s.options.books);
    // A little headroom over the book itself, KOReader's own 128 KiB: a card
    // filled to the last byte is a card nothing else can be written on.
    if free < length + 128 * 1024 {
        say!("libra2-calibred: there is no room for {lpath} ({length} bytes, {free} free)");
        return s.send(
            Op::Error,
            &serde_json::json!({
                "message": format!("There is no room on this device for {lpath}."),
            }),
        );
    }

    if let Some(parent) = dest.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            say!("libra2-calibred: cannot make {}: {e}", parent.display());
            return s.send(
                Op::Error,
                &serde_json::json!({ "message": format!("{lpath} could not be written.") }),
            );
        }
    }
    let part = dest.with_extension("part");
    let mut file = match std::fs::File::create(&part) {
        Ok(f) => f,
        Err(e) => {
            say!("libra2-calibred: cannot write {}: {e}", part.display());
            return s.send(
                Op::Error,
                &serde_json::json!({ "message": format!("{lpath} could not be written.") }),
            );
        }
    };

    // The OK goes FIRST, because it is what tells calibre to start sending.
    let received = s.ok(&serde_json::json!({})).and_then(|()| s.read_raw(length, &mut file));
    drop(file);
    let got = match received {
        Ok(got) => got,
        Err(error) => {
            let _ = std::fs::remove_file(&part);
            return Err(error);
        }
    };
    if got != length {
        let _ = std::fs::remove_file(&part);
        say!(
            "libra2-calibred: {lpath} stopped after {got} of {length} bytes, so nothing was kept"
        );
        return Ok(());
    }
    if let Err(e) = std::fs::rename(&part, &dest) {
        let _ = std::fs::remove_file(&part);
        say!("libra2-calibred: cannot put {} in place: {e}", dest.display());
        return Ok(());
    }
    say!("libra2-calibred: took book {this} of {total}: {} ({length} bytes)", dest.display());
    // The list this connection is answering from has to grow with it, or a
    // DELETE_BOOK in the same session would be about a book this daemon does
    // not know it has.
    s.rescan();
    Ok(())
}

/// Give a book back.
fn send_to_calibre(s: &mut Session<'_>, arg: &serde_json::Value) -> std::io::Result<()> {
    let lpath = arg.get("lpath").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let path = library::landing(&s.options.books, &lpath);
    let file = path.as_ref().and_then(|p| std::fs::File::open(p).ok());
    let (Some(path), Some(mut file)) = (path, file) else {
        // KOReader answers a book it has not got with a NOOP, which is what
        // calibre reads as "nothing follows".
        say!("libra2-calibred: calibre asked for {lpath:?}, which is not on this device");
        return s.send(Op::Noop, &serde_json::json!({}));
    };
    let length = file.metadata().map(|m| m.len()).unwrap_or(0);
    s.ok(&serde_json::json!({ "fileLength": length }))?;
    let mut chunk = vec![0u8; s.options.packet];
    let mut sent = 0u64;
    while sent < length {
        let n = match file.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) => {
                say!("libra2-calibred: cannot read {}: {e}", path.display());
                break;
            }
        };
        s.stream.write_all(&chunk[..n])?;
        sent += n as u64;
    }
    say!("libra2-calibred: sent {sent} of {length} bytes of {}", path.display());
    Ok(())
}

/// Remove the books calibre named, one answer each.
fn delete_books(s: &mut Session<'_>, arg: &serde_json::Value) -> std::io::Result<()> {
    s.ok(&serde_json::json!({}))?;
    let empty = Vec::new();
    let lpaths = arg.get("lpaths").and_then(|v| v.as_array()).unwrap_or(&empty).clone();
    for entry in lpaths {
        let lpath = entry.as_str().unwrap_or("");
        let uuid = s
            .books
            .iter()
            .find(|b| b.lpath == lpath)
            .map(|b| b.uuid.clone())
            .unwrap_or_default();
        match library::landing(&s.options.books, lpath) {
            Some(path) => match std::fs::remove_file(&path) {
                Ok(()) => say!("libra2-calibred: removed {}", path.display()),
                Err(e) => {
                    say!("libra2-calibred: cannot remove {}: {e}", path.display())
                }
            },
            None => say!("libra2-calibred: calibre asked to remove {lpath:?}, which is not \
                               a place on this device"),
        }
        s.ok(&serde_json::json!({ "uuid": uuid }))?;
    }
    s.rescan();
    Ok(())
}

// ---------------------------------------------------------------------------

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    std::process::exit(run(&args));
}

fn run(args: &[String]) -> i32 {
    let options = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            say!("libra2-calibred: {e}");
            return EXIT_FAILED;
        }
    };
    install_stop_signals();

    if let Err(e) = std::fs::create_dir_all(&options.books) {
        say!(
            "libra2-calibred: there is nowhere to put books: {}: {e}",
            options.books.display()
        );
        return EXIT_FAILED;
    }

    loop {
        if stopping() {
            break;
        }
        let conf = Conf::load(&options.conf);
        say(&options, LOOKING);
        match discover(&options) {
            Some((address, found)) => {
                say!(
                    "libra2-calibred: calibre answered from {address} (host {:?})",
                    found.host
                );
                match TcpStream::connect(address) {
                    Ok(stream) => {
                        say(&options, &connected_to(&found.host));
                        let refused = serve(&options, &conf, stream, &found.host);
                        if refused {
                            say(&options, REFUSED);
                            // A password this device cannot answer will not
                            // start answering on its own, so it waits rather
                            // than hammering the library.
                            if !wait(&options, options.retry) {
                                break;
                            }
                        }
                    }
                    Err(e) => {
                        say!("libra2-calibred: cannot connect to {address}: {e}");
                        say(&options, NOT_THERE);
                        if !wait(&options, options.retry) {
                            break;
                        }
                    }
                }
            }
            None => {
                say(&options, NOT_THERE);
                if !wait(&options, options.retry) {
                    break;
                }
            }
        }
        if options.once {
            break;
        }
    }
    say!("libra2-calibred: stopping.");
    // The sentence goes with the daemon: a state file left behind would have
    // the page saying "connected" over a process that is not there.
    let _ = std::fs::remove_file(&options.state);
    0
}

/// Sleep, in tenths, so that a stop is acted on promptly. False when stopped.
fn wait(options: &Options, how_long: Duration) -> bool {
    if options.once {
        return false;
    }
    let until = Instant::now() + how_long;
    while Instant::now() < until {
        if stopping() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    !stopping()
}
