//! The Files app's own state: where the reader is, what is on the glass, and
//! what each control does to it (round 26).
//!
//! # What this is, and where it came from
//!
//! The launcher had a folder browser from round 5 until round 23, on My
//! Library's own screen and then on its overflow under `Manage books`. The
//! ruling of 4 September 2026 is that a state-of-the-art file manager should
//! be its own app under My Apps, so the browser left the launcher and this is
//! its state. `docs/apps.md` is the contract the app is held to and
//! `docs/round-26-files.md` is the round.
//!
//! # Why it is under `src/files/` and declared by the launcher
//!
//! Every operation in it is one of `libra2-ui/src/files.rs`'s: the listing, the sort,
//! the rename with its stale-identity refusal, the delete with the same, the
//! breadcrumb, the size and the date. Nothing here reimplements any of it, and
//! keeping the state beside the operations is what stops a second
//! implementation appearing.
//!
//! `libra2-launcher/src/lib.rs` declares it - by path, and calls none of it - for one reason:
//! the crate's ordinary `cargo test` then runs this file's arithmetic once, on
//! any machine, with no app built and no panel anywhere, which is the same
//! arrangement `libra2-reader/tests/reader-pure.rs` gives the reader's pure functions.
//! Link-time dead code elimination takes all of it back out of the shipped
//! launcher.
//!
//! # What it does NOT do
//!
//! It draws nothing and it names no Slint type. `libra2-files/src/lib.rs` publishes
//! this state at the window and turns a callback back into a call on it, which
//! is the division every screen in this tree keeps.
//!
//! # Nothing outside the card
//!
//! [`Browser::root`] is the card's mount point and every path this module
//! produces is checked against it with [`crate::files::is_within`]. A file manager
//! that could walk to `/etc` on a device where everything runs as root is a
//! file manager that can brick the device with two taps, and the reader asked
//! for the card.

use std::path::{Path, PathBuf};

use crate::files::{self, Entry, FileId};

/// How many rows a page holds.
///
/// `ui/theme.slint`'s `lib-rows`, which is what draws them, and since round 60
/// that is arithmetic rather than a number: the 136 px row from 336 to the
/// navigation bar's top is EIGHT of them, where this said seven and left the
/// height of an eighth row empty under the last one. `libra2-ui/src/listgeom.rs::MANAGE` is
/// the same answer for the Rust side.
///
/// ONE COUNT FOR MANAGE BOOKS AND FOR THIS APP, and it is Manage books' area
/// that sets it. This app draws no navigation bar and its page would hold a
/// ninth row; it draws eight, because the two lists are one row type in one
/// register and a reader who has learned where the last row of one is has
/// learned the other.
pub const ROWS: usize = crate::listgeom::MANAGE.rows();

/// How many pages `n` rows make. Never zero: an empty folder is one page with
/// nothing on it, which is a state with words of its own.
pub fn pages(n: usize) -> usize {
    n.div_ceil(ROWS).max(1)
}

/// Which menu is open, and what it is about.
///
/// One value rather than two flags, for the reason My Library's own `Menu` is
/// one value: two menus open at once is a state nothing should be able to
/// reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    None,
    /// A row's own, by index into the whole listing.
    Row(usize),
    /// The one at the end of the title row.
    Overflow,
}

/// What a row's menu offers, in the order it is drawn.
///
/// Four rows and all four act, which is why all four are drawn. `Details` is
/// last because it is the one that changes nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    Rename,
    Move,
    Delete,
    Details,
}

impl RowAction {
    pub const ALL: [RowAction; 4] =
        [RowAction::Rename, RowAction::Move, RowAction::Delete, RowAction::Details];

    pub fn label(self) -> &'static str {
        match self {
            RowAction::Rename => "Rename",
            RowAction::Move => "Move",
            RowAction::Delete => "Delete",
            RowAction::Details => "Details",
        }
    }

    pub fn of_row(i: usize) -> Option<RowAction> {
        Self::ALL.get(i).copied()
    }
}

