//! What this device tells calibre it has, and what the reader's records say
//! about it.
//!
//! Round 30. `docs/calibre.md` is the round.
//!
//! # Where a book list comes from
//!
//! The card, walked by `files::walk_books` - the SAME walk My Library counts
//! and lists with, so a book calibre is told about is a book a reader can see,
//! and neither can show something the other does not have.
//!
//! What a book is CALLED comes from the launcher's own index
//! (`library/index.tab`), which is the record the launcher builds by opening
//! every book once and keeps beside the library. Reading it is what makes a
//! connect cheap: a three hundred book library is one file read here where
//! opening three hundred zip archives on a class 4 card would be a minute.
//! A book the index has not met yet - one that arrived since the last scan -
//! falls back to `bookmeta::from_name`, which splits `Title - Author.epub` the
//! way a reader who copies books by hand already writes them.
//!
//! **This module has its own reader for that file rather than `libra2-launcher/src/index.rs`'s.**
//! That is the one duplication in this round and it is deliberate:
//! `index.rs` reaches `crate::prefs` for the directory, `prefs` reaches
//! `weather`, `sysfs` and `orient`, and `orient` reaches `fb` and `input` -
//! so a daemon that wanted `Index::parse` would link the launcher's
//! framebuffer. `fixtures/library/index.tab` is what stops the two drifting:
//! `index::tests` writes it and this module's tests read it, so a change to
//! the format on either side fails on the other.
//!
//! # What of a reading position goes back
//!
//! The protocol carries `_is_read_` and `_last_read_date_` on every book, and
//! calibre files them into two columns a device NAMES in its initialisation
//! reply. This device fills both fields in from the reader's own records - the
//! `.read` sidecar's `finished` flag and the `.pos`'s modification time - and
//! names the columns only when somebody has told it what they are called
//! (`calibre.conf`, `docs/calibre.md` section 6). A device that guessed would
//! put a message box in front of half its owners saying their library has no
//! such column.

use std::path::{Path, PathBuf};

/// One book, as calibre needs it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Book {
    /// The path relative to the books directory, with forward slashes. This is
    /// calibre's `lpath` and it is what every other message names a book by.
    pub lpath: String,
    /// Where it really is.
    pub path: PathBuf,
    pub size: u64,
    /// Seconds since the epoch.
    pub mtime: i64,
    pub title: String,
    pub author: String,
    pub series: String,
    pub series_index: Option<u32>,
    /// A name for this book that is the same every time this device is asked.
    pub uuid: String,
    /// Has the reader finished it?
    pub is_read: bool,
    /// When this device last saved a position in it, or `None`.
    pub last_read: Option<i64>,
}

/// The machinery directory, which the walk skips.
///
/// `crate::kosync::MACHINERY`, which `prefs::tests` holds against
/// `prefs::MACHINERY`, so there is one spelling of it in the tree and a test
/// behind it. This daemon cannot reach `prefs` itself: see the head of this
/// file.
pub fn machinery() -> &'static str {
    crate::kosync::MACHINERY
}

/// The launcher's own index, relative to the card.
pub const INDEX_PATH: &str = "libra2-linux/launcher/library/index.tab";

/// One record of that file, as far as this daemon reads it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Known {
    pub path: PathBuf,
    pub title: String,
    pub author: String,
    pub series: String,
    pub series_index: Option<u32>,
}

/// Read `index.tab`.
///
/// Nine tab separated fields in the order `libra2-launcher/src/index.rs` writes them: path,
/// size, mtime, thumb, format, series index, title, author, series. A line
/// with any other number of fields is skipped and reported, exactly as
/// `index.rs`'s own parser skips it, because a book that is looked at again is
/// a book that costs one open and never a wrong answer.
pub fn parse_index(text: &str) -> Vec<Known> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() != 9 {
            say!(
                "libra2-calibred: index.tab line {} has {} fields and not nine, so that book \
                 is named from its file name",
                n + 1,
                f.len()
            );
            continue;
        }
        out.push(Known {
            path: PathBuf::from(unescape(f[0])),
            series_index: f[5].parse::<u32>().ok(),
            title: unescape(f[6]),
            author: unescape(f[7]),
            series: unescape(f[8]),
        });
    }
    out
}

