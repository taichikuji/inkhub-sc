//! The library scanner: one book at a time, behind whatever is on the glass.
//!
//! `libra2-launcher/src/index.rs` is what the launcher knows about the books on the card.
//! This is how it comes to know it, and the whole of the design is in one
//! sentence: **a scan never blocks a tap**.
//!
//! # The shape of it
//!
//! [`Scanner::step`] does at most one unit of work and returns. The loop in
//! `libra2-launcher/src/lib.rs` calls it when it has nothing else to do, exactly as it reaps
//! the Wi-Fi helper and the clock helper, so the scan advances between frames
//! and never inside one. There is no thread here and there is no thread
//! anywhere in this launcher: it is a single-threaded program that owns its
//! own poll loop, and a background thread writing an index another thread is
//! rendering from would be the one kind of bug this tree has never had.
//!
//! A unit of work is either reading one book's metadata, which is a few
//! kilobytes off the card and some string handling, or making one book's
//! thumbnail, which is a child process and is not waited for at all: it is
//! started, and a later `step` reaps it.
//!
//! # Metadata first, then pictures
//!
//! Every book gets a title before any book gets a cover. A reader who has just
//! copied thirty books across opens My Library and wants to see what is
//! there; the file names are on the glass immediately, the titles arrive over
//! the next second or two, and the covers fill in behind them. The other
//! order - each book completely, one at a time - would leave the bottom of the
//! list showing file names for a minute.
//!
//! # The thumbnails come from the reader, or from a plate it already made
//!
//! There is exactly one thing in this system that knows how to turn a book
//! into a picture, and it is the engine inside the reader binary. So the
//! scanner runs `libra2-reader --thumb BOOK OUT.pgm`, which is that engine
//! with no panel, no input and no position saved. It is niced to the bottom of
//! the run queue, because the only thing it must not do is make a page turn
//! feel slow.
//!
//! A book the reader has already been in has a plate already: round 21 has it
//! writing `<sha>.thumb.pgm` beside its other records on every open and every
//! park, at exactly the size this wants. That plate is COPIED rather than
//! remade, which costs one 86 kilobyte read and write instead of an engine
//! run. It is found the way `libra2-launcher/src/recents.rs` finds everything
//! else: by reading the `.home` records, each of which says which book it is
//! for.
//!
//! # ROUND 66: THE COPY HAPPENS ONCE
//!
//! It used to happen on every pass that asked. The bench found the cost on 7
//! September 2026 - "75% of the covers on the first page were not rendering" -
//! and the log said why: a hundred and twenty two "already has a plate from
//! the reader, copied to" lines in one day, thirty two of them in one minute,
//! each one an 86 kilobyte read and write of a picture that was already there.
//!
//! The memory of what has been copied is THE PLATE ITSELF. A plate that exists
//! and is newer than the reader's own is the answer. Within vfat's two-second
//! timestamp granularity, an idle step compares the bytes before deciding to
//! copy: an unchanged image is never written again. A reader who
//! opens the book again and gets a better jacket writes a newer plate, and the
//! next pass takes exactly one copy of it. There is no new file, no new
//! database and nothing to keep in step.
//!
//! # What a failure does
//!
//! A book whose metadata will not read gets a record with the file's name in
//! it and nothing else, and is not read again until the file changes. A book
//! whose thumbnail the engine says it has not got is marked as having none, and
//! is not asked again. A book whose thumbnail run FAILED - the binary is
//! missing, the card went away, the process was killed - keeps its "wanted"
//! mark and is tried again next time. The difference between those last two is
//! the whole reason [`crate::index::Thumb`] has three states and not two.
//!
//! # ROUND 66: A BOOK THAT WILL NOT INDEX IS NOT TRIED FOR EVER
//!
//! A words run that failed used to leave nothing behind but a line in a
//! `Vec<PathBuf>` in memory, so every start of the launcher began the loop
//! again: the same 2.8 MB novel, the same engine, the same failure, ten times
//! in one log on the bench device. It now leaves a `<digest>.failed` beside
//! the indexes with the engine's own last word inside it
//! ([`crate::words::Failed`]), and the book is not asked again until the file
//! under it changes.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::bookmeta::Meta;
use crate::files::BookFile;
use crate::index::{self, Index, Record, Thumb};
use crate::store;
use crate::words;

/// What the next unit of work is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// Read the book and write a record.
    Meta,
    /// Get this book a plate.
    Thumb,
    /// ROUND 55: get this book's words into the index Search looks inside.
    Words,
}

/// One unit of work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: i64,
    pub want: Want,
}

/// The next thing to do, or nothing when the index is complete.
///
/// Metadata for every book that has none or whose file has changed under its
/// record, and then a thumbnail for every book that wants one, in the order
/// the caller handed the books over. The caller sorts, so this is
/// deterministic: two runs over the same card do the same work in the same
/// order, which is what makes a half-finished scan resumable rather than
/// random.
pub fn next_job(on_card: &[BookFile], ix: &Index, words: &Words) -> Option<Job> {
    next_job_visible(on_card, ix, words, &[])
}

/// Metadata stays first; only wanted covers are reordered by the visible page.
/// The normal card order resumes when visible covers are settled or absent.
fn next_job_visible(on_card: &[BookFile], ix: &Index, words: &Words, visible: &[PathBuf]) -> Option<Job> {
    let known = ix.by_path();
    for book in on_card {
        let fresh = known.get(book.path.as_path()).is_some_and(|r| r.describes(book));
        if !fresh {
            return Some(Job {
                path: book.path.clone(),
                size: book.size,
                mtime: book.mtime,
                want: Want::Meta,
            });
        }
    }
    let preferred = visible.iter().take(crate::library::GRID_TILES.max(crate::library::LIST_ROWS))
        .filter_map(|path| on_card.iter().find(|book| &book.path == path));
    for book in preferred.chain(on_card.iter()) {
        if let Some(r) = known.get(book.path.as_path()) {
            if r.thumb == Thumb::Wanted {
                return Some(Job {
                    path: book.path.clone(),
                    size: book.size,
                    mtime: book.mtime,
                    want: Want::Thumb,
                });
            }
        }
    }
    // AND THE WORDS LAST (round 55), which is the brief's own order: after
    // the covers, because a reader looking at My Library is looking at
    // covers, and this is the most expensive thing the housekeeping does.
    for book in on_card {
        if words.wanted(book) {
            return Some(Job {
                path: book.path.clone(),
                size: book.size,
                mtime: book.mtime,
                want: Want::Words,
            });
        }
    }
    None
}

/// What the housekeeping knows about the word index (round 55).
///
/// The shelf itself; the books this session has already run the reader over,
/// so that one run cannot be started twice while its answer is still coming;
/// and, since round 66, the books that WILL NOT index, read off the card.
///
/// Round 55 left the last of those three in memory alone and said so: "the
/// next start tries again, exactly as a thumbnail that would not render is
/// tried again". A thumbnail that will not render costs one engine run over
/// one cover. A word index that will not build costs a walk of every page of
/// the book, and the bench log has one book paying it ten times. So it is
/// written down now, with the reason in it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Words {
    pub shelf: words::Shelf,
    pub tried: Vec<PathBuf>,
    /// ROUND 66: the tombstones on the card, read once at start.
    pub failed: Vec<words::Failed>,
}

impl Words {
    /// Does this book want an index?
    ///
    /// Four answers and they are all no when the shelf is FULL: a card with
    /// more books than the budget holds indexes as many as fit, in the order
    /// the card is walked, rather than evicting one book to make room for
    /// another and then the other way round on the next pass.
    pub fn wanted(&self, book: &BookFile) -> bool {
        if self.tried.iter().any(|p| *p == book.path) {
            return false;
        }
        // ROUND 66: A BOOK THAT WOULD NOT INDEX, and the file under it has not
        // changed since it would not. The answer would be the same answer.
        if self.marked(book) {
            return false;
        }
        if self.shelf.current(&book.path, book.size, book.mtime) {
            return false;
        }
        // A book whose index is STALE is rebuilt whether or not there is room,
        // because the room is already spent on the copy that is wrong.
        self.shelf.of(&book.path).is_some() || self.shelf.has_room()
    }

    /// Is there a tombstone for this book, and does it still describe the file?
    pub fn marked(&self, book: &BookFile) -> bool {
        self.failed
            .iter()
            .any(|f| f.book == book.path && f.describes(book.size, book.mtime))
    }

    /// Drop the tombstones of books that are no longer on the card, and say
    /// which files went. `words::Shelf::retain`'s own rule: a mark about
    /// nothing is a file about nothing.
    pub fn retain(&mut self, dir: &Path, on_card: &[PathBuf]) -> Vec<PathBuf> {
        let mut gone = Vec::new();
        self.failed.retain(|f| {
            if on_card.iter().any(|b| *b == f.book) {
                return true;
            }
            let file = words::Failed::file_in(dir, &store::digest_of(&f.book));
            let _ = std::fs::remove_file(&file);
            gone.push(file);
            false
        });
        gone
    }

    /// Forget this book's tombstone, on the card and here. Called when a run
    /// SUCCEEDED, which is the one thing that can prove the mark wrong.
    fn unmark(&mut self, dir: &Path, book: &Path) {
        let file = words::Failed::file_in(dir, &store::digest_of(book));
        let _ = std::fs::remove_file(&file);
        self.failed.retain(|f| f.book != book);
    }

    /// How many of the books on the card have a current index, and how many
    /// there are: the two numbers My Library's notice line says.
    pub fn done(&self, on_card: &[BookFile]) -> (usize, usize) {
        let done = on_card
            .iter()
            .filter(|b| self.shelf.current(&b.path, b.size, b.mtime))
            .count();
        (done, on_card.len())
    }
}

