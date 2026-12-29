//! Collections: the reader's own shelves, in one file on the card.
//!
//! Stock's fourth tab. A collection is a name and a list of books, nothing
//! else: no cover, no order of its own, no nesting. That is stock's model and
//! it is the right one for a device with a page-at-a-time screen, because
//! anything more would need a way of arranging things that this panel is a bad
//! surface for.
//!
//! # One file, on the card, in words
//!
//! `collections.tab`, beside the index in the launcher's own directory. A
//! collection is a block: its name in square brackets, when it was made, and
//! then one line per book, each the book's whole path. It is meant to be
//! legible to somebody who mounts the card on a computer, because that is the
//! only backup of it there is and because a reader who has made forty shelves
//! should be able to see them without this program.
//!
//! Books are named by PATH and not by anything cleverer. A book that is moved
//! on a computer falls out of its collections, which is a real cost and is the
//! honest one: the alternatives are a digest, which round 21 kept out of this
//! program, or a title match, which would put two different books called
//! Ulysses on the same shelf.
//!
//! # What is pruned and when
//!
//! A book that is no longer on the card is dropped from every collection at
//! the moment the card is walked, and the file is written back. So a
//! collection cannot slowly fill with paths to books that went away two years
//! ago, and the count under a collection's name is always the number of books
//! a tap would actually show.

use std::path::{Path, PathBuf};

/// The file, beside `index.tab` in the launcher's library directory.
pub const FILE: &str = "collections.tab";

/// How long a name may be.
///
/// It is the length of a vfat file name, and it is not arbitrary: a name is
/// what a reader types with the on-screen keyboard onto a row that has to fit
/// on this panel beside its count, and 255 characters is already far past what
/// that row can draw. It exists so that a paste from a computer into the file
/// by hand cannot produce a row nothing can render.
pub const NAME_MAX: usize = 255;

/// One shelf.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Collection {
    pub name: String,
    /// When it was made, in seconds since the epoch, or 0 for one whose file
    /// did not say. Stock's Collections tab offers Date created as a sort, so
    /// the moment is kept; a zero sorts oldest, which is where a collection
    /// somebody wrote into the file by hand belongs.
    pub created: i64,
    /// The books in it, from the shared crate, in the order they were added.
    pub books: Vec<PathBuf>,
}

/// Every shelf on the card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Collections {
    list: Vec<Collection>,
}

/// Why a name was refused, in words the sheet can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameError {
    Empty,
    Taken,
    TooLong,
    /// A newline, which the file cannot carry, or a control character, which
    /// nothing can draw.
    Unwritable,
}

impl NameError {
    /// What the sheet says. A sentence, because a reader who has just been
    /// refused wants to know what to type instead.
    pub fn sentence(&self) -> &'static str {
        match self {
            NameError::Empty => "A collection needs a name.",
            NameError::Taken => "There is already a collection with that name.",
            NameError::TooLong => "That name is too long for this device.",
            NameError::Unwritable => "That name has a character this device cannot keep.",
        }
    }
}

/// How the Collections tab is ordered. Stock's three, in stock's order
/// (`fb-114203`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Name,
    Books,
    Created,
}

impl Sort {
    pub const ALL: [Sort; 3] = [Sort::Name, Sort::Books, Sort::Created];

    /// Stock's own words.
    pub fn label(&self) -> &'static str {
        match self {
            Sort::Name => "Collection name",
            Sort::Books => "Number of books",
            Sort::Created => "Date created",
        }
    }
}

const HEADER: &str = "\
# libra2-linux launcher: the collections you have made.
#
# One collection to a block. A line in square brackets is a collection's name,
# the created= line under it is when it was made in seconds since the epoch,
# and every line after that is the whole path of a book in it.
#
# A name is everything between the first [ and the last ] on the line, so a
# name with brackets in it is kept as it is. A name cannot contain a newline,
# because a line is what this file is made of.
#
# Safe to edit with the device off. The launcher writes this file whole, so an
# edit made while it is running would go with the next save.
";

impl Collections {
    pub fn all(&self) -> &[Collection] {
        &self.list
    }

    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The shelf with this name, or none. Names are compared exactly: a reader
    /// who types `Poetry` and `poetry` has made two shelves and meant to.
    pub fn get(&self, name: &str) -> Option<&Collection> {
        self.list.iter().find(|c| c.name == name)
    }

