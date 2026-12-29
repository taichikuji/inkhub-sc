//! Home's missing plates, made again without opening the book.
//!
//! Round 9c-5 item 4, and it exists because of what the bench saw after the
//! install of build 485: every plate on Home was the no-cover glyph and the
//! sleeping face composed "with no cover". The install writes p1 whole, and p1
//! carries `/var/lib/libra2/reader/`, which is where every `<sha>.thumb.pgm`
//! lives since round 37. The `.home` records are on the card and survived; the
//! pictures beside them did not.
//!
//! Item 2 of the same round stops that happening again, by keeping the caches
//! on the card across the write. This is the other half: it repairs a device
//! where it has already happened, and it repairs every other way a plate can
//! go missing while its record stays - a card taken to a computer, a p1 that
//! was reformatted, a book whose plate was never written because the reader
//! that opened it was an older build.
//!
//! # Nothing new is invented here, and that is the point
//!
//! The verb exists already. `libra2-reader --thumb BOOK OUT.pgm` renders the
//! cover through the engine and writes the plate at the jacket's own size
//! (round 39b), with no panel, no input and no position saved, and
//! `libra2-launcher/src/scan.rs` has been running it for My Library's grid since round 23.
//! What was missing was anybody running it for HOME: the row and the carousel
//! read `<stem>.thumb.pgm` out of the cache and draw the book glyph when it is
//! not there, and no walk ever put one back. So this module is the same child
//! process, at the same nice, started from the same loop, over the list of
//! books Home's own records name.
//!
//! # One at a time, at the bottom of the run queue
//!
//! [`Thumbs::step`] does at most one unit of work and returns, exactly as
//! [`crate::scan::Scanner::step`] does, and the loop in `libra2-launcher/src/lib.rs` calls it
//! when it has nothing else to do. There is no thread here and there is no
//! thread anywhere in this launcher. The child is niced to 19 for the scanner's
//! reason, which is the only rule this work has: a cover being made must never
//! be the reason a page turn feels slow.
//!
//! **Newest first**, which is `libra2-launcher/src/recents.rs`'s own order. The four books on
//! the row and the three on the carousel are the newest records, so the plates
//! a reader is looking at arrive first and the rest fill in behind them.
//!
//! # One partial update per plate, and never a flash
//!
//! A plate that lands sets [`Thumbs::take_arrived`], the loop republishes the
//! row and the carousel through `refresh_books`, and the pass that follows is
//! an ordinary one: the screen has not changed, so `refresh::Tracker::paint`
//! answers `InPage` and the driver is handed AUTO over the damage rectangle
//! Slint reported. That is a partial update over one plate. Nothing here asks
//! for a repaint of its own and nothing here navigates, which is what keeps
//! the panel from flashing while a reader is looking at it. `hittest` measures
//! it rather than trusting this paragraph.
//!
//! # What is said, and how often
//!
//! Once per book, ever, for each of the three endings that are not a picture:
//! the book's file is gone, the book carries no artwork, or the run failed.
//! [`Thumbs::settled`] is what makes it once rather than once per pass, and it
//! is cleared by [`Thumbs::restart`], which is what an install calls: a device
//! that has just been written to deserves a fresh look at everything.
//!
//! # My Library's grid is already served by this
//!
//! It is served, and it is served without a second walk. `scan::begin_thumb`
//! copies the reader's own plate when there is one rather than running the
//! engine again, and it finds that plate through the same `.home` records this
//! module writes beside. So a plate this walk makes is a plate the scanner
//! copies into the grid the next time it wants one for that book, at the cost
//! of one file copy instead of an engine run. There is nothing to add for the
//! grid and this module deliberately adds nothing.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

/// One book whose Home record has no plate beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Owed {
    /// The digest that names all of this book's files. Computed by nobody
    /// here: it is the STEM of the record, exactly as it is in
    /// `libra2-launcher/src/recents.rs`.
    pub stem: String,
    /// The book the record names.
    pub book: PathBuf,
    /// Where the plate goes, which is `<cache>/<stem>.thumb.pgm`.
    pub plate: PathBuf,
    /// When the record was last written, which is when the book was last open.
    pub at: i64,
}

