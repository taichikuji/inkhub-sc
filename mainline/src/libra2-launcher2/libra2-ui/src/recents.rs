//! The books Home draws, out of the records our own reader keeps.
//!
//! Round 21. Stock's Home is a row of the books you are in the middle of, a
//! fanned stack over `My Books` and a count, and two cards under a hairline
//! (`~/Downloads/kobostockui/reader2/png/screen_012.png`, measured in
//! `docs/round-21-home.md` section 2). Everything in the first two of those
//! comes from here.
//!
//! # Why it is in the shared crate (round 63)
//!
//! It was `libra2-launcher/src/recents.rs` whole until the Stats app. THREE
//! programs read these records now: the launcher draws Home's row and its
//! Reading stats card from them, `libra2-stats` draws its two pages from the
//! same files, and neither may have a second reading of what a `.home` record
//! means. So this file is the RECORD half - the listing, the recency order,
//! the two menu writes, the device's own totals - and the launcher keeps a
//! module of the same name for the half that is typed against `MainWindow`:
//! the plate cache, the two publishers and the carousel's swipe guard. It is
//! the arrangement round 50 gave `clock`, `twotone` and `weather`, for the
//! same reason.
//!
//! # Where the facts come from, and where they do NOT
//!
//! **Our own reader writes them.** On every open and every park it leaves
//! `<sha>.home` - the same keys `face.conf` carries - in its `LIBRA2_DATA_DIR`
//! on the card, and once per book ever it leaves `<sha>.thumb.pgm`, a 256 by
//! 339 plate, in its `LIBRA2_STATE_DIR` on p1 (`libra2-ui/src/store.rs`). This
//! module lists the records by modification time and reads them, and reads a
//! plate out of the cache for the four it draws.
//!
//! It computes no digest of its own: the STEM of the file is the key, so a
//! `.home`, its `.thumb.pgm` and its `.read` are found by string and the
//! sha256 stays in the one program that has a book to hash.
//!
//! **TWO DIRECTORIES SINCE ROUND 37**, and the split is the app contract's own
//! two classes. A `.home` is the only record that a reader ever opened that
//! book, so it is durable and lives on the card. A plate is a picture the
//! engine can make again out of a book that has not changed, so it is cache
//! and lives on p1 with the powered-off face. A flash costs Home's row its
//! jackets and not its books, and each jacket comes back the next time its
//! book is opened.
//!
//! **Nothing here reads another app's history.** A book read in KOReader does
//! not appear on this row, and that is the ruling rather than a limitation:
//! "every book tapped in My Library uses the default system Reader"
//! (4 September 2026). KOReader's own history is Lua under `KO_HOME` and this
//! launcher has never parsed it.
//!
//! # What can make a book fall off the row, and all of it is ordinary
//!
//! The `.home` file names a book that is no longer on the card - a reader
//! deleted it in My Library, or took the card to a computer. A row that opened
//! a file that is not there would be a tap that does nothing, so the book is
//! skipped and said so once. `Remove` on the long-press menu is the same
//! ending reached deliberately: the record goes and the book does not.
//!
//! # Why this file is a module and not a corner of main.rs
//!
//! The listing, the recency order, the two menu writes and the words on the
//! cards are all arithmetic on files, and every one of them can be walked by
//! `cargo test` against a scratch directory with no panel, no card and no
//! reader. The launcher is left with the moments: publish, tap, menu.

use std::path::{Path, PathBuf};

use crate::face;

/// How many books the row draws, at most.
///
/// Stock shows four across (`docs/plans/round-9e-ui-parity-gaps.md` 3.2, off
/// IMG_2517); `screen_012` shows one, because that unit had one in progress.
pub const SHOWN: usize = 4;

/// How many covers the My Books stack fans.
pub const STACK: usize = 3;

/// How many books the Read carousel can reach (round 39).
///
/// The stock row draws four because four is what fits across the page. The
/// carousel draws one at a time, so the row's own bound would leave a swipe
/// with almost nowhere to go: the brief asks for eight, which is two swipes
/// past the four a reader can already see on the other layout.
pub const CAROUSEL_SHOWN: usize = 8;

/// How many books it takes for the carousel to be a ring (round 39c).
///
/// Three. Below it a ring has nothing to say: with two books the one
/// neighbour would be BOTH the book before the hero and the book after it, so
/// the same cover would be drawn on both sides of the page, and with one there
/// is only the hero. From three up the row closes on itself and every state of
/// it has three covers on the page, which is the mock's own arrangement and
/// what a reader sees on the very first frame.
pub const RING: usize = 3;

/// How many books it takes to fill the wide carousel's FIVE slots (round 39d).
///
/// [`RING`]'s rule counted out to the second neighbour. Five slots need five
/// different books, so a row of four fills four of them and a row of three
/// fills three; the slots that would have to draw a book already on the page
/// are left empty instead, outermost first. A BOOK IS NEVER DRAWN TWICE ON ONE
/// PAGE - two covers of the same jacket at two sizes read as an error, and a
/// tap on one of them could only mean one thing anyway.
pub const WIDE_RING: usize = 5;

/// The suffix on a book's Home record (on the card), and on its thumbnail (in
/// the cache on p1).
///
/// Spelled here and in `libra2-ui/src/store.rs`, which is the program that writes
/// them; `tests/89c-reader.sh` holds the two spellings together, the way it
/// already does for `face.conf` and `cover.pgm`.
pub const HOME_EXT: &str = ".home";
pub const THUMB_EXT: &str = ".thumb.pgm";

/// The reading record the reader keeps per book, whose `finished=` key Mark as
/// finished writes and whose absence is a book nobody has finished.
pub const READ_EXT: &str = ".read";

/// The reader's own settings file, which carries the DEVICE-wide reading
/// record: `read-seconds` is the sum over every book this device has read.
/// `libra2-ui/src/conf.rs` writes it; the Stats card divides one number out of
/// it.
pub const READER_CONF: &str = "reader.conf";

/// One book, as Home needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct Recent {
    /// A Home suggestion with no reading history; never written as a read record.
    pub new: bool,
    /// The digest that names all three of this book's files. It is the handle
    /// the menu acts on, because it is a string the UI can carry and a path is
    /// not.
    pub stem: String,
    pub path: PathBuf,
    pub title: String,
    /// Who wrote it, as the record carries it, and empty for a book whose
    /// metadata says nothing. HOME'S ROW DOES NOT DRAW IT and never has - a
    /// cover, a title and a percentage are what stock puts there - and it is
    /// read all the same since round 63, because the Stats app's book row is
    /// the title with the author under it and this is the pass that already
    /// has the record open.
    pub author: String,
    pub percent: u32,
    pub finished: bool,
    /// When the record was last written, which is when the book was last open.
    pub at: i64,
    /// The 256 by 339 plate, or none for a book whose file carries no artwork.
    pub thumb: Option<face::Grey>,
}