    /// Is this name usable for a new collection?
    pub fn check_name(&self, name: &str) -> Result<(), NameError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(NameError::Empty);
        }
        if trimmed.chars().count() > NAME_MAX {
            return Err(NameError::TooLong);
        }
        if trimmed.chars().any(|c| c.is_control()) {
            return Err(NameError::Unwritable);
        }
        if self.get(trimmed).is_some() {
            return Err(NameError::Taken);
        }
        Ok(())
    }

    /// Make a shelf.
    pub fn create(&mut self, name: &str, now: i64) -> Result<(), NameError> {
        self.check_name(name)?;
        self.list.push(Collection {
            name: name.trim().to_string(),
            created: now,
            books: Vec::new(),
        });
        Ok(())
    }

    /// Rename one, keeping its books and the day it was made.
    ///
    /// A rename to the name it already has is allowed and does nothing, which
    /// is what a reader who opened the sheet and pressed Save meant.
    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), NameError> {
        if from == to.trim() {
            return Ok(());
        }
        self.check_name(to)?;
        match self.list.iter_mut().find(|c| c.name == from) {
            Some(c) => {
                c.name = to.trim().to_string();
                Ok(())
            }
            // A shelf that is not there cannot be renamed, and the sheet that
            // asked was opened on a row that has since gone.
            None => Err(NameError::Empty),
        }
    }

    /// Take a shelf away. The books are untouched: a collection is a list of
    /// where books are and never the books themselves.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.list.len();
        self.list.retain(|c| c.name != name);
        before != self.list.len()
    }

    /// Is this book on this shelf?
    pub fn holds(&self, name: &str, book: &Path) -> bool {
        self.get(name).is_some_and(|c| c.books.iter().any(|b| b == book))
    }

    /// Put a book on a shelf, or take it off. True when something changed.
    pub fn set(&mut self, name: &str, book: &Path, on: bool) -> bool {
        let Some(c) = self.list.iter_mut().find(|c| c.name == name) else { return false };
        let at = c.books.iter().position(|b| b == book);
        match (at, on) {
            (None, true) => {
                c.books.push(book.to_path_buf());
                true
            }
            (Some(i), false) => {
                c.books.remove(i);
                true
            }
            _ => false,
        }
    }

    /// Which shelves this book is on, in the order the shelves are in.
    pub fn holding(&self, book: &Path) -> Vec<&str> {
        self.list
            .iter()
            .filter(|c| c.books.iter().any(|b| b == book))
            .map(|c| c.name.as_str())
            .collect()
    }

    /// Drop every path that is no longer a book on the card, and say how many
    /// went.
    pub fn prune(&mut self, on_card: &[crate::files::BookFile]) -> usize {
        let keep: std::collections::HashSet<&Path> =
            on_card.iter().map(|b| b.path.as_path()).collect();
        let mut gone = 0;
        for c in &mut self.list {
            let before = c.books.len();
            c.books.retain(|b| keep.contains(b.as_path()));
            gone += before - c.books.len();
        }
        gone
    }

    /// The shelves in the order the tab is asked for.
    ///
    /// The name breaks every tie, folded for case, so two shelves with the same
    /// number of books come out in an order a reader can predict rather than
    /// the order they were typed in.
    pub fn sorted(&self, order: Sort) -> Vec<&Collection> {
        let mut out: Vec<&Collection> = self.list.iter().collect();
        out.sort_by(|a, b| {
            match order {
                Sort::Name => std::cmp::Ordering::Equal,
                Sort::Books => b.books.len().cmp(&a.books.len()),
                // Newest first, which is what a date sort means everywhere
                // else this UI offers one.
                Sort::Created => b.created.cmp(&a.created),
            }
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
        });
        out
    }

    /// Read the file.
    pub fn parse(text: &str) -> Collections {
        let mut list: Vec<Collection> = Vec::new();
        // A block whose name was already used is skipped WHOLE, and this is
        // what makes that true: without it the paths under the second `[M]`
        // would fall through into the first one, which is a file somebody
        // edited badly quietly changing a shelf.
        let mut skipping = false;
        for line in text.lines() {
            let line = line.trim_end_matches('\r');
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() >= 2 {
                let name = trimmed[1..trimmed.len() - 1].to_string();
                if name.is_empty() {
                    skipping = true;
                    continue;
                }
                if list.iter().any(|c| c.name == name) {
                    say!(
                        "libra2-launcher2: library: {FILE} names the collection {name:?} \
                         twice, so the second block is ignored"
                    );
                    skipping = true;
                    continue;
                }
                skipping = false;
                list.push(Collection { name, created: 0, books: Vec::new() });
                continue;
            }
            if skipping {
                continue;
            }
            let Some(last) = list.last_mut() else {
                say!(
                    "libra2-launcher2: library: {FILE} has {trimmed:?} before any collection \
                     name, so that line is ignored"
                );
                continue;
            };
            if let Some(v) = trimmed.strip_prefix("created=") {
                last.created = v.trim().parse::<i64>().unwrap_or(0);
                continue;
            }
            let book = PathBuf::from(trimmed);
            if !last.books.contains(&book) {
                last.books.push(book);
            }
        }
        Collections { list }
    }

    /// The file as it goes back to the card.
    pub fn render(&self) -> String {
        let mut out = String::from(HEADER);
        for c in &self.list {
            out.push_str(&format!("\n[{}]\ncreated={}\n", c.name, c.created));
            for b in &c.books {
                out.push_str(&format!("{}\n", b.display()));
            }
        }
        out
    }

    /// Read the collections out of the library directory. A missing file is no
    /// collections, which is what every device ships with.
    pub fn load(dir: &Path) -> Collections {
        let path = dir.join(FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Collections::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Collections::default(),
            Err(e) => {
                say!(
                    "libra2-launcher2: library: cannot read {}: {e}. This device has no \
                     collections until it can be read.",
                    path.display()
                );
                Collections::default()
            }
        }
    }

    /// Write them, whole and renamed into place.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        if let Err(e) = std::fs::create_dir_all(dir) {
            return Err(format!("cannot make {}: {e}", dir.display()));
        }
        let path = dir.join(FILE);
        let temp = dir.join(format!("{FILE}.new"));
        std::fs::write(&temp, self.render().as_bytes())
            .map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
        std::fs::rename(&temp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            format!("cannot put {} in place: {e}", path.display())
        })
    }
}

