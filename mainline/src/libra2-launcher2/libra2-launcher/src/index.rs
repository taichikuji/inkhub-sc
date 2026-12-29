//! The library index: what every book on the card says about itself.
//!
//! Stock's My Books knows a title, an author, a series and a cover for every
//! book on the device, and it knows them the moment the screen opens. It can,
//! because Nickel keeps a database. Round 23 gives this launcher the same
//! knowledge and this module is where it is kept.
//!
//! # What is in a record, and what is deliberately not
//!
//! Where the file is, how big it is, when it last changed, what it is called,
//! who wrote it, what series it belongs to and which plate carries its
//! thumbnail. That is all. In particular:
//!
//! - **No reading state.** Whether a book is Unread, part read or Finished is
//!   the reader's business and the reader's records answer it
//!   (`libra2-launcher/src/recents.rs`). A copy here would be a second answer that goes stale
//!   the moment somebody turns a page.
//! - **No synopsis.** A description runs to a couple of kilobytes and My
//!   Library never shows one; the details sheet reads it out of the book at
//!   the moment it is opened, which is what opening a sheet costs anyway.
//! - **No digest in a RECORD.** A book's identity in this file is its path, and
//!   whether the record still describes the file under it is its size and its
//!   modification time, which is `libra2-ui/src/files.rs`'s own rule. Round 66
//!   does compute a digest to NAME a plate; see below.
//!
//! # Why it is one file and not one file per book
//!
//! The card is vfat on a class-4 microSD. A directory with a thousand small
//! files in it is a thousand directory entries to read before the first row
//! can be drawn, and vfat has no index of its own to make that cheap. One
//! tab-separated file is one read, and the whole of a three hundred book
//! library is about thirty kilobytes of it.
//!
//! It is written whole and renamed into place, which is the rule every other
//! writer of a file on this card keeps: a power cut during a save costs the
//! records written since the last one and never the file.
//!
//! # Why the thumbnails are named after their books (round 66)
//!
//! They were numbered: a plate was `0007.pgm` and the record said which number
//! was its. `Index::free_plate` handed the lowest free number to the next book
//! that wanted one, so a number meant a ROW POSITION and nothing more, and the
//! whole mapping was invalidated by any change of order. The bench found the
//! cost on 7 September 2026: three quarters of the covers on the first page of
//! My Books were not drawn, and the log showed the scanner copying every plate
//! it already had, over and over, because a numbered file could never be
//! recognised as the plate of the book in front of it.
//!
//! A plate is now `<digest>.pgm`, where the digest is `store::digest_of` - the
//! sha256 of the book's own path, which is the SAME 64-hex stem the reader
//! names its sidecars with. That is not a new idea in this system, it is the
//! one the reader has used since round 21, and it settles three things at
//! once: a plate is found from the book alone, no two books can share one, and
//! the name is 64 characters of lower-case hex, which vfat takes without any
//! escaping at all.
//!
//! Round 21's rule was that the launcher computes no digest. It computes one
//! here, for a NAME and never for an identity: a record still knows its book by
//! path, size and time, and nothing in this file hashes a book's CONTENT.
//!
//! Numbered plates from before this round are migrated on the first scan -
//! renamed to the name their record's book gives them - and then every
//! numbered file left in the directory is removed. See [`migrate_plates`].

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::store;

/// The index's own directory, under the launcher's directory on the card.
pub const DIR: &str = "library";
/// The records.
pub const FILE: &str = "index.tab";
/// The thumbnails, one plate per numbered file.
pub const THUMB_DIR: &str = "thumb";
/// A plate's extension. It is the same grey PGM the reader writes and
/// `libra2-launcher/src/recents.rs` reads, so one picture serves Home's row and both of My
/// Library's views.
///
/// ROUND 39B: IT IS THE JACKET AT ITS OWN SIZE and no longer a fixed 256 by
/// 339 card with the jacket centred on it. Nothing here reads the header - a
/// plate is copied byte for byte and decoded by `face::read_pgm`, which takes
/// whatever size it finds - so what changed is only what a screen does with the
/// aspect it can now see (`home::plate_w`).
pub const THUMB_EXT: &str = "pgm";