/// Every Home record with no plate beside it, newest first.
///
/// A readdir of the reader's data directory and a read of each record whose
/// plate is missing: a few dozen files on a device somebody actually owns,
/// because the only books with a record are the ones that have been opened.
/// The plate is stat'ed BEFORE the record is read, so a device where nothing
/// is owed pays one stat per book and no reads at all.
///
/// A book whose file has gone is still returned, because the caller is the
/// thing that has to say so once; a record that names no book at all is not a
/// book and is skipped here.
pub fn owed(data: &Path, cache: &Path) -> Vec<Owed> {
    let mut out: Vec<Owed> = Vec::new();
    let Ok(entries) = std::fs::read_dir(data) else { return out };
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else { continue };
        let Some(stem) = name.strip_suffix(crate::recents::HOME_EXT) else { continue };
        if stem.is_empty() {
            continue;
        }
        let plate = crate::recents::thumb_path(cache, stem);
        if plate.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else { continue };
        let facts = crate::face::Facts::parse(&text);
        if facts.path.is_empty() {
            continue;
        }
        let at = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        out.push(Owed { stem: stem.to_string(), book: PathBuf::from(facts.path), plate, at });
    }
    // `recents::list`'s own order, and the tie is broken by the stem for its
    // reason: vfat keeps mtimes to two seconds, so two books closed in the
    // same breath carry the same stamp and an order that depended on readdir
    // would make a different plate first on every boot.
    out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.stem.cmp(&b.stem)));
    out
}

/// The walk, as `libra2-launcher/src/lib.rs` holds it.
pub struct Thumbs {
    /// The reader's durable directory on the card, where the `.home` records
    /// are, or none when there is no card and therefore no records.
    data: Option<PathBuf>,
    /// The reader's cache directory on p1, where the plates go.
    cache: PathBuf,
    /// The reader binary, out of the installed app's own directory rather than
    /// a path written down here.
    reader: Option<PathBuf>,
    /// What is still owed, newest first. The front is the next one made.
    queue: Vec<Owed>,
    /// The run in flight, with the book it is for.
    running: Option<(Owed, Child)>,
    /// Has a plate landed since the caller last redrew?
    arrived: bool,
    /// Every book this walk has finished with for a reason that is not a
    /// picture, so neither the work nor the line about it happens twice.
    settled: HashSet<String>,
    /// Has the "there is no reader here" line been said yet?
    said_no_reader: bool,
}

impl Thumbs {
    /// A walk with nothing to look at, which is what a device with no card
    /// has.
    pub fn idle() -> Thumbs {
        Thumbs {
            data: None,
            // p1's own path, which is there whether or not the card is: this
            // launcher is running off it.
            cache: PathBuf::from(crate::face::DIR),
            reader: None,
            queue: Vec::new(),
            running: None,
            arrived: false,
            settled: HashSet::new(),
            said_no_reader: false,
        }
    }

    /// A walk over the reader's records, with the cache the plates go in and
    /// the reader binary if there is one.
    ///
    /// A missing reader is not a failure: Home draws the book glyph for a book
    /// with no plate and always did, and a device with no reader installed has
    /// no plates to make.
    pub fn new(data: Option<PathBuf>, cache: PathBuf, reader: Option<PathBuf>) -> Thumbs {
        Thumbs { data, cache, reader, ..Thumbs::idle() }
    }

    /// Look at the records again and queue whatever is owed.
    ///
    /// Called at the launcher's start, and again whenever the reader's records
    /// may have moved, which is the same moment Home's row is refreshed. A
    /// book already queued, already running or already settled is not queued
    /// twice.
    pub fn look(&mut self) {
        let Some(data) = self.data.clone() else { return };
        let mut queued = 0usize;
        for job in owed(&data, &self.cache) {
            if self.settled.contains(&job.stem) {
                continue;
            }
            if self.running.as_ref().is_some_and(|(r, _)| r.stem == job.stem) {
                continue;
            }
            if self.queue.iter().any(|q| q.stem == job.stem) {
                continue;
            }
            // A BOOK THAT IS NOT THERE HAS NO COVER TO MAKE. Said once, per
            // the head of this file, and settled so the next look is silent.
            if !job.book.is_file() {
                say!(
                    "libra2-launcher2: home: {} has no cover here and {} is not a file on \
                     this device, so there is nothing to make one from",
                    job.stem,
                    job.book.display()
                );
                self.settled.insert(job.stem);
                continue;
            }
            self.queue.push(job);
            queued += 1;
        }
        if queued > 0 {
            say!(
                "libra2-launcher2: home: {queued} book(s) on Home have no cover, so they are \
                 being made one at a time behind whatever is on the glass"
            );
        }
    }

    /// Look at everything again, including the books a previous look gave up
    /// on.
    ///
    /// THIS IS WHAT AN INSTALL CALLS. p1 is written whole, so every plate on
    /// it has gone and a book that had no artwork under the old build is worth
    /// asking about again under the new one. It is also the honest answer to a
    /// run that failed: those are settled so the walk does not spin, and the
    /// next start is when they are tried again.
    pub fn restart(&mut self) {
        self.settled.clear();
        self.said_no_reader = false;
        self.look();
    }