/// `libra2-launcher/src/index.rs`'s own `unescape`, and the same four escapes.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// A stable name for a book, in the shape calibre expects a uuid in.
///
/// The SHA-256 of the lpath, laid out 8-4-4-4-12. It is a name and not an
/// identity claim: what it has to be is the same every time this device is
/// asked about the same book, so that calibre's own cache of what is on the
/// device survives a disconnect. A book that is renamed on the card is a
/// different book to calibre, which is also true of every other device driver
/// calibre has.
pub fn uuid_for(lpath: &str) -> String {
    let d = crate::sha256::hex(lpath.as_bytes());
    format!("{}-{}-{}-{}-{}", &d[0..8], &d[8..12], &d[12..16], &d[16..20], &d[20..32])
}

/// The path a book is known by, relative to the books directory.
///
/// Forward slashes, which is what they already are on this device: the card is
/// vfat under Linux and every path in this tree is a Unix path. `None` for a
/// book outside the directory, which the walk cannot produce and which is
/// therefore a bug rather than a case.
pub fn lpath_of(root: &Path, book: &Path) -> Option<String> {
    let rel = book.strip_prefix(root).ok()?;
    Some(rel.to_string_lossy().replace('\\', "/"))
}

/// Every book on the card, named as well as this device can name it.
///
/// `data` is the reader's own durable directory, where the per-book records
/// are. A device with no reader records answers the same list with every
/// `_is_read_` false, which is the truth about a book nobody has opened.
pub fn scan(root: &Path, index: &Path, data: &Path) -> Vec<Book> {
    let known = match std::fs::read_to_string(index) {
        Ok(text) => parse_index(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => {
            say!(
                "libra2-calibred: cannot read {}: {e}. Books are named from their file names.",
                index.display()
            );
            Vec::new()
        }
    };
    let by_path: std::collections::HashMap<&Path, &Known> =
        known.iter().map(|k| (k.path.as_path(), k)).collect();

    let mut out = Vec::new();
    for file in crate::files::walk_books(root, machinery()) {
        let Some(lpath) = lpath_of(root, &file.path) else {
            say!(
                "libra2-calibred: {} is not inside {}, so it is not offered",
                file.path.display(),
                root.display()
            );
            continue;
        };
        let mut book = Book {
            uuid: uuid_for(&lpath),
            lpath,
            size: file.size,
            mtime: file.mtime,
            path: file.path.clone(),
            ..Book::default()
        };
        match by_path.get(file.path.as_path()) {
            Some(k) => {
                book.title = k.title.clone();
                book.author = k.author.clone();
                book.series = k.series.clone();
                book.series_index = k.series_index;
            }
            None => {
                let name =
                    file.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let meta = crate::bookmeta::from_name(&name);
                book.title = meta.title;
                book.author = meta.author;
            }
        }
        if book.title.trim().is_empty() {
            book.title = file
                .path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| book.lpath.clone());
        }
        book.is_read = crate::store::load_speed_in(data, &file.path).finished;
        let moved = crate::store::modified_in(data, &file.path);
        book.last_read = if moved > 0 { Some(moved) } else { None };
        out.push(book);
    }
    // BY lpath, so that two connections in a row list the same library in the
    // same order. `walk_books` walks a directory tree with a stack and the
    // order it comes back in is the filesystem's.
    out.sort_by(|a, b| a.lpath.cmp(&b.lpath));
    out
}

// ------------------------------------------------------------------- to JSON

/// What `GET_BOOK_COUNT` streams first: enough to look a book up in calibre's
/// own cache without sending its metadata.
///
/// KOReader's `CalibreMetadata:getBookId`: `priKey`, `uuid`, `lpath` and
/// `last_modified`, and calibre's `books()` reads exactly those four out of it.
pub fn id_json(book: &Book, prikey: usize) -> serde_json::Value {
    serde_json::json!({
        "priKey": prikey,
        "uuid": book.uuid,
        "lpath": book.lpath,
        "last_modified": iso8601(book.mtime),
        "extension": extension_of(&book.lpath),
    })
}