/// Where the index lives, given the card's mount point.
pub fn dir(onboard: &Path) -> PathBuf {
    crate::prefs::dir(onboard).join(DIR)
}

/// The file the records are in.
pub fn file(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// This book's plate, as a path (round 66).
///
/// The stem is `store::digest_of`, which is the sha256 of the book's own path
/// and is exactly the stem the reader's `<sha>.thumb.pgm`, `.home` and `.pos`
/// carry. The extension is this directory's, not the reader's: a plate here is
/// a copy the launcher owns and sweeps, and a plate there is the reader's.
pub fn plate_path(dir: &Path, book: &Path) -> PathBuf {
    dir.join(THUMB_DIR).join(format!("{}.{THUMB_EXT}", store::digest_of(book)))
}

/// Plate number `n`, as a path: the shape this directory had BEFORE round 66.
///
/// Kept for exactly one caller, [`migrate_plates`], which renames these onto
/// their books' own names and then sweeps whatever is left.
pub fn numbered_plate_path(dir: &Path, n: u32) -> PathBuf {
    dir.join(THUMB_DIR).join(format!("{n:04}.{THUMB_EXT}"))
}

/// Is this the name a plate had before round 66?
///
/// Digits and nothing else, whatever the width: `0007.pgm` and `12345.pgm`
/// were both names `free_plate` could hand out. A digest is 64 hex characters
/// and always has a letter in it in practice, but this asks for digits rather
/// than trusting that: a name that is all digits cannot be a sha256 of
/// anything this build would write, because this build writes 64 of them.
pub fn is_numbered_plate(name: &str) -> bool {
    match name.strip_suffix(&format!(".{THUMB_EXT}")) {
        Some(stem) => !stem.is_empty() && stem.len() < 64 && stem.bytes().all(|b| b.is_ascii_digit()),
        None => false,
    }
}

/// Put the numbered plates on their books' own names, then sweep the numbers
/// (round 66).
///
/// `was` is what [`Index::take_numbered`] gave back: every book whose line in
/// the file on the card said a NUMBER, which is every line any build before
/// this one wrote. Each one's plate is renamed to the name its book gives it,
/// and then every numbered file still in the directory is removed - the ones
/// just renamed are gone by definition, so what this sweeps is the orphans, the
/// plates of books that left the card while an older build was running.
///
/// A rename that fails is not fatal and not silent: the plate stays where it
/// is, the book has no cover under its own name, and the next pass of the
/// scanner copies or makes one. Returns how many were renamed and how many
/// numbered files were swept, so the caller can say it in one line.
pub fn migrate_plates(dir: &Path, was: &[(PathBuf, u32)]) -> (usize, usize, Vec<String>) {
    let mut moved = 0;
    let mut swept = 0;
    let mut faults = Vec::new();
    for (book, n) in was {
        let from = numbered_plate_path(dir, *n);
        if !from.is_file() {
            continue;
        }
        let to = plate_path(dir, book);
        // A digest plate already in place is the answer, and the numbered one
        // beside it is swept below rather than written over it.
        if to.exists() {
            continue;
        }
        match std::fs::rename(&from, &to) {
            Ok(()) => moved += 1,
            Err(e) => {
                faults.push(format!("cannot rename {} to {}: {e}", from.display(), to.display()))
            }
        }
    }
    let listing = match std::fs::read_dir(dir.join(THUMB_DIR)) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (moved, swept, faults),
        Err(e) => {
            faults.push(format!("cannot read {}: {e}", dir.join(THUMB_DIR).display()));
            return (moved, swept, faults);
        }
    };
    for e in listing.flatten() {
        let Some(name) = e.file_name().to_str().map(|s| s.to_string()) else { continue };
        if !is_numbered_plate(&name) {
            continue;
        }
        match std::fs::remove_file(e.path()) {
            Ok(()) => swept += 1,
            Err(e2) => faults.push(format!("cannot remove {}: {e2}", e.path().display())),
        }
    }
    (moved, swept, faults)
}