/// What a book says about itself, whichever format it is in.
///
/// The dispatch is on the extension and not on the bytes, which is the same
/// choice `libra2-ui/src/files.rs` makes about what counts as a book and for the same
/// reason: this device has to decide before it opens anything, and a reader
/// who names a file `.epub` has said what they think it is.
///
/// A format that carries no metadata at all - plain text, HTML, a comic
/// archive - falls back to the file's own name, which is the only thing there
/// is. So does a book whose metadata will not read: the name is never worse
/// than nothing.
pub fn read_meta(path: &Path) -> Meta {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let fallback = crate::bookmeta::from_name(&name);
    let found = match ext.as_str() {
        "epub" | "kepub" => match crate::epub::read(path) {
            Ok(m) => m,
            Err(e) => {
                say!("libra2-launcher2: library: {}: {e}", path.display());
                Meta::default()
            }
        },
        "fb2" => match std::fs::read(path) {
            Ok(bytes) => crate::bookmeta::from_fb2(&bytes),
            Err(e) => {
                say!("libra2-launcher2: library: cannot read {}: {e}", path.display());
                Meta::default()
            }
        },
        // A MOBI's own metadata is in its first few kilobytes, so the whole
        // file is read and the header taken off the front of it. These are
        // small next to an EPUB and there is no seeking to be saved.
        "mobi" | "azw" | "azw3" => match std::fs::read(path) {
            Ok(bytes) => crate::bookmeta::from_mobi(&bytes),
            Err(e) => {
                say!("libra2-launcher2: library: cannot read {}: {e}", path.display());
                Meta::default()
            }
        },
        _ => Meta::default(),
    };
    Meta {
        title: pick(&found.title, &fallback.title),
        author: pick(&found.author, &fallback.author),
        series: found.series,
        series_index: found.series_index,
    }
}

/// The book's own word for it, or the file name's, in that order.
fn pick(found: &str, fallback: &str) -> String {
    if found.trim().is_empty() {
        fallback.trim().to_string()
    } else {
        found.trim().to_string()
    }
}

/// The record a job produces, given what the book said.
///
/// Split out from the reading so that the shape of a record can be tested
/// without a book on disk, which is what most of this module's own tests do.
pub fn record_for(job: &Job, meta: &Meta) -> Record {
    Record {
        path: job.path.clone(),
        size: job.size,
        mtime: job.mtime,
        thumb: Thumb::Wanted,
        format: index::format_of(&job.path),
        title: meta.title.clone(),
        author: meta.author.clone(),
        series: meta.series.clone(),
        series_index: meta.series_index,
    }
}

/// Which of the reader's own plates belongs to which book.
///
/// The `.home` records name the book they are for, so this is a readdir of the
/// reader's data directory and a read of each record: a few dozen files on the
/// device a person actually owns, because the only books with one are the ones
/// that have been opened. Nothing here computes a digest; the STEM of the file
/// is the key, exactly as it is in `libra2-launcher/src/recents.rs`.
///
/// TWO DIRECTORIES SINCE ROUND 37: the records are on the card and the plates
/// are in the cache on p1, because a plate is a picture the engine can make
/// again and a record is the only thing that says a book was ever opened.
pub fn readers_plates(data: &Path, cache: &Path) -> Vec<(PathBuf, PathBuf)> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(data) else { return out };
    for e in entries.flatten() {
        let Some(name) = e.file_name().to_str().map(|s| s.to_string()) else { continue };
        let Some(stem) = name.strip_suffix(crate::recents::HOME_EXT) else { continue };
        let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
        let facts = crate::face::Facts::parse(&text);
        if facts.path.is_empty() {
            continue;
        }
        let plate = crate::recents::thumb_path(cache, stem);
        if plate.is_file() {
            out.push((PathBuf::from(facts.path), plate));
        }
    }
    out
}

/// ROUND 66: have we already copied this plate?
///
/// Two stats usually answer. The reader's cache is ext4 but the destination
/// may be vfat, whose timestamp rounds to two seconds. In that ambiguous
/// interval compare the bytes: rounding must neither cause repeated writes
/// nor hide a second changed image in the same interval.
///
/// A source that cannot be measured answers NO, so the copy is attempted and
/// its own error is what a person sees. A destination that is not there
/// answers no for the ordinary reason.
fn have_it(source: &Path, plate: &Path) -> bool {
    match plate_current_by_time(source, plate) {
        Some(answer) => answer,
        None => match (std::fs::read(source), std::fs::read(plate)) {
            (Ok(theirs), Ok(mine)) => theirs == mine,
            _ => false,
        },
    }
}

/// None means an idle byte comparison is needed; refresh itself only stats.
fn plate_current_by_time(source: &Path, plate: &Path) -> Option<bool> {
    let (Ok(theirs), Ok(mine)) = (std::fs::metadata(source), std::fs::metadata(plate)) else {
        return Some(false);
    };
    if !mine.is_file() || mine.len() == 0 || mine.len() != theirs.len() {
        return Some(false);
    }
    match (theirs.modified(), mine.modified()) {
        (Ok(t), Ok(m)) if m < t => Some(false),
        (Ok(t), Ok(m)) if m.duration_since(t).unwrap_or_default().as_secs() >= 2 => Some(true),
        (Ok(_), Ok(_)) => None,
        // A filesystem that will not say when a file changed cannot be asked
        // this question, and the plate being there is the best answer there is.
        // vfat says, and so does the ext4 the cache is on.
        _ => Some(true),
    }
}

