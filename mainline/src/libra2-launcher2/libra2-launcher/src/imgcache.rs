//! Decoded pictures, once (round 38 item 3).
//!
//! # What was happening
//!
//! Two places in this launcher turn a file on disk into something Slint can
//! draw: Home's row of plates (`libra2-launcher/src/recents.rs`, `thumb` then `face::image`)
//! and My Library's covers (`Shelf::plate`). Both do the same three things -
//! read a 86,784 byte PGM, parse it into a [`crate::face::Grey`], and widen
//! every byte three ways into an RGB8 `slint::Image` of 260,352 bytes - and
//! before this round both did them again every time the screen they are on was
//! published.
//!
//! Home's row is published on the way back from every app and on every change
//! to the reading records, which is four plates read and widened. My Library's
//! were kept, in a `HashMap<u32, slint::Image>` on the shelf, and that was the
//! other half of the problem: **nothing bounded it**. A reader paging through
//! a three hundred book library in the cover view ended the afternoon holding
//! three hundred widened plates, which is 78 MB on a device with 509.
//!
//! # What this is
//!
//! One cache for both, keyed by the file rather than by the caller's own idea
//! of what a picture is, and bounded by COUNT.
//!
//! - **The key is the path, the size and the modification time.** The path
//!   alone would be wrong the moment a plate is re-rendered under the same
//!   name, which is exactly what `Remove` and then a rescan does to a numbered
//!   plate in `library/thumb/`. Size and modification time together are
//!   `libra2-launcher/src/index.rs`'s own rule for whether a record still describes the file
//!   it names, and this is the same question about the same card.
//! - **The bound is a count and not a byte total**, because every picture this
//!   holds is one plate at one size: 256 by 339, widened, 260,352 bytes each.
//!   A count is therefore a byte total anybody can multiply, and a byte total
//!   would be the same rule with arithmetic in front of it.
//! - **The rescan stamp empties it.** The key already catches a plate that has
//!   been rewritten; the stamp catches the case the key cannot see cheaply,
//!   which is a card that has been taken away and brought back with different
//!   books on it. It is `share::Stamp`, the same two numbers round 28 has been
//!   asking the card for every three seconds since the share existed.
//!
//! # Why it is generic
//!
//! `Cache<V>` holds anything cloneable, and the launcher instantiates it with
//! `slint::Image`. That is `libra2-ui/src/panel.rs`'s own reason for `hand_over` being
//! generic: a `slint::Image` needs a Slint platform behind it and the tests
//! that matter here are about the KEY and the BOUND, which are arithmetic over
//! file metadata. So they run on the bench with no window, no framebuffer and
//! no card.

use std::path::{Path, PathBuf};

/// How many decoded pictures the launcher keeps.
///
/// It derives itself from the screens that draw them rather than being a
/// number somebody liked:
///
/// - **one page of My Library's cover view**, which is
///   `library::GRID_TILES` and is eight;
/// - **and the page a reader turns back to**, which is eight more. A page turn
///   in the cover view is the motion this item exists for, and a bound of one
///   page would decode eight plates going forward and eight more coming back,
///   which is the behaviour it is replacing;
/// - **and Home's row**, which is `recents::SHOWN` and is four. The stack fans
///   the first three of the same four, so it costs nothing extra.
///
/// Twenty plates at 260,352 bytes each is 5,207,040 bytes, which is one and a
/// quarter panel surfaces (`panel::PANEL_SURFACE` is 4,247,040) on a device
/// with 509 MB. That is the cost, and it is a cost that could not be stated at
/// all before this round, because what it replaced had no bound.
///
/// My Apps is in the brief's own list and is NOT in this sum, and the reason
/// is that it draws no pictures: an app's tile is a glyph chosen by
/// `apps::icon_index` and drawn by Slint from a path, so there is nothing on
/// disk to decode and nothing here to hold.
pub const BOUND: usize = 2 * crate::library::GRID_TILES + crate::recents::SHOWN;