/// The whole of a book, as calibre's `json_codec.raw_to_book` reads one.
///
/// The fields are KOReader's `used_metadata` list, which is the set calibre
/// keeps for a smart device, plus the three the read-state sync rides on.
///
/// `_sync_type_` IS 1 AND NOT 3, and the difference matters: calibre reads 3
/// as "the device built this metadata out of the book file itself, so it must
/// not be synced" and skips the read state entirely. What this device sends is
/// the reader's own record of whether a book is finished, which is a fact
/// about the reading rather than about the file, and 1 is the ordinary case
/// where the device's value wins when it has changed.
pub fn metadata_json(book: &Book) -> serde_json::Value {
    let authors: Vec<&str> = if book.author.trim().is_empty() {
        Vec::new()
    } else {
        vec![book.author.as_str()]
    };
    serde_json::json!({
        "lpath": book.lpath,
        "uuid": book.uuid,
        "size": book.size,
        "last_modified": iso8601(book.mtime),
        "title": book.title,
        "authors": authors,
        "author_sort": book.author,
        "tags": Vec::<&str>::new(),
        "series": if book.series.is_empty() { serde_json::Value::Null }
                  else { serde_json::Value::from(book.series.as_str()) },
        "series_index": match book.series_index {
            Some(n) => serde_json::Value::from(n),
            None => serde_json::Value::Null,
        },
        "thumbnail": serde_json::Value::Null,
        "_is_read_": book.is_read,
        "_last_read_date_": match book.last_read {
            Some(at) => serde_json::Value::from(iso8601(at)),
            None => serde_json::Value::Null,
        },
        "_sync_type_": 1,
    })
}

/// The extension without its dot, lower cased, or an empty string.
pub fn extension_of(lpath: &str) -> String {
    match lpath.rsplit_once('.') {
        Some((_, ext)) if !ext.is_empty() && !ext.contains('/') => ext.to_lowercase(),
        _ => String::new(),
    }
}

/// Seconds since the epoch as calibre's own date string.
///
/// `json_codec.datetime_to_string` writes `isoformat(dateval)`, which is
/// `YYYY-MM-DDTHH:MM:SS+00:00` for a UTC time, and `string_to_datetime` reads
/// it back with `parse_iso8601`. UTC and not local, because this device's idea
/// of a zone is a file on the card and calibre's is its own machine's, and a
/// timestamp that means two things is worse than one an hour out.
///
/// Howard Hinnant's `civil_from_days`, which is the same arithmetic
/// `libra2-ui/src/clock.rs` uses for the same job and is written out again here because
/// that module reaches `crate::sysfs` and this daemon must not.
pub fn iso8601(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let mut rest = seconds.rem_euclid(86_400);
    let hour = rest / 3600;
    rest %= 3600;
    let minute = rest / 60;
    let second = rest % 60;
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}+00:00")
}

/// Days since 1970-01-01 to a year, a month and a day.
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ------------------------------------------------- where a book calibre sends
//                                                    is allowed to land

/// Is this an `lpath` this device will accept a book at?
///
/// calibre composes it from a template and it arrives over a network, so it is
/// checked rather than trusted. Four refusals, and every one of them is a real
/// shape rather than a hypothetical:
///
/// - empty, which names the directory itself;
/// - absolute, which would put a book outside the library;
/// - carrying a `..` component, which is the same thing said differently;
/// - carrying a NUL or a backslash, neither of which can be in a name on this
///   card and both of which are how a path becomes two paths.
///
/// A refused book is one line in the log and an `ERROR` back to calibre, which
/// is the message the protocol has for exactly this
/// (`driver.py`, `MESSAGE_SHOW_TOAST`).
pub fn safe_lpath(lpath: &str) -> bool {
    if lpath.is_empty() || lpath.len() > 1024 {
        return false;
    }
    if lpath.starts_with('/') || lpath.contains('\\') || lpath.contains('\0') {
        return false;
    }
    lpath.split('/').all(|part| !part.is_empty() && part != "." && part != "..")
}