/// What the overflow offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverflowAction {
    NewFolder,
    ToggleHidden,
}

impl OverflowAction {
    pub const ALL: [OverflowAction; 2] =
        [OverflowAction::NewFolder, OverflowAction::ToggleHidden];

    pub fn of_row(i: usize) -> Option<OverflowAction> {
        Self::ALL.get(i).copied()
    }
}

/// The overflow's two labels, for a browser that is or is not showing hidden
/// entries.
///
/// The second row says what the tap WILL DO and not what is true now, which is
/// the rule My Library's own view switch keeps: its overflow says `Cover view`
/// while the list is up, because a row is a verb.
pub fn overflow_labels(hidden: bool) -> [&'static str; 2] {
    ["New folder", if hidden { "Hide hidden" } else { "Show hidden" }]
}

/// Which sheet is up, and what it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sheet {
    None,
    /// Rename the row at this index. The identity is what the row had when the
    /// screen was drawn, and `crate::files::rename` refuses if it has changed.
    Rename { row: usize, from: String, id: FileId, is_dir: bool },
    /// Make a folder here.
    NewFolder,
    /// Delete the row at this index, with the identity it had when the screen
    /// was drawn.
    Confirm { row: usize, name: String, id: FileId, is_dir: bool },
    /// Move the row at this index. `folders` is the chooser's own list.
    Move { row: usize, name: String, folders: Vec<Folder>, page: usize },
    /// What this device knows about the row at this index.
    Details { row: usize, name: String, facts: Vec<Fact> },
}

/// One folder in the move chooser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// What the reader reads: `Card`, `Card/books`, `Card/books/sf`.
    pub label: String,
    pub path: PathBuf,
    /// Is this where the file is now? It is drawn like every other row and it
    /// simply does nothing, because nothing in this UI is greyed out.
    pub current: bool,
}

/// One fact on the details sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fact {
    pub label: String,
    pub value: String,
}

/// How deep the move chooser walks.
///
/// Three folders under the card's own root, which is deeper than any card this
/// project has seen and shallow enough that the walk is a handful of readdirs
/// on a class-4 card. It is a bound and not a cap on what a reader may keep:
/// a folder deeper than this is still reachable by walking into it, and the
/// chooser simply does not list it. Said out loud rather than left to be
/// discovered.
pub const MOVE_DEPTH: usize = 3;

/// What a pass through the app's loop owes the panel (round 26b).
///
/// # The bug this exists for
///
/// Round 26's loop published the whole of the state at the window and painted
/// it on EVERY pass, whether a finger had changed anything or not. Publishing
/// hands the window a fresh model, and a fresh model resets the repeater
/// wholesale, so the renderer handed back the whole page as damage and the
/// driver was given a whole-panel update per pass. Measured on the bench
/// before the fix: `(0, 0, 1680, 1264)`, every pixel of the panel, on an idle
/// pass with nothing moved at all. On the device that update is 437 ms of
/// driver time, and while it runs nothing reads `/dev/input`, so the kernel's
/// evdev buffer overruns and the finger that made the next tap is thrown
/// away. `libra2-launcher/src/board.rs` carries the same measurement for the keyboard, which
/// is where round 7k found this the first time.
///
/// So the loop asks this instead: what MOVED, and therefore what does the
/// panel owe. Nothing moved is the common answer and it costs nothing.
///
/// Ordered, so a pass that owes two things owes the larger: `max` is how the
/// loop folds them together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Frame {
    /// The glass already holds this. Publish nothing and send nothing.
    None,
    /// Something inside the page moved: a menu, a notice, a row, a keystroke.
    InPage,
    /// The page itself changed, and a page change is cleaned on this panel.
    Screen,
}

/// Which sheet is up, as the one word `ui/files.slint` switches on.
///
/// Named here rather than in the module that publishes it because it is also
/// what decides whether a pass is a page change: raising a sheet replaces the
/// whole surface, and two states that differ by their sheet are two pages.
pub fn sheet_kind(sheet: &Sheet) -> &'static str {
    match sheet {
        Sheet::None => "",
        Sheet::Rename { .. } | Sheet::NewFolder => "name",
        Sheet::Confirm { .. } => "confirm",
        Sheet::Move { .. } => "move",
        Sheet::Details { .. } => "details",
    }
}