/// Which file a cached picture came from, and whether that file is still the
/// one it came from.
///
/// Three fields and no digest: `libra2-launcher/src/index.rs` settled that this launcher
/// computes no digest of anything, and the question here is the one that file
/// asks about a book - is the thing under this path still the thing this
/// record describes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub path: PathBuf,
    pub len: u64,
    /// Seconds since the epoch. Zero for a file whose time could not be read,
    /// which is a key that will simply keep missing rather than one that
    /// matches the wrong file.
    pub mtime: u64,
}

impl Key {
    /// A key made by hand, which is what the tests use.
    pub fn new(path: impl Into<PathBuf>, len: u64, mtime: u64) -> Key {
        Key { path: path.into(), len, mtime }
    }

    /// The key for a file on disk, or none when there is no such file.
    ///
    /// One `stat`, which is what the caller would have paid to open the file
    /// anyway. A file that cannot be read is `None` and not a key with zeros
    /// in it: the caller's next step is to read it and say so.
    pub fn of(path: &Path) -> Option<Key> {
        let meta = std::fs::metadata(path).ok()?;
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        Some(Key { path: path.to_path_buf(), len: meta.len(), mtime })
    }
}

/// The pictures this launcher has already decoded, newest first.
///
/// A `Vec` and not a `HashMap`, and that is not laziness: the bound is twenty,
/// a lookup is twenty comparisons of a path and two integers, and the order
/// IS the policy - the least recently used entry is the last one, which a map
/// would need a second structure to know.
#[derive(Debug)]
pub struct Cache<V> {
    bound: usize,
    entries: Vec<(Key, V)>,
    /// What the card looked like when this was last emptied, or none for a
    /// cache nobody has stamped.
    stamp: Option<crate::share::Stamp>,
    hits: u64,
    misses: u64,
    evictions: u64,
    emptied: u64,
}

impl<V: Clone> Cache<V> {
    /// A cache holding at most [`BOUND`] pictures.
    pub fn new() -> Cache<V> {
        Cache::with_bound(BOUND)
    }

    /// A cache with a bound of its own, which is what lets a test walk the
    /// eviction without twenty files.
    ///
    /// A bound of 0 is a cache that holds nothing, which is a legitimate thing
    /// to ask for and is what a caller gets if it asks: every look is a miss
    /// and `make` runs every time. It is not a silent no-op, because
    /// [`Cache::stats`] says how many misses there have been.
    pub fn with_bound(bound: usize) -> Cache<V> {
        Cache {
            bound,
            entries: Vec::new(),
            stamp: None,
            hits: 0,
            misses: 0,
            evictions: 0,
            emptied: 0,
        }
    }

    /// How many pictures are held.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The bound this cache was built with.
    pub fn bound(&self) -> usize {
        self.bound
    }

    /// Hits, misses, evictions and how many times the card moved under it.
    pub fn stats(&self) -> (u64, u64, u64, u64) {
        (self.hits, self.misses, self.evictions, self.emptied)
    }

    /// Throw everything away. The card has gone, or the launcher wants the
    /// memory back.
    pub fn clear(&mut self) {
        if !self.entries.is_empty() {
            self.emptied += 1;
        }
        self.entries.clear();
        self.stamp = None;
    }

    /// The card as it is now. Everything is thrown away when it has moved.
    ///
    /// `None` is a card that is not there, which empties the cache and is
    /// remembered as nothing at all, so the card coming back empties it again
    /// rather than trusting a stamp taken before it went. `Shelf::rescan`
    /// already clears its own plates on an unmounted card and this is the same
    /// rule in one place.
    ///
    /// THE FIRST STAMP DOES NOT EMPTY ANYTHING. A cache nobody has stamped has
    /// nothing to compare against, and emptying on the first call would throw
    /// away Home's four plates on the pass after they were read.
    pub fn stamped(&mut self, now: Option<crate::share::Stamp>) {
        match (self.stamp, now) {
            (Some(was), Some(now)) if was == now => {}
            (None, Some(now)) => self.stamp = Some(now),
            (_, Some(now)) => {
                self.clear();
                self.stamp = Some(now);
            }
            (_, None) => self.clear(),
        }
    }