impl Recent {
    /// What goes under the cover: stock's own `14% Read`, or `Finished`.
    ///
    /// Capital R, because that is what the framebuffer shows. The sleeping
    /// face says `14% read` in lower case and keeps saying it: that wording is
    /// `docs/reader-survey/photos.md` 3.6's, measured off a different screen,
    /// and one of them being wrong would be worse than the two differing.
    pub fn read_line(&self) -> String {
        if self.new { return "New".to_string(); }
        if self.finished {
            return "Finished".to_string();
        }
        format!("{}% Read", self.percent.min(100))
    }
}

pub fn home_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}{HOME_EXT}"))
}

pub fn thumb_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}{THUMB_EXT}"))
}

pub fn read_path(dir: &Path, stem: &str) -> PathBuf {
    dir.join(format!("{stem}{READ_EXT}"))
}

/// Every book with a record, newest first.
///
/// `covers` is how many of them to read a thumbnail for, AFTER the sort, and
/// it is a count rather than a flag because that is the only expensive part
/// here: a plate is 86,784 bytes and a card with three hundred books would
/// otherwise have three hundred of them read to draw four. The caller asks for
/// what it draws.
///
/// A book whose file is gone is SKIPPED and said once, per the head of this
/// file. A record that will not parse is skipped the same way: a row with no
/// title and no path is not a book.
pub fn list(dir: &Path, cache: &Path, covers: usize) -> Vec<Recent> {
    let mut out: Vec<Recent> = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return out,
        Err(e) => {
            say!(
                "libra2-launcher2: home: cannot read {}: {e}, so the row is empty",
                dir.display()
            );
            return out;
        }
    };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else { continue };
        let Some(stem) = name.strip_suffix(HOME_EXT) else { continue };
        if stem.is_empty() {
            continue;
        }
        let path = entry.path();
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) => {
                say!("libra2-launcher2: home: cannot read {}: {e}", path.display());
                continue;
            }
        };
        let facts = face::Facts::parse(&text);
        let book = PathBuf::from(&facts.path);
        if facts.path.is_empty() || !book.is_file() {
            say!(
                "libra2-launcher2: home: {} names {:?}, which is not a file here, so that \
                 book is not on the row",
                path.display(),
                facts.path
            );
            continue;
        }
        let at = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let title = if facts.title.trim().is_empty() {
            // A BOOK WITH NO TITLE IS STILL A BOOK. The engine hands back an
            // empty string for one whose metadata says nothing, and the file's
            // own name is what My Library shows for it, so it is what this
            // shows too.
            book.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
        } else {
            facts.title.clone()
        };
        out.push(Recent {
            new: false,
            stem: stem.to_string(),
            path: book,
            title,
            author: facts.author.clone(),
            percent: facts.percent,
            finished: finished(dir, stem),
            at,
            thumb: None,
        });
    }
    // Newest first, and the STEM breaks a tie. vfat keeps mtimes to two
    // seconds, so two books closed in the same breath can carry the same
    // stamp, and an order that depended on readdir would put them in a
    // different place on every boot.
    out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.stem.cmp(&b.stem)));
    // THE PLATES COME OUT OF THE CACHE (round 37), and only for the ones
    // that are drawn: a plate is 86,784 bytes and a card with three hundred
    // books would otherwise have three hundred of them read to draw four.
    for book in out.iter_mut().take(covers) {
        book.thumb = thumb(cache, &book.stem);
    }
    out
}

/// This book's thumbnail, or none.
pub fn thumb(dir: &Path, stem: &str) -> Option<face::Grey> {
    thumb_at(&thumb_path(dir, stem))
}