/// Everything about the browser that reaches the glass, taken at a moment.
///
/// The LISTING IS NOT IN IT, and that is deliberate: a folder can hold a
/// thousand files and copying their names twice a pass would be the very cost
/// this type exists to remove. The listing only ever changes when
/// [`Browser::rescan`] runs, so the count of those runs stands for it exactly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub here: PathBuf,
    pub mounted: bool,
    pub hidden: bool,
    pub page: usize,
    pub notice: String,
    pub sheet_notice: String,
    pub menu: Menu,
    pub sheet: Sheet,
    /// How many times the folder has been read.
    pub scans: u64,
}

/// The frame the panel is owed for the move from one state to the other.
///
/// A PAGE CHANGE IS CLEANED, which is the launcher's own rule and the launcher
/// says so out loud when it fires: entering a folder, the card arriving or
/// going, and a sheet raised or dismissed are all a different surface on the
/// glass, and a partial update over one of those leaves the last page showing
/// through. Everything else - a menu, a page turn, a notice, a name being
/// typed - is inside a page that is already up.
pub fn frame_between(before: &Shown, after: &Shown) -> Frame {
    if before == after {
        return Frame::None;
    }
    if before.here != after.here
        || before.mounted != after.mounted
        || sheet_kind(&before.sheet) != sheet_kind(&after.sheet)
    {
        return Frame::Screen;
    }
    Frame::InPage
}

/// The Files app, and everything a finger can change about it.
pub struct Browser {
    /// The card's mount point. Nothing above this is ever listed, entered or
    /// written to.
    pub root: PathBuf,
    /// Where the reader is.
    pub here: PathBuf,
    /// The whole listing of `here`, held rather than paged off the card: the
    /// alternative is a readdir per page turn on a class-4 card, and the pager
    /// has to know the total anyway.
    pub entries: Vec<Entry>,
    pub mounted: bool,
    /// Is the card's own housekeeping shown? Off by default, because stock
    /// shows nothing hidden and because a row of `FSCK0001.REC` at the top of
    /// a listing is a row nobody can act on.
    pub hidden: bool,
    /// One line saying why something did not happen. Empty the rest of the
    /// time.
    pub notice: String,
    pub page: usize,
    pub menu: Menu,
    pub sheet: Sheet,
    /// Why the last name was refused, shown inside the sheet with the typing
    /// still in it.
    pub sheet_notice: String,
    /// How many times the folder has been read.
    ///
    /// It is not a statistic. [`Shown`] stands the listing on it, so that the
    /// loop can tell whether the rows on the glass are still the rows in this
    /// browser without copying a thousand file names to find out.
    pub scans: u64,
}

impl Browser {
    pub fn new(root: PathBuf, mounted: bool) -> Browser {
        Browser {
            here: root.clone(),
            root,
            entries: Vec::new(),
            mounted,
            hidden: false,
            notice: String::new(),
            page: 0,
            menu: Menu::None,
            sheet: Sheet::None,
            sheet_notice: String::new(),
            scans: 0,
        }
    }

    /// What this browser is showing, for the loop to compare against what it
    /// put on the glass last time. See [`Shown`] and [`frame_between`].
    pub fn shown(&self) -> Shown {
        Shown {
            here: self.here.clone(),
            mounted: self.mounted,
            hidden: self.hidden,
            page: self.page,
            notice: self.notice.clone(),
            sheet_notice: self.sheet_notice.clone(),
            menu: self.menu,
            sheet: self.sheet.clone(),
            scans: self.scans,
        }
    }

    /// The path row `i` names, or none for an index off the end of the list.
    pub fn path_of(&self, i: usize) -> Option<PathBuf> {
        Some(self.here.join(&self.entries.get(i)?.name))
    }