    /// Is a run in flight?
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }

    /// Is there anything left to do?
    pub fn done(&self) -> bool {
        self.running.is_none() && self.queue.is_empty()
    }

    /// How many books are still owed a plate, the one in flight included.
    pub fn owing(&self) -> usize {
        self.queue.len() + usize::from(self.running.is_some())
    }

    /// Has a plate landed since this was last asked? Asking clears it.
    ///
    /// The caller republishes Home's row and the carousel when it says yes,
    /// which is what turns a book glyph into a jacket without a reader having
    /// to do anything.
    pub fn take_arrived(&mut self) -> bool {
        std::mem::take(&mut self.arrived)
    }

    /// One unit of work.
    ///
    /// It reaps a finished run first, for `Scanner::step`'s reason: that is the
    /// cheapest thing it can do, and a child that has exited is holding a
    /// process slot for nothing.
    pub fn step(&mut self) {
        if self.reap() {
            return;
        }
        if self.running.is_some() || self.queue.is_empty() {
            return;
        }
        let job = self.queue.remove(0);
        self.begin(job);
    }

    /// Start one book's plate.
    fn begin(&mut self, job: Owed) {
        let Some(reader) = self.reader.clone() else {
            // No reader on this device, so no plates on this device. Said
            // once, and the whole queue is settled rather than tried again
            // every pass: not one of these can be made until a reader is
            // installed, and installing one restarts the launcher.
            if !self.said_no_reader {
                self.said_no_reader = true;
                say!(
                    "libra2-launcher2: home: there is no reader binary on this device, so \
                     the books on Home have no covers. Everything else on Home is \
                     unaffected."
                );
            }
            self.settled.insert(job.stem);
            let rest: Vec<String> = self.queue.iter().map(|q| q.stem.clone()).collect();
            self.settled.extend(rest);
            self.queue.clear();
            return;
        };
        if let Some(parent) = job.plate.parent() {
            if let Err(e) = std::fs::create_dir_all(parent) {
                say!("libra2-launcher2: home: cannot make {}: {e}", parent.display());
                self.settled.insert(job.stem);
                return;
            }
        }
        let child = Command::new(&reader)
            .arg("--thumb")
            .arg(&job.book)
            .arg(&job.plate)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(child) => {
                // LOWEST PRIORITY, which is `scan::begin_thumb`'s rule and the
                // whole of what makes this safe to run behind a reading page.
                // Set from here rather than through a pre-exec hook because
                // the few milliseconds before it takes effect cost nothing,
                // and a hook runs between fork and exec where almost nothing
                // is allowed. A refusal is ignored on purpose: not every
                // kernel and not every container permits it, and the answer to
                // "this could not be niced" is still to make the plate.
                unsafe {
                    libc::setpriority(libc::PRIO_PROCESS, child.id(), 19);
                }
                self.running = Some((job, child));
            }
            Err(e) => {
                say!(
                    "libra2-launcher2: home: cannot run {} for {}: {e}",
                    reader.display(),
                    job.book.display()
                );
                self.settled.insert(job.stem);
            }
        }
    }

    /// Reap a finished run. True when there was one.
    fn reap(&mut self) -> bool {
        let done = match self.running.as_mut().map(|(_, c)| c.try_wait()) {
            None => return false,
            Some(Ok(None)) => return false,
            Some(Ok(Some(status))) => Some(status),
            Some(Err(e)) => {
                say!("libra2-launcher2: home: cannot wait for the cover run: {e}");
                None
            }
        };
        let (job, _) = self.running.take().expect("try_wait said it had exited");
        // THE PLATE ON DISK IS THE ANSWER, not the exit code alone, which is
        // `Scanner::reap`'s rule and the same three outcomes: a book with no
        // artwork exits cleanly and writes nothing, and anything that went
        // wrong is worth another look at the next start.
        let wrote = job.plate.is_file();
        let ok = done.map(|s| s.success()).unwrap_or(false);
        if ok && wrote {
            say!(
                "libra2-launcher2: home: made the cover for {} at {}",
                job.book.display(),
                job.plate.display()
            );
            self.arrived = true;
            return true;
        }
        if ok {
            say!(
                "libra2-launcher2: home: {} carries no artwork, so it has no cover here",
                job.book.display()
            );
        } else {
            say!(
                "libra2-launcher2: home: making a cover for {} did not work, so it is left \
                 until the next start",
                job.book.display()
            );
            let _ = std::fs::remove_file(&job.plate);
        }
        self.settled.insert(job.stem);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scratch directory that takes itself away.
    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(name: &str) -> Scratch {
        let root = std::env::temp_dir().join(format!("libra2-thumbs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch");
        Scratch(root)
    }

    /// One `.home` record naming one book, with the stem the reader would have
    /// given it. The stem is made up here for the reason the launcher never
    /// computes one: it is a string this side only ever matches on.
    fn record(data: &Path, stem: &str, book: &Path) {
        std::fs::create_dir_all(data).unwrap();
        std::fs::write(
            data.join(format!("{stem}{}", crate::recents::HOME_EXT)),
            format!("path={}\ntitle=Moor\nauthor=Alice Fenwick\npercent=14\n", book.display()),
        )
        .unwrap();
    }

    /// A stand-in for `libra2-reader --thumb`: it writes a one pixel PGM where
    /// it is told to and exits zero. The engine is not what these tests are
    /// about; what they are about is the walk that runs it.
    fn stand_in_reader(at: &Path) -> PathBuf {
        let path = at.join("libra2-reader");
        std::fs::write(
            &path,
            "#!/bin/sh\n# --thumb BOOK OUT.pgm\nprintf 'P5\\n1 1\\n255\\n\\000' > \"$3\"\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        path
    }

    /// One `step` per pass until the walk is done, with a bound so a test can
    /// never hang: the child is a shell script and is reaped by a later pass,
    /// exactly as it is on the device.
    fn drain(t: &mut Thumbs) -> usize {
        let mut arrivals = 0;
        for _ in 0..2000 {
            t.step();
            if t.take_arrived() {
                arrivals += 1;
            }
            if t.done() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        arrivals
    }

    #[test]
    fn a_walk_over_no_card_has_nothing_to_do() {
        let mut t = Thumbs::idle();
        t.look();
        assert!(t.done());
        assert!(!t.busy());
        assert_eq!(t.owing(), 0);
        t.step();
        assert!(!t.take_arrived());
    }

    #[test]
    fn a_record_with_a_plate_beside_it_is_owed_nothing() {
        let s = scratch("has-plate");
        let data = s.0.join("reader");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        let book = s.0.join("moor.epub");
        std::fs::write(&book, b"not really a book").unwrap();
        let stem = "a".repeat(64);
        record(&data, &stem, &book);
        assert_eq!(owed(&data, &cache).len(), 1);
        std::fs::write(
            crate::recents::thumb_path(&cache, &stem),
            b"P5\n1 1\n255\n\x00",
        )
        .unwrap();
        assert!(owed(&data, &cache).is_empty());
    }

    /// THE ROUND'S OWN TEST: three records, no plates, and the walk ends with
    /// three plates and three publishes.
    #[test]
    fn three_records_with_no_plates_end_with_three_plates_and_three_publishes() {
        let s = scratch("three");
        let data = s.0.join("reader");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        let reader = stand_in_reader(&s.0);

        let mut stems = Vec::new();
        for (i, letter) in ["a", "b", "c"].iter().enumerate() {
            let book = s.0.join(format!("book-{i}.epub"));
            std::fs::write(&book, b"not really a book").unwrap();
            let stem = letter.repeat(64);
            record(&data, &stem, &book);
            stems.push(stem);
        }

        let mut t = Thumbs::new(Some(data.clone()), cache.clone(), Some(reader));
        t.look();
        assert_eq!(t.owing(), 3);
        let arrivals = drain(&mut t);

        assert!(t.done(), "the walk finished");
        assert_eq!(arrivals, 3, "one publish per plate");
        for stem in &stems {
            let plate = crate::recents::thumb_path(&cache, stem);
            assert!(plate.is_file(), "{} was made", plate.display());
            assert_eq!(std::fs::read(&plate).unwrap(), b"P5\n1 1\n255\n\x00");
        }
        // And a second look has nothing to say, because the plates are there.
        t.look();
        assert!(t.done());
        assert_eq!(t.owing(), 0);
    }

    /// AND THE OTHER HALF OF IT: a book whose file has gone is skipped, and
    /// skipped once however many times the walk looks.
    #[test]
    fn a_book_whose_file_is_gone_is_skipped_and_only_settled_once() {
        let s = scratch("gone");
        let data = s.0.join("reader");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        let reader = stand_in_reader(&s.0);

        let here = s.0.join("here.epub");
        std::fs::write(&here, b"not really a book").unwrap();
        record(&data, &"a".repeat(64), &here);
        // The record is there and the book is not, which is a reader who
        // deleted it in My Library or took the card to a computer.
        record(&data, &"b".repeat(64), &s.0.join("gone.epub"));

        // `owed` returns both, because saying so is the caller's job.
        assert_eq!(owed(&data, &cache).len(), 2);

        let mut t = Thumbs::new(Some(data.clone()), cache.clone(), Some(reader));
        t.look();
        assert_eq!(t.owing(), 1, "only the book that is there is queued");
        assert_eq!(t.settled.len(), 1, "and the one that is not is settled");
        // Looked at ten more times, it is settled once and not ten times.
        for _ in 0..10 {
            t.look();
        }
        assert_eq!(t.settled.len(), 1);
        assert_eq!(t.owing(), 1);

        let arrivals = drain(&mut t);
        assert_eq!(arrivals, 1);
        assert!(crate::recents::thumb_path(&cache, &"a".repeat(64)).is_file());
        assert!(!crate::recents::thumb_path(&cache, &"b".repeat(64)).exists());
    }

    /// The order is the row's: the newest record is the first plate made, so
    /// the books a reader is looking at fill in before the ones they are not.
    #[test]
    fn the_newest_record_is_the_first_plate_made() {
        let s = scratch("order");
        let data = s.0.join("reader");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        for (i, letter) in ["a", "b", "c"].iter().enumerate() {
            let book = s.0.join(format!("book-{i}.epub"));
            std::fs::write(&book, b"not really a book").unwrap();
            record(&data, &letter.repeat(64), &book);
            // vfat's two second granularity is what the tie break is for; here
            // the records are given three distinct times on purpose, so the
            // sort itself is what is under test.
            std::thread::sleep(std::time::Duration::from_millis(1100));
        }
        let list = owed(&data, &cache);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].stem, "c".repeat(64), "newest first");
        assert_eq!(list[2].stem, "a".repeat(64), "oldest last");
    }

    /// A device with no reader binary says so once and does not spin.
    #[test]
    fn no_reader_is_one_line_and_an_empty_queue() {
        let s = scratch("no-reader");
        let data = s.0.join("reader");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        for (i, letter) in ["a", "b"].iter().enumerate() {
            let book = s.0.join(format!("book-{i}.epub"));
            std::fs::write(&book, b"not really a book").unwrap();
            record(&data, &letter.repeat(64), &book);
        }
        let mut t = Thumbs::new(Some(data), cache, None);
        t.look();
        assert_eq!(t.owing(), 2);
        t.step();
        assert!(t.done(), "both books are settled by the one attempt");
        assert!(t.said_no_reader);
        t.look();
        assert!(t.done(), "and a second look queues nothing");
    }

    /// AN INSTALL LOOKS AT EVERYTHING AGAIN. A book settled because its run
    /// failed under the old build is queued again under the new one.
    #[test]
    fn an_install_clears_what_a_previous_look_gave_up_on() {
        let s = scratch("restart");
        let data = s.0.join("reader");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        let book = s.0.join("moor.epub");
        std::fs::write(&book, b"not really a book").unwrap();
        record(&data, &"a".repeat(64), &book);

        // No reader, so the one book settles.
        let mut t = Thumbs::new(Some(data.clone()), cache.clone(), None);
        t.look();
        t.step();
        assert!(t.done());
        // A reader arrives with the install, and the walk starts over.
        t.reader = Some(stand_in_reader(&s.0));
        t.restart();
        assert_eq!(t.owing(), 1);
        assert_eq!(drain(&mut t), 1);
        assert!(crate::recents::thumb_path(&cache, &"a".repeat(64)).is_file());
    }

    /// AND THE GRID IS SERVED BY THE SAME PLATE. `scan::readers_plates` is
    /// what My Library's walk finds a reader's plate through, and a plate this
    /// walk made is one of them, so the grid copies it instead of running the
    /// engine a second time for the same book.
    #[test]
    fn a_plate_this_walk_makes_is_the_plate_my_library_copies() {
        let s = scratch("grid");
        let data = s.0.join("reader");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        let reader = stand_in_reader(&s.0);
        let book = s.0.join("moor.epub");
        std::fs::write(&book, b"not really a book").unwrap();
        let stem = "a".repeat(64);
        record(&data, &stem, &book);

        assert!(
            crate::scan::readers_plates(&data, &cache).is_empty(),
            "before the walk the grid has nothing to copy"
        );
        let mut t = Thumbs::new(Some(data.clone()), cache.clone(), Some(reader));
        t.look();
        assert_eq!(drain(&mut t), 1);
        let found = crate::scan::readers_plates(&data, &cache);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, book);
        assert_eq!(found[0].1, crate::recents::thumb_path(&cache, &stem));
    }
}