    /// The picture for this key, decoded at most once.
    ///
    /// `make` is called only on a miss and may say there is no picture, which
    /// is NOT cached: a plate that has not been rendered yet is a plate the
    /// scanner is about to render, and a remembered "no" would be a book with
    /// no cover until the next reboot.
    pub fn get_or_insert(&mut self, key: Key, make: impl FnOnce() -> Option<V>) -> Option<V> {
        if let Some(at) = self.entries.iter().position(|(k, _)| *k == key) {
            self.hits += 1;
            // Most recently used first, which is what makes the last entry the
            // one the bound takes.
            let entry = self.entries.remove(at);
            let value = entry.1.clone();
            self.entries.insert(0, entry);
            return Some(value);
        }
        self.misses += 1;
        let value = make()?;
        if self.bound == 0 {
            return Some(value);
        }
        self.entries.insert(0, (key, value.clone()));
        while self.entries.len() > self.bound {
            self.entries.pop();
            self.evictions += 1;
        }
        Some(value)
    }
}

impl<V: Clone> Default for Cache<V> {
    fn default() -> Cache<V> {
        Cache::new()
    }
}

// --------------------------------------------------------------------- tests

#[cfg(test)]
mod tests {
    use super::*;

    /// The bound is twenty and the arithmetic behind it is stated, so that a
    /// change to either screen's page size is a change somebody has to make on
    /// purpose.
    #[test]
    fn the_bound_is_two_pages_of_covers_and_homes_row() {
        assert_eq!(crate::library::GRID_TILES, 8);
        assert_eq!(crate::recents::SHOWN, 4);
        assert_eq!(BOUND, 20);
        // And what it costs, in the units the head note gives it in: a plate
        // is 256 by 339 widened three ways.
        assert_eq!(BOUND * 256 * 339 * 3, 5_207_040);
    }

    #[test]
    fn a_picture_is_decoded_once_and_then_read_out_of_the_cache() {
        let mut c: Cache<u32> = Cache::new();
        let k = Key::new("/thumb/0007.pgm", 86_784, 1_000);
        let mut decodes = 0;
        for _ in 0..5 {
            let got = c.get_or_insert(k.clone(), || {
                decodes += 1;
                Some(7)
            });
            assert_eq!(got, Some(7));
        }
        assert_eq!(decodes, 1, "the file was read more than once");
        assert_eq!(c.stats(), (4, 1, 0, 0));
    }

    /// The key is the whole point: the same path with different bytes under it
    /// is a different picture, and both halves of "different bytes" count.
    #[test]
    fn the_same_path_with_a_new_file_under_it_is_a_miss() {
        let mut c: Cache<u32> = Cache::new();
        let first = Key::new("/thumb/0007.pgm", 86_784, 1_000);
        assert_eq!(c.get_or_insert(first.clone(), || Some(1)), Some(1));

        // Re-rendered: same name, same length, a later time.
        let later = Key::new("/thumb/0007.pgm", 86_784, 1_001);
        assert_eq!(c.get_or_insert(later, || Some(2)), Some(2));

        // And a different length at the same time, which is the other half.
        let longer = Key::new("/thumb/0007.pgm", 90_000, 1_000);
        assert_eq!(c.get_or_insert(longer, || Some(3)), Some(3));

        // The original is still there and still itself.
        assert_eq!(c.get_or_insert(first, || panic!("decoded again")), Some(1));
        assert_eq!(c.len(), 3);
    }

    #[test]
    fn a_picture_that_is_not_there_is_not_remembered_as_absent() {
        let mut c: Cache<u32> = Cache::new();
        let k = Key::new("/thumb/0009.pgm", 0, 0);
        assert_eq!(c.get_or_insert(k.clone(), || None), None);
        assert!(c.is_empty(), "a missing plate took a slot");
        // The scanner renders it, and the next look finds it.
        assert_eq!(c.get_or_insert(k, || Some(9)), Some(9));
        assert_eq!(c.len(), 1);
    }