/// What a record knows about this book's thumbnail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Thumb {
    /// Nobody has looked yet. The scanner will.
    Wanted,
    /// There is a plate, in the index's own thumbnail directory, under the name
    /// [`plate_path`] gives this record's book.
    ///
    /// ROUND 66: it carried a NUMBER before this round, and the number was the
    /// whole fault the round exists for. The field in the file is now `p`, and
    /// a number in a file an older build wrote still reads as this - the plate
    /// under that number is renamed onto its book on the first scan.
    Plate,
    /// The book was opened and it carries no artwork at all. This is an
    /// ANSWER and not a failure: it stops the scanner asking the same question
    /// of the same file on every boot for the life of the device. A book whose
    /// thumbnail could not be made because something went wrong keeps
    /// [`Thumb::Wanted`] and is tried again.
    NoArtwork,
}

impl Thumb {
    fn as_str(&self) -> String {
        match self {
            Thumb::Wanted => "-".to_string(),
            Thumb::Plate => "p".to_string(),
            Thumb::NoArtwork => "x".to_string(),
        }
    }

    /// The field, and the number it may still be on a card an older build
    /// wrote.
    fn parse(v: &str) -> (Thumb, Option<u32>) {
        match v {
            "-" => (Thumb::Wanted, None),
            "x" => (Thumb::NoArtwork, None),
            "p" => (Thumb::Plate, None),
            other => match other.parse::<u32>() {
                // A PLATE FROM BEFORE ROUND 66. It exists, under a number, and
                // the number is handed to the migration.
                Ok(n) => (Thumb::Plate, Some(n)),
                // A field this build does not understand is a book whose
                // thumbnail is looked for again, which costs one engine run
                // and never a wrong picture.
                Err(_) => (Thumb::Wanted, None),
            },
        }
    }
}

/// One book, as the index knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub path: PathBuf,
    /// The file's size and modification time when the record was made. Size
    /// and mtime together are `libra2-ui/src/files.rs`'s answer to "is this the same
    /// file", and this is the one place in the tree where that answer is kept
    /// across sessions rather than taken twice seconds apart. The cost is
    /// vfat's two-second mtime granularity, which cannot make two different
    /// files look the same; it can only make one file look changed when it has
    /// been copied about, and the cost of that is one rescan.
    pub size: u64,
    pub mtime: i64,
    pub thumb: Thumb,
    /// `EPUB`, `MOBI`, `FB2`: the extension in capitals, which is what stock's
    /// own right-hand column says.
    pub format: String,
    pub title: String,
    pub author: String,
    pub series: String,
    pub series_index: Option<u32>,
}

impl Record {
    /// Does this record still describe the file on the card?
    pub fn describes(&self, book: &crate::files::BookFile) -> bool {
        self.size == book.size && self.mtime == book.mtime
    }

    /// What My Library shows when the record has nothing better: the file's
    /// own name, which is what the file browser has always shown.
    pub fn shown_title(&self) -> String {
        if !self.title.trim().is_empty() {
            return self.title.clone();
        }
        self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    }
}

/// Every record, and the order they were read in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Index {
    records: Vec<Record>,
    /// ROUND 66: the books whose line in the file said a plate NUMBER, which is
    /// every line any build before round 66 wrote and no line this one writes.
    /// [`Index::take_numbered`] hands it to the migration once and it is empty
    /// for ever after.
    numbered: Vec<(PathBuf, u32)>,
}

/// The header the file carries, so that somebody who opens it over USB can
/// tell what it is and what each column means.
const HEADER: &str = "\
# libra2-linux launcher: what every book on this card says about itself.
#
# One line a book, tab separated, in this order:
#
#   path  size  mtime  thumb  format  series-index  title  author  series
#
# size is bytes and mtime is seconds since the epoch; together they are how
# the launcher tells whether a line still describes the file it names. thumb
# is p for a book whose cover is in thumb/, under the sha256 of the path in
# the first column, or - for one nobody has looked for yet, or x for a book
# that carries no artwork. A number there is a plate from before round 66 and
# is renamed onto its book on the next scan. series-index is a number or -.
#
# A tab, a newline or a backslash inside a field is written \\t, \\n and \\\\.
#
# Safe to delete: the launcher builds it again, one book at a time, in the
# background. Not safe to edit while the launcher is running - it writes this
# file whole and your edit would go with the next save.
";