/// The same, given the path rather than the two halves of it. Round 38's
/// cache has the path already, because that is what its key is made of.
pub fn thumb_at(path: &Path) -> Option<face::Grey> {
    match std::fs::read(path) {
        Ok(bytes) => match face::read_pgm(&bytes) {
            Ok(g) => Some(g),
            Err(e) => {
                say!(
                    "libra2-launcher2: home: {} is not a picture this can read: {e}. The \
                     row draws the book glyph instead.",
                    path.display()
                );
                None
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            say!("libra2-launcher2: home: cannot read {}: {e}", path.display());
            None
        }
    }
}

/// Has this book been read to the end?
///
/// The reader's own `.read` record, whose `finished=` key it sets when a book
/// reaches its last page. No file is a book nobody has finished, which is what
/// every book that has never been read has.
pub fn finished(dir: &Path, stem: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(read_path(dir, stem)) else { return false };
    value_of(&text, "finished").map(|v| v == "yes").unwrap_or(false)
}

/// Mark this book finished, which is the menu's own row.
///
/// THE OTHER KEYS ARE KEPT. The file is the reader's reading record - pages,
/// seconds, sessions - and a launcher that wrote a one-key file over it would
/// throw away how long somebody has spent in the book to record that they
/// finished it. So it is read, one key is changed or added, and the whole file
/// is written back and renamed into place, which is the rule every other
/// writer of these files keeps.
///
/// A book with no record at all gets one with the three counters at zero,
/// because "finished" is a fact about the book whether or not this device
/// counted the pages.
pub fn mark_finished(dir: &Path, stem: &str) -> Result<(), String> {
    let path = read_path(dir, stem);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let keep = |key: &str| value_of(&text, key).unwrap_or_else(|| "0".to_string());
    let body = format!(
        "# libra2-linux reader: this book's own reading record.\n\
         # pages and seconds are what Time remaining divides; a gap between two\n\
         # turns longer than five minutes counts as five, because a book left\n\
         # open is not being read. Delete this file to start it again.\n\
         pages={}\n\
         seconds={}\n\
         sessions={}\n\
         finished=yes\n",
        keep("pages"),
        keep("seconds"),
        keep("sessions"),
    );
    atomically(&path, body.as_bytes())
}

/// Mark this book unread, which is My Library's own menu row (round 23).
///
/// TWO WRITES AND A DELIBERATE OMISSION.
///
/// `finished=no` goes into the `.read` record, keeping every other key in it
/// for [`mark_finished`]'s reason. Then the book's Home record goes, through
/// [`forget`], and that is what makes the book say `Unread` rather than
/// `21% Read`: the percentage lives in that record and nowhere else, so a book
/// with no record is a book nobody here has opened, which is exactly what
/// unread means. It comes off Home's row with it, which is the same statement
/// made on the other screen.
///
/// **The reader's own POSITION is not touched.** A reader who marks a book
/// unread to get it out of a filter has not asked to lose the page they were
/// on, so opening it again puts them back there. The library's own copy of the
/// cover is untouched too: the index keeps its own plate
/// (`libra2-launcher/src/index.rs`), so the row that now says Unread still has its jacket.
pub fn mark_unread(dir: &Path, cache: &Path, stem: &str) -> Result<(), String> {
    let path = read_path(dir, stem);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let keep = |key: &str| value_of(&text, key).unwrap_or_else(|| "0".to_string());
    let body = format!(
        "# libra2-linux reader: this book's own reading record.\n\
         # pages and seconds are what Time remaining divides; a gap between two\n\
         # turns longer than five minutes counts as five, because a book left\n\
         # open is not being read. Delete this file to start it again.\n\
         pages={}\n\
         seconds={}\n\
         sessions={}\n\
         finished=no\n",
        keep("pages"),
        keep("seconds"),
        keep("sessions"),
    );
    atomically(&path, body.as_bytes())?;
    forget(dir, cache, stem)
}

/// Take a book off the row.
///
/// Remove the Home record and picture, and remember that this book was hidden
/// so an unopened suggestion stays removed. Stock's `Remove` on a book
/// you have side-loaded takes the file off the device; ours takes it off Home,
/// which is what the round's brief says and is the only reading under which
/// the row and My Library each mean one thing. The book, its position, its
/// notes and its reading record all stay exactly where they are, so opening it
/// again from My Library puts the reader back on the page they left.
pub fn forget(dir: &Path, cache: &Path, stem: &str) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    atomically(&dir.join(format!("{stem}.home-hidden")), b"hidden from Home\n")?;
    let home = home_path(dir, stem);
    match std::fs::remove_file(&home) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot remove {}: {e}", home.display())),
    }
    // AND THE PLATE, WHICH IS ON THE OTHER PARTITION (round 37). A record
    // removed without its picture would leave 87 kB of a book nobody can see
    // on p1 for ever.
    let thumb = thumb_path(cache, stem);
    match std::fs::remove_file(&thumb) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("cannot remove {}: {e}", thumb.display())),
    }
    Ok(())
}

/// Drop the records that are not about books (round 49).
///
/// From the bench, 6 September 2026: "I opened a txt file in Reader and now it
/// shows in Home carousel, but it doesn't have a cover and is not really a
/// book." The reader wrote a `.home` for whatever it was handed, so the
/// installer's own report became this device's current read. The reader writes
/// none for a document as of this round; this is the one line that clears the
/// ones already on a card, and it runs once, at the launcher's start.
///
/// `is_book` is [`crate::files::indexes`] with the card's root and the
/// machinery directory already in it, passed in rather than reached for so
/// this module keeps importing nothing but `face`. It is a question about the
/// PATH and not about the disk, and that is what makes this safe to run on
/// every start: a card that is on somebody's computer answers exactly as it
/// does in the slot, so a reader's history cannot be thrown away by a missing
/// card. A record that names nothing at all is LEFT, because "cannot say" is
/// not "is a document".
///
/// The plate goes with the record, through [`forget`], for that function's own
/// reason: a record removed on its own leaves 87 kB of a book nobody can see.
///
/// Returns how many went.
pub fn drop_documents(dir: &Path, cache: &Path, is_book: impl Fn(&Path) -> bool) -> usize {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return 0,
        Err(e) => {
            say!(
                "libra2-launcher2: home: cannot read {} to tidy it: {e}",
                dir.display()
            );
            return 0;
        }
    };
    let mut gone = 0usize;
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else { continue };
        let Some(stem) = name.strip_suffix(HOME_EXT) else { continue };
        if stem.is_empty() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        let facts = face::Facts::parse(&text);
        if facts.path.trim().is_empty() || is_book(Path::new(&facts.path)) {
            continue;
        }
        match forget(dir, cache, stem) {
            Ok(()) => {
                say!(
                    "libra2-launcher2: home: {} is a document and not a book, so its Home \
                     record and its plate have gone",
                    facts.path
                );
                gone += 1;
            }
            Err(e) => say!("libra2-launcher2: home: {e}"),
        }
    }
    gone
}

/// The device's own reading record: seconds read, books finished, and what
/// this week holds.
///
/// The first three come out of the reader's `reader.conf`, which is where
/// `libra2-ui/src/conf.rs` keeps the sum over every book. The fourth is round 22
/// and it comes out of a different file: `sessions.read`, one appended line a
/// sitting, with the moment the sitting began beside its two numbers. Round 21
/// could only draw the lifetime total because no record here carried a date;
/// this one does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stats {
    pub seconds: u64,
    pub books: u64,
    pub finished: u64,
    /// Seconds read since Monday, or `None` when the record cannot say -
    /// which is a device that has not finished a stamped sitting yet, and is
    /// every device on the morning it upgrades into this build. See
    /// `speed::this_week`.
    pub week: Option<u64>,
}

/// Read the record, in the reader's own local time.
///
/// `now_utc` and `offset` are seconds: the instant, and the reader's chosen
/// zone east of UTC. They are passed in rather than read here for the reason
/// `clock::publish` takes the same pair - one program decides what time it is,
/// and a card that asked the clock itself would be a second opinion about
/// which day it is.
pub fn stats(dir: &Path, now_utc: i64, offset: i64) -> Stats {
    let mut s = Stats::default();
    // The sittings first, because they are answerable with no reader.conf at
    // all: the two files are written by the same program and a device can be
    // interrupted between them.
    if let Ok(text) = std::fs::read_to_string(dir.join(crate::speed::SESSIONS_FILE)) {
        s.week = crate::speed::this_week(&crate::speed::parse_sessions(&text), now_utc, offset);
    }
    let path = dir.join(READER_CONF);
    let Ok(text) = std::fs::read_to_string(&path) else { return s };
    let n = |key: &str| value_of(&text, key).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    s.seconds = n("read-seconds");
    s.books = n("books-read");
    s.finished = n("books-finished");
    s
}