/// `0 books`, `1 book`, `12 books`, which is what stock writes under a
/// collection's name and beside an author's.
pub fn books_line(n: usize) -> String {
    if n == 1 {
        "1 book".to_string()
    } else {
        format!("{n} books")
    }
}

/// What an empty collection says, in stock's own sentence (`screen_005`).
pub const EMPTY_SENTENCE: &str = "You have no books in this collection";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::BookFile;

    fn book(path: &str) -> BookFile {
        BookFile { path: PathBuf::from(path), size: 1, mtime: 1 }
    }

    fn two() -> Collections {
        let mut c = Collections::default();
        c.create("Moorland", 100).unwrap();
        c.create("Poetry", 200).unwrap();
        c.set("Moorland", Path::new("/a.epub"), true);
        c.set("Moorland", Path::new("/b.epub"), true);
        c.set("Poetry", Path::new("/c.epub"), true);
        c
    }

    #[test]
    fn a_shelf_round_trips_through_the_file() {
        let c = two();
        assert_eq!(Collections::parse(&c.render()), c);
    }

    #[test]
    fn the_file_carries_a_header_a_person_can_read() {
        let text = Collections::default().render();
        assert!(text.lines().all(|l| l.starts_with('#') || l.trim().is_empty()));
        assert!(text.contains("One collection to a block"));
    }

    #[test]
    fn a_name_with_brackets_in_it_survives() {
        let mut c = Collections::default();
        c.create("[work] reading", 1).unwrap();
        let back = Collections::parse(&c.render());
        assert_eq!(back.all()[0].name, "[work] reading");
    }

    #[test]
    fn an_empty_name_is_refused() {
        let c = Collections::default();
        assert_eq!(c.check_name("   "), Err(NameError::Empty));
    }

    #[test]
    fn a_name_already_used_is_refused() {
        let c = two();
        assert_eq!(c.check_name("Poetry"), Err(NameError::Taken));
        // And leading space does not make it a different name.
        assert_eq!(c.check_name("  Poetry "), Err(NameError::Taken));
    }

    #[test]
    fn a_name_with_a_newline_in_it_is_refused_because_the_file_cannot_carry_it() {
        let c = Collections::default();
        assert_eq!(c.check_name("two\nlines"), Err(NameError::Unwritable));
    }

    #[test]
    fn a_name_past_the_file_names_own_length_is_refused() {
        let c = Collections::default();
        assert_eq!(c.check_name(&"x".repeat(NAME_MAX + 1)), Err(NameError::TooLong));
        assert!(c.check_name(&"x".repeat(NAME_MAX)).is_ok());
    }

    #[test]
    fn every_refusal_has_a_sentence() {
        for e in [
            NameError::Empty,
            NameError::Taken,
            NameError::TooLong,
            NameError::Unwritable,
        ] {
            assert!(e.sentence().ends_with('.'), "{e:?}");
        }
    }

    #[test]
    fn a_rename_keeps_the_books_and_the_day_it_was_made() {
        let mut c = two();
        c.rename("Moorland", "The Moor").unwrap();
        let m = c.get("The Moor").unwrap();
        assert_eq!(m.books.len(), 2);
        assert_eq!(m.created, 100);
        assert!(c.get("Moorland").is_none());
    }

    #[test]
    fn a_rename_to_the_name_it_already_has_is_allowed() {
        let mut c = two();
        assert!(c.rename("Poetry", "Poetry").is_ok());
        assert_eq!(c.len(), 2);
    }

    #[test]
    fn a_rename_onto_another_shelfs_name_is_refused() {
        let mut c = two();
        assert_eq!(c.rename("Poetry", "Moorland"), Err(NameError::Taken));
    }

    #[test]
    fn removing_a_shelf_leaves_the_books_alone() {
        let mut c = two();
        assert!(c.remove("Moorland"));
        assert!(!c.remove("Moorland"));
        assert_eq!(c.len(), 1);
    }

    #[test]
    fn a_book_goes_on_and_comes_off() {
        let mut c = two();
        assert!(!c.holds("Poetry", Path::new("/a.epub")));
        assert!(c.set("Poetry", Path::new("/a.epub"), true));
        assert!(c.holds("Poetry", Path::new("/a.epub")));
        // Adding it twice changes nothing.
        assert!(!c.set("Poetry", Path::new("/a.epub"), true));
        assert!(c.set("Poetry", Path::new("/a.epub"), false));
        assert!(!c.holds("Poetry", Path::new("/a.epub")));
        // And taking off a book that is not on changes nothing.
        assert!(!c.set("Poetry", Path::new("/a.epub"), false));
    }

    #[test]
    fn a_shelf_that_is_not_there_takes_no_book() {
        let mut c = two();
        assert!(!c.set("Nowhere", Path::new("/a.epub"), true));
    }

    #[test]
    fn a_book_says_which_shelves_it_is_on() {
        let mut c = two();
        c.set("Poetry", Path::new("/a.epub"), true);
        assert_eq!(c.holding(Path::new("/a.epub")), vec!["Moorland", "Poetry"]);
        assert!(c.holding(Path::new("/nowhere.epub")).is_empty());
    }

    #[test]
    fn a_book_that_left_the_card_leaves_every_shelf() {
        let mut c = two();
        let gone = c.prune(&[book("/a.epub"), book("/c.epub")]);
        assert_eq!(gone, 1);
        assert_eq!(c.get("Moorland").unwrap().books, vec![PathBuf::from("/a.epub")]);
        assert_eq!(c.get("Poetry").unwrap().books.len(), 1);
    }

    #[test]
    fn the_three_sorts_are_stocks_three_and_the_name_breaks_every_tie() {
        let mut c = Collections::default();
        c.create("beta", 300).unwrap();
        c.create("Alpha", 100).unwrap();
        c.create("gamma", 200).unwrap();
        c.set("gamma", Path::new("/a.epub"), true);
        let names = |o| c.sorted(o).iter().map(|c| c.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(Sort::Name), vec!["Alpha", "beta", "gamma"]);
        assert_eq!(names(Sort::Books), vec!["gamma", "Alpha", "beta"]);
        assert_eq!(names(Sort::Created), vec!["beta", "gamma", "Alpha"]);
        for s in Sort::ALL {
            assert!(!s.label().is_empty());
        }
    }

    #[test]
    fn a_book_listed_twice_in_one_block_is_kept_once() {
        let c = Collections::parse("[M]\n/a.epub\n/a.epub\n");
        assert_eq!(c.get("M").unwrap().books.len(), 1);
    }

    #[test]
    fn a_path_before_any_collection_name_is_ignored() {
        let c = Collections::parse("/stray.epub\n[M]\n/a.epub\n");
        assert_eq!(c.len(), 1);
        assert_eq!(c.get("M").unwrap().books.len(), 1);
    }

    #[test]
    fn a_name_written_twice_keeps_the_first_block() {
        let c = Collections::parse("[M]\n/a.epub\n[M]\n/b.epub\n");
        assert_eq!(c.len(), 1);
        assert_eq!(c.get("M").unwrap().books, vec![PathBuf::from("/a.epub")]);
    }

    #[test]
    fn a_block_with_no_created_line_is_the_oldest_there_is() {
        let c = Collections::parse("[M]\n/a.epub\n");
        assert_eq!(c.get("M").unwrap().created, 0);
    }

    #[test]
    fn the_count_under_a_name_is_written_the_way_stock_writes_it() {
        assert_eq!(books_line(0), "0 books");
        assert_eq!(books_line(1), "1 book");
        assert_eq!(books_line(12), "12 books");
    }

    #[test]
    fn save_then_load_gives_the_same_shelves() {
        let dir = std::env::temp_dir().join(format!("libra2-coll-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let c = two();
        c.save(&dir).unwrap();
        assert_eq!(Collections::load(&dir), c);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_file_is_no_collections_and_not_a_failure() {
        let dir = std::env::temp_dir().join(format!("libra2-coll-none-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(Collections::load(&dir).is_empty());
    }
}