impl Index {
    pub fn records(&self) -> &[Record] {
        &self.records
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    /// The record for this book, or none.
    pub fn get(&self, path: &Path) -> Option<&Record> {
        self.records.iter().find(|r| r.path == path)
    }

    /// Put a record in, replacing the one for the same path.
    pub fn put(&mut self, record: Record) {
        match self.records.iter_mut().find(|r| r.path == record.path) {
            Some(slot) => *slot = record,
            None => self.records.push(record),
        }
    }

    /// Drop every record whose book is no longer on the card, and say which
    /// BOOKS that frees a plate for.
    ///
    /// The caller deletes the plates. This module does not, for the reason
    /// nothing else in this tree deletes from inside a parse: a function that
    /// both decides and destroys cannot be tested without a filesystem. Since
    /// round 66 what comes back is the departed books' paths rather than plate
    /// numbers, because the path IS the plate's name.
    pub fn retain(&mut self, on_card: &[crate::files::BookFile]) -> Vec<PathBuf> {
        let keep: std::collections::HashSet<&Path> =
            on_card.iter().map(|b| b.path.as_path()).collect();
        let mut freed = Vec::new();
        self.records.retain(|r| {
            if keep.contains(r.path.as_path()) {
                return true;
            }
            if r.thumb == Thumb::Plate {
                freed.push(r.path.clone());
            }
            false
        });
        // A book that has gone cannot want its old numbered plate migrated
        // either.
        let gone: std::collections::HashSet<&Path> = freed.iter().map(|p| p.as_path()).collect();
        self.numbered.retain(|(book, _)| !gone.contains(book.as_path()));
        freed
    }

    /// The books whose plate is still under a number, taken once (round 66).
    pub fn take_numbered(&mut self) -> Vec<(PathBuf, u32)> {
        std::mem::take(&mut self.numbered)
    }

    /// Read the file. A missing file is an empty index and not a failure: it
    /// is what a card that has never met this build has.
    pub fn parse(text: &str) -> Index {
        let mut records = Vec::new();
        let mut numbered = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim_end_matches('\r');
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            let f: Vec<&str> = line.split('\t').collect();
            if f.len() != 9 {
                say!(
                    "libra2-launcher2: library: {FILE} line {} has {} fields and not nine, \
                     so that book is looked at again",
                    n + 1,
                    f.len()
                );
                continue;
            }
            let path = PathBuf::from(unescape(f[0]));
            let (Ok(size), Ok(mtime)) = (f[1].parse::<u64>(), f[2].parse::<i64>()) else {
                say!(
                    "libra2-launcher2: library: {FILE} line {} has a size or a time that is \
                     not a number, so that book is looked at again",
                    n + 1
                );
                continue;
            };
            let (thumb, was) = Thumb::parse(f[3]);
            if let Some(number) = was {
                numbered.push((path.clone(), number));
            }
            records.push(Record {
                path,
                size,
                mtime,
                thumb,
                format: unescape(f[4]),
                series_index: f[5].parse::<u32>().ok(),
                title: unescape(f[6]),
                author: unescape(f[7]),
                series: unescape(f[8]),
            });
        }
        Index { records, numbered }
    }

    /// The file as it goes back to the card.
    ///
    /// Sorted by path, so that two saves of the same library produce the same
    /// bytes and a reader diffing the file over USB sees only what changed.
    pub fn render(&self) -> String {
        let mut rows: Vec<&Record> = self.records.iter().collect();
        rows.sort_by(|a, b| a.path.cmp(&b.path));
        let mut out = String::from(HEADER);
        for r in rows {
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                escape(&r.path.to_string_lossy()),
                r.size,
                r.mtime,
                r.thumb.as_str(),
                escape(&r.format),
                r.series_index.map(|n| n.to_string()).unwrap_or_else(|| "-".to_string()),
                escape(&r.title),
                escape(&r.author),
                escape(&r.series),
            ));
        }
        out
    }

    /// Read the index out of its directory.
    pub fn load(dir: &Path) -> Index {
        let path = file(dir);
        match std::fs::read_to_string(&path) {
            Ok(text) => Index::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Index::default(),
            Err(e) => {
                say!(
                    "libra2-launcher2: library: cannot read {}: {e}. The index is built \
                     again from the books on the card.",
                    path.display()
                );
                Index::default()
            }
        }
    }

    /// Write the index, whole and renamed into place.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        if let Err(e) = std::fs::create_dir_all(dir.join(THUMB_DIR)) {
            return Err(format!("cannot make {}: {e}", dir.join(THUMB_DIR).display()));
        }
        let path = file(dir);
        let temp = dir.join(format!("{FILE}.new"));
        std::fs::write(&temp, self.render().as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
        std::fs::rename(&temp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            format!("cannot put {} in place: {e}", path.display())
        })
    }

    /// Every record by path, for a caller that is about to look a great many
    /// of them up at once.
    pub fn by_path(&self) -> HashMap<&Path, &Record> {
        self.records.iter().map(|r| (r.path.as_path(), r)).collect()
    }
}