impl Stats {
    /// The headline on the Stats card.
    ///
    /// THE WEEK WHEN THE RECORD CAN SAY, AND THE TOTAL WHEN IT CANNOT, and
    /// that is the whole of round 22 on this card. Round 21 wrote the reason
    /// it could only ever be the total: "the reader's records carry pages,
    /// seconds and sessions and NO TIMESTAMP of any kind, so neither a week
    /// nor a day can be told from them". The sittings record carries one now,
    /// so the card says what stock's says.
    ///
    /// The fallback is not a softening of that. A device that upgraded into
    /// this build this morning has read this week and has no record of it, and
    /// `Nothing read this week` on such a device would be a measurement nobody
    /// took - the same objection that kept this card on the total for a round.
    /// So an unanswerable week draws the total, which is true, and the card
    /// moves to the week as soon as one sitting has been finished under this
    /// build.
    ///
    /// A device that has read nothing at all says so in words rather than
    /// printing a zero, for the same reason.
    pub fn line(&self) -> String {
        match self.week {
            Some(week) => Self::week_line(week),
            None => Self::total_line(self.seconds),
        }
    }

    /// `4 h 12 min this week`, which is what the card says on a device that
    /// has been read on since Monday.
    fn week_line(seconds: u64) -> String {
        if seconds == 0 {
            return "Nothing read this week".to_string();
        }
        let (hours, minutes) = (seconds / 3600, (seconds % 3600) / 60);
        match (hours, minutes) {
            (0, 0) => "Under a minute this week".to_string(),
            (0, m) => format!("{m} min this week"),
            (h, 0) => format!("{h} h this week"),
            (h, m) => format!("{h} h {m} min this week"),
        }
    }

    /// The lifetime total, which is the same number the reader's own Reading
    /// Stats sheet prints under `ALL ITEMS`.
    fn total_line(seconds: u64) -> String {
        if seconds == 0 {
            return "Nothing read yet".to_string();
        }
        let (hours, minutes) = (seconds / 3600, (seconds % 3600) / 60);
        match (hours, minutes) {
            (0, 0) => "Under a minute read".to_string(),
            (0, m) => format!("{m} {} read", plural(m, "minute")),
            (h, 0) => format!("{h} {} read", plural(h, "hour")),
            (h, m) => format!("{h} {} {m} {} read", plural(h, "hour"), plural(m, "minute")),
        }
    }
}

fn plural(n: u64, word: &str) -> String {
    if n == 1 {
        word.to_string()
    } else {
        format!("{word}s")
    }
}

/// `29 BOOKS`, the caps sans line under `My Books`.
///
/// Composed here rather than in the .slint for the rule the weather cell is
/// built on: a count is arithmetic and a plural is a decision, and neither
/// belongs in a scene description.
pub fn books_line(n: usize) -> String {
    if n == 1 {
        return "1 BOOK".to_string();
    }
    format!("{n} BOOKS")
}

/// What the row says on a device that has read nothing.
///
/// IMG_2517's own sentence, which stock puts where a first cover would go.
pub const EMPTY_LINE: &str = "Books you open appear here.";

/// How many books the carousel actually has to walk.
///
/// The records are every book this reader has opened, and the carousel reaches
/// the first [`CAROUSEL_SHOWN`] of them. Written once because the step, the
/// three plates and the harnesses all have to agree about where the end is.
pub fn carousel_len(books: usize) -> usize {
    books.min(CAROUSEL_SHOWN)
}

/// Where a swipe or a page key leaves the carousel.
///
/// `by` is +1 for the next book and -1 for the one before. FROM [`RING`] BOOKS
/// UP THE ROW CONTINUES ROUND (round 39c): a step past the last book is the
/// first and a step before the first is the last, because the row is a ring
/// and a ring has no end to stop at. This is not `library::page_by_swipe`'s
/// question and does not get its answer: a paged list has a first page and a
/// last page a reader is counting through, and this is one row of at most
/// eight books with a cover of it on each side of the hero, so the book beyond
/// the edge is already on the page before the finger asks for it.
///
/// With two books it clamps, because a ring of two would put one book on both
/// sides of the hero; with one there is nowhere to go.
///
/// AN INDEX FROM A LONGER ROW IS HELD INSIDE THIS ONE FIRST, before the step
/// is applied, which is what a book removed in the long-press menu does to the
/// carousel behind it: the hero moves to the last book of the shorter row
/// rather than round to its first.
pub fn step(books: usize, index: usize, by: i32) -> usize {
    let len = carousel_len(books);
    if len == 0 {
        return 0;
    }
    let from = index.min(len - 1) as i64;
    if len >= RING {
        return (from + by as i64).rem_euclid(len as i64) as usize;
    }
    (from + by as i64).clamp(0, len as i64 - 1) as usize
}

/// The three the carousel draws: the book before the hero, the hero, and the
/// book after it, as indices into the row.
///
/// FROM [`RING`] BOOKS UP EVERY SLOT IS FILLED, per [`step`]: the book before
/// the first is the last and the book after the last is the first, so the page
/// has three covers on it wherever the row is standing - including on open,
/// which is the frame this layout is looked at on most and the one the mock
/// draws.
///
/// With two books the hero has one neighbour, on the right at the first book
/// and on the left at the second; with one, the hero alone; with none, nothing
/// at all and the sentence in the hero's frame.
///
/// It is [`ring`] with three slots, which is the same rule the wide carousel's
/// [`quintet`] keeps with five (round 39d).
pub fn trio(books: usize, index: usize) -> (Option<usize>, Option<usize>, Option<usize>) {
    let [before, hero, after] = ring::<3>(books, index);
    (before, hero, after)
}

/// The five the wide carousel draws (round 39d), outermost first: the book two
/// before the hero, the one before it, the hero, the one after it, and the one
/// two after.
///
/// [`trio`]'s rule counted one slot further out, and it is the same function:
/// see [`ring`].
pub fn quintet(books: usize, index: usize) -> [Option<usize>; 5] {
    ring::<5>(books, index)
}