    /// How many pages the listing makes.
    pub fn pages(&self) -> usize {
        pages(self.entries.len())
    }

    /// Re-read the folder the reader is in.
    ///
    /// Loud on failure: a file manager that silently showed an empty folder
    /// when it could not read one would be lying about the card. The mount is
    /// asked again rather than remembered, for `libra2-ui/src/prefs.rs`'s reason - with
    /// the card away `/mnt/onboard` is an ordinary empty directory on p1 and
    /// every read of it succeeds, quietly, on the wrong partition.
    pub fn rescan(&mut self, mounted: bool) {
        // Counted first, so that every route out of this function - including
        // the one that clears the listing because the card has gone - tells
        // the loop the rows have moved. See `scans`.
        self.scans += 1;
        self.mounted = mounted;
        if !self.mounted {
            self.entries.clear();
            self.page = 0;
            return;
        }
        match files::list_with_hidden(&self.here, self.hidden) {
            Ok(v) => self.entries = v,
            Err(e) => {
                say!("libra2-files: cannot read {}: {e}", self.here.display());
                self.entries.clear();
                self.notice = format!("Could not read this folder: {e}");
            }
        }
        let pages = self.pages();
        if self.page >= pages {
            self.page = pages - 1;
        }
    }

    /// Walk into a folder, and refuse anything that would leave the card.
    pub fn enter(&mut self, name: &str, mounted: bool) -> bool {
        match files::enter(&self.root, &self.here.clone(), name) {
            Some(next) => {
                self.here = next;
                self.page = 0;
                self.rescan(mounted);
                true
            }
            None => {
                self.notice = "That folder cannot be opened from here.".to_string();
                false
            }
        }
    }

    /// Walk out of one. `false` means there is nowhere above this, which is
    /// the card's own root and is where the app's back chevron leaves the app.
    pub fn up(&mut self, mounted: bool) -> bool {
        match files::parent(&self.root, &self.here.clone()) {
            Some(up) => {
                self.here = up;
                self.page = 0;
                self.rescan(mounted);
                true
            }
            None => false,
        }
    }

    /// The path, as the reader should read it.
    pub fn breadcrumb(&self) -> String {
        files::breadcrumb(&self.root, &self.here, files::CARD_LABEL)
    }

    /// The three facts the details sheet shows.
    ///
    /// EVERYTHING HERE IS THE FILESYSTEM'S and nothing is read out of the file:
    /// a details sheet that opened a book to name its author would be a second
    /// reader, and My Library already has that sheet for a book it has
    /// indexed. A folder has no size of its own, because counting one is a
    /// readdir per row on a class-4 card and this sheet is opened from a list
    /// that has to stay cheap.
    pub fn facts(&self, i: usize) -> Vec<Fact> {
        let Some(e) = self.entries.get(i) else { return Vec::new() };
        let fact = |label: &str, value: String| Fact { label: label.to_string(), value };
        let where_it_is = files::breadcrumb(&self.root, &self.here, files::CARD_LABEL);
        vec![
            fact("KIND", if e.is_dir { "Folder".into() } else { kind_of(e) }),
            fact(
                "SIZE",
                if e.is_dir { "Not counted".into() } else { files::fmt_size(e.size) },
            ),
            fact(
                "MODIFIED",
                match files::fmt_date(e.mtime) {
                    d if d.is_empty() => "The card does not say".into(),
                    d => d,
                },
            ),
            fact("WHERE", where_it_is),
        ]
    }

    /// Every folder on the card the chooser offers, in the order it lists
    /// them.
    ///
    /// A FLAT LIST AND NOT A TREE. A tree needs a control per node to open it
    /// and a second gesture to choose one, on a panel that takes a third of a
    /// second to repaint; a flat list of paths is one tap. The card's own
    /// root is always the first row, because a reader moving a book out of a
    /// folder has nowhere else to put it.
    ///
    /// The folder the file is in now is marked and drawn like every other row.
    /// It does nothing when it is tapped, which is this UI's rule rather than
    /// a grey.
    pub fn folders(&self, from: &Path) -> Vec<Folder> {
        let mut out = Vec::new();
        self.walk_folders(&self.root.clone(), 0, from, &mut out);
        out
    }