/// Publish a complete, readable plate without truncating the previous one.
/// Round the source timestamp up to a vfat-safe two-second boundary. The
/// ambiguous interval is byte-compared by have_it, including another source
/// update within the same interval. Failures leave the previous plate intact.
fn copy_reader_plate(source: &Path, plate: &Path) -> std::io::Result<()> {
    let modified = std::fs::metadata(source)?.modified()?;
    let bytes = std::fs::read(source)?;
    crate::face::read_pgm(&bytes)
        .map_err(|why| std::io::Error::new(std::io::ErrorKind::InvalidData, why))?;
    if let Some(parent) = plate.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let temporary = plate.with_extension("pgm.copy");
    let result = (|| {
        std::fs::write(&temporary, bytes)?;
        let stamp = modified.duration_since(std::time::UNIX_EPOCH).map(|age| {
            let round_up = u64::from(age.as_secs() % 2 != 0 || age.subsec_nanos() != 0);
            std::time::UNIX_EPOCH + std::time::Duration::from_secs((age.as_secs() / 2 + round_up) * 2)
        }).unwrap_or(modified);
        std::fs::File::open(&temporary)?.set_modified(stamp)?;
        std::fs::rename(&temporary, plate)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    result
}

/// ROUND 66: the engine's own last word, out of what a failed run wrote.
///
/// The LAST line the run said, because the run says what it is doing as it
/// goes and the thing that stopped it is the last of those. The reader's OWN
/// last line for preference: the engine underneath it writes the odd note of
/// its own on the way past, and the sentence that names the fault is written
/// by the program that decided to stop. Lines this system wrote carry the
/// log's stamp on the front; it is taken off, because the tombstone carries
/// the book's own time and a second time in the middle of a sentence reads as
/// noise.
///
/// A run that failed and said nothing gets a sentence saying exactly that,
/// rather than an empty field: "why" is the whole point of the file.
fn last_word(output: &str) -> String {
    let lines: Vec<&str> = output.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
    let ours = lines.iter().rev().find(|l| l.contains("libra2-reader:"));
    let Some(line) = ours.copied().or_else(|| lines.last().copied()) else {
        return "the run failed and wrote nothing to say why".to_string();
    };
    match line.strip_prefix('[').and_then(|rest| rest.split_once(']')) {
        Some((_stamp, said)) => said.trim().to_string(),
        None => line.to_string(),
    }
}

/// The scanner, as `libra2-launcher/src/lib.rs` holds it.
pub struct Scanner {
    /// The index's own directory on the card, or none when there is no card
    /// and therefore nowhere to keep an index.
    dir: Option<PathBuf>,
    /// The reader's durable directory, where its own plates are.
    data: Option<PathBuf>,
    /// The reader's cache directory on p1, where its plates are since round 37.
    cache: PathBuf,
    /// The reader binary, out of the installed app's own directory rather than
    /// a path written down here.
    reader: Option<PathBuf>,
    /// Every book on the card, in path order.
    on_card: Vec<BookFile>,
    /// What the launcher knows.
    pub index: Index,
    /// The run in flight and the job it is for. A words run is in the same
    /// slot, because one unit of work at a time is one unit of work at a time.
    running: Option<(Job, Child)>,
    words_allowed: bool,
    /// Existing indexed covers whose reader plate changed. These are copies,
    /// never engine jobs, and do not erase a usable Plate on failure.
    refresh_plates: Vec<(BookFile, PathBuf)>,
    /// Reader sidecars are listed once per sweep, shared by all thumbnail jobs.
    reader_plates: Option<std::collections::HashMap<PathBuf, PathBuf>>,
    /// A replaced file can have the same second-resolution image-cache key.
    plates_changed: bool,
    /// ROUND 55: where the word indexes go, and what is in there now.
    words_dir: Option<PathBuf>,
    pub words: Words,
    /// Completion is remembered until a refresh or a unit of work changes
    /// the inputs. Idle checks must not rebuild the index's path map.
    settled: std::cell::Cell<bool>,
    /// Has anything changed since the index was last written?
    dirty: bool,
    /// Has anything changed since the caller last redrew?
    changed: bool,
    /// Has the "there is no reader here" line been said yet?
    ///
    /// Once per scan and not once per book: without it a card of three hundred
    /// books would write three hundred identical lines into the log on a
    /// device that simply has no reader installed.
    said_no_reader: bool,
}

impl Scanner {
    /// A scanner with nothing to do, which is what a device with no card has.
    pub fn idle() -> Scanner {
        Scanner {
            dir: None,
            data: None,
            // The cache is p1's own path, which is there whether or not the
            // card is: this launcher is running off it.
            cache: PathBuf::from(crate::face::DIR),
            reader: None,
            on_card: Vec::new(),
            index: Index::default(),
            running: None,
            words_allowed: true,
            refresh_plates: Vec::new(),
            reader_plates: None,
            plates_changed: false,
            words_dir: None,
            words: Words::default(),
            settled: std::cell::Cell::new(false),
            dirty: false,
            changed: false,
            said_no_reader: false,
        }
    }

    /// A scanner over a card, with the reader's directory and binary if there
    /// are any.
    ///
    /// A missing reader is not a failure and not a refusal to scan: every
    /// title, author and series still lands, and the books simply have no
    /// covers. A launcher built without the reader feature is exactly that
    /// device, and so is one whose reader has not been installed yet.
    pub fn new(
        dir: PathBuf,
        data: Option<PathBuf>,
        cache: PathBuf,
        reader: Option<PathBuf>,
        words_dir: Option<PathBuf>,
    ) -> Scanner {
        let mut index = Index::load(&dir);
        // ROUND 66: THE PLATES COME OVER TO THEIR BOOKS' OWN NAMES, once, here,
        // before anything looks for one. A card this build has already seen has
        // no numbered lines in its file and this costs one `read_dir` of a
        // directory it is about to use anyway.
        let was = index.take_numbered();
        let (moved, swept, faults) = index::migrate_plates(&dir, &was);
        for why in faults {
            say!("libra2-launcher2: library: {why}");
        }
        if moved > 0 || swept > 0 {
            say!(
                "libra2-launcher2: library: {moved} plate(s) now carry their own book's name \
                 and {swept} numbered file(s) went with the old scheme"
            );
        }
        // ROUND 55: the word indexes already on the card. One readdir and one
        // small header a book, read once at start, because a query needs to
        // know which file is which book and nothing else does.
        let shelf = match &words_dir {
            Some(d) => words::Shelf::read(d),
            None => words::Shelf::default(),
        };
        for why in &shelf.faults {
            say!("libra2-launcher2: library: {why}");
        }
        // ROUND 66: and the books that would not index, on the same terms.
        let (failed, why_not) = match &words_dir {
            Some(d) => words::failures(d),
            None => (Vec::new(), Vec::new()),
        };
        for why in why_not {
            say!("libra2-launcher2: library: {why}");
        }
        for mark in &failed {
            say!(
                "libra2-launcher2: library: {} would not index and is left alone until it \
                 changes: {}",
                mark.book.display(),
                mark.why
            );
        }
        Scanner {
            dir: Some(dir),
            data,
            cache,
            reader,
            on_card: Vec::new(),
            index,
            running: None,
            words_allowed: true,
            refresh_plates: Vec::new(),
            reader_plates: None,
            plates_changed: false,
            words_dir,
            words: Words { shelf, tried: Vec::new(), failed },
            settled: std::cell::Cell::new(false),
            dirty: false,
            changed: false,
            said_no_reader: false,
        }
    }

    /// Take a fresh walk of the card, drop the records whose books have gone
    /// and delete the plates that frees.
    pub fn refresh(&mut self, mut on_card: Vec<BookFile>) {
        self.settled.set(false);
        self.said_no_reader = false;
        on_card.sort_by(|a, b| a.path.cmp(&b.path));
        self.on_card = on_card;
        // ROUND 55: an index of a book that has left the card is spending the
        // budget on nothing, so it goes with the book.
        let here: Vec<PathBuf> = self.on_card.iter().map(|b| b.path.clone()).collect();
        for file in self.words.shelf.retain(&here) {
            say!("libra2-launcher2: library: {} is of a book that has gone", file.display());
        }
        // ROUND 66: and a tombstone about a book that has gone is a file about
        // nothing.
        if let Some(wd) = self.words_dir.clone() {
            for file in self.words.retain(&wd, &here) {
                say!("libra2-launcher2: library: {} is of a book that has gone", file.display());
            }
        }
        let freed = self.index.retain(&self.on_card);
        if !freed.is_empty() {
            self.dirty = true;
            self.changed = true;
        }
        let Some(dir) = self.dir.clone() else { return };
        for book in freed {
            let plate = index::plate_path(&dir, &book);
            match std::fs::remove_file(&plate) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    say!("libra2-launcher2: library: cannot remove {}: {e}", plate.display())
                }
            }
        }
        self.refresh_reader_plates();
    }

    /// Check the reader's plates on arrival and return from an app, including
    /// when the card's book files have not changed. Previously only Wanted
    /// covers reached begin_thumb, so a persisted Plate could never improve.
    /// This gathers paths/stats; each actual copy remains one idle step.
    pub fn refresh_reader_plates(&mut self) {
        self.settled.set(false);
        self.refresh_plates.clear();
        self.reader_plates = None;
        let (Some(data), Some(dir)) = (&self.data, &self.dir) else { return };
        let plates: std::collections::HashMap<_, _> = readers_plates(data, &self.cache).into_iter().collect();
        self.reader_plates = Some(plates);
        let known = self.index.by_path();
        for (path, source) in self.reader_plates.as_ref().unwrap() {
            let Some(book) = self.on_card.iter().find(|b| &b.path == path) else { continue };
            let Some(record) = known.get(path.as_path()) else { continue };
            if record.describes(book)
                && record.thumb != Thumb::Wanted
                && plate_current_by_time(&source, &index::plate_path(dir, &path)) != Some(true)
            {
                self.refresh_plates.push((book.clone(), source.clone()));
            }
        }
        self.refresh_plates.sort_by(|a, b| b.0.path.cmp(&a.0.path));
    }

    /// A real replacement invalidates decoded pictures even on filesystems
    /// whose timestamp resolution would otherwise retain the old cache key.
    pub fn take_plates_changed(&mut self) -> bool {
        std::mem::take(&mut self.plates_changed)
    }

    /// The books on the card, as the last walk found them.
    pub fn on_card(&self) -> &[BookFile] {
        &self.on_card
    }

    /// Pause the expensive word worker without throwing away its progress.
    /// A paused worker must not hold the device awake or count as failed.
    pub fn allow_words(&mut self, allowed: bool) {
        if allowed == self.words_allowed { return; }
        if let Some((job, child)) = &self.running {
            if job.want == Want::Words {
                unsafe { libc::kill(child.id() as i32, if allowed { libc::SIGCONT } else { libc::SIGSTOP }); }
            }
        }
        if !allowed { self.flush(); }
        self.words_allowed = allowed;
        self.changed = true;
        self.settled.set(false);
    }

    pub fn cancel_words(&mut self) {
        if self.running.as_ref().is_some_and(|(j,_)|j.want == Want::Words) {
            let (job,mut child)=self.running.take().unwrap();
            let _=child.kill(); let _=child.wait();
            self.words.tried.retain(|p|p != &job.path);
            if let Some(dir)=&self.words_dir {
                let _=std::fs::remove_file(words::Failed::part_in(dir,&store::digest_of(&job.path)));
            }
            self.settled.set(false);
        }
    }

    /// Is there a thumbnail run in flight?
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Is there anything left to do?
    ///
    /// **INCLUDING THE WRITING OF THE INDEX**, since round 66, and that is not
    /// tidiness. The caller's loop is `if !done() { step() }`, and [`flush`]
    /// lives in the branch of `step` that runs when there is no job left - so a
    /// scanner that said it was done the moment the last job finished never got
    /// the pass that writes the file. The bench device had thirty two plates in
    /// `library/thumb/` and no `index.tab` beside them at all, so every start
    /// read every book again and asked for every cover again. One more `step`
    /// and the file is on the card.
    ///
    /// [`flush`]: Scanner::flush
    pub fn done(&self) -> bool {
        if self.running.as_ref().is_some_and(|(j,_)|j.want != Want::Words || self.words_allowed)
            || !self.refresh_plates.is_empty() || self.dirty {
            return false;
        }
        if !self.settled.get() {
            self.settled.set(next_job(&self.on_card, &self.index, &self.words)
                .is_none_or(|j| j.want == Want::Words && !self.words_allowed));
        }
        self.settled.get()
    }

    /// How far the word index has got, while there is any of it left to do
    /// (round 55).
    ///
    /// `None` the moment there is no words job waiting, which is both the
    /// finished card and the card whose index has filled the budget: My
    /// Library's notice line says what is happening and stops when nothing is.
    pub fn indexing(&self) -> Option<(usize, usize)> {
        if !self.words_allowed { return None; }
        let waiting = matches!(self.running.as_ref().map(|(j, _)| j.want), Some(Want::Words))
            || self.on_card.iter().any(|b| self.words.wanted(b));
        if !waiting {
            return None;
        }
        Some(self.words.done(&self.on_card))
    }

    /// Has the index changed since this was last asked? Asking clears it.
    ///
    /// The caller redraws My Library when it says yes, which is what turns a
    /// row showing a file name into a row showing a title without the reader
    /// having to do anything.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    /// One unit of work.
    ///
    /// It reaps a running thumbnail first, because that is the cheapest thing
    /// it can do and because a child that has finished is holding a process
    /// slot for nothing.
    pub fn step(&mut self) {
        self.step_visible(&[]);
    }

    /// Take the latest visible page for this pass without retaining a stale queue.
    /// Running children are reaped normally, never interrupted just to reorder.
    pub fn step_visible(&mut self, visible: &[PathBuf]) {
        if self.done() {
            return;
        }
        self.settled.set(false);
        if self.reap() {
            return;
        }
        if self.running.is_some() {
            return;
        }
        let job = next_job_visible(&self.on_card, &self.index, &self.words, visible);
        if !matches!(job.as_ref().map(|j| j.want), Some(Want::Meta)) {
            let visible_copy = visible.iter().find_map(|path|
                self.refresh_plates.iter().position(|(book, _)| &book.path == path));
            let visible_cover = job.as_ref().is_some_and(|j|
                j.want == Want::Thumb && visible.contains(&j.path));
            let copy = visible_copy.or_else(|| if visible_cover { None }
                else { self.refresh_plates.len().checked_sub(1) });
            if let Some(at) = copy {
                let (book, source) = self.refresh_plates.remove(at);
                self.refresh_reader_plate(&book, &source);
                return;
            }
        }
        let Some(job) = job else {
            // Nothing left. The index is written once, here, rather than after
            // every record: a scan of three hundred books would otherwise
            // write a thirty kilobyte file three hundred times on a class-4
            // card.
            self.flush();
            return;
        };
        match job.want {
            Want::Meta => {
                let meta = read_meta(&job.path);
                self.index.put(record_for(&job, &meta));
                self.dirty = true;
                self.changed = true;
            }
            Want::Thumb => self.begin_thumb(job),
            Want::Words if self.words_allowed => self.begin_words(job),
            Want::Words => self.flush(),
        }
    }

    fn refresh_reader_plate(&mut self, book: &BookFile, source: &Path) {
        let Some(dir) = &self.dir else { return };
        let Some(record) = self.index.get(&book.path) else { return };
        if !record.describes(book) || !self.on_card.iter().any(|b| b == book) {
            return;
        }
        let plate = index::plate_path(dir, &book.path);
        if have_it(source, &plate) {
            return;
        }
        match copy_reader_plate(source, &plate) {
            Ok(()) => {
                if record.thumb != Thumb::Plate {
                    self.index.put(Record { thumb: Thumb::Plate, ..record.clone() });
                    self.dirty = true;
                }
                self.changed = true;
                self.plates_changed = true;
                say!("libra2-launcher2: library: refreshed {} from the reader", plate.display());
            }
            Err(e) => say!(
                "libra2-launcher2: library: cannot refresh {}: {e}; the previous cover is kept",
                plate.display()
            ),
        }
    }

    /// Write the index if anything has changed since it was last written.
    pub fn flush(&mut self) {
        if !self.dirty {
            return;
        }
        let Some(dir) = &self.dir else {
            self.dirty = false;
            return;
        };
        match self.index.save(dir) {
            Ok(()) => say!(
                "libra2-launcher2: library: wrote {} with {} book(s) in it",
                index::file(dir).display(),
                self.index.len()
            ),
            Err(e) => say!("libra2-launcher2: library: {e}"),
        }
        self.dirty = false;
    }

    /// Start, or answer without starting, one book's thumbnail.
    fn begin_thumb(&mut self, job: Job) {
        let Some(dir) = self.dir.clone() else { return };
        let plate = index::plate_path(&dir, &job.path);

        // The reader's own plate first, when there is one: a copy beats an
        // engine run by three orders of magnitude and produces the same
        // picture, because it IS the same picture.
        if let Some(data) = &self.data {
            let plates = self.reader_plates.get_or_insert_with(||
                readers_plates(data, &self.cache).into_iter().collect());
            let mine = plates.get(&job.path).cloned();
            if let Some(source) = mine {
                // ROUND 66: AND ONLY ONCE. The plate on disk is the memory of
                // the copy, and its time against the reader's is the memory of
                // WHICH copy: a plate at least as new as the reader's own is
                // the same picture, and copying it again would be 86 kilobytes
                // of card wear and a log line for nothing.
                if have_it(&source, &plate) {
                    self.finish_thumb(&job, Thumb::Plate);
                    return;
                }
                match copy_reader_plate(&source, &plate) {
                    Ok(_) => {
                        say!(
                            "libra2-launcher2: library: {} already has a plate from the \
                             reader, copied to {}",
                            job.path.display(),
                            plate.display()
                        );
                        self.finish_thumb(&job, Thumb::Plate);
                        return;
                    }
                    Err(e) => say!(
                        "libra2-launcher2: library: cannot copy {} to {}: {e}. The engine \
                         is asked instead.",
                        source.display(),
                        plate.display()
                    ),
                }
            }
        }

        let Some(reader) = self.reader.clone() else {
            // No reader on this device, so no covers on this device, and the
            // mark stays "wanted" so that installing one later fills them in.
            self.on_card.retain(|b| b.path != job.path);
            if !self.said_no_reader {
                self.said_no_reader = true;
                say!(
                    "libra2-launcher2: library: there is no reader binary on this device, \
                     so the books have no covers. Everything else in the library is \
                     unaffected."
                );
            }
            return;
        };
        if let Some(parent) = plate.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                say!(
                    "libra2-launcher2: library: cannot make {}: {e}",
                    parent.display()
                );
                return;
            }
        }
        let child = Command::new(&reader)
            .arg("--thumb")
            .arg(&job.path)
            .arg(&plate)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(child) => {
                // LOWEST PRIORITY, and it is the whole of what makes this safe
                // to run behind a reading page: a cover being made must never
                // be the reason a page turn waits. Set from here rather than
                // through a pre-exec hook because the few milliseconds before
                // it takes effect cost nothing, and a hook runs between fork
                // and exec where almost nothing is allowed.
                //
                // A refusal is ignored on purpose: not every kernel and not
                // every container permits it, and the answer to "this could
                // not be niced" is still to make the thumbnail.
                unsafe {
                    libc::setpriority(libc::PRIO_PROCESS, child.id(), 19);
                }
                self.running = Some((job, child));
            }
            Err(e) => {
                say!(
                    "libra2-launcher2: library: cannot run {} for {}: {e}",
                    reader.display(),
                    job.path.display()
                );
                // Same as no reader at all: this book is out of THIS scan and
                // its mark stays wanted, so the next start tries again.
                self.on_card.retain(|b| b.path != job.path);
            }
        }
    }

    /// Start one book's word index (round 55).
    ///
    /// The same shape as a thumbnail run and for the same reasons: the reader
    /// binary, one book at a time, niced to the bottom of the run queue,
    /// started here and reaped by a later pass. What is different is the file's
    /// NAME, which is the reader's to decide - this launcher computes no digest
    /// and did not start doing so for this round - so what it is handed is the
    /// directory.
    fn begin_words(&mut self, job: Job) {
        let Some(dir) = self.words_dir.clone() else { return };
        // Once a session per book, whatever happens: a run that fails leaves
        // no file, and without this the same book would start a child on every
        // pass of the loop for ever.
        self.words.tried.push(job.path.clone());
        let Some(reader) = self.reader.clone() else {
            if !self.said_no_reader {
                self.said_no_reader = true;
                say!(
                    "libra2-launcher2: library: there is no reader binary on this device, \
                     so the books' words are not indexed. Everything else in the library is \
                     unaffected."
                );
            }
            return;
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            say!("libra2-launcher2: library: cannot make {}: {e}", dir.display());
            return;
        }
        // ROUND 66: THE RUN'S OWN STANDARD ERROR GOES INTO A FILE, so that a
        // failure can say WHY in the tombstone rather than "did not work".
        //
        // A file and not a pipe, and that is the whole of the reasoning: a pipe
        // nobody is reading holds 64 kilobytes and then blocks the writer, and
        // this run says one line per page it cannot read - a comic archive of
        // three thousand image pages would fill it and stop for ever, with the
        // launcher's loop spinning beside a child that can never exit. A file
        // cannot block, and it is a `.new`, which this directory has always
        // swept past.
        let part = words::Failed::part_in(&dir, &store::digest_of(&job.path));
        let sink = match std::fs::File::create(&part) {
            Ok(f) => f,
            Err(e) => {
                say!("libra2-launcher2: library: cannot write {}: {e}", part.display());
                return;
            }
        };
        let child = Command::new(&reader)
            .arg("--words")
            .arg(&job.path)
            .arg(&dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(sink))
            .spawn();
        match child {
            Ok(child) => {
                // LOWEST PRIORITY, `begin_thumb`'s own reason: reading a whole
                // book must never be why a page turn waits.
                unsafe {
                    libc::setpriority(libc::PRIO_PROCESS, child.id(), 19);
                }
                // The notice line under My Library's tabs says what the
                // device is doing, and it can only say it once something has
                // told the screen to redraw.
                self.changed = true;
                self.running = Some((job, child));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&part);
                say!(
                    "libra2-launcher2: library: cannot run {} for {}: {e}",
                    reader.display(),
                    job.path.display()
                )
            }
        }
    }

    /// Reap a finished words run.
    ///
    /// THE FILE ON THE CARD IS THE ANSWER, which is `reap`'s own rule for a
    /// plate: the launcher does not know what the reader called it, so it
    /// looks for the names it has not seen. One readdir, once a book.
    fn reap_words(&mut self, job: &Job, ok: bool) {
        let Some(dir) = self.words_dir.clone() else { return };
        let name = store::digest_of(&job.path);
        let part = words::Failed::part_in(&dir, &name);
        if !ok {
            // ROUND 66: THE MARK, WITH THE ENGINE'S OWN WORDS IN IT. The run
            // wrote its standard error into `part`; this reads the last thing
            // it said, puts a header on the front of it and renames it into
            // place, which is this card's rule for every file on it.
            let output = std::fs::read_to_string(&part).unwrap_or_default();
            let mark = words::Failed {
                book: job.path.clone(),
                size: job.size,
                mtime: job.mtime,
                why: last_word(&output),
            };
            let file = words::Failed::file_in(&dir, &name);
            let wrote = std::fs::write(&part, format!("{}\n{output}", mark.render()))
                .and_then(|()| std::fs::rename(&part, &file));
            match wrote {
                Ok(()) => {
                    self.words.failed.retain(|f| f.book != job.path);
                    self.words.failed.push(mark.clone());
                    say!(
                        "libra2-launcher2: library: indexing the words of {} did not work \
                         ({}), so {} says so and it is not tried again until the book \
                         changes",
                        job.path.display(),
                        mark.why,
                        file.display()
                    );
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    say!(
                        "libra2-launcher2: library: indexing the words of {} did not work \
                         ({}), and neither would {}: {e}",
                        job.path.display(),
                        mark.why,
                        file.display()
                    );
                }
            }
            return;
        }
        // A run that WORKED is the one thing that can prove a mark wrong, and
        // it takes the mark and its own scratch file with it.
        let _ = std::fs::remove_file(&part);
        self.words.unmark(&dir, &job.path);
        self.words.shelf.take_new();
        for why in std::mem::take(&mut self.words.shelf.faults) {
            say!("libra2-launcher2: library: {why}");
        }
        // AND THE BUDGET, checked here because here is where it can have been
        // exceeded: a book that was rewritten longer than it was indexes
        // bigger than the file it replaced.
        for file in self.words.shelf.evict_to(words::BUDGET) {
            say!(
                "libra2-launcher2: library: the word index is full, so {} was dropped",
                file.display()
            );
        }
        self.changed = true;
    }

    /// Reap a finished child. True when there was one.
    fn reap(&mut self) -> bool {
        let done = match self.running.as_mut().map(|(_, c)| c.try_wait()) {
            None => return false,
            Some(Ok(None)) => return false,
            Some(Ok(Some(status))) => Some(status),
            Some(Err(e)) => {
                say!("libra2-launcher2: library: cannot wait for the housekeeping run: {e}");
                None
            }
        };
        let (job, _) = self.running.take().expect("try_wait said it had exited");
        if job.want == Want::Words {
            self.reap_words(&job, done.map(|s| s.success()).unwrap_or(false));
            return true;
        }
        let Some(dir) = self.dir.clone() else { return true };
        let plate = index::plate_path(&dir, &job.path);
        let wrote = plate.is_file();
        let ok = done.map(|s| s.success()).unwrap_or(false);
        // THE PLATE ON DISK IS THE ANSWER, not the exit code alone. A book
        // with no artwork exits cleanly and writes nothing, which is the one
        // outcome that must never be tried again; anything that went wrong
        // stays wanted.
        let mark = if ok && wrote {
            Thumb::Plate
        } else if ok {
            say!(
                "libra2-launcher2: library: {} carries no artwork, so it has no cover here",
                job.path.display()
            );
            Thumb::NoArtwork
        } else {
            say!(
                "libra2-launcher2: library: making a cover for {} did not work, so it is \
                 left to be tried again",
                job.path.display()
            );
            let _ = std::fs::remove_file(&plate);
            // Out of this scan, so the loop does not sit on one bad book.
            self.on_card.retain(|b| b.path != job.path);
            return true;
        };
        self.finish_thumb(&job, mark);
        true
    }

    /// Put a thumbnail answer into the record for that book.
    fn finish_thumb(&mut self, job: &Job, mark: Thumb) {
        if let Some(r) = self.index.get(&job.path).cloned() {
            self.index.put(Record { thumb: mark, ..r });
            self.dirty = true;
            self.changed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book(path: &str, size: u64, mtime: i64) -> BookFile {
        BookFile { path: PathBuf::from(path), size, mtime }
    }

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/library").join(name)
    }

    /// A card with nothing indexed, which is every card before round 55.
    fn no_words() -> Words {
        Words::default()
    }

    /// A card whose books all have a current word index.
    fn indexed(card: &[BookFile]) -> Words {
        Words {
            shelf: words::Shelf {
                dir: PathBuf::from("/card/libra2-linux/index"),
                entries: card
                    .iter()
                    .enumerate()
                    .map(|(i, b)| words::Entry {
                        file: PathBuf::from(format!("/card/libra2-linux/index/{i:02}")),
                        book: b.path.clone(),
                        size: b.size,
                        mtime: b.mtime,
                        bytes: 1024,
                        made: 100 + i as i64,
                        words: 10,
                    })
                    .collect(),
                faults: Vec::new(),
            },
            tried: Vec::new(),
            failed: Vec::new(),
        }
    }

    #[test]
    fn an_empty_index_wants_the_first_books_metadata() {
        let card = [book("/a.epub", 1, 2), book("/b.epub", 3, 4)];
        let job = next_job(&card, &Index::default(), &no_words()).unwrap();
        assert_eq!(job.path, PathBuf::from("/a.epub"));
        assert_eq!(job.want, Want::Meta);
        assert_eq!((job.size, job.mtime), (1, 2));
    }

    #[test]
    fn every_book_gets_a_title_before_any_book_gets_a_cover() {
        let card = [book("/a.epub", 1, 2), book("/b.epub", 3, 4)];
        let mut ix = Index::default();
        ix.put(record_for(&next_job(&card, &ix, &no_words()).unwrap(), &Meta::default()));
        // Two books, one record: the next job is the SECOND book's metadata
        // and not the first book's cover.
        let job = next_job(&card, &ix, &no_words()).unwrap();
        assert_eq!(job.path, PathBuf::from("/b.epub"));
        assert_eq!(job.want, Want::Meta);
    }

    #[test]
    fn the_covers_come_after_the_last_title() {
        let card = [book("/a.epub", 1, 2), book("/b.epub", 3, 4)];
        let mut ix = Index::default();
        for b in &card {
            let job =
                Job { path: b.path.clone(), size: b.size, mtime: b.mtime, want: Want::Meta };
            ix.put(record_for(&job, &Meta::default()));
        }
        let job = next_job(&card, &ix, &no_words()).unwrap();
        assert_eq!(job.path, PathBuf::from("/a.epub"));
        assert_eq!(job.want, Want::Thumb);
    }

    #[test]
    fn visible_covers_follow_screen_order_and_skip_settled_or_missing_books() {
        let card = [book("/a.epub",1,2),book("/b.epub",3,4),book("/c.epub",5,6)];
        let mut ix = Index::default();
        for b in &card {
            ix.put(record_for(&Job { path:b.path.clone(),size:b.size,mtime:b.mtime,want:Want::Meta }, &Meta::default()));
        }
        let visible = vec!["/gone.epub".into(),"/c.epub".into(),"/b.epub".into()];
        let job = next_job_visible(&card,&ix,&no_words(),&visible).unwrap();
        assert_eq!(job.path,card[2].path);
        assert_eq!(job.want,Want::Thumb);
        // A page change is used immediately, without a persistent priority list.
        assert_eq!(next_job_visible(&card,&ix,&no_words(),&[card[1].path.clone()]).unwrap().path,card[1].path);
        for (b,thumb) in [(&card[2],Thumb::NoArtwork),(&card[1],Thumb::Plate)] {
            let mut record=record_for(&Job { path:b.path.clone(),size:b.size,mtime:b.mtime,want:Want::Meta }, &Meta::default());
            record.thumb=thumb;
            ix.put(record);
        }
        assert_eq!(next_job_visible(&card,&ix,&no_words(),&visible).unwrap().path,card[0].path);
        assert_eq!(next_job_visible(&card,&ix,&no_words(),&[]),next_job(&card,&ix,&no_words()));
        let mut replaced=card.clone();
        replaced[0].size+=1;
        assert_eq!(next_job_visible(&replaced,&ix,&no_words(),&visible).unwrap().want,Want::Meta);
    }

    #[test]
    fn a_complete_index_wants_nothing() {
        let card = [book("/a.epub", 1, 2)];
        let mut ix = Index::default();
        let job = Job { path: card[0].path.clone(), size: 1, mtime: 2, want: Want::Meta };
        let mut r = record_for(&job, &Meta::default());
        r.thumb = Thumb::Plate;
        ix.put(r);
        assert!(next_job(&card, &ix, &indexed(&card)).is_none());
    }

    #[test]
    fn a_book_with_no_artwork_is_never_asked_again() {
        let card = [book("/a.epub", 1, 2)];
        let mut ix = Index::default();
        let job = Job { path: card[0].path.clone(), size: 1, mtime: 2, want: Want::Meta };
        let mut r = record_for(&job, &Meta::default());
        r.thumb = Thumb::NoArtwork;
        ix.put(r);
        assert!(next_job(&card, &ix, &indexed(&card)).is_none());
    }

    #[test]
    fn a_file_that_has_changed_under_its_record_is_read_again() {
        let mut ix = Index::default();
        let job = Job { path: "/a.epub".into(), size: 1, mtime: 2, want: Want::Meta };
        let mut r = record_for(&job, &Meta::default());
        r.thumb = Thumb::Plate;
        ix.put(r);
        // Same path, bigger file.
        let card = [book("/a.epub", 9, 2)];
        let again = next_job(&card, &ix, &indexed(&card)).unwrap();
        assert_eq!(again.want, Want::Meta);
        assert_eq!(again.size, 9);
    }

    /// ROUND 55: the words come after the covers, and the rules about which
    /// book wants one.
    #[test]
    fn the_words_are_the_last_thing_the_housekeeping_does() {
        let card = [book("/a.epub", 1, 2), book("/b.epub", 3, 4)];
        let mut ix = Index::default();
        for b in &card {
            let job = Job { path: b.path.clone(), size: b.size, mtime: b.mtime, want: Want::Meta };
            let mut r = record_for(&job, &Meta::default());
            r.thumb = Thumb::Wanted;
            ix.put(r);
        }
        // A book with no plate yet is a COVER job, even with no index at all:
        // a reader looking at My Library is looking at covers.
        assert_eq!(next_job(&card, &ix, &no_words()).unwrap().want, Want::Thumb);
        for b in &card {
            let job = Job { path: b.path.clone(), size: b.size, mtime: b.mtime, want: Want::Meta };
            let mut r = record_for(&job, &Meta::default());
            r.thumb = Thumb::Plate;
            ix.put(r);
        }
        // With the covers done, the words are what is left, in the order the
        // card was walked.
        let job = next_job(&card, &ix, &no_words()).unwrap();
        assert_eq!((job.want, job.path), (Want::Words, PathBuf::from("/a.epub")));
        // A book already indexed is not asked again; a book whose FILE has
        // changed under its index is.
        let mut done = indexed(&card);
        assert!(next_job(&card, &ix, &done).is_none());
        done.shelf.entries[0].mtime = 999;
        assert_eq!(next_job(&card, &ix, &done).unwrap().path, PathBuf::from("/a.epub"));
        // A book tried once this session is not tried again, whatever
        // happened, so one book that will not index cannot start a child on
        // every pass of the loop.
        done.tried.push(PathBuf::from("/a.epub"));
        assert!(next_job(&card, &ix, &done).is_none());
        // AND A FULL SHELF STOPS THE ROUND rather than evicting one book to
        // make room for another and then the other way round: a card with
        // more books than the budget holds indexes as many as fit.
        let mut full = no_words();
        full.shelf.entries.push(words::Entry {
            file: PathBuf::from("/card/libra2-linux/index/big"),
            book: PathBuf::from("/c.epub"),
            size: 1,
            mtime: 1,
            bytes: words::BUDGET,
            made: 1,
            words: 1,
        });
        assert!(next_job(&card, &ix, &full).is_none(), "the budget is spent");
        // The two numbers the notice line says.
        assert_eq!(indexed(&card).done(&card), (2, 2));
        assert_eq!(no_words().done(&card), (0, 2));
    }

    #[test]
    fn a_record_carries_the_format_and_the_identity_of_the_file_it_was_made_from() {
        let job = Job { path: "/books/moor.KEPUB".into(), size: 12, mtime: 34, want: Want::Meta };
        let meta = Meta {
            title: "The Wind on the Moor".into(),
            author: "Alice Fenwick".into(),
            series: "Moorland".into(),
            series_index: Some(2),
        };
        let r = record_for(&job, &meta);
        assert_eq!(r.format, "KEPUB");
        assert_eq!((r.size, r.mtime), (12, 34));
        assert_eq!(r.thumb, Thumb::Wanted);
        assert_eq!(r.title, "The Wind on the Moor");
        assert_eq!(r.series_index, Some(2));
    }

    #[test]
    fn the_epub_fixture_reads_its_own_metadata() {
        let m = read_meta(&fixture("sample.epub"));
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
        assert_eq!(m.series, "Moorland");
        assert_eq!(m.series_index, Some(2));
    }

    #[test]
    fn the_fb2_fixture_reads_its_own_metadata() {
        let m = read_meta(&fixture("sample.fb2"));
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
        assert_eq!(m.series, "Moorland");
    }

    #[test]
    fn the_mobi_fixture_reads_its_own_metadata() {
        let m = read_meta(&fixture("sample.mobi"));
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
    }

    #[test]
    fn a_format_with_no_metadata_falls_back_to_the_file_name() {
        let m = read_meta(Path::new("/books/The Wind on the Moor - Alice Fenwick.txt"));
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
    }

    #[test]
    fn a_book_that_is_not_there_reads_as_its_own_name_and_does_not_panic() {
        let m = read_meta(Path::new("/nowhere/Ghost Story.epub"));
        assert_eq!(m.title, "Ghost Story");
        assert_eq!(m.author, "");
    }

    #[test]
    fn the_scanner_over_no_card_has_nothing_to_do() {
        let mut s = Scanner::idle();
        assert!(s.done());
        assert!(!s.busy());
        s.step();
        assert!(!s.take_changed());
    }

    #[test]
    fn a_finished_scan_stays_quiet_until_a_new_walk_invalidates_it() {
        let dir = std::env::temp_dir().join(format!("libra2-scan-idle-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut s = Scanner::new(dir.clone(), None, dir.join("p1"), None, None);
        s.refresh(vec![]);
        for _ in 0..1000 {
            assert!(s.done());
            s.step();
        }
        assert!(!index::file(&dir).exists(), "an idle scan writes nothing");
        let path = fixture("sample.epub");
        let book = BookFile { size: std::fs::metadata(&path).unwrap().len(), path, mtime: 1 };
        s.refresh(vec![book.clone()]);
        assert!(!s.done(), "a new book invalidates completion");
        for _ in 0..8 {
            if s.done() { break; }
            s.step();
        }
        assert!(s.done());
        assert!(index::file(&dir).exists(), "completion still includes flushing");
        let mut replaced = book;
        replaced.mtime += 1;
        s.refresh(vec![replaced]);
        assert!(!s.done(), "a replaced book invalidates completion too");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_walk_that_lost_a_book_drops_its_record_and_its_plate() {
        let dir = std::env::temp_dir().join(format!("libra2-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(index::THUMB_DIR)).unwrap();
        let mut s = Scanner::new(dir.clone(), None, dir.join("p1"), None, None);
        let job = Job { path: "/a.epub".into(), size: 1, mtime: 2, want: Want::Meta };
        let mut r = record_for(&job, &Meta::default());
        r.thumb = Thumb::Plate;
        s.index.put(r);
        let plate = index::plate_path(&dir, Path::new("/a.epub"));
        std::fs::write(&plate, b"P5\n1 1\n255\n\x00").unwrap();

        s.refresh(vec![]);
        assert!(s.index.is_empty());
        assert!(!plate.exists());
        assert!(s.take_changed());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_scanner_reads_a_real_book_and_writes_the_index() {
        let dir = std::env::temp_dir().join(format!("libra2-scan-meta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let epub = fixture("sample.epub");
        let md = std::fs::metadata(&epub).unwrap();
        let mut s = Scanner::new(dir.clone(), None, dir.join("p1"), None, None);
        s.refresh(vec![BookFile { path: epub.clone(), size: md.len(), mtime: 0 }]);
        // One step reads the book.
        s.step();
        assert!(s.take_changed());
        assert_eq!(s.index.get(&epub).map(|r| r.title.clone()).as_deref(), Some("The Wind on the Moor"));
        // The next wants a thumbnail, and with no reader on this machine it
        // takes the book out of the scan rather than looping on it.
        s.step();
        // ROUND 66: NOT DONE YET, because the index has not been written. The
        // caller's loop is `if !done() { step() }`, so a scanner that said it
        // was done here would never take the pass that puts the file on the
        // card - which is exactly what the bench device had, thirty two plates
        // and no `index.tab` beside them.
        assert!(!s.done(), "there is still the file to write");
        assert!(!index::file(&dir).exists());
        // And the last step writes the file.
        s.step();
        assert!(index::file(&dir).is_file());
        assert_eq!(Index::load(&dir).len(), 1);
        assert!(s.done(), "and now there is nothing at all");
        // A pass over the same card again asks for nothing and writes nothing.
        let before = std::fs::metadata(index::file(&dir)).unwrap().len();
        s.step();
        assert_eq!(std::fs::metadata(index::file(&dir)).unwrap().len(), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_readers_own_plates_are_found_by_their_home_records() {
        let dir = std::env::temp_dir().join(format!("libra2-scan-plates-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let stem = "a".repeat(64);
        std::fs::write(
            dir.join(format!("{stem}.home")),
            "path=/mnt/onboard/books/moor.epub\ntitle=The Wind on the Moor\nauthor=Alice \
             Fenwick\npercent=14\n",
        )
        .unwrap();
        // No plate yet, so nothing is offered.
        let cache = dir.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        assert!(readers_plates(&dir, &cache).is_empty());
        // THE RECORD IS ON THE CARD AND THE PLATE IS IN THE CACHE, so a plate
        // written beside the record is not a plate this can find.
        std::fs::write(dir.join(format!("{stem}.thumb.pgm")), b"P5\n1 1\n255\n\x00").unwrap();
        assert!(readers_plates(&dir, &cache).is_empty());
        std::fs::write(cache.join(format!("{stem}.thumb.pgm")), b"P5\n1 1\n255\n\x00").unwrap();
        let found = readers_plates(&dir, &cache);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, PathBuf::from("/mnt/onboard/books/moor.epub"));
        assert_eq!(found[0].1, cache.join(format!("{stem}.thumb.pgm")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_readers_plate_is_copied_rather_than_remade() {
        let card = std::env::temp_dir().join(format!("libra2-scan-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&card);
        let data = card.join("reader");
        let ixdir = card.join("index");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&ixdir).unwrap();
        let bookpath = card.join("moor.epub");
        std::fs::write(&bookpath, b"not really a book").unwrap();
        let stem = "b".repeat(64);
        std::fs::write(
            data.join(format!("{stem}.home")),
            format!("path={}\ntitle=Moor\nauthor=A\npercent=1\n", bookpath.display()),
        )
        .unwrap();
        let cache = card.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::write(cache.join(format!("{stem}.thumb.pgm")), b"P5\n1 1\n255\n\x01").unwrap();

        // No words directory: this test is about the plate, and a scanner
        // with nowhere to write an index simply never asks for one.
        let mut s = Scanner::new(ixdir.clone(), Some(data.clone()), cache, None, None);
        let job = Job { path: bookpath.clone(), size: 17, mtime: 0, want: Want::Meta };
        s.index.put(record_for(&job, &Meta::default()));
        s.refresh(vec![BookFile { path: bookpath.clone(), size: 17, mtime: 0 }]);
        // The sweep has captured the sidecar listing. Removing the record now
        // must not force each thumb job to list and parse the directory again.
        std::fs::remove_file(data.join(format!("{stem}.home"))).unwrap();
        // The only job left is the thumbnail, and it is answered with a copy
        // even though there is no reader binary here at all.
        s.step();
        assert_eq!(s.index.get(&bookpath).map(|r| r.thumb), Some(Thumb::Plate));
        // AND IT LANDED UNDER THE BOOK'S OWN NAME, not under a number.
        let plate = index::plate_path(&ixdir, &bookpath);
        assert_eq!(std::fs::read(&plate).unwrap(), b"P5\n1 1\n255\n\x01");
        assert_eq!(
            plate.file_name().unwrap().to_string_lossy(),
            format!("{}.{}", store::digest_of(&bookpath), index::THUMB_EXT)
        );
        let _ = std::fs::remove_dir_all(&card);
    }

    /// ROUND 66 ITEM 1: the copy happens ONCE.
    #[test]
    fn a_plate_that_is_already_here_is_not_copied_again() {
        let card = std::env::temp_dir().join(format!("libra2-scan-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&card);
        let data = card.join("reader");
        let ixdir = card.join("index");
        let cache = card.join("p1");
        for d in [&data, &ixdir, &cache] {
            std::fs::create_dir_all(d).unwrap();
        }
        let bookpath = card.join("moor.epub");
        std::fs::write(&bookpath, b"not really a book").unwrap();
        let stem = "c".repeat(64);
        std::fs::write(
            data.join(format!("{stem}.home")),
            format!("path={}\ntitle=Moor\nauthor=A\npercent=1\n", bookpath.display()),
        )
        .unwrap();
        let source = cache.join(format!("{stem}.thumb.pgm"));
        std::fs::write(&source, b"P5\n1 1\n255\n\x01").unwrap();

        let on_card = vec![BookFile { path: bookpath.clone(), size: 17, mtime: 0 }];
        let job = Job { path: bookpath.clone(), size: 17, mtime: 0, want: Want::Meta };
        let plate = index::plate_path(&ixdir, &bookpath);

        // The first pass copies.
        let mut s = Scanner::new(ixdir.clone(), Some(data.clone()), cache.clone(), None, None);
        s.index.put(record_for(&job, &Meta::default()));
        s.refresh(on_card.clone());
        s.step();
        assert!(plate.is_file(), "the first pass copied it");
        let first = std::fs::metadata(&plate).unwrap().modified().unwrap();

        // A SECOND SCANNER OVER THE SAME CARD, which is what every start of
        // the launcher is. It has no record at all, so it reads the book and
        // then asks for the cover, exactly as the bench device did a hundred
        // and twenty two times - and this time it copies nothing.
        let mut again = Scanner::new(ixdir.clone(), Some(data), cache, None, None);
        again.refresh(on_card);
        again.step();
        again.step();
        assert_eq!(again.index.get(&bookpath).map(|r| r.thumb), Some(Thumb::Plate));
        assert_eq!(
            std::fs::metadata(&plate).unwrap().modified().unwrap(),
            first,
            "the plate was not written again"
        );

        // A READER THAT WROTE A BETTER JACKET is the one thing that lifts it,
        // and it lifts it exactly once.
        std::thread::sleep(std::time::Duration::from_millis(1100));
        std::fs::write(&source, b"P5\n1 1\n255\n\x02").unwrap();
        assert!(!have_it(&source, &plate), "the reader's is newer than ours");
        let mut third = Scanner::new(ixdir.clone(), Some(card.join("reader")), card.join("p1"), None, None);
        third.refresh(vec![BookFile { path: bookpath.clone(), size: 17, mtime: 0 }]);
        third.step();
        third.step();
        assert_eq!(std::fs::read(&plate).unwrap(), b"P5\n1 1\n255\n\x02");
        assert!(have_it(&source, &plate), "and now we have that one too");
        let _ = std::fs::remove_dir_all(&card);
    }

    /// A real saved thumbnail record, including coarse-filesystem timestamps.
    fn refresh_fixture(label: &str, mark: Thumb) -> (PathBuf, Scanner, BookFile, PathBuf, PathBuf) {
        let card = std::env::temp_dir().join(format!("libra2-refresh-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&card);
        let data = card.join("reader");
        let ixdir = card.join("index");
        let cache = card.join("p1");
        for dir in [&data, &ixdir, &cache] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let book = BookFile { path: card.join("moor.epub"), size: 17, mtime: 42 };
        let stem = store::digest_of(&book.path);
        std::fs::write(data.join(format!("{stem}.home")), format!("path={}\ntitle=Moor\n", book.path.display())).unwrap();
        let source = cache.join(format!("{stem}.thumb.pgm"));
        let plate = index::plate_path(&ixdir, &book.path);
        std::fs::create_dir_all(plate.parent().unwrap()).unwrap();
        std::fs::write(&plate, b"P5\n1 1\n255\n\x01").unwrap();
        std::fs::write(&source, b"P5\n1 1\n255\n\x02").unwrap();
        set_plate_time(&plate, 0);
        set_plate_time(&source, 1);
        let job = Job { path: book.path.clone(), size: book.size, mtime: book.mtime, want: Want::Meta };
        let mut record = record_for(&job, &Meta { title: "Keep this title".into(), ..Meta::default() });
        record.thumb = mark;
        let mut index = Index::default();
        index.put(record);
        index.save(&ixdir).unwrap();
        // Start from the persisted Plate, which the older copy-once test
        // never did: it reopened scanners without first saving their index.
        let mut scanner = Scanner::new(ixdir, Some(data), cache, None, None);
        scanner.words = indexed(std::slice::from_ref(&book));
        scanner.refresh(vec![book.clone()]);
        (card, scanner, book, source, plate)
    }

    #[test]
    fn visible_plate_copy_precedes_other_refreshes() {
        let (card,mut scanner,book,_,plate)=refresh_fixture("visible-copy",Thumb::Plate);
        let other=BookFile {path:card.join("other.epub"),size:1,mtime:1};
        scanner.refresh_plates.push((other.clone(),card.join("other.pgm")));
        scanner.step_visible(&[book.path.clone()]);
        assert_eq!(std::fs::read(plate).unwrap(),b"P5\n1 1\n255\n\x02");
        assert_eq!(scanner.refresh_plates.len(),1);
        assert_eq!(scanner.refresh_plates[0].0,other);
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn changing_visible_page_does_not_interrupt_running_child() {
        let (card,mut scanner,book,_,plate)=refresh_fixture("visible-running",Thumb::Plate);
        let child=std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let pid=child.id();
        scanner.running=Some((Job {path:book.path.clone(),size:book.size,mtime:book.mtime,want:Want::Thumb},child));
        scanner.step_visible(&[card.join("new-page.epub")]);
        assert_eq!(scanner.running.as_ref().unwrap().1.id(),pid);
        assert_eq!(std::fs::read(plate).unwrap(),b"P5\n1 1\n255\n\x01");
        let (_,mut child)=scanner.running.take().unwrap();
        child.kill().unwrap(); child.wait().unwrap();
        std::fs::remove_dir_all(card).unwrap();
    }

    fn set_plate_time(path: &Path, nanos: u32) {
        let time = std::time::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, nanos);
        std::fs::File::open(path).unwrap().set_modified(time).unwrap();
    }

    #[test]
    fn a_persisted_plate_refreshes_once_without_rewriting_its_index() {
        let (card, mut s, book, source, plate) = refresh_fixture("persisted", Thumb::Plate);
        let index_file = index::file(&card.join("index"));
        let index_before = std::fs::read(&index_file).unwrap();
        let index_time = std::fs::metadata(&index_file).unwrap().modified().unwrap();
        assert!(!s.done(), "an indexed Plate must still admit a newer reader plate");
        s.step();
        assert_eq!(std::fs::read(&plate).unwrap(), std::fs::read(&source).unwrap());
        assert_eq!(s.index.get(&book.path).unwrap().thumb, Thumb::Plate);
        assert_eq!(s.index.get(&book.path).unwrap().title, "Keep this title");
        assert!(s.take_changed());
        assert!(s.take_plates_changed());
        assert!(s.done());
        let copied_time = std::fs::metadata(&plate).unwrap().modified().unwrap();
        let coarse = copied_time.duration_since(std::time::UNIX_EPOCH).unwrap();
        assert_eq!(coarse.as_secs() % 2, 0, "timestamp survives vfat's two-second truncation");
        assert_eq!(coarse.subsec_nanos(), 0);
        s.refresh_reader_plates();
        s.step();
        assert!(s.done(), "one idle comparison resolves the coarse timestamp");
        assert!(!s.take_changed());
        assert!(!s.take_plates_changed());
        assert_eq!(std::fs::read(&index_file).unwrap(), index_before);
        assert_eq!(std::fs::metadata(&index_file).unwrap().modified().unwrap(), index_time);
        assert_eq!(std::fs::metadata(&plate).unwrap().modified().unwrap(), copied_time, "unchanged bytes are not copied again");
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn a_return_from_the_reader_refreshes_without_a_new_book_walk() {
        let (card, mut s, _, source, plate) = refresh_fixture("return", Thumb::Plate);
        s.step();
        s.take_changed();
        s.take_plates_changed();
        let before_key = crate::imgcache::Key::of(&plate).unwrap();
        std::fs::write(&source, b"P5\n1 1\n255\n\x03").unwrap();
        set_plate_time(&source, 2);
        // This is the app-return path when card_moved is false.
        s.refresh_reader_plates();
        assert!(!s.done());
        s.step();
        assert_eq!(std::fs::read(&plate).unwrap(), b"P5\n1 1\n255\n\x03");
        assert!(s.take_changed());
        assert!(s.take_plates_changed(), "different bytes inside the same vfat interval invalidate the cache");
        assert_eq!(crate::imgcache::Key::of(&plate).unwrap(), before_key);
        assert!(s.done());
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn an_unreadable_new_plate_keeps_the_previous_cover_and_record() {
        let (card, mut s, book, source, plate) = refresh_fixture("failed", Thumb::Plate);
        let index_before = std::fs::read(index::file(&card.join("index"))).unwrap();
        std::fs::write(&source, b"P5\n100 100\n255\nshort").unwrap();
        set_plate_time(&source, 1);
        s.step();
        assert_eq!(std::fs::read(&plate).unwrap(), b"P5\n1 1\n255\n\x01");
        assert_eq!(s.index.get(&book.path).unwrap().thumb, Thumb::Plate);
        assert!(!s.take_changed());
        assert!(!s.take_plates_changed());
        assert!(s.done(), "a failed copy is not retried on every idle pass");
        assert!(!plate.with_extension("pgm.copy").exists());
        assert_eq!(std::fs::read(index::file(&card.join("index"))).unwrap(), index_before);
        // A source removed after it was queued also leaves the old plate.
        s.refresh_reader_plates();
        std::fs::remove_file(source).unwrap();
        s.step();
        assert_eq!(std::fs::read(&plate).unwrap(), b"P5\n1 1\n255\n\x01");
        assert!(s.done());
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn a_book_removed_before_its_plate_refresh_is_not_resurrected() {
        let (card, mut s, _, _, plate) = refresh_fixture("removed", Thumb::Plate);
        s.refresh(vec![]);
        s.step();
        assert!(!plate.exists());
        assert!(s.index.is_empty());
        assert!(s.done());
        std::fs::remove_dir_all(card).unwrap();
    }

    #[test]
    fn a_new_reader_plate_replaces_a_persisted_no_artwork_answer() {
        let (card, mut s, book, _, plate) = refresh_fixture("noart", Thumb::NoArtwork);
        s.step();
        assert_eq!(std::fs::read(&plate).unwrap(), b"P5\n1 1\n255\n\x02");
        assert!(!s.done(), "the changed thumbnail state still needs flushing");
        s.step();
        assert_eq!(Index::load(&card.join("index")).get(&book.path).unwrap().thumb, Thumb::Plate);
        assert!(s.done());
        std::fs::remove_dir_all(card).unwrap();
    }

    /// ROUND 66 ITEM 2: the tombstone, and what lifts it.
    #[test]
    fn a_book_that_will_not_index_is_marked_with_the_reason_and_left_alone() {
        let card = std::env::temp_dir().join(format!("libra2-scan-mark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&card);
        let ixdir = card.join("index");
        let wdir = card.join("words");
        std::fs::create_dir_all(&ixdir).unwrap();
        std::fs::create_dir_all(&wdir).unwrap();
        let bookpath = PathBuf::from("/mnt/onboard/Books/Anna Karenina - Leo Tolstoy.epub");
        let name = store::digest_of(&bookpath);

        let mut s =
            Scanner::new(ixdir.clone(), None, card.join("p1"), None, Some(wdir.clone()));
        let job = Job { path: bookpath.clone(), size: 2_815_719, mtime: 1_757_112_900, want: Want::Words };
        // What the run left on its way out, which is exactly what the device
        // wrote on 7 September 2026.
        std::fs::write(
            words::Failed::part_in(&wdir, &name),
            "[ 74166.152] libra2-reader: the engine keeps 10 MB of nodes uncompressed\n\
             [ 74172.270] libra2-reader: the engine would not say where page 2 starts \
             (cre_get_position: the engine has no position for this page \
             (CRE_ERR_NOTFOUND, -6)).\n",
        )
        .unwrap();
        s.reap_words(&job, false);

        // THE MARK IS ON THE CARD, with the engine's own words in it and no
        // log stamp in the middle of the sentence.
        let file = words::Failed::file_in(&wdir, &name);
        assert!(file.is_file(), "{}", file.display());
        assert!(!words::Failed::part_in(&wdir, &name).exists(), "the scratch file went");
        let mark = words::Failed::read(&file).expect("a mark this build wrote");
        assert_eq!(mark.book, bookpath);
        assert_eq!((mark.size, mark.mtime), (2_815_719, 1_757_112_900));
        assert!(mark.why.starts_with("libra2-reader: the engine would not say where page 2"));
        assert!(mark.why.contains("CRE_ERR_NOTFOUND"));
        // And the whole of what the run said is under the header, so nothing
        // is lost by the summarising.
        let whole = std::fs::read_to_string(&file).unwrap();
        assert!(whole.contains("the engine keeps 10 MB of nodes uncompressed"));

        // THE BOOK IS NOT ASKED AGAIN while the file under it is that file.
        let same = BookFile { path: bookpath.clone(), size: 2_815_719, mtime: 1_757_112_900 };
        assert!(s.words.marked(&same));
        assert!(!s.words.wanted(&same));
        // A fresh scanner reads it back off the card, which is the whole
        // point: the memory survives the start that used to lose it.
        let back = Scanner::new(ixdir.clone(), None, card.join("p1"), None, Some(wdir.clone()));
        assert!(!back.words.wanted(&same));
        // The mark is not an index, so nothing counts it as one.
        assert!(back.words.shelf.entries.is_empty());
        assert!(back.words.shelf.faults.is_empty(), "{:?}", back.words.shelf.faults);

        // A BOOK THAT CHANGED gets the try the change earned it.
        let rewritten = BookFile { path: bookpath.clone(), size: 2_815_719, mtime: 1_757_200_000 };
        assert!(!back.words.marked(&rewritten));
        assert!(back.words.wanted(&rewritten));
        let bigger = BookFile { path: bookpath.clone(), size: 9_000_000, mtime: 1_757_112_900 };
        assert!(back.words.wanted(&bigger));

        // AND A RUN THAT WORKED takes the mark with it.
        let mut third =
            Scanner::new(ixdir, None, card.join("p1"), None, Some(wdir.clone()));
        std::fs::write(words::Failed::part_in(&wdir, &name), "").unwrap();
        third.reap_words(&job, true);
        assert!(!file.exists(), "a run that worked proved the mark wrong");
        assert!(!third.words.marked(&same));
        let _ = std::fs::remove_dir_all(&card);
    }

    /// ROUND 66 ITEM 2: a mark about a book that has left the card goes with
    /// the book.
    #[test]
    fn a_mark_for_a_book_that_has_gone_goes_with_it() {
        let card = std::env::temp_dir().join(format!("libra2-scan-swept-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&card);
        let ixdir = card.join("index");
        let wdir = card.join("words");
        std::fs::create_dir_all(&ixdir).unwrap();
        std::fs::create_dir_all(&wdir).unwrap();
        let bookpath = PathBuf::from("/mnt/onboard/Books/gone.epub");
        let name = store::digest_of(&bookpath);
        let mark = words::Failed {
            book: bookpath.clone(),
            size: 12,
            mtime: 34,
            why: "libra2-reader: nope".into(),
        };
        let file = words::Failed::file_in(&wdir, &name);
        std::fs::write(&file, mark.render()).unwrap();

        let mut s = Scanner::new(ixdir, None, card.join("p1"), None, Some(wdir));
        assert_eq!(s.words.failed, vec![mark]);
        s.refresh(vec![]);
        assert!(!file.exists());
        assert!(s.words.failed.is_empty());
        let _ = std::fs::remove_dir_all(&card);
    }

    #[test]
    fn deferred_words_release_the_work_lease_and_cancel_without_failure() {
        let mut s=Scanner::idle();
        let path=PathBuf::from("/tmp/a-book.epub");
        s.words.tried.push(path.clone());
        let child=Command::new("sleep").arg("30").spawn().unwrap();
        let pid=child.id();
        s.running=Some((Job {path:path.clone(),size:1,mtime:0,want:Want::Words},child));
        assert!(!s.done());
        s.allow_words(false);
        assert!(s.done(),"a paused index must not veto transparent sleep");
        assert!(s.indexing().is_none());
        s.allow_words(true);
        assert!(!s.done());
        s.allow_words(false);
        s.cancel_words();
        assert!(!s.words.tried.contains(&path));
        assert!(s.words.failed.is_empty());
        assert_eq!(unsafe {libc::kill(pid as i32,0)},-1);
    }

    /// ROUND 66 ITEM 2: what goes in the `why` field.
    #[test]
    fn the_reason_is_the_readers_own_last_line_without_the_log_stamp() {
        // The device's own text, stamp and all.
        assert_eq!(
            last_word(
                "[ 74166.152] libra2-reader: the document cache is /tmp/state/doccache\n\
                 [ 74172.270] libra2-reader: the engine would not say where page 2 starts.\n"
            ),
            "libra2-reader: the engine would not say where page 2 starts."
        );
        // The engine writes the odd note of its own on the way past, and the
        // sentence that names the fault is the one our program wrote.
        assert_eq!(
            last_word(
                "[ 1.000] libra2-reader: page 4 has no text the engine would give.\n\
                 CRE: document loaded, but styles re-init needed\n"
            ),
            "libra2-reader: page 4 has no text the engine would give."
        );
        // Something nothing of ours wrote is still better than nothing.
        assert_eq!(last_word("Killed\n"), "Killed");
        // And a run that said nothing at all says so, rather than leaving the
        // one field the file exists for empty.
        assert_eq!(last_word(""), "the run failed and wrote nothing to say why");
        assert_eq!(last_word("  \n\n"), "the run failed and wrote nothing to say why");
    }
}

impl Drop for Scanner {
    fn drop(&mut self) {
        if let Some((_,mut child))=self.running.take() {
            let _=child.kill(); let _=child.wait();
        }
    }
}