/// The row's own books in the `N` slots a carousel draws, hero in the middle.
///
/// ONE RULE FOR BOTH CAROUSELS, and it is round 39c's said generally: the row
/// is a ring from [`RING`] books up, so the book before the first is the last
/// and the book after the last is the first; below that it is a line with an
/// end, because a ring of two would put one book on both sides of the hero.
///
/// THE SLOTS ARE FILLED FROM THE CENTRE OUT AND NO BOOK IS PLACED TWICE. That
/// one sentence is every case the wide carousel's brief lists: five books or
/// more fill all five slots, four leave the outer RIGHT slot empty (the book
/// two after the hero is the book two before it, and the nearer side was
/// filled first), three leave both outer slots empty, two are the pair with
/// one neighbour on the right at the first book, and one is the hero alone.
fn ring<const N: usize>(books: usize, index: usize) -> [Option<usize>; N] {
    let mut out = [None; N];
    let len = carousel_len(books);
    if len == 0 {
        return out;
    }
    let reach = (N / 2) as i64;
    let hero = index.min(len - 1) as i64;
    let place = |out: &mut [Option<usize>; N], by: i64| {
        let book = if len >= RING {
            (hero + by).rem_euclid(len as i64) as usize
        } else {
            let at = hero + by;
            if at < 0 || at >= len as i64 {
                return;
            }
            at as usize
        };
        if out.iter().any(|slot| *slot == Some(book)) {
            return;
        }
        out[(reach + by) as usize] = Some(book);
    };
    place(&mut out, 0);
    for by in 1..=reach {
        place(&mut out, -by);
        place(&mut out, by);
    }
    out
}

/// The sub-line on the Stats card, which never changes: this card is the
/// reading stats. `WEATHER` is `weather::CARD_SUB`, beside the state it names.
pub const STATS_SUB: &str = "READING STATS";

/// One value out of a flat KEY=value file.
///
/// A fourth parser of this shape, and it is nine lines rather than a reach for
/// `prefs::HomePrefs` or the reader's `conf::pairs`: those two read files this
/// launcher OWNS, and this reads two files another program owns, of which it
/// wants one key each.
///
/// Public since round 47, because `libra2-launcher/src/stats.rs` reads a third file the reader
/// owns - a book's own `<sha>.read` - and a fifth copy of nine lines would be
/// how the five come to disagree about what a comment is.
pub fn value_of(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim() == key {
            return Some(v.trim().to_string());
        }
    }
    None
}