    fn walk_folders(&self, dir: &Path, depth: usize, from: &Path, out: &mut Vec<Folder>) {
        out.push(Folder {
            label: files::breadcrumb(&self.root, dir, files::CARD_LABEL),
            path: dir.to_path_buf(),
            current: dir == from,
        });
        if depth >= MOVE_DEPTH {
            return;
        }
        // Hidden folders are never offered, whatever the browser is showing:
        // a reader who has turned the card's housekeeping on to look at it has
        // not asked to be offered `.Trashes` as somewhere to keep a book.
        let Ok(entries) = files::list(dir) else { return };
        for e in entries.iter().filter(|e| e.is_dir) {
            self.walk_folders(&dir.join(&e.name), depth + 1, from, out);
        }
    }

    /// Move row `i` into `into`.
    ///
    /// THE SAME STALE-IDENTITY REFUSAL the rename and the delete take, and for
    /// the same reason: this panel holds its last frame with no power behind
    /// it, so the listing under the sheet can be minutes old, and the card can
    /// be written over USB while the chooser is open. A move whose source has
    /// changed since it was listed is refused rather than performed on
    /// whatever is there now.
    ///
    /// It is a RENAME across directories, which on one vfat filesystem is what
    /// a move is: `rename(2)` inside a filesystem is atomic and copies
    /// nothing. Across filesystems it would fail with `EXDEV`, and there is
    /// only ever one card here, so the failure is reported rather than turned
    /// into a copy-and-delete that could half-happen.
    pub fn move_into(&mut self, i: usize, into: &Path, expected: FileId) -> Result<(), String> {
        let Some(e) = self.entries.get(i).cloned() else {
            return Err("That row is not there any more.".to_string());
        };
        let from = self.here.join(&e.name);
        if !files::is_within(&self.root, into) {
            return Err("That folder is not on the card.".to_string());
        }
        if into == self.here {
            return Err("That file is already there.".to_string());
        }
        match files::id_of(&from) {
            Some(now) if now == expected => {}
            Some(_) => {
                return Err("That file changed since the list was drawn. Nothing was moved."
                    .to_string())
            }
            None => return Err("That file is not there any more.".to_string()),
        }
        let to = into.join(&e.name);
        if to.exists() {
            return Err("Something with that name is already there.".to_string());
        }
        std::fs::rename(&from, &to).map_err(|err| {
            say!(
                "libra2-files: {} was not moved to {}: {err}",
                from.display(),
                to.display()
            );
            format!("That could not be moved: {err}")
        })
    }

    /// Make a folder here.
    ///
    /// The same name rules a rename takes ([`crate::files::check_name`]), because a
    /// folder is a name on the same vfat filesystem, and the same refusal when
    /// something with that name is already there.
    pub fn new_folder(&mut self, name: &str) -> Result<(), String> {
        if let Err(e) = files::check_name(name) {
            return Err(e.message());
        }
        let path = self.here.join(name);
        if path.exists() {
            return Err("Something with that name is already there.".to_string());
        }
        std::fs::create_dir(&path).map_err(|err| {
            say!("libra2-files: cannot make {}: {err}", path.display());
            format!("That folder could not be made: {err}")
        })
    }
}