    /// The bound is a bound, and what it drops is the one nothing has looked
    /// at for longest.
    #[test]
    fn the_least_recently_used_picture_is_the_one_that_goes() {
        let mut c: Cache<u32> = Cache::with_bound(3);
        for n in 0..3u32 {
            let k = Key::new(format!("/thumb/{n}.pgm"), 10, 1);
            assert_eq!(c.get_or_insert(k, || Some(n)), Some(n));
        }
        assert_eq!(c.len(), 3);
        // Look at the oldest, which moves it to the front.
        let zero = Key::new("/thumb/0.pgm", 10, 1);
        assert_eq!(c.get_or_insert(zero.clone(), || panic!("decoded again")), Some(0));
        // A fourth arrives: the bound holds and 1 is the one that goes,
        // because 0 has just been looked at and 2 is newer than 1.
        let fourth = Key::new("/thumb/3.pgm", 10, 1);
        assert_eq!(c.get_or_insert(fourth, || Some(3)), Some(3));
        assert_eq!(c.len(), 3);
        assert_eq!(c.stats().2, 1, "nothing was evicted");
        assert_eq!(c.get_or_insert(zero, || panic!("0 was evicted")), Some(0));
        let one = Key::new("/thumb/1.pgm", 10, 1);
        let mut decoded = false;
        assert_eq!(
            c.get_or_insert(one, || {
                decoded = true;
                Some(1)
            }),
            Some(1)
        );
        assert!(decoded, "1 should have been the entry the bound took");
    }

    #[test]
    fn a_bound_of_nothing_holds_nothing_and_says_so() {
        let mut c: Cache<u32> = Cache::with_bound(0);
        let k = Key::new("/thumb/0.pgm", 10, 1);
        let mut decodes = 0;
        for _ in 0..3 {
            c.get_or_insert(k.clone(), || {
                decodes += 1;
                Some(1)
            });
        }
        assert_eq!(decodes, 3);
        assert!(c.is_empty());
        assert_eq!(c.stats().1, 3);
    }

    /// The stamp is the second half of the invalidation, and the first stamp
    /// of all must not throw anything away.
    #[test]
    fn the_card_moving_empties_the_cache_and_the_first_look_does_not() {
        let mut c: Cache<u32> = Cache::new();
        let k = Key::new("/thumb/0.pgm", 10, 1);
        c.get_or_insert(k.clone(), || Some(1));

        let one = crate::share::Stamp { dirs: 3, newest: 100 };
        c.stamped(Some(one));
        assert_eq!(c.len(), 1, "the first stamp threw the row away");
        c.stamped(Some(one));
        assert_eq!(c.len(), 1, "an unmoved card threw the row away");

        // A book arrives, so a directory's time moves.
        c.stamped(Some(crate::share::Stamp { dirs: 3, newest: 101 }));
        assert!(c.is_empty(), "the card moved and the pictures stayed");
        assert_eq!(c.stats().3, 1);

        // And a card that has gone empties it and is remembered as nothing, so
        // the card coming back empties it again rather than trusting a stamp
        // from before it left.
        c.get_or_insert(k.clone(), || Some(1));
        c.stamped(None);
        assert!(c.is_empty());
        c.get_or_insert(k, || Some(1));
        c.stamped(Some(crate::share::Stamp { dirs: 3, newest: 101 }));
        assert_eq!(c.len(), 1, "the first stamp after a card came back is still the first");
    }

    /// `Key::of` is the one part of this that touches a filesystem, so it is
    /// walked on a real one.
    #[test]
    fn a_key_reads_the_file_and_a_missing_file_has_none() {
        let dir = std::env::temp_dir()
            .join(format!("libra2-imgcache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch");
        let path = dir.join("plate.pgm");
        std::fs::write(&path, b"P5\n1 1\n255\nx").expect("plate");

        let key = Key::of(&path).expect("the file is there");
        assert_eq!(key.path, path);
        assert_eq!(key.len, 12);
        assert!(key.mtime > 0, "no modification time was read");

        assert_eq!(Key::of(&dir.join("nothing.pgm")), None);

        // The same file read twice is the same key, which is what makes a hit
        // a hit.
        assert_eq!(Key::of(&path), Some(key));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