/// Write a file whole and then rename it into place, which is the rule every
/// other writer of these files keeps: a reader who pulls the power out
/// mid-write finds either the old file or the new one and never half of
/// either.
fn atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    }
    let temp = path.with_extension("new");
    std::fs::write(&temp, bytes).map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
    match std::fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(format!("cannot put {} in place: {e}", path.display()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// A scratch data directory, with the cache directory beside it. Built by
    /// hand rather than with a helper crate: this binary has three
    /// dependencies and none of them is tempfile.
    ///
    /// TWO DIRECTORIES SINCE ROUND 37, because the record and the plate are
    /// two classes and live on two partitions: `.0` stands for the card and
    /// `.1` for the cache on p1.
    struct Scratch(PathBuf, PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-recents-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch root");
            let cache = p.join("p1");
            std::fs::create_dir_all(&cache).expect("scratch cache");
            Scratch(p, cache)
        }

        /// One book on the card, and its record in the data directory.
        fn book(&self, stem: &str, name: &str, title: &str, percent: u32) -> PathBuf {
            let book = self.0.join(name);
            let mut f = std::fs::File::create(&book).expect("a book");
            f.write_all(b"not really an epub").expect("book body");
            std::fs::write(
                home_path(&self.0, stem),
                format!(
                    "# a record\npath={}\ntitle={title}\nauthor=Nobody\npercent={percent}\n",
                    book.display()
                ),
            )
            .expect("a record");
            book
        }

        /// Backdate a record, which is how the recency order is driven without
        /// sleeping through it.
        fn age(&self, stem: &str, seconds: u64) {
            let path = home_path(&self.0, stem);
            let when = std::time::SystemTime::now() - std::time::Duration::from_secs(seconds);
            set_mtime(&path, when);
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// `utimes`, by hand. std has no way to set a modification time, and the
    /// recency order is the whole of what this module promises.
    fn set_mtime(path: &Path, when: std::time::SystemTime) {
        use std::os::unix::ffi::OsStrExt;
        let secs = when
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as libc::time_t)
            .unwrap_or(0);
        let times = [
            libc::timeval { tv_sec: secs, tv_usec: 0 },
            libc::timeval { tv_sec: secs, tv_usec: 0 },
        ];
        let c = std::ffi::CString::new(path.as_os_str().as_bytes()).expect("a path");
        // SAFETY: a NUL-terminated path and a two-element timeval array, which
        // is exactly what utimes takes.
        let rc = unsafe { libc::utimes(c.as_ptr(), times.as_ptr()) };
        assert_eq!(rc, 0, "utimes on {}", path.display());
    }

    /// ROUND 49: the records that are not about books go, once, at the start.
    ///
    /// The bench's own device has one: the installer's report, a `.txt` opened
    /// from Files, sitting in the carousel with no cover. This is the cleanup
    /// on a fixture record, over the real `forget`, so the plate goes with it.
    #[test]
    fn a_home_record_the_library_does_not_index_is_dropped_with_its_plate() {
        let s = Scratch::new("documents");
        let book = s.book("aaa", "regime-change.epub", "Regime Change", 14);
        let doc = s.book("bbb", "report.txt", "A report", 100);
        // A record that names nothing at all: it stays, because "cannot say"
        // is not "is a document".
        std::fs::write(home_path(&s.0, "ccc"), "# a record\npath=\ntitle=Nothing\n")
            .expect("an empty record");
        // Both plates exist, so it can be seen that the right one went.
        std::fs::write(thumb_path(&s.1, "aaa"), b"P5\n1 1\n255\n\0").expect("a plate");
        std::fs::write(thumb_path(&s.1, "bbb"), b"P5\n1 1\n255\n\0").expect("a plate");

        // The library's own rule: a book format under the card. Both fixture
        // files are under the scratch root, so the only thing separating them
        // is the extension, which is the whole point.
        let gone = drop_documents(&s.0, &s.1, |p| {
            crate::files::indexes(&s.0, "libra2-linux", p)
        });
        assert_eq!(gone, 1, "the document and only the document");
        assert!(home_path(&s.0, "aaa").is_file(), "the book keeps its record");
        assert!(thumb_path(&s.1, "aaa").is_file(), "and its plate");
        assert!(!home_path(&s.0, "bbb").exists(), "the document loses its record");
        assert!(!thumb_path(&s.1, "bbb").exists(), "and its plate goes with it");
        assert!(home_path(&s.0, "ccc").is_file(), "a record that names nothing is left");
        // AND NEITHER FILE WAS TOUCHED. `Remove` on Home takes a book off the
        // row and not off the card, and so does this.
        assert!(book.is_file());
        assert!(doc.is_file(), "the reader's own document is still theirs");

        // And the row is the book alone afterwards.
        let row = list(&s.0, &s.1, 0);
        let titles: Vec<&str> = row.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(titles, ["Regime Change"]);

        // Run again and nothing happens: the cleanup is idempotent, which it
        // has to be, because it runs at every start.
        assert_eq!(
            drop_documents(&s.0, &s.1, |p| crate::files::indexes(&s.0, "libra2-linux", p)),
            0
        );
    }

    #[test]
    fn the_row_is_the_readers_own_records_newest_first() {
        let s = Scratch::new("order");
        s.book("aaa", "one.epub", "One", 14);
        s.book("bbb", "two.epub", "Two", 3);
        s.book("ccc", "three.epub", "Three", 99);
        s.age("aaa", 300);
        s.age("bbb", 100);
        s.age("ccc", 900);

        let found = list(&s.0, &s.1, 0);
        let order: Vec<&str> = found.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(order, vec!["Two", "One", "Three"], "most recently read first");
        assert_eq!(found[1].read_line(), "14% Read", "stock's own wording");
        assert_eq!(found[0].stem, "bbb");
        assert!(found.iter().all(|r| r.thumb.is_none()), "no covers were asked for");
    }

    #[test]
    fn a_book_that_is_gone_is_not_on_the_row() {
        let s = Scratch::new("gone");
        let book = s.book("aaa", "one.epub", "One", 14);
        s.book("bbb", "two.epub", "Two", 3);
        std::fs::remove_file(&book).expect("a reader deleted it in My Library");
        let found = list(&s.0, &s.1, 0);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Two");

        // And a record that names nothing at all is not a book either.
        std::fs::write(home_path(&s.0, "ccc"), "title=Nowhere\npercent=4\n").expect("a record");
        assert_eq!(list(&s.0, &s.1, 0).len(), 1);
    }

    #[test]
    fn a_book_with_no_title_falls_back_to_its_file_name() {
        let s = Scratch::new("untitled");
        s.book("aaa", "regime-change.epub", "", 21);
        let found = list(&s.0, &s.1, 0);
        assert_eq!(found[0].title, "regime-change.epub");
    }

    #[test]
    fn the_thumbnail_is_read_only_when_it_is_asked_for() {
        let s = Scratch::new("thumb");
        s.book("aaa", "one.epub", "One", 14);
        let plate = face::Grey::paper(face::THUMB_W, face::THUMB_H);
        std::fs::write(thumb_path(&s.1, "aaa"), plate.pgm()).expect("a plate");

        assert!(list(&s.0, &s.1, 0)[0].thumb.is_none());
        let with = list(&s.0, &s.1, SHOWN);
        let got = with[0].thumb.as_ref().expect("the plate");
        assert_eq!((got.w, got.h), (face::THUMB_W, face::THUMB_H));

        // A file that is not a picture is one line in the log and the book
        // glyph on the glass, not a book that disappears.
        std::fs::write(thumb_path(&s.1, "aaa"), b"P4\n1 1\n").expect("a bad plate");
        assert!(list(&s.0, &s.1, SHOWN)[0].thumb.is_none());
        assert_eq!(list(&s.0, &s.1, SHOWN).len(), 1);
    }

    #[test]
    fn mark_as_finished_keeps_the_record_it_is_marking() {
        let s = Scratch::new("finished");
        s.book("aaa", "one.epub", "One", 88);
        std::fs::write(
            read_path(&s.0, "aaa"),
            "pages=412\nseconds=9000\nsessions=7\nfinished=no\n",
        )
        .expect("a reading record");
        assert!(!finished(&s.0, "aaa"));
        assert_eq!(list(&s.0, &s.1, 0)[0].read_line(), "88% Read");

        mark_finished(&s.0, "aaa").expect("the menu row");
        let after = std::fs::read_to_string(read_path(&s.0, "aaa")).expect("the record");
        assert!(after.contains("pages=412"), "the pages are still there");
        assert!(after.contains("seconds=9000"));
        assert!(after.contains("sessions=7"));
        assert!(after.contains("finished=yes"));
        assert!(finished(&s.0, "aaa"));
        assert_eq!(list(&s.0, &s.1, 0)[0].read_line(), "Finished");

        // A book this device never counted can still be finished.
        s.book("bbb", "two.epub", "Two", 0);
        mark_finished(&s.0, "bbb").expect("a book with no record");
        assert!(finished(&s.0, "bbb"));
        let fresh = std::fs::read_to_string(read_path(&s.0, "bbb")).expect("the record");
        assert!(fresh.contains("pages=0"));
    }

    #[test]
    fn remove_takes_the_book_off_the_row_and_not_off_the_card() {
        let s = Scratch::new("remove");
        let book = s.book("aaa", "one.epub", "One", 14);
        std::fs::write(thumb_path(&s.1, "aaa"), face::Grey::paper(4, 4).pgm()).expect("a plate");
        std::fs::write(read_path(&s.0, "aaa"), "pages=9\nseconds=90\n").expect("a record");

        forget(&s.0, &s.1, "aaa").expect("the menu row");
        assert!(list(&s.0, &s.1, 0).is_empty(), "off the row");
        assert!(book.is_file(), "and still on the card");
        assert!(
            read_path(&s.0, "aaa").is_file(),
            "and the reading record it took years to make is untouched"
        );
        assert!(!thumb_path(&s.1, "aaa").exists(), "the picture goes with the record");

        // Twice is not an error: a second tap on a row that is already gone
        // must not put a failure on the glass.
        forget(&s.0, &s.1, "aaa").expect("removing nothing");
    }

    /// Thursday 3 September 2026, 12:00:00 UTC, which is the instant every
    /// assertion below is asked at.
    const THURSDAY: i64 = 1_788_436_800;

    #[test]
    fn the_stats_card_says_what_the_record_can_support() {
        let s = Scratch::new("stats");
        // No reader.conf at all: a device that has read nothing.
        assert_eq!(stats(&s.0, THURSDAY, 0), Stats::default());
        assert_eq!(stats(&s.0, THURSDAY, 0).line(), "Nothing read yet");

        std::fs::write(
            s.0.join(READER_CONF),
            "# the reader's own\nread-pages=1204\nread-seconds=15960\nbooks-read=9\n\
             books-finished=3\n",
        )
        .expect("reader.conf");
        let d = stats(&s.0, THURSDAY, 0);
        assert_eq!(d, Stats { seconds: 15960, books: 9, finished: 3, week: None });
        // No sittings record yet, so the week cannot be told and the card says
        // the total, exactly as it did before round 22.
        assert_eq!(d.line(), "4 hours 26 minutes read");

        // The three shapes either side of it, and the plurals.
        assert_eq!(Stats { seconds: 3600, ..Default::default() }.line(), "1 hour read");
        assert_eq!(Stats { seconds: 60, ..Default::default() }.line(), "1 minute read");
        assert_eq!(Stats { seconds: 90, ..Default::default() }.line(), "1 minute read");
        assert_eq!(Stats { seconds: 20, ..Default::default() }.line(), "Under a minute read");
    }

    /// Round 22: with a stamped record the card is the week, and the fixture
    /// is deliberately mixed - two lines from before the stamp existed, three
    /// with one, and one of those from last week.
    #[test]
    fn the_card_is_the_week_once_the_record_carries_dates() {
        let s = Scratch::new("week");
        let day = 86_400;
        std::fs::write(
            s.0.join(READER_CONF),
            "read-seconds=15960\nbooks-read=9\nbooks-finished=3\n",
        )
        .expect("reader.conf");
        std::fs::write(
            s.0.join(crate::speed::SESSIONS_FILE),
            format!(
                "# one line a sitting\n\
                 session=10 600\n\
                 session={} 30 1800\n\
                 session={} 40 12600\n\
                 session={} 20 2520\n\
                 session=4 80\n",
                THURSDAY - 6 * day, // the Friday before: last week
                THURSDAY - 2 * day, // Tuesday
                THURSDAY,           // today
            ),
        )
        .expect("sessions.read");

        let d = stats(&s.0, THURSDAY, 0);
        assert_eq!(
            d,
            Stats { seconds: 15960, books: 9, finished: 3, week: Some(12600 + 2520) },
            "the lifetime total is still the reader.conf's, and the week is the record's"
        );
        assert_eq!(d.line(), "4 h 12 min this week", "the brief's own line");

        // Every shape of the week's words.
        let w = |seconds| Stats { week: Some(seconds), ..Default::default() }.line();
        assert_eq!(w(0), "Nothing read this week");
        assert_eq!(w(20), "Under a minute this week");
        assert_eq!(w(60), "1 min this week");
        assert_eq!(w(3600), "1 h this week");
        assert_eq!(w(3660), "1 h 1 min this week");

        // A week with nothing in it is a real zero and says so, which is a
        // different fact from a week that cannot be told.
        assert_eq!(stats(&s.0, THURSDAY + 30 * day, 0).line(), "Nothing read this week");
        // And a record of nothing but unstamped lines still cannot be asked.
        std::fs::write(s.0.join(crate::speed::SESSIONS_FILE), "session=10 600\n")
            .expect("sessions.read");
        assert_eq!(stats(&s.0, THURSDAY, 0).week, None);
        assert_eq!(stats(&s.0, THURSDAY, 0).line(), "4 hours 26 minutes read");
    }

    #[test]
    fn the_count_under_my_books_is_a_count_and_a_plural() {
        assert_eq!(books_line(0), "0 BOOKS");
        assert_eq!(books_line(1), "1 BOOK");
        assert_eq!(books_line(29), "29 BOOKS", "screen_012's own line");
    }

    // --- round 39: the carousel's own arithmetic --------------------------

    /// The row draws four and the carousel reaches eight, and a card with
    /// three hundred books on it still reaches eight.
    #[test]
    fn the_carousel_reaches_eight_books_and_the_row_still_draws_four() {
        assert_eq!(SHOWN, 4);
        assert_eq!(CAROUSEL_SHOWN, 8);
        assert_eq!(carousel_len(0), 0);
        assert_eq!(carousel_len(3), 3);
        assert_eq!(carousel_len(8), 8);
        assert_eq!(carousel_len(300), 8, "a full card is still eight books deep");
    }

    /// A swipe moves the row by ONE BOOK, and from three books up it continues
    /// round rather than stopping (round 39c).
    #[test]
    fn a_step_moves_one_book_and_from_three_books_up_it_goes_round() {
        assert_eq!(RING, 3);
        assert_eq!(step(8, 0, 1), 1);
        assert_eq!(step(8, 1, -1), 0);
        assert_eq!(step(8, 0, -1), 7, "the book before the first is the last");
        assert_eq!(step(8, 7, 1), 0, "and the book after the last is the first");
        assert_eq!(step(300, 7, 1), 0, "even with more books on the card");
        assert_eq!(step(3, 2, 1), 0, "three books is the shortest ring");
        assert_eq!(step(3, 0, -1), 2);
        // TWO IS NOT A RING: one book cannot be on both sides of the hero, so
        // this pair clamps exactly as the whole row used to.
        assert_eq!(step(2, 0, 1), 1);
        assert_eq!(step(2, 1, 1), 1, "there is no third book to go round to");
        assert_eq!(step(2, 0, -1), 0);
        assert_eq!(step(1, 0, 1), 0, "one book is one book");
        assert_eq!(step(0, 0, 1), 0, "and no books is no move");
        // An index left over from a longer row is held inside the shorter one
        // BEFORE the step, which is what a book being removed from Home in the
        // menu does to the carousel behind the menu: the hero lands on the last
        // book of the shorter row rather than round on its first.
        assert_eq!(step(2, 6, 1), 1);
        assert_eq!(step(3, 9, 0), 2);
    }

    /// The three plates, and which of them there are.
    #[test]
    fn the_carousel_is_a_ring_from_three_books_up() {
        assert_eq!(trio(0, 0), (None, None, None), "nothing to draw at all");
        assert_eq!(trio(1, 0), (None, Some(0), None), "one book is the hero alone");
        // Two books: one neighbour, on the right on open and on the left after
        // one step.
        assert_eq!(trio(2, 0), (None, Some(0), Some(1)));
        assert_eq!(trio(2, 1), (Some(0), Some(1), None));
        // Three and up: three covers on the page wherever the row stands, and
        // the ends join.
        assert_eq!(trio(3, 0), (Some(2), Some(0), Some(1)), "the last is before the first");
        assert_eq!(trio(3, 1), (Some(0), Some(1), Some(2)), "the middle is unchanged");
        assert_eq!(trio(3, 2), (Some(1), Some(2), Some(0)), "the first is after the last");
        assert_eq!(trio(4, 0), (Some(3), Some(0), Some(1)));
        assert_eq!(trio(4, 3), (Some(2), Some(3), Some(0)));
        assert_eq!(trio(8, 0), (Some(7), Some(0), Some(1)));
        assert_eq!(trio(8, 7), (Some(6), Some(7), Some(0)));
        // The ring closes at the eighth book, not at the last record on the
        // card: past the eighth there is nothing to reach.
        assert_eq!(trio(300, 7), (Some(6), Some(7), Some(0)));
        // And an index off the end is held on the last book rather than
        // drawing an empty hero over a row that has books in it.
        assert_eq!(trio(3, 9), (Some(1), Some(2), Some(0)));
        // A ring never leaves a slot empty, and never draws one book twice.
        for len in RING..=CAROUSEL_SHOWN {
            for at in 0..len {
                let (before, hero, after) = trio(len, at);
                let (before, hero, after) =
                    (before.expect("before"), hero.expect("hero"), after.expect("after"));
                assert_eq!(hero, at);
                assert!(before != hero && after != hero && before != after, "{len} books at {at}");
                assert_eq!(step(len, at, -1), before, "{len} books at {at}");
                assert_eq!(step(len, at, 1), after, "{len} books at {at}");
            }
        }
    }

    // --- round 39d: the wide carousel's five slots -------------------------

    /// The five plates, and which of them there are: every length the brief
    /// names, written out.
    #[test]
    fn the_wide_carousel_fills_five_slots_from_five_books_up() {
        assert_eq!(WIDE_RING, 5);
        assert_eq!(quintet(0, 0), [None; 5], "nothing to draw at all");
        assert_eq!(quintet(1, 0), [None, None, Some(0), None, None], "the hero alone");
        // TWO BOOKS ARE STILL NOT A RING, and the pair is round 39c's own:
        // the one neighbour is on the right on open and on the left after a
        // step, and both outer slots are paper.
        assert_eq!(quintet(2, 0), [None, None, Some(0), Some(1), None]);
        assert_eq!(quintet(2, 1), [None, Some(0), Some(1), None, None]);
        // THREE BOOKS FILL THE THREE MIDDLE SLOTS and leave both outer ones
        // empty: the book two before the hero is the book one after it, and no
        // book is drawn twice on one page.
        assert_eq!(quintet(3, 0), [None, Some(2), Some(0), Some(1), None]);
        assert_eq!(quintet(3, 2), [None, Some(1), Some(2), Some(0), None]);
        // FOUR BOOKS LEAVE THE OUTER RIGHT SLOT EMPTY, because the slots are
        // filled from the centre out and the left of a pair goes first.
        assert_eq!(quintet(4, 0), [Some(2), Some(3), Some(0), Some(1), None]);
        assert_eq!(quintet(4, 3), [Some(1), Some(2), Some(3), Some(0), None]);
        // FIVE AND UP: every slot carries a different book, wherever the row
        // is standing, which is the frame this layout is looked at on most.
        assert_eq!(quintet(5, 0), [Some(3), Some(4), Some(0), Some(1), Some(2)]);
        assert_eq!(quintet(5, 4), [Some(2), Some(3), Some(4), Some(0), Some(1)]);
        assert_eq!(quintet(8, 0), [Some(6), Some(7), Some(0), Some(1), Some(2)]);
        assert_eq!(quintet(8, 7), [Some(5), Some(6), Some(7), Some(0), Some(1)]);
        // The row is eight books deep whatever is on the card, and an index
        // off the end is held on the last book.
        assert_eq!(quintet(300, 7), [Some(5), Some(6), Some(7), Some(0), Some(1)]);
        assert_eq!(quintet(8, 99), quintet(8, 7));
    }

    /// And the rules that hold at every length and every index at once: no
    /// book twice on a page, the slots filled from the centre out, a tap on a
    /// slot landing on the book that was under the finger, and the middle
    /// three being the three-cover carousel's own three.
    #[test]
    fn the_wide_row_never_draws_a_book_twice_and_a_tap_lands_on_it() {
        for len in 1..=CAROUSEL_SHOWN {
            for at in 0..len {
                let five = quintet(len, at);
                assert_eq!(five[2], Some(at), "{len} books at {at}: the hero");
                // NO BOOK TWICE.
                for (i, slot) in five.iter().enumerate() {
                    let Some(book) = slot else { continue };
                    assert!(book < &len, "{len} books at {at}: slot {i} is book {book}");
                    assert_eq!(
                        five.iter().filter(|s| *s == slot).count(),
                        1,
                        "{len} books at {at}: book {book} is on the page twice"
                    );
                }
                // FILLED FROM THE CENTRE OUT: an empty slot never has a full
                // one outside it.
                assert!(
                    five[1].is_some() || five[0].is_none(),
                    "{len} books at {at}: an outer plate over an empty inner slot"
                );
                assert!(
                    five[3].is_some() || five[4].is_none(),
                    "{len} books at {at}: an outer plate over an empty inner slot"
                );
                // HOW MANY SLOTS ARE FULL is how many books there are, up to
                // five: nothing is left out that could have been drawn.
                assert_eq!(five.iter().filter(|s| s.is_some()).count(), len.min(WIDE_RING));
                // A TAP ON A SLOT BRINGS THAT BOOK TO THE CENTRE, one step or
                // two, through the one `step` all three ways of moving use.
                for (slot, by) in [(0usize, -2i32), (1, -1), (3, 1), (4, 2)] {
                    if let Some(book) = five[slot] {
                        assert_eq!(
                            step(len, at, by),
                            book,
                            "{len} books at {at}: slot {slot} steps {by}"
                        );
                    }
                }
                // AND THE MIDDLE THREE ARE THE THREE-COVER CAROUSEL'S THREE,
                // which is what lets one hero, one title and one percentage
                // serve both layouts.
                assert_eq!((five[1], five[2], five[3]), trio(len, at));
            }
        }
        // With four books the row is still a ring for the INDEX, and the two
        // outer slots would be the same book: the right-hand one is the one
        // that is left empty and the left-hand one carries it.
        assert_eq!(step(4, 0, -2), step(4, 0, 2), "two either way is one book");
        assert_eq!(quintet(4, 0)[0], Some(step(4, 0, -2)));
        assert_eq!(quintet(4, 0)[4], None);
    }
}