/// A tab, a newline or a backslash written so a line survives a round trip.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

/// The other half of [`escape`]. An unknown escape keeps its backslash, which
/// is what makes a hand edit somebody got slightly wrong survive legibly.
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

/// The extension in capitals, which is what the right-hand column of a row
/// says: `EPUB`, `MOBI`, `FB2`.
pub fn format_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_uppercase()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::BookFile;

    fn book(path: &str, size: u64, mtime: i64) -> BookFile {
        BookFile { path: PathBuf::from(path), size, mtime }
    }

    /// THE FIXTURE IS THE JOIN WITH THE CALIBRE DAEMON.
    ///
    /// `/usr/bin/libra2-calibred` reads this file to tell calibre what is on
    /// the card, and it has a reader of its own rather than this one - because
    /// `dir()` above reaches `crate::prefs`, which reaches `weather`, `sysfs`
    /// and `orient`, and `orient` reaches the framebuffer. A daemon with no
    /// screen must not link one (`libra2-calibred/src/library.rs` says so at its
    /// head).
    ///
    /// So the format is held by a fixture written from THIS side and read from
    /// the other: `fixtures/library/index.tab` is exactly what `render` makes
    /// of the three records below, and
    /// `calibred::library::tests::the_launchers_own_index_is_read` reads the
    /// same bytes back. A change to the escaping, the column order or the
    /// header fails on one side or the other.
    #[test]
    fn the_index_file_is_the_one_the_calibre_daemon_reads() {
        let mut ix = Index::default();
        ix.put(Record {
            path: PathBuf::from("/mnt/onboard/books/Middlemarch.epub"),
            size: 5140,
            mtime: 1_757_030_400,
            thumb: Thumb::Wanted,
            format: "EPUB".into(),
            title: "Middlemarch".into(),
            author: "George Eliot".into(),
            series: String::new(),
            series_index: None,
        });
        ix.put(Record {
            path: PathBuf::from("/mnt/onboard/books/Tolkien/Fellowship.epub"),
            size: 900_123,
            mtime: 1_757_030_401,
            thumb: Thumb::Plate,
            format: "EPUB".into(),
            title: "The Fellowship of the Ring".into(),
            author: "J R R Tolkien".into(),
            series: "The Lord of the Rings".into(),
            series_index: Some(1),
        });
        // The awkward one: a tab and a backslash inside two fields, which is
        // the whole reason this file has an escaping rule at all.
        ix.put(Record {
            path: PathBuf::from("/mnt/onboard/books/odd.epub"),
            size: 12,
            mtime: 1_757_030_402,
            thumb: Thumb::NoArtwork,
            format: "EPUB".into(),
            title: "A\ttitle with a tab".into(),
            author: "Somebody\\Else".into(),
            series: String::new(),
            series_index: None,
        });
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("fixtures/library/index.tab");
        let want = std::fs::read_to_string(&fixture).expect("the index fixture");
        assert_eq!(ix.render(), want, "{}", fixture.display());
        // And it round trips through this side's own parser as well.
        assert_eq!(Index::parse(&want).records().len(), 3);
    }

    fn record(path: &str, title: &str) -> Record {
        Record {
            path: PathBuf::from(path),
            size: 100,
            mtime: 200,
            thumb: Thumb::Wanted,
            format: "EPUB".into(),
            title: title.into(),
            author: "Alice Fenwick".into(),
            series: String::new(),
            series_index: None,
        }
    }

    #[test]
    fn a_record_round_trips_through_the_file() {
        let mut ix = Index::default();
        let mut r = record("/mnt/onboard/books/moor.epub", "The Wind on the Moor");
        r.series = "Moorland".into();
        r.series_index = Some(2);
        r.thumb = Thumb::Plate;
        ix.put(r.clone());
        let back = Index::parse(&ix.render());
        assert_eq!(back.records(), &[r]);
    }

    #[test]
    fn the_file_carries_a_header_a_person_can_read() {
        let text = Index::default().render();
        assert!(text.starts_with('#'));
        assert!(text.contains("path  size  mtime  thumb"));
        // And nothing else, because there are no records in it.
        assert!(text.lines().all(|l| l.starts_with('#')));
    }

    #[test]
    fn a_tab_in_a_title_survives_the_round_trip() {
        let mut ix = Index::default();
        let mut r = record("/mnt/onboard/a.epub", "One\tTwo\\Three");
        r.author = "Line\nBreak".into();
        ix.put(r.clone());
        let rendered = ix.render();
        // One line, whatever is inside the fields.
        assert_eq!(rendered.lines().filter(|l| !l.starts_with('#')).count(), 1);
        assert_eq!(Index::parse(&rendered).records(), &[r]);
    }

    #[test]
    fn a_path_with_a_tab_in_it_survives_too() {
        let mut ix = Index::default();
        ix.put(record("/mnt/onboard/od\td.epub", "Odd"));
        let back = Index::parse(&ix.render());
        assert_eq!(back.records()[0].path, PathBuf::from("/mnt/onboard/od\td.epub"));
    }

    #[test]
    fn a_short_line_is_skipped_and_the_rest_of_the_file_is_kept() {
        let text = "# head\n\
                    /a.epub\t1\t2\t-\tEPUB\t-\tA\tAuthor\t\n\
                    /b.epub\tnot enough fields\n\
                    /c.epub\t3\t4\t-\tEPUB\t-\tC\tAuthor\t\n";
        let ix = Index::parse(text);
        assert_eq!(ix.len(), 2);
        assert_eq!(ix.records()[0].title, "A");
        assert_eq!(ix.records()[1].title, "C");
    }

    #[test]
    fn a_line_whose_size_is_not_a_number_is_skipped() {
        let text = "/a.epub\tbig\t2\t-\tEPUB\t-\tA\tAuthor\t\n";
        assert!(Index::parse(text).is_empty());
    }

    #[test]
    fn the_three_thumbnail_states_are_told_apart() {
        assert_eq!(Thumb::parse("-"), (Thumb::Wanted, None));
        assert_eq!(Thumb::parse("x"), (Thumb::NoArtwork, None));
        assert_eq!(Thumb::parse("p"), (Thumb::Plate, None));
        // ROUND 66: A NUMBER IS A PLATE FROM BEFORE THIS ROUND. The record says
        // there is one, and the number goes to the migration, which is the only
        // thing in this build that has any use for it.
        assert_eq!(Thumb::parse("12"), (Thumb::Plate, Some(12)));
        // Anything else means look again, which costs an engine run and never
        // a wrong picture.
        assert_eq!(Thumb::parse("wat"), (Thumb::Wanted, None));
    }

    #[test]
    fn a_record_describes_a_file_by_size_and_time_together() {
        let r = record("/a.epub", "A");
        assert!(r.describes(&book("/a.epub", 100, 200)));
        assert!(!r.describes(&book("/a.epub", 101, 200)));
        assert!(!r.describes(&book("/a.epub", 100, 201)));
    }

    #[test]
    fn put_replaces_the_record_for_the_same_path() {
        let mut ix = Index::default();
        ix.put(record("/a.epub", "First"));
        ix.put(record("/a.epub", "Second"));
        assert_eq!(ix.len(), 1);
        assert_eq!(ix.records()[0].title, "Second");
    }

    #[test]
    fn retain_drops_the_books_that_have_gone_and_frees_their_plates() {
        let mut ix = Index::default();
        let mut a = record("/a.epub", "A");
        a.thumb = Thumb::Plate;
        let mut b = record("/b.epub", "B");
        b.thumb = Thumb::Plate;
        ix.put(a);
        ix.put(b);
        let freed = ix.retain(&[book("/a.epub", 100, 200)]);
        assert_eq!(freed, vec![PathBuf::from("/b.epub")]);
        assert_eq!(ix.len(), 1);
        assert_eq!(ix.records()[0].path, PathBuf::from("/a.epub"));
    }

    #[test]
    fn retain_frees_nothing_for_a_book_that_never_had_a_plate() {
        let mut ix = Index::default();
        ix.put(record("/a.epub", "A"));
        assert!(ix.retain(&[]).is_empty());
        assert!(ix.is_empty());
    }

    /// ROUND 66 ITEM 1: the plate is the BOOK's, not the row's.
    #[test]
    fn a_plate_is_named_after_its_book_and_no_two_books_share_one() {
        let d = Path::new("/card/library");
        let a = Path::new("/mnt/onboard/books/moor.epub");
        let b = Path::new("/mnt/onboard/books/Moor.epub");
        let plate = plate_path(d, a);
        // The stem is the reader's own: 64 hex characters of `store::digest_of`,
        // which is what names `<sha>.home` and `<sha>.thumb.pgm` beside it.
        let stem = plate.file_stem().unwrap().to_string_lossy().to_string();
        assert_eq!(stem, store::digest_of(a));
        assert_eq!(stem.len(), 64);
        assert!(stem.bytes().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(plate.parent(), Some(Path::new("/card/library/thumb")));
        assert_eq!(plate.extension(), Some(std::ffi::OsStr::new(THUMB_EXT)));
        // Two books that differ by one character do not collide, and the same
        // book asked twice gives the same answer whatever order the card was
        // walked in, which is the whole of what this round bought.
        assert_ne!(plate_path(d, a), plate_path(d, b));
        assert_eq!(plate_path(d, a), plate_path(d, a));
    }

    #[test]
    fn a_record_with_no_title_shows_the_file_name() {
        let mut r = record("/mnt/onboard/books/moor.epub", "");
        assert_eq!(r.shown_title(), "moor.epub");
        r.title = "The Wind on the Moor".into();
        assert_eq!(r.shown_title(), "The Wind on the Moor");
    }

    #[test]
    fn a_title_that_is_nothing_but_spaces_is_no_title() {
        let r = record("/books/a.epub", "   ");
        assert_eq!(r.shown_title(), "a.epub");
    }

    #[test]
    fn the_format_is_the_extension_in_capitals() {
        assert_eq!(format_of(Path::new("/a/b.epub")), "EPUB");
        assert_eq!(format_of(Path::new("/a/b.KePub")), "KEPUB");
        assert_eq!(format_of(Path::new("/a/b")), "");
    }

    #[test]
    fn the_file_is_written_in_path_order_whatever_order_it_was_built_in() {
        let mut ix = Index::default();
        ix.put(record("/z.epub", "Z"));
        ix.put(record("/a.epub", "A"));
        let text = ix.render();
        let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
        assert!(lines[0].starts_with("/a.epub"));
        assert!(lines[1].starts_with("/z.epub"));
    }

    #[test]
    fn an_unknown_escape_keeps_its_backslash() {
        assert_eq!(unescape("a\\qb"), "a\\qb");
        assert_eq!(unescape("trailing\\"), "trailing\\");
    }

    #[test]
    fn a_numbered_plate_is_four_digits_and_the_fifth_was_never_refused() {
        let d = Path::new("/card/library");
        assert_eq!(numbered_plate_path(d, 7), Path::new("/card/library/thumb/0007.pgm"));
        assert_eq!(numbered_plate_path(d, 12345), Path::new("/card/library/thumb/12345.pgm"));
        // And what the sweep will and will not take: a numbered name whatever
        // its width, and never a digest, whose stem is 64 characters.
        assert!(is_numbered_plate("0007.pgm"));
        assert!(is_numbered_plate("12345.pgm"));
        assert!(!is_numbered_plate("0007.txt"));
        assert!(!is_numbered_plate(".pgm"));
        assert!(!is_numbered_plate("index.tab"));
        let digest = store::digest_of(Path::new("/mnt/onboard/books/moor.epub"));
        assert!(!is_numbered_plate(&format!("{digest}.pgm")));
        // Not even the one digest in a million that happens to be all digits.
        assert!(!is_numbered_plate(&format!("{}.pgm", "7".repeat(64))));
    }

    /// ROUND 66 ITEM 1, the migration: the numbered files are renamed onto
    /// their books and then the numbers are swept.
    #[test]
    fn the_numbered_plates_are_migrated_and_then_the_numbers_are_swept() {
        let dir = std::env::temp_dir().join(format!("libra2-index-mig-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(THUMB_DIR)).unwrap();
        // A file an older build wrote: two books with numbered plates, one
        // with none at all.
        let text = "/a.epub\t1\t2\t3\tEPUB\t-\tA\tAuthor\t\n\
                    /b.epub\t3\t4\t9\tEPUB\t-\tB\tAuthor\t\n\
                    /c.epub\t5\t6\t-\tEPUB\t-\tC\tAuthor\t\n";
        let mut ix = Index::parse(text);
        // Every numbered line reads as a plate, and the numbers came out with
        // their books.
        assert_eq!(ix.records()[0].thumb, Thumb::Plate);
        assert_eq!(ix.records()[2].thumb, Thumb::Wanted);
        let was = ix.take_numbered();
        assert_eq!(
            was,
            vec![(PathBuf::from("/a.epub"), 3), (PathBuf::from("/b.epub"), 9)]
        );
        assert!(ix.take_numbered().is_empty(), "taken once and once only");

        std::fs::write(numbered_plate_path(&dir, 3), b"A's cover").unwrap();
        std::fs::write(numbered_plate_path(&dir, 9), b"B's cover").unwrap();
        // And an orphan: a plate whose book left the card under an older build.
        std::fs::write(numbered_plate_path(&dir, 4), b"nobody's").unwrap();

        let (moved, swept, faults) = migrate_plates(&dir, &was);
        assert_eq!((moved, swept), (2, 1));
        assert!(faults.is_empty(), "{faults:?}");
        assert_eq!(
            std::fs::read(plate_path(&dir, Path::new("/a.epub"))).unwrap(),
            b"A's cover"
        );
        assert_eq!(
            std::fs::read(plate_path(&dir, Path::new("/b.epub"))).unwrap(),
            b"B's cover"
        );
        // Not one numbered file is left, the orphan included.
        let left: Vec<String> = std::fs::read_dir(dir.join(THUMB_DIR))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| is_numbered_plate(n))
            .collect();
        assert!(left.is_empty(), "{left:?}");
        // Running it again is a no-op and not a second rename.
        assert_eq!(migrate_plates(&dir, &was).0, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_index_lives_under_the_launchers_own_directory() {
        let d = dir(Path::new("/mnt/onboard"));
        assert_eq!(d, Path::new("/mnt/onboard/libra2-linux/launcher/library"));
        assert_eq!(file(&d), Path::new("/mnt/onboard/libra2-linux/launcher/library/index.tab"));
    }

    #[test]
    fn a_missing_file_is_an_empty_index_and_not_a_failure() {
        let dir = std::env::temp_dir().join(format!("libra2-index-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(Index::load(&dir).is_empty());
    }

    #[test]
    fn save_then_load_gives_the_same_records() {
        let dir = std::env::temp_dir().join(format!("libra2-index-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut ix = Index::default();
        ix.put(record("/mnt/onboard/books/moor.epub", "The Wind on the Moor"));
        ix.save(&dir).unwrap();
        // And the thumbnail directory is made with it, so the scanner has
        // somewhere to put a plate before it makes one.
        assert!(dir.join(THUMB_DIR).is_dir());
        assert_eq!(Index::load(&dir), ix);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn by_path_finds_every_record() {
        let mut ix = Index::default();
        ix.put(record("/a.epub", "A"));
        ix.put(record("/b.epub", "B"));
        let map = ix.by_path();
        assert_eq!(map.get(Path::new("/b.epub")).map(|r| r.title.as_str()), Some("B"));
        assert!(map.get(Path::new("/c.epub")).is_none());
    }
}