/// Where a book with this `lpath` goes.
pub fn landing(root: &Path, lpath: &str) -> Option<PathBuf> {
    if !safe_lpath(lpath) {
        return None;
    }
    let mut out = root.to_path_buf();
    for part in lpath.split('/') {
        out.push(part);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/library/index.tab")
    }

    /// THE FIXTURE IS THE JOIN between this parser and `libra2-launcher/src/index.rs`'s
    /// writer. `index::tests::the_index_file_is_the_one_the_calibre_daemon_reads`
    /// writes exactly these bytes; this reads them. A change to the format on
    /// either side fails on the other, which is the whole reason the
    /// duplication at the head of this file is safe.
    #[test]
    fn the_launchers_own_index_is_read() {
        let text = std::fs::read_to_string(fixture()).expect("the index fixture");
        let known = parse_index(&text);
        assert_eq!(known.len(), 3, "{known:?}");
        assert_eq!(known[0].path, Path::new("/mnt/onboard/books/Middlemarch.epub"));
        assert_eq!(known[0].title, "Middlemarch");
        assert_eq!(known[0].author, "George Eliot");
        assert_eq!(known[0].series, "");
        assert_eq!(known[0].series_index, None);
        assert_eq!(known[1].title, "The Fellowship of the Ring");
        assert_eq!(known[1].series, "The Lord of the Rings");
        assert_eq!(known[1].series_index, Some(1));
        // The third row is the one with the awkward characters in it.
        assert_eq!(known[2].title, "A\ttitle with a tab");
        assert_eq!(known[2].author, "Somebody\\Else");
    }

    #[test]
    fn a_line_that_is_not_nine_fields_is_skipped_rather_than_guessed_at() {
        assert!(parse_index("a\tb\tc\n").is_empty());
        assert!(parse_index("# a comment\n\n").is_empty());
    }

    #[test]
    fn a_book_is_named_the_same_way_every_time() {
        let a = uuid_for("books/Middlemarch.epub");
        assert_eq!(a, uuid_for("books/Middlemarch.epub"));
        assert_ne!(a, uuid_for("books/Middlemarch2.epub"));
        // 8-4-4-4-12, which is the shape calibre stores as a uuid.
        let parts: Vec<&str> = a.split('-').collect();
        assert_eq!(parts.iter().map(|p| p.len()).collect::<Vec<_>>(), vec![8, 4, 4, 4, 12]);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit() || c == '-'));
    }

    #[test]
    fn an_lpath_is_the_path_under_the_books_directory() {
        let root = Path::new("/mnt/onboard");
        assert_eq!(
            lpath_of(root, Path::new("/mnt/onboard/books/A.epub")).as_deref(),
            Some("books/A.epub")
        );
        assert_eq!(lpath_of(root, Path::new("/elsewhere/A.epub")), None);
    }

    #[test]
    fn a_time_is_written_the_way_calibre_reads_one() {
        // date -u -d @1757030400 -> 2026-09-05T00:00:00+00:00
        assert_eq!(iso8601(1_757_030_400), "2025-09-05T00:00:00+00:00");
        assert_eq!(iso8601(0), "1970-01-01T00:00:00+00:00");
        assert_eq!(iso8601(86_399), "1970-01-01T23:59:59+00:00");
        assert_eq!(iso8601(86_400), "1970-01-02T00:00:00+00:00");
        // A leap day, which is where a wrong calendar shows up first.
        assert_eq!(iso8601(1_709_164_800), "2024-02-29T00:00:00+00:00");
        // And a device whose clock is behind the epoch still writes a date
        // rather than a panic.
        assert_eq!(iso8601(-1), "1969-12-31T23:59:59+00:00");
    }

    #[test]
    fn an_extension_is_what_follows_the_last_dot() {
        assert_eq!(extension_of("books/A.EPUB"), "epub");
        assert_eq!(extension_of("books/A.kepub.epub"), "epub");
        assert_eq!(extension_of("books/plain"), "");
        assert_eq!(extension_of("books.with.dots/plain"), "");
    }

    #[test]
    fn a_book_calibre_sends_may_not_land_outside_the_library() {
        for bad in [
            "",
            "/etc/passwd",
            "../../etc/passwd",
            "books/../../etc/passwd",
            "books/./A.epub",
            "books//A.epub",
            "books\\A.epub",
            "books/A\0.epub",
        ] {
            assert!(!safe_lpath(bad), "{bad:?}");
            assert_eq!(landing(Path::new("/mnt/onboard/books"), bad), None, "{bad:?}");
        }
        assert!(safe_lpath("A.epub"));
        assert!(safe_lpath("Author/Title - Author.epub"));
        assert_eq!(
            landing(Path::new("/mnt/onboard/books"), "Author/Title.epub"),
            Some(PathBuf::from("/mnt/onboard/books/Author/Title.epub"))
        );
    }

    fn scratch(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-calibred-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("scratch");
        p
    }

    #[test]
    fn the_card_is_walked_and_the_index_names_what_it_can() {
        let dir = scratch("scan");
        let root = dir.join("onboard");
        std::fs::create_dir_all(root.join("Fiction")).unwrap();
        std::fs::write(root.join("Fiction/Middlemarch.epub"), b"a book").unwrap();
        std::fs::write(root.join("Ulysses - James Joyce.epub"), b"another").unwrap();
        // The machinery directory is skipped, which is what keeps the reader's
        // own records and KOReader's whole library out of a book list.
        std::fs::create_dir_all(root.join(machinery())).unwrap();
        std::fs::write(root.join(machinery()).join("notabook.epub"), b"x").unwrap();

        let index = dir.join("index.tab");
        std::fs::write(
            &index,
            format!(
                "{}\t6\t0\t-\tEPUB\t-\tMiddlemarch\tGeorge Eliot\t\n",
                root.join("Fiction/Middlemarch.epub").display()
            ),
        )
        .unwrap();

        let data = dir.join("data");
        let books = scan(&root, &index, &data);
        assert_eq!(books.len(), 2, "{books:?}");
        assert_eq!(books[0].lpath, "Fiction/Middlemarch.epub");
        assert_eq!(books[0].title, "Middlemarch");
        assert_eq!(books[0].author, "George Eliot");
        // The one the index has never met is named from its own file name.
        assert_eq!(books[1].lpath, "Ulysses - James Joyce.epub");
        assert_eq!(books[1].title, "Ulysses");
        assert_eq!(books[1].author, "James Joyce");
        // And nothing has been read.
        assert!(!books[0].is_read);
        assert_eq!(books[0].last_read, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_the_reader_knows_about_a_book_goes_back_with_it() {
        let dir = scratch("records");
        let root = dir.join("onboard");
        std::fs::create_dir_all(&root).unwrap();
        let book = root.join("A.epub");
        std::fs::write(&book, b"a book").unwrap();
        let data = dir.join("data");
        std::fs::create_dir_all(&data).unwrap();

        // The reader finished it, and saved a position in it.
        crate::store::save_speed_in(
            &data,
            &book,
            &crate::speed::Speed { pages: 10, seconds: 600, sessions: 2, finished: true },
        );
        crate::store::save_in(&data, &book, "/body/DocFragment[9]", true, None);

        let books = scan(&root, &dir.join("nothing.tab"), &data);
        assert_eq!(books.len(), 1);
        assert!(books[0].is_read);
        assert!(books[0].last_read.is_some());

        let json = metadata_json(&books[0]);
        assert_eq!(json["_is_read_"], true);
        assert!(json["_last_read_date_"].is_string());
        assert_eq!(json["_sync_type_"], 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_books_metadata_carries_the_fields_calibre_reads() {
        let book = Book {
            lpath: "Fiction/A.epub".to_string(),
            path: PathBuf::from("/mnt/onboard/Fiction/A.epub"),
            size: 5140,
            mtime: 1_757_030_400,
            title: "A".to_string(),
            author: "Somebody".to_string(),
            series: "A Series".to_string(),
            series_index: Some(2),
            uuid: uuid_for("Fiction/A.epub"),
            is_read: false,
            last_read: None,
        };
        let j = metadata_json(&book);
        assert_eq!(j["lpath"], "Fiction/A.epub");
        assert_eq!(j["size"], 5140);
        assert_eq!(j["title"], "A");
        assert_eq!(j["authors"], serde_json::json!(["Somebody"]));
        assert_eq!(j["author_sort"], "Somebody");
        assert_eq!(j["series"], "A Series");
        assert_eq!(j["series_index"], 2);
        assert_eq!(j["tags"], serde_json::json!([]));
        assert!(j["thumbnail"].is_null());
        assert_eq!(j["last_modified"], "2025-09-05T00:00:00+00:00");
        assert!(j["_last_read_date_"].is_null());

        let id = id_json(&book, 3);
        assert_eq!(id["priKey"], 3);
        assert_eq!(id["uuid"], book.uuid);
        assert_eq!(id["lpath"], "Fiction/A.epub");
        assert_eq!(id["last_modified"], "2025-09-05T00:00:00+00:00");
        assert_eq!(id["extension"], "epub");
    }

    #[test]
    fn a_book_with_no_author_sends_an_empty_list_and_not_an_empty_name() {
        let book = Book { title: "A".to_string(), ..Book::default() };
        let j = metadata_json(&book);
        assert_eq!(j["authors"], serde_json::json!([]));
        assert!(j["series"].is_null());
        assert!(j["series_index"].is_null());
    }
}