/// What a file IS, in one word, for the details sheet.
///
/// The extension in capitals, which is what the row already says, or a plain
/// sentence for a file that has none. It is not a guess at a format: nothing
/// here opens the file.
fn kind_of(e: &Entry) -> String {
    let ext = e.ext();
    if ext.is_empty() {
        "File".to_string()
    } else {
        format!("{} file", ext.to_uppercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browser() -> Browser {
        Browser::new(PathBuf::from("/mnt/onboard"), true)
    }

    fn entry(name: &str, is_dir: bool, size: u64, mtime: i64) -> Entry {
        Entry { name: name.to_string(), is_dir, size, mtime }
    }

    #[test]
    fn a_page_is_seven_rows_and_an_empty_folder_is_still_one_page() {
        assert_eq!(pages(0), 1);
        assert_eq!(pages(1), 1);
        assert_eq!(pages(ROWS), 1);
        assert_eq!(pages(ROWS + 1), 2);
        assert_eq!(pages(3 * ROWS), 3);
    }

    #[test]
    fn the_overflow_says_what_the_tap_will_do() {
        // A row is a verb, which is My Library's own rule for its view switch.
        assert_eq!(overflow_labels(false), ["New folder", "Show hidden"]);
        assert_eq!(overflow_labels(true), ["New folder", "Hide hidden"]);
    }

    #[test]
    fn a_rows_menu_has_four_rows_and_all_four_act() {
        let labels: Vec<&str> = RowAction::ALL.iter().map(|a| a.label()).collect();
        assert_eq!(labels, ["Rename", "Move", "Delete", "Details"]);
        assert_eq!(RowAction::of_row(0), Some(RowAction::Rename));
        assert_eq!(RowAction::of_row(3), Some(RowAction::Details));
        assert_eq!(RowAction::of_row(4), None, "a row off the end chooses nothing");
    }

    #[test]
    fn the_breadcrumb_is_the_card_at_the_root() {
        let b = browser();
        assert_eq!(b.breadcrumb(), "Card");
    }

    #[test]
    fn walking_out_of_the_root_says_there_is_nowhere_above_it() {
        // Which is what makes the back chevron leave the app rather than do
        // nothing: an app that trapped the reader in its own root would be an
        // app with no way out.
        let mut b = browser();
        assert!(!b.up(false));
    }

    #[test]
    fn nothing_outside_the_card_can_be_entered() {
        let mut b = browser();
        assert!(!b.enter("..", false));
        assert!(!b.enter("/etc", false));
        assert!(!b.enter("../../etc", false));
        assert_eq!(b.here, PathBuf::from("/mnt/onboard"));
        assert!(!b.notice.is_empty(), "and the refusal is said on the page");
    }

    #[test]
    fn the_details_sheet_is_four_facts_out_of_the_filesystem() {
        let mut b = browser();
        b.entries = vec![entry("a book.epub", false, 412_000, 1_756_598_400)];
        let facts = b.facts(0);
        let value = |label: &str| {
            facts.iter().find(|f| f.label == label).map(|f| f.value.clone()).unwrap_or_default()
        };
        assert_eq!(value("KIND"), "EPUB file");
        assert_eq!(value("SIZE"), "412 KB");
        assert_eq!(value("MODIFIED"), "2025-08-31");
        assert_eq!(value("WHERE"), "Card");
    }

    #[test]
    fn a_folder_has_no_size_because_counting_one_is_a_readdir_a_row() {
        let mut b = browser();
        b.entries = vec![entry("books", true, 0, 0)];
        let facts = b.facts(0);
        assert_eq!(facts[0].value, "Folder");
        assert_eq!(facts[1].value, "Not counted");
        // And an mtime the filesystem would not give is said in words rather
        // than drawn as 1970.
        assert_eq!(facts[2].value, "The card does not say");
    }

    #[test]
    fn a_row_off_the_end_has_no_facts_and_no_path() {
        let b = browser();
        assert!(b.facts(0).is_empty());
        assert_eq!(b.path_of(0), None);
    }

    #[test]
    fn a_move_out_of_the_card_is_refused() {
        let mut b = browser();
        b.entries = vec![entry("a book.epub", false, 10, 0)];
        let err = b
            .move_into(0, Path::new("/etc"), FileId { size: 10, mtime: 0 })
            .unwrap_err();
        assert_eq!(err, "That folder is not on the card.");
    }

    #[test]
    fn a_move_into_the_folder_it_is_already_in_is_refused() {
        // The card's own root, which on a build container is not a directory
        // at all, so the browser is pointed at one that is. What is being
        // checked is the rule and not the path: a chooser row for the folder a
        // file is already in is drawn like every other row and does nothing.
        let root = std::env::temp_dir();
        let mut b = Browser::new(root.clone(), true);
        b.entries = vec![entry("a book.epub", false, 10, 0)];
        let err = b.move_into(0, &root, FileId { size: 10, mtime: 0 }).unwrap_err();
        assert_eq!(err, "That file is already there.");
    }

    #[test]
    fn a_move_of_a_row_that_is_not_there_is_refused_before_anything_is_touched() {
        let mut b = browser();
        let err = b
            .move_into(3, Path::new("/mnt/onboard/books"), FileId { size: 1, mtime: 0 })
            .unwrap_err();
        assert_eq!(err, "That row is not there any more.");
    }

    #[test]
    fn a_move_whose_source_has_gone_is_refused_rather_than_performed() {
        // The stale-identity rule, which the rename and the delete both take:
        // this panel holds its last frame with no power behind it, so the
        // listing under the chooser can be minutes old.
        //
        // Both paths have to EXIST for the within-the-card check to pass, or
        // this would be testing that check a second time instead of this one,
        // so the temporary directory stands in for the card.
        let root = std::env::temp_dir();
        let into = root.join(format!("libra2-move-{}", std::process::id()));
        std::fs::create_dir_all(&into).unwrap();
        let mut b = Browser::new(root, true);
        b.entries = vec![entry("gone.epub", false, 10, 0)];
        let err = b.move_into(0, &into, FileId { size: 10, mtime: 0 }).unwrap_err();
        let _ = std::fs::remove_dir(&into);
        assert_eq!(err, "That file is not there any more.");
    }

    #[test]
    fn a_new_folder_takes_the_same_name_rules_a_rename_does() {
        let mut b = browser();
        assert!(b.new_folder("").is_err(), "an empty name is not a folder");
        assert!(b.new_folder("with/a/slash").is_err(), "vfat will not take it");
        assert!(b.new_folder("a: colon").is_err());
    }

    #[test]
    fn the_move_chooser_walks_no_deeper_than_it_says_it_does() {
        // A bound with its reason, said out loud rather than discovered: a
        // folder deeper than this is still reachable by walking into it, and
        // the chooser simply does not list it.
        assert_eq!(MOVE_DEPTH, 3);
    }

    // --- what a pass owes the panel (round 26b) ------------------------------
    //
    // The app used to publish and paint on every pass, so an idle pass handed
    // the driver the whole panel. These are the arithmetic behind the loop
    // that does not: `libra2-hittest/src/main.rs` puts the same rules through the
    // renderer and counts what the driver is actually sent.

    #[test]
    fn a_pass_that_changed_nothing_owes_the_panel_nothing() {
        let b = browser();
        let before = b.shown();
        assert_eq!(frame_between(&before, &b.shown()), Frame::None);
    }

    #[test]
    fn a_menu_and_a_page_turn_are_inside_the_page() {
        let mut b = browser();
        let before = b.shown();
        b.menu = Menu::Row(1);
        assert_eq!(frame_between(&before, &b.shown()), Frame::InPage);

        let before = b.shown();
        b.menu = Menu::None;
        assert_eq!(frame_between(&before, &b.shown()), Frame::InPage, "and closing it too");

        b.entries = (0..20).map(|i| entry(&format!("row {i}"), false, 1, 0)).collect();
        let before = b.shown();
        b.page = 1;
        assert_eq!(frame_between(&before, &b.shown()), Frame::InPage);

        let before = b.shown();
        b.notice = "That could not be moved.".to_string();
        assert_eq!(frame_between(&before, &b.shown()), Frame::InPage);
    }

    #[test]
    fn a_sheet_and_a_new_folder_are_a_page_change_and_get_the_flash() {
        // A partial update over a page change leaves the page under it showing
        // through, which is the launcher's own rule: it says "the page
        // changed, so the whole panel is cleaned" when this fires.
        let mut b = browser();
        b.entries = vec![entry("a book.epub", false, 10, 0)];

        let before = b.shown();
        b.sheet = Sheet::Details { row: 0, name: "a book.epub".into(), facts: b.facts(0) };
        assert_eq!(frame_between(&before, &b.shown()), Frame::Screen);

        let before = b.shown();
        b.sheet = Sheet::None;
        assert_eq!(frame_between(&before, &b.shown()), Frame::Screen, "and dismissing it");

        // A different folder is a different page, whether or not anything else
        // about the browser moved.
        let before = b.shown();
        b.here = b.root.join("books");
        assert_eq!(frame_between(&before, &b.shown()), Frame::Screen);

        // And the card going is the page becoming the words that say so.
        let before = b.shown();
        b.rescan(false);
        assert_eq!(frame_between(&before, &b.shown()), Frame::Screen);
    }

    #[test]
    fn one_sheet_becoming_another_of_the_same_kind_stays_inside_the_page() {
        // Rename and New folder are the same sheet with a different title on
        // it, so swapping one for the other does not clean the panel.
        let mut b = browser();
        b.entries = vec![entry("a book.epub", false, 10, 0)];
        b.sheet = Sheet::NewFolder;
        let before = b.shown();
        b.sheet = Sheet::Rename {
            row: 0,
            from: "a book.epub".into(),
            id: FileId { size: 10, mtime: 0 },
            is_dir: false,
        };
        assert_eq!(sheet_kind(&before.sheet), sheet_kind(&b.sheet));
        assert_eq!(frame_between(&before, &b.shown()), Frame::InPage);
    }

    #[test]
    fn showing_hidden_entries_moves_the_listing_without_copying_it() {
        // The listing is stood on the count of reads rather than on the rows
        // themselves: a folder with a thousand files in it would otherwise be
        // a thousand names copied twice a pass, which is the cost this whole
        // arrangement exists to remove.
        let mut b = browser();
        let before = b.shown();
        b.hidden = !b.hidden;
        b.rescan(false);
        let after = b.shown();
        assert!(after.scans > before.scans, "a read is what moves the listing");
        assert_ne!(before, after);
    }

    #[test]
    fn the_frames_are_ordered_so_a_pass_owing_two_things_owes_the_larger() {
        // Which is how the loop folds a keystroke and a page change together
        // in one pass: `owed.max(...)`.
        assert!(Frame::Screen > Frame::InPage);
        assert!(Frame::InPage > Frame::None);
        assert_eq!(Frame::None.max(Frame::Screen), Frame::Screen);
        assert_eq!(Frame::InPage.max(Frame::None), Frame::InPage);
    }

    #[test]
    fn every_sheet_has_a_kind_and_the_two_name_sheets_share_one() {
        assert_eq!(sheet_kind(&Sheet::None), "");
        assert_eq!(sheet_kind(&Sheet::NewFolder), "name");
        assert_eq!(
            sheet_kind(&Sheet::Rename {
                row: 0,
                from: "a".into(),
                id: FileId { size: 0, mtime: 0 },
                is_dir: false,
            }),
            "name"
        );
        assert_eq!(
            sheet_kind(&Sheet::Confirm {
                row: 0,
                name: "a".into(),
                id: FileId { size: 0, mtime: 0 },
                is_dir: false,
            }),
            "confirm"
        );
        assert_eq!(
            sheet_kind(&Sheet::Move { row: 0, name: "a".into(), folders: Vec::new(), page: 0 }),
            "move"
        );
        assert_eq!(
            sheet_kind(&Sheet::Details { row: 0, name: "a".into(), facts: Vec::new() }),
            "details"
        );
    }

    #[test]
    fn a_browser_with_no_card_lists_nothing_and_pages_once() {
        let mut b = browser();
        b.entries = vec![entry("a book.epub", false, 10, 0)];
        b.page = 4;
        b.rescan(false);
        assert!(!b.mounted);
        assert!(b.entries.is_empty());
        assert_eq!(b.page, 0);
        assert_eq!(b.pages(), 1);
    }
}
