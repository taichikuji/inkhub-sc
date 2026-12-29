//! My Library: the four tabs, the two views, and everything that decides what
//! is on a row.
//!
//! Round 23. Until this round My Library was a file browser: a folder, its
//! files, a pencil and a bin. Stock's My Books is not a file browser at all
//! and has never been one, and the ruling of 4 September was that ours should
//! match it: "We did not do My Library - it's not on par with My Books from
//! Stock (do not change My Library to read My Books)". So the name stays and
//! everything else is stock's - four tabs, a filter, a sort, a list view and a
//! cover view - and the folder browser moves to `Manage books` on the
//! overflow, where stock keeps the one screen of its own that is about files.
//!
//! # What this module is, and what `libra2-launcher/src/index.rs` is
//!
//! The index knows what is on the card. This knows what a reader is looking
//! at: which tab, which filter, which sort, which page, and therefore which
//! rows. Everything in here is arithmetic over a list of books, which is what
//! lets `cargo test` walk every filter and every sort with no card, no panel
//! and no reader.
//!
//! # Where a book's state comes from, and where it deliberately does not
//!
//! `Unread`, `21% Read` and `Finished` come out of the records our own reader
//! writes, exactly as Home's row does (`libra2-launcher/src/recents.rs`). A book read only in
//! KOReader is Unread here, and that is the ruling rather than a limitation:
//! "every book tapped in My Library uses the default system Reader"
//! (4 September 2026), and KOReader's own history is Lua under `KO_HOME` that
//! this launcher has never parsed.
//!
//! # Why Date added is the file's modification time
//!
//! The card is vfat. It records no creation time of any kind, and there is no
//! database here that could have written one down when a book first appeared.
//! The nearest true thing is when the file last changed, which for a book
//! copied across and never touched again is when it arrived. It is said out
//! loud here and in `docs/round-23-library.md` rather than quietly presented
//! as something it is not.

use std::path::{Path, PathBuf};

use crate::index::{Index, Thumb};

/// The four tabs, in stock's own order (`screen_002`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    Books,
    Authors,
    Series,
    Collections,
}

impl Tab {
    pub const ALL: [Tab; 4] = [Tab::Books, Tab::Authors, Tab::Series, Tab::Collections];

    pub fn label(&self) -> &'static str {
        match self {
            Tab::Books => "Books",
            Tab::Authors => "Authors",
            Tab::Series => "Series",
            Tab::Collections => "Collections",
        }
    }

    /// The word the preferences file keeps, and reads back.
    pub fn as_str(&self) -> &'static str {
        match self {
            Tab::Books => "books",
            Tab::Authors => "authors",
            Tab::Series => "series",
            Tab::Collections => "collections",
        }
    }
}

/// The list or the grid. Stock offers both from the overflow and remembers
/// which you chose, and so does this: `library-view` in `home.conf`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    List,
    Cover,
}

impl View {
    pub fn as_str(&self) -> &'static str {
        match self {
            View::List => "list",
            View::Cover => "cover",
        }
    }

    /// What the overflow's first row offers, which is always the OTHER one.
    pub fn other_label(&self) -> &'static str {
        match self {
            View::List => "Cover view",
            View::Cover => "List view",
        }
    }

    pub fn other(&self) -> View {
        match self {
            View::List => View::Cover,
            View::Cover => View::List,
        }
    }

    pub fn parse(v: &str) -> View {
        match v.trim() {
            "cover" => View::Cover,
            "list" => View::List,
            other => {
                say!(
                    "libra2-launcher2: home.conf: library-view={other:?} is neither list nor \
                     cover - the list is used"
                );
                View::List
            }
        }
    }
}

/// How far into a book somebody is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Unread,
    Reading(u32),
    Finished,
}

impl State {
    /// The words stock puts at the right of a row: `Unread`, `21% Read`,
    /// `Finished` (`screen_002`). Capital R, because that is what the
    /// framebuffer shows, and the same string `libra2-launcher/src/recents.rs` composes for
    /// Home so the two screens cannot disagree about one book.
    pub fn line(&self) -> String {
        match self {
            State::Unread => "Unread".to_string(),
            State::Reading(p) => format!("{}% Read", (*p).min(100)),
            State::Finished => "Finished".to_string(),
        }
    }
}

/// The filter, in stock's own order and with stock's own words, minus the
/// three that mean nothing here.
///
/// Stock offers All, eBooks, Unread, Reading, Imported and Downloaded
/// (`fb-113542`). On that unit every one of the 29 books was an eBook, an
/// import AND a download, because there is no store on this device and nothing
/// else to be. Three filters that always answer "all of them" are three rows
/// that do nothing, so they are out, and `Finished` is in because this device
/// knows which books are finished and stock's own row list has nowhere else to
/// say so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Unread,
    Reading,
    Finished,
}

impl Filter {
    pub const ALL: [Filter; 4] = [Filter::All, Filter::Unread, Filter::Reading, Filter::Finished];

    pub fn label(&self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Unread => "Unread",
            Filter::Reading => "Reading",
            Filter::Finished => "Finished",
        }
    }

    pub fn holds(&self, b: &Book) -> bool {
        match (self, b.state) {
            (Filter::All, _) => true,
            (Filter::Unread, State::Unread) => true,
            (Filter::Reading, State::Reading(_)) => true,
            (Filter::Finished, State::Finished) => true,
            _ => false,
        }
    }
}

/// The sort, stock's seven, in stock's order (`fb-113721`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Recent,
    DateAdded,
    Title,
    Author,
    Series,
    FileSize,
    FileType,
}

impl Sort {
    pub const ALL: [Sort; 7] = [
        Sort::Recent,
        Sort::DateAdded,
        Sort::Title,
        Sort::Author,
        Sort::Series,
        Sort::FileSize,
        Sort::FileType,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Sort::Recent => "Recent",
            Sort::DateAdded => "Date added",
            Sort::Title => "Title",
            Sort::Author => "Author",
            Sort::Series => "Series",
            Sort::FileSize => "File size",
            Sort::FileType => "File type",
        }
    }
}

/// The Authors tab's own sort, stock's four (`fb-114110`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameSort {
    LastName,
    FirstName,
    Recent,
    Books,
}

impl NameSort {
    pub const ALL: [NameSort; 4] =
        [NameSort::LastName, NameSort::FirstName, NameSort::Recent, NameSort::Books];

    pub fn label(&self) -> &'static str {
        match self {
            NameSort::LastName => "Last name",
            NameSort::FirstName => "First name",
            NameSort::Recent => "Recent",
            NameSort::Books => "Number of books",
        }
    }
}

/// One book, as a row or a tile needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    pub path: PathBuf,
    pub title: String,
    pub author: String,
    pub series: String,
    pub series_index: Option<u32>,
    pub size: u64,
    /// When the file last changed, which is this filesystem's nearest thing to
    /// when the book arrived. See the head of this file.
    pub mtime: i64,
    /// `EPUB`, `MOBI`, and so on.
    pub format: String,
    pub state: State,
    /// Is there a plate for this book in the index's own thumbnail directory?
    ///
    /// ROUND 66: a `bool` and no longer a plate NUMBER. The plate is named
    /// after the book (`index::plate_path`), so the row does not need to be
    /// told which file is its - it needs to be told whether there is one.
    pub thumb: bool,
    /// When the reader was last in it, or 0 for a book nobody has opened.
    pub read_at: i64,
}

impl Book {
    /// The right-hand line under the state: `EPUB · 5.1 MB`.
    ///
    /// The separator is passed in for `libra2-ui/src/files.rs`'s reason: the glyph this
    /// panel can draw is declared in `ui/app.slint` and no module may carry a
    /// second opinion about it.
    pub fn meta_line(&self, dot: char) -> String {
        if self.format.is_empty() {
            return crate::files::fmt_size(self.size);
        }
        format!("{} {dot} {}", self.format, crate::files::fmt_size(self.size))
    }

    /// The surname, for the two sorts that want one.
    ///
    /// The last whitespace-separated word, which is right for `Alice Fenwick`
    /// and for `bell hooks`, and wrong for `Ursula K. Le Guin`. There is no
    /// rule that is right for every name in every language, and stock is wrong
    /// on the same ones: `fb-114110`'s own list has `Robert Jackson Bennett`
    /// filed under B.
    pub fn surname(&self) -> String {
        self.author.split_whitespace().last().unwrap_or("").to_lowercase()
    }
}

/// Every book the index knows about, with the reader's own records folded in.
///
/// `read` is `recents::list`'s answer, which is one entry per book the system
/// reader has ever opened, carrying how far in it is and whether it is
/// finished. A book that is not in that list has never been opened here and is
/// Unread, which is what stock says about a book you have not started.
pub fn build(ix: &Index, read: &[crate::recents::Recent]) -> Vec<Book> {
    ix.records()
        .iter()
        .map(|r| {
            let seen = read.iter().find(|s| s.path == r.path);
            let state = match seen {
                Some(s) if s.finished => State::Finished,
                Some(s) if !s.new || s.percent > 0 => State::Reading(s.percent),
                _ => State::Unread,
            };
            Book {
                path: r.path.clone(),
                title: r.shown_title(),
                author: r.author.clone(),
                series: r.series.clone(),
                series_index: r.series_index,
                size: r.size,
                mtime: r.mtime,
                format: r.format.clone(),
                state,
                thumb: r.thumb == Thumb::Plate,
                read_at: seen.map(|s| s.at).unwrap_or(0),
            }
        })
        .collect()
}

/// How many books each filter would show, which is the number stock puts
/// beside every row of the filter menu.
pub fn counts(books: &[Book]) -> [usize; Filter::ALL.len()] {
    let mut out = [0usize; Filter::ALL.len()];
    for (i, f) in Filter::ALL.iter().enumerate() {
        out[i] = books.iter().filter(|b| f.holds(b)).count();
    }
    out
}

/// Filter and order, which is what a page of rows is made of.
pub fn arrange(books: &[Book], filter: Filter, sort: Sort) -> Vec<Book> {
    let mut out: Vec<Book> = books.iter().filter(|b| filter.holds(b)).cloned().collect();
    out.sort_by(|a, b| {
        match sort {
            // Newest first, which is what Recent means everywhere else it is
            // offered. A book nobody has opened has no moment at all, so it
            // sorts under every book that has one rather than at some
            // arbitrary epoch.
            Sort::Recent => b.read_at.cmp(&a.read_at),
            Sort::DateAdded => b.mtime.cmp(&a.mtime),
            Sort::Title => std::cmp::Ordering::Equal,
            Sort::Author => a.surname().cmp(&b.surname()),
            // A book with no series sorts under every book that has one: a
            // series sort is a request to see the series together, and putting
            // the loose books at the top would bury them.
            Sort::Series => a
                .series
                .is_empty()
                .cmp(&b.series.is_empty())
                .then_with(|| a.series.to_lowercase().cmp(&b.series.to_lowercase()))
                .then_with(|| a.series_index.cmp(&b.series_index)),
            // Largest first, for Recent's reason: the row a size sort is
            // looking for is the big one.
            Sort::FileSize => b.size.cmp(&a.size),
            Sort::FileType => a.format.cmp(&b.format),
        }
        // The title breaks every tie, so two rows that are equal anywhere
        // above still come out in an order a reader can predict.
        .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        .then_with(|| a.path.cmp(&b.path))
    });
    out
}

/// One row of the Authors or Series tab: a name and how many books are under
/// it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub count: usize,
    /// The most recent moment any book under this name was read, for the
    /// Recent sort.
    pub read_at: i64,
}

/// The books grouped by author.
///
/// A book whose file says nothing about its author is not here, and it is not
/// hidden either: it is on the Books tab like every other book. There is
/// simply no name to file it under, and a group called `Unknown` would be a
/// shelf this device invented.
pub fn authors(books: &[Book], sort: NameSort) -> Vec<Group> {
    let mut groups = group_by(books, |b| b.author.trim().to_string());
    groups.sort_by(|a, b| {
        match sort {
            NameSort::LastName => surname_key(&a.name).cmp(&surname_key(&b.name)),
            NameSort::FirstName => std::cmp::Ordering::Equal,
            NameSort::Recent => b.read_at.cmp(&a.read_at),
            NameSort::Books => b.count.cmp(&a.count),
        }
        .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        .then_with(|| a.name.cmp(&b.name))
    });
    groups
}

/// The books grouped by series, by name.
///
/// There is no sort menu on this tab, because stock's Series tab has none:
/// `screen_002`'s row of tabs is the whole of what that tab offers, and a
/// menu with one row in it would be a control that does nothing.
pub fn series(books: &[Book]) -> Vec<Group> {
    let mut groups = group_by(books, |b| b.series.trim().to_string());
    groups.sort_by(|a, b| {
        a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.name.cmp(&b.name))
    });
    groups
}

fn group_by(books: &[Book], key: impl Fn(&Book) -> String) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    for b in books {
        let name = key(b);
        if name.is_empty() {
            continue;
        }
        match out.iter_mut().find(|g| g.name == name) {
            Some(g) => {
                g.count += 1;
                g.read_at = g.read_at.max(b.read_at);
            }
            None => out.push(Group { name, count: 1, read_at: b.read_at }),
        }
    }
    out
}

fn surname_key(name: &str) -> String {
    name.split_whitespace().last().unwrap_or("").to_lowercase()
}

/// The books under one author, most recently read first and then by title.
pub fn by_author(books: &[Book], author: &str) -> Vec<Book> {
    let mut out: Vec<Book> = books.iter().filter(|b| b.author.trim() == author).cloned().collect();
    out.sort_by(|a, b| {
        b.read_at
            .cmp(&a.read_at)
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    out
}

/// The books in one series, in the series' own order.
///
/// The number the book carries first, which is the only order a series has
/// that is not somebody's guess, and the title for the ones with no number.
pub fn in_series(books: &[Book], series: &str) -> Vec<Book> {
    let mut out: Vec<Book> = books.iter().filter(|b| b.series.trim() == series).cloned().collect();
    out.sort_by(|a, b| {
        a.series_index
            .is_none()
            .cmp(&b.series_index.is_none())
            .then_with(|| a.series_index.cmp(&b.series_index))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    out
}

/// The books on one shelf, in the order they were added to it.
pub fn in_collection(books: &[Book], paths: &[PathBuf]) -> Vec<Book> {
    paths
        .iter()
        .filter_map(|p| books.iter().find(|b| b.path == *p))
        .cloned()
        .collect()
}

/// How many rows a view fits on one page.
/// What opening My Library has to do, given what the shelf is already holding
/// (round 38 item 4).
///
/// # What was happening
///
/// Every arrival at My Library walked the card: `files::walk_books`, which is
/// a `stat` of every book on a class 4 microSD, and then a re-read of the
/// reader's records for every book that has one, and then a rebuild of the
/// list. A reader who tapped My Books, looked at it, went Home and tapped it
/// again paid for all of it twice, and nothing on the card had moved.
///
/// The index itself was already in memory - `scan::Scanner` has held it since
/// round 23 and reads `index.tab` once, at start - so what the walk was for
/// was finding books the index does not know about yet. That question has an
/// answer that costs a handful of `readdir` calls: `share::stamp`, which round
/// 28 has been asking the card every three seconds since the Wi-Fi share
/// existed.
///
/// # The three answers, and why the middle one exists
///
/// - **Walk** when the card has moved, or when it is not there, or when this
///   shelf has never walked one. A book that arrived over the share, over USB
///   or from a browser is in that answer, and so is a card that went to a
///   computer and came back.
/// - **Reread** when the card has NOT moved but the reader's own records may
///   have: the percentage beside a title and whether a book is Finished are
///   the reader's, they live in the machinery directory that the stamp skips
///   by construction, and the way back from a book is exactly the moment they
///   have changed. It is the records and the rebuild, and no walk.
/// - **Nothing** when neither. The list on the glass is the list, and drawing
///   it again is what publishing already does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Open {
    /// The card has not moved and the records are in hand: draw what is here.
    Nothing,
    /// Read the reader's records again and rebuild the list from the index
    /// that is already in memory. No walk of the card.
    Reread,
    /// Walk the card, then everything Reread does.
    Walk,
}

/// What opening My Library costs.
///
/// `mounted` is whether this shelf believes there is a card, `moved` is
/// `share::moved` over the stamp it last walked at, and `records` is whether
/// the reader's own records have been read since anything could have changed
/// them. All three are the caller's to establish, so this is arithmetic and
/// runs on the bench.
pub fn on_open(mounted: bool, moved: bool, records: bool) -> Open {
    if !mounted || moved {
        Open::Walk
    } else if !records {
        Open::Reread
    } else {
        Open::Nothing
    }
}

/// How many book rows a page holds.
///
/// FIVE, and round 60 stopped declaring it: it is what the list's area holds
/// at stock's own 242.5 px pitch, which `libra2-ui/src/listgeom.rs` works out from the
/// list's top and the navigation bar. Stock's My Books is five rows, so the
/// rule gives back the number this was.
pub const LIST_ROWS: usize = crate::listgeom::BOOKS.rows();
/// Four across and two down.
pub const GRID_COLS: usize = 4;
pub const GRID_ROWS: usize = 2;
pub const GRID_TILES: usize = GRID_COLS * GRID_ROWS;
/// The Authors, Series and Collections tabs, whose rows are a name and a
/// count and are therefore half the height of a book's. Ten, and the same rule
/// gives it.
pub const NAME_ROWS: usize = crate::listgeom::NAMES.rows();
/// The Add books sheet's own page, measured off `fb-114307`: six books, each a
/// title over an author with a tick or a plus at the end.
pub const ADD_ROWS: usize = 6;

/// How many pages a list of this length needs. Never fewer than one: an empty
/// library is on page one of one, not page one of zero.
pub fn pages(items: usize, per_page: usize) -> usize {
    if per_page == 0 {
        return 1;
    }
    ((items + per_page - 1) / per_page).max(1)
}

/// The slice of a list that is on this page, clamped so that a page number
/// left over from a longer list cannot show an empty screen.
pub fn page_of<T>(items: &[T], page: usize, per_page: usize) -> &[T] {
    if per_page == 0 || items.is_empty() {
        return &[];
    }
    let last = pages(items.len(), per_page) - 1;
    let page = page.min(last);
    let from = page * per_page;
    let to = (from + per_page).min(items.len());
    &items[from..to]
}

/// The six rows of a book's own menu, in stock's order and stock's words
/// (`fb-113749`).
///
/// All six act here, which is why all six are drawn: the house rule is that
/// nothing appears on this glass that cannot do anything. Stock's own overflow
/// greys two rows out (`fb-113607`) and ours does not have them at all.
pub const BOOK_MENU: [&str; 6] = [
    "Read now",
    "View Details",
    "Add to collection",
    "Mark as unread",
    "Mark as finished",
    "Remove",
];

/// What each row of [`BOOK_MENU`] does, named rather than numbered so that a
/// row inserted later cannot silently renumber the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BookAction {
    Read,
    Details,
    AddToCollection,
    MarkUnread,
    MarkFinished,
    Remove,
}

impl BookAction {
    pub fn of_row(i: usize) -> Option<BookAction> {
        [
            BookAction::Read,
            BookAction::Details,
            BookAction::AddToCollection,
            BookAction::MarkUnread,
            BookAction::MarkFinished,
            BookAction::Remove,
        ]
        .get(i)
        .copied()
    }
}

/// The overflow menu at the right of the filter row.
///
/// Two rows where stock has five. Stock's `Download all`, `Cancel all
/// downloads` and `Manage downloads` are about a store this device cannot
/// reach, and stock draws the first two in grey because they have nothing to
/// act on. The house rule here is the stronger one: a row that cannot act is
/// not drawn at all.
/// THREE ROWS SINCE ROUND 29, and the third is where books come from rather
/// than what is done with the ones that are here. It sits under Manage books
/// because that is the order a reader meets them: the books on the card first,
/// and then a way of getting more.
pub fn overflow(view: View) -> Vec<String> {
    vec![view.other_label().to_string(), "Manage books".to_string(), "Get books".to_string(), "Export all notes".to_string()]
}

/// What the three rows of [`overflow`] do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverflowAction {
    SwitchView,
    ManageBooks,
    GetBooks,
    ExportNotes,
}

impl OverflowAction {
    pub fn of_row(i: usize) -> Option<OverflowAction> {
        match i {
            0 => Some(OverflowAction::SwitchView),
            1 => Some(OverflowAction::ManageBooks),
            2 => Some(OverflowAction::GetBooks),
            3 => Some(OverflowAction::ExportNotes),
            _ => None,
        }
    }
}

/// The rows of a collection's own menu.
pub const COLLECTION_MENU: [&str; 3] = ["Add books", "Rename", "Remove"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CollectionAction {
    AddBooks,
    Rename,
    Remove,
}

impl CollectionAction {
    pub fn of_row(i: usize) -> Option<CollectionAction> {
        match i {
            0 => Some(CollectionAction::AddBooks),
            1 => Some(CollectionAction::Rename),
            2 => Some(CollectionAction::Remove),
            _ => None,
        }
    }
}

/// `Adding: 2  Removing: 0`, the line under the Add books sheet
/// (`fb-114307`).
pub fn adding_line(adding: usize, removing: usize) -> String {
    format!("Adding: {adding}   Removing: {removing}")
}

/// What an empty tab says, which is a heading and a sentence rather than a
/// full stop, and is the register stock uses for one.
pub fn empty_heading(tab: Tab) -> &'static str {
    match tab {
        Tab::Books => "Nothing here yet",
        Tab::Authors => "No authors yet",
        Tab::Series => "No series yet",
        Tab::Collections => "No collections yet",
    }
}

pub fn empty_sentence(tab: Tab) -> &'static str {
    match tab {
        Tab::Books => "Books you copy to the card appear here.",
        Tab::Authors => "Books that say who wrote them appear here.",
        Tab::Series => "Books that belong to a series appear here.",
        Tab::Collections => "Make a collection to put books on a shelf of your own.",
    }
}

/// The line under the tabs while the card is still being read.
///
/// It is a real state and not a spinner: a card with three hundred books takes
/// a few seconds to read, the rows are on the glass the whole time with the
/// file names on them, and this says why they will change.
pub fn scanning_line(done: usize, total: usize) -> String {
    format!("Reading the card: {done} of {total}")
}

/// The line under the tabs while the books' own words are being indexed
/// (round 55).
///
/// The same shape as [`scanning_line`] and the same reason: a card of a
/// hundred books takes a long while to read all the way through, the rows are
/// on the glass the whole time, and this says what the device is doing with
/// the other core. It stops when there is nothing left to index, which is both
/// the finished card and the card whose index has filled its budget.
///
/// IT NEVER STANDS OVER A FAULT. `libra2-launcher/src/lib.rs` puts this line up only when the
/// screen has nothing else to say, because a reader who has just been told
/// that a book could not be removed should not have it replaced by a progress
/// count two seconds later.
pub fn indexing_line(done: usize, total: usize) -> String {
    format!("Looking inside your books: {done} of {total}")
}

/// The details sheet's own facts, in the order it draws them.
///
/// Composed here rather than in the .slint for the reason every other
/// formatted value in this UI is: a size and a date are numbers, and a .slint
/// that formatted them would be a second opinion about what a size looks like.
pub fn details_rows(b: &Book, collections: &[&str]) -> Vec<(String, String)> {
    let mut rows = vec![
        ("Format".to_string(), if b.format.is_empty() { "Unknown".into() } else { b.format.clone() }),
        ("File size".to_string(), crate::files::fmt_size(b.size)),
        ("Date added".to_string(), crate::files::fmt_date(b.mtime)),
        ("State".to_string(), b.state.line()),
    ];
    if !b.series.is_empty() {
        let v = match b.series_index {
            Some(n) => format!("{} (book {n})", b.series),
            None => b.series.clone(),
        };
        rows.push(("Series".to_string(), v));
    }
    if !collections.is_empty() {
        rows.push(("Collections".to_string(), collections.join(", ")));
    }
    rows.push(("File".to_string(), b.path.display().to_string()));
    rows
}

/// What the sheet says when the book carries no description of its own.
pub const NO_SYNOPSIS: &str = "This book carries no description.";

/// Read a book's description, for the details sheet.
///
/// EPUB only, and that is not laziness: it is the one format in a real library
/// that reliably carries one. An FB2's annotation is optional and rare, and a
/// MOBI keeps its description in an EXTH record that half the producers in the
/// world do not write. A sheet that showed a synopsis for some books and a
/// blank for others by format would read as a bug; a sheet that says the book
/// carries none is telling the truth.
pub fn synopsis(path: &Path) -> String {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext != "epub" && ext != "kepub" {
        return NO_SYNOPSIS.to_string();
    }
    match crate::epub::synopsis(path) {
        Ok(text) if !text.trim().is_empty() => text,
        Ok(_) => NO_SYNOPSIS.to_string(),
        Err(e) => {
            say!("libra2-launcher2: library: no synopsis for {}: {e}", path.display());
            NO_SYNOPSIS.to_string()
        }
    }
}

// --- the models the scene draws ----------------------------------------------
//
// Here rather than in `libra2-launcher/src/lib.rs` for `libra2-launcher/src/recents.rs`'s reason: the preview
// harness pulls this module in by path and composes its shots through these,
// so every word in a shot is written by the code the device runs. A harness
// that filled a struct itself would be showing a screen nobody ships.

/// One book, as a row or a tile.
///
/// ROUND 39B: THE GRID'S PLATE IS AS WIDE AS THE JACKET IN IT. The rule is
/// `home::plate_w`, which is the carousel's and the stock row's, and it is
/// asked HERE because only Rust has the picture: `slint::Image` carries the
/// size of the thing it was made from, and the reader now writes
/// `<sha>.thumb.pgm` at the jacket's own size rather than centred on a paper
/// card. A book with no artwork gets the plate's own 254, which is what
/// `plate_w` answers for no cover.
pub fn book_row(b: &Book, cover: Option<slint::Image>, dot: char) -> crate::LibraryRow {
    let size = cover.as_ref().map(|i| {
        let s = i.size();
        (s.width, s.height)
    });
    crate::LibraryRow {
        title: b.title.clone().into(),
        sub: b.author.clone().into(),
        state: b.state.line().into(),
        meta: b.meta_line(dot).into(),
        has_cover: cover.is_some(),
        cover: cover.unwrap_or_default(),
        cover_w: crate::home::plate_w(COVER_H, size),
        is_book: true,
        ticked: false,
    }
}

/// Final plate dimensions, matching BookTile and BookRow in library.slint.
pub fn cover_box(cover_w: f32, grid: bool) -> (f32, f32) {
    if grid {
        let fit = (COVER_W / cover_w.max(1.0)).min(1.0);
        ((cover_w * fit).round(), (COVER_H * fit).round())
    } else { (PLATE_W, PLATE_H) }
}

/// One author, series or collection, with the count stock puts beside it.
pub fn name_row(name: &str, count: usize) -> crate::LibraryRow {
    crate::LibraryRow {
        title: name.into(),
        sub: "".into(),
        state: crate::collections::books_line(count).into(),
        meta: "".into(),
        cover: slint::Image::default(),
        has_cover: false,
        // A name row draws no plate at all, so this is the plate's own width
        // rather than a zero: a zero would be a number nothing could use if a
        // later screen ever did draw one.
        cover_w: COVER_W,
        is_book: false,
        ticked: false,
    }
}

/// One row of a menu.
pub fn menu_row(label: &str, count: &str, ticked: bool) -> crate::MenuRow {
    crate::MenuRow { label: label.into(), count: count.into(), ticked }
}

// --- the geometry, in Rust ---------------------------------------------------
//
// `ui/theme.slint` holds the same numbers for the scene and its `lib-` block
// says where each one was measured. They are spelled twice for `libra2-launcher/src/home.rs`'s
// reason, written out at the head of that file: a hit test that asked the
// .slint where a control was would pass whatever the .slint believed, and the
// menu's position is arithmetic on a row's geometry, which is Rust's.
//
// One place for the second spelling, and the launcher itself reads it: the two
// harnesses pull this module in by path and tap and shoot exactly the boxes the
// launcher believes in.

pub const PAGE_W: f32 = 1264.0;
pub const PAGE_H: f32 = 1680.0;
pub const STATUS_H: f32 = 160.0;
pub const NAV_H: f32 = 127.0;

pub const EDGE: f32 = 67.0;
pub const EDGE_RIGHT: f32 = 1196.0;
pub const TAB_GAP: f32 = 42.0;
pub const CHIP_Y: f32 = 206.0;
pub const CHIP_H: f32 = 124.0;
/// The paper between one chip's box and the next one's, measured off
/// fb-113542 and fb-113721: the Filter box ends on 311 and the Sort box begins
/// on 321. `ui/theme.slint`'s `lib-chip-step` is the same number.
pub const CHIP_STEP: f32 = 9.0;
/// Half the ellipsis, which is what a menu about a row is measured from: the
/// gap stock leaves is between the DOTS and the box, and the anchor these
/// functions take is the middle of the dots.
pub const DOTS_HALF: f32 = 13.0;
pub const OVER_X: f32 = 1144.0;
pub const OVER_Y: f32 = 266.0;

pub const LIST_TOP: f32 = 319.5;
pub const LIST_ROW: f32 = 242.5;
/// The plate at the left of a list row, measured off screen_002.
/// `ui/theme.slint`'s `lib-plate-x`, `lib-plate-w`, `lib-plate-h` and
/// `lib-plate-dy` are the same four numbers.
///
/// SPELLED HERE SINCE ROUND 40d because a second screen draws one: My Apps'
/// rows carry the app's glyph in this box, and both harnesses read the plate
/// off a frame to say what treatment it is in.
pub const PLATE_X: f32 = 88.0;
pub const PLATE_W: f32 = 124.0;
pub const PLATE_H: f32 = 164.0;
pub const PLATE_DY: f32 = 43.5;
pub const NAME_TOP: f32 = 327.0;
pub const NAME_ROW: f32 = 120.0;
pub const GRID_X: f32 = 75.0;
pub const GRID_Y: f32 = 445.0;
pub const GRID_PITCH_X: f32 = 269.0;
pub const GRID_PITCH_Y: f32 = 575.0;
pub const COVER_W: f32 = 254.0;
pub const COVER_H: f32 = 336.0;
pub const COVER_DOTS_X: f32 = 14.0;
pub const COVER_DOTS_Y: f32 = 91.0;
pub const CONTENT_RIGHT: f32 = 1143.0;
pub const VALUE_INSET: f32 = 20.0;
pub const ROW_DOTS_Y: f32 = 152.5;

pub const MENU_W: f32 = 380.0;
pub const MENU_W_WIDE: f32 = 415.0;
pub const MENU_W_COUNT: f32 = 425.0;
pub const MENU_BORDER: f32 = 3.0;
pub const MENU_PAD: f32 = 6.0;
pub const MENU_ROW_H: f32 = 91.0;
/// The paper the notch lives in, between the thing that opened a menu and the
/// box itself.
pub const MENU_GAP: f32 = 28.0;

pub const RAIL_X: f32 = crate::listgeom::RAIL_X;

/// This screen's own rail: the track runs between the chevrons (round 60b).
///
/// There is no rail band typed anywhere any more. `PagingBar` places both
/// chevrons off the list it is drawing beside and then the track off the
/// chevrons, and this is the same derivation for the harnesses and for the
/// swipe - see `libra2-ui/src/listgeom.rs`. Feed it My Library's own five rows and
/// stock's own numbers come back: chevrons on 371 and 1472 and a track from
/// 439 to 1418, which is where `screen_002` has all four.
pub fn rail(names: bool) -> crate::listgeom::Rail {
    if names { crate::listgeom::NAMES.rail() } else { crate::listgeom::BOOKS.rail() }
}

/// The middle of the band of the track that page `page` of `pages` occupies,
/// which is where the thumb for that page sits and where a tap that asks for
/// it has to land. The bar cuts the track into `pages` equal bands, so this is
/// the same division `PagingBar` draws with.
pub fn rail_page_mid(page: usize, pages: usize) -> (f32, f32) {
    (RAIL_X, rail(false).page_mid(page, pages))
}

/// How tall a menu of `rows` rows is. The same arithmetic `libra2-launcher/src/home.rs` does,
/// because it is the same box.
pub fn menu_h(rows: usize) -> f32 {
    2.0 * MENU_BORDER + 2.0 * MENU_PAD + rows as f32 * MENU_ROW_H
}

/// The top of list row `i`, rounded exactly once.
///
/// Stock's four separators are on rows 562, 805, 1047 and 1290, which is a
/// pitch of 242 and a half from a top of 319 and a half. Rounding the PITCH
/// walks a pixel off on alternate rows; rounding each row's own position lands
/// all four on stock's rows. `ui/library.slint`'s `at` does the same
/// arithmetic with `Math.round`.
pub fn list_row_y(i: usize) -> f32 {
    (LIST_TOP + i as f32 * LIST_ROW).round()
}

/// Where a tap on the tab standing on column `x` lands.
///
/// The column is measured and the width is the word's, which Rust cannot
/// measure; a little way into the SHORTEST word on either strip is what a tap
/// wants, so this is the column plus a little, which lands inside every one of
/// them. My Apps' shortest is `All`.
///
/// AND 48 ROWS DOWN THE STRIP RATHER THAN 24, which is not cosmetic: the
/// status bar paints an opaque band down to row 157 over every screen and its
/// own icons take presses inside it, so a tap on the tab row at 156 lands on
/// whichever icon is above that column. The strip's target runs from 97 to
/// 237, so 180 is inside every tab and clear of the band. Round 40d found it
/// with My Apps' fifth column, which stands under one of those icons.
///
/// It takes a column rather than an index since round 40d, because My Apps'
/// columns are worked out in `ui/app.slint` from the words themselves: the
/// tabs a device shows depend on which categories have an app in them, so the
/// fifth tab's column depends on whether the second one is drawn at all.
pub fn tab_mid_at(x: f32) -> (f32, f32) {
    (x + 30.0, TAB_Y + 48.0)
}

/// The middle of My Library's tab `i`, on stock's own four columns.
pub fn tab_mid(i: usize) -> (f32, f32) {
    tab_mid_at(TAB_COLUMNS[i.min(TAB_COLUMNS.len() - 1)])
}

/// Where each tab's word begins, measured off screen_002: `Books`,
/// `Authors`, `Series` and `Collections` start on 80, 221, 391 and 532.
/// `ui/theme.slint`'s `lib-tab-x` is the same four numbers.
pub const TAB_COLUMNS: [f32; 4] = [80.0, 221.0, 391.0, 532.0];
pub const TAB_Y: f32 = 132.0;

/// Where the two chips are, in the row under the tabs.
///
/// MEASURED BY SLINT AND READ BACK, which is round 26's arrangement and the
/// reason there is not a number in this struct. Each chip hugs its own words
/// and the Sort chip begins [`CHIP_STEP`] past wherever the Filter box ended,
/// so both boxes are the width of a string set in the italic serif - and
/// Slint is the only thing in this program that can measure one. Rust has no
/// font metrics and is not getting any: the rule here is that Rust hands a
/// screen finished strings, not that it lays them out.
///
/// `ui/app.slint` sets both strings in two Texts that are never on the glass
/// and publishes the three lengths; this reads them. So the menu that drops
/// under a chip and the tap that opens it are placed from the box that is
/// actually on the glass, and there is one measurement rather than two.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chips {
    /// The Filter chip's box. It always begins on [`EDGE`].
    pub filter_w: f32,
    /// Where the Sort chip's box begins.
    pub sort_x: f32,
    /// And how wide it is.
    pub sort_w: f32,
}

impl Chips {
    /// What the window says the row measures right now.
    pub fn of(ui: &crate::MainWindow) -> Chips {
        Chips {
            filter_w: ui.get_library_chip_filter_w(),
            sort_x: ui.get_library_chip_sort_x(),
            sort_w: ui.get_library_chip_sort_w(),
        }
    }

    /// The middle of a chip: the Filter one, or the Sort one beside it.
    pub fn mid(&self, sort: bool) -> (f32, f32) {
        let (x, w) = if sort { (self.sort_x, self.sort_w) } else { (EDGE, self.filter_w) };
        (x + w / 2.0, CHIP_Y + CHIP_H / 2.0)
    }
}

/// The overflow ellipsis at the right of the filter row.
pub fn overflow_mid() -> (f32, f32) {
    (OVER_X + DOTS_HALF, OVER_Y + 3.0)
}

/// The middle of list row `i`, which is where a tap on it lands.
pub fn list_row_mid(i: usize) -> (f32, f32) {
    (400.0, list_row_y(i) + LIST_ROW / 2.0)
}

/// The ellipsis at the end of list row `i`, at the middle of its three dots.
pub fn list_row_dots(i: usize) -> (f32, f32) {
    (CONTENT_RIGHT - VALUE_INSET - 13.0, list_row_y(i) + ROW_DOTS_Y + 2.0)
}

/// The middle of name row `i` on the Authors, Series or Collections tab.
pub fn name_row_mid(i: usize) -> (f32, f32) {
    name_row_mid_from(NAME_TOP, i)
}

/// The same for a name list that begins somewhere else.
///
/// Get books is the one that does since round 59: its rows sit under a page
/// head and a chip row rather than under the tab rule, so its own top is
/// `listgeom::OPDS`. One function, so a list that moved cannot be tapped at
/// where it used to be.
pub fn name_row_mid_from(top: f32, i: usize) -> (f32, f32) {
    (400.0, top + i as f32 * NAME_ROW + NAME_ROW / 2.0)
}

/// The ellipsis on a collection's row.
pub fn name_row_dots(i: usize) -> (f32, f32) {
    name_row_dots_from(NAME_TOP, i)
}

pub fn name_row_dots_from(top: f32, i: usize) -> (f32, f32) {
    (CONTENT_RIGHT - VALUE_INSET - 13.0, top + i as f32 * NAME_ROW + NAME_ROW / 2.0)
}

/// The middle of tile `i` in the cover view.
pub fn tile_mid(i: usize) -> (f32, f32) {
    let col = (i % GRID_COLS) as f32;
    let rowno = (i / GRID_COLS) as f32;
    (
        GRID_X + col * GRID_PITCH_X + COVER_W / 2.0,
        GRID_Y + rowno * GRID_PITCH_Y + COVER_H / 2.0,
    )
}

/// The ellipsis under tile `i`.
pub fn tile_dots(i: usize) -> (f32, f32) {
    let col = (i % GRID_COLS) as f32;
    let rowno = (i / GRID_COLS) as f32;
    (
        GRID_X + col * GRID_PITCH_X + COVER_DOTS_X + 13.0,
        GRID_Y + rowno * GRID_PITCH_Y + COVER_H + COVER_DOTS_Y + 2.0,
    )
}

/// Where a menu box goes, and which way its pointer faces.
///
/// `notch` is the edge the pointer is on, in the same numbering
/// `ui/library.slint` draws: 0 none, 1 top, 2 left, 3 right. `notch_at` is how
/// far along that edge, measured from the box's own origin, so the .slint never
/// has to know where the thing that opened the menu was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub notch: i32,
    pub notch_at: f32,
}

/// A menu that hangs off something in the filter row: either chip, or the
/// overflow ellipsis.
///
/// It hangs from the bottom of the chip row with its pointer on top, which is
/// stock's arrangement in all three captures. `anchor` is the middle of the
/// thing that opened it, and `right` says the box is aligned to the page's
/// right-hand edge rather than to the anchor, which is what the overflow does.
pub fn drop_at(left: f32, points_at: f32, w: f32, right: bool) -> Placement {
    let y = CHIP_Y + CHIP_H - MENU_BORDER;
    // LEFT-ALIGNED WITH THE THING THAT OPENED IT, which is what stock draws:
    // the Filter box and the Filter chip share the column x 67, and the
    // overflow's box ends on the same column the tab rule does. Then held
    // inside the page, so nothing can push a menu off the glass.
    let x = if right { EDGE_RIGHT - w } else { left };
    let x = x.min(EDGE_RIGHT - w).max(EDGE);
    Placement { x, y, w, notch: 1, notch_at: (points_at - x).clamp(20.0, w - 20.0) }
}

/// A menu that belongs to one row or one tile, pointing back at the ellipsis
/// that opened it.
///
/// To the RIGHT of the ellipsis with the pointer on the box's left edge, which
/// is stock's own arrangement (fb-113749), for as long as the box fits between
/// the ellipsis and the right margin; to the left with the pointer turned over
/// when it does not. It is centred on the ellipsis and then held inside the
/// page, so a menu can never open with rows off the top or under the
/// navigation bar.
pub fn menu_at(anchor_x: f32, anchor_y: f32, rows: usize, w: f32) -> Placement {
    let h = menu_h(rows);
    let right_of = anchor_x + DOTS_HALF + MENU_GAP;
    let (x, notch) = if right_of + w <= EDGE_RIGHT {
        (right_of, 2)
    } else {
        ((anchor_x - DOTS_HALF - MENU_GAP - w).max(EDGE), 3)
    };
    let y = (anchor_y - h / 2.0).clamp(STATUS_H, PAGE_H - NAV_H - h);
    Placement { x, y, w, notch, notch_at: (anchor_y - y).clamp(20.0, h - 20.0) }
}

// --- the vertical swipe that pages a list (round 26) -------------------------

/// Does a vertical swipe turn a page on the screen that is up?
///
/// My Library and Manage books, on any tab and in either view, when nothing is
/// open over them. A menu, a sheet, a card or the keyboard has taken the
/// page's own gestures, and a swipe over an open menu that paged the list
/// underneath it would be a page turn nobody asked for. One page of rows is
/// not paged either: there is nowhere to go.
pub fn pages_by_swipe(ui: &crate::MainWindow) -> bool {
    if !ui.get_open_card().is_empty() || ui.get_keyboard_showing() {
        return false;
    }
    match ui.get_screen().as_str() {
        "library" => {
            ui.get_library_menu().is_empty()
                && ui.get_library_details().is_empty()
                && ui.get_library_add_to().is_empty()
                && ui.get_confirm_name().is_empty()
                && ui.get_library_pages() > 1
        }
        "manage" => ui.get_confirm_name().is_empty() && ui.get_manage_pages() > 1,
        // Get books (round 29), which is a list on this same register with
        // this same bar. Its last position can be a page the catalogue has not
        // sent yet, and a swipe reaches it the same way a chevron does,
        // because both go through one callback.
        "get-books" => ui.get_opds_menu().is_empty() && ui.get_opds_pages() > 1,
        // --- round 36: every other paged screen, on the same rule ----------
        //
        // The bench, on build 425: "in screens with more pages i cannot swipe
        // to scroll between pages". Each of these draws `PagingBar` and each
        // of them answers the same gesture, and the guard is always the same
        // one: nothing open over the page, and more than one page to go to.
        // MY APPS IS A LIST IN THIS REGISTER SINCE ROUND 40d, so it is guarded
        // the way My Library is: nothing open over the page, and more than one
        // page to go to. Its details sheet is My Library's own box about an
        // app, drawn from properties of its own so that a library redraw
        // cannot put it away.
        "apps" => {
            ui.get_apps_menu().is_empty()
                && ui.get_apps_details().is_empty()
                && ui.get_apps_pages() > 1
        }
        "wifi-join" => ui.get_wifi_join_pages() > 1,
        "wifi-edit" => ui.get_wifi_known_pages() > 1,
        // The Bluetooth page's sheet and its help card both take the page's
        // own gestures while they are up.
        "bluetooth" => !ui.get_bt_sheet_open() && !ui.get_bt_help() && ui.get_bt_pages() > 1,
        "time-zone" => ui.get_zone_pages() > 1,
        // Add apps has no list at all while the helper is running, and its
        // narration is not a paged thing.
        "addapps" => !ui.get_addapps_busy() && ui.get_addapps_pages() > 1,
        _ => false,
    }
}

/// Turn to the page a swipe asked for, through the screen's own paging.
///
/// `by` is +1 for the next page and -1 for the one before. It goes through the
/// same callback the paging bar's chevrons fire rather than round the side of
/// it, so a swipe and a chevron are one code path and a page a swipe cannot
/// reach is a page a chevron cannot reach either. A swipe past either end does
/// nothing at all, which is the paging bar's own answer to a tap on the top
/// chevron of the first page.
pub fn page_by_swipe(ui: &crate::MainWindow, by: i32) {
    let screen = ui.get_screen().to_string();
    let (page, pages) = match screen.as_str() {
        "library" => (ui.get_library_page(), ui.get_library_pages()),
        "manage" => (ui.get_manage_page(), ui.get_manage_pages()),
        "get-books" => (ui.get_opds_page(), ui.get_opds_pages()),
        "apps" => (ui.get_home_page(), ui.get_apps_pages()),
        "wifi-join" => (ui.get_wifi_join_page(), ui.get_wifi_join_pages()),
        "wifi-edit" => (ui.get_wifi_known_page(), ui.get_wifi_known_pages()),
        "bluetooth" => (ui.get_bt_page(), ui.get_bt_pages()),
        "time-zone" => (ui.get_zone_page(), ui.get_zone_pages()),
        "addapps" => (ui.get_addapps_page(), ui.get_addapps_pages()),
        _ => return,
    };
    let want = page + by;
    if want < 0 || want >= pages {
        return;
    }
    match screen.as_str() {
        "library" => ui.invoke_library_paged(want),
        "manage" => ui.set_manage_page(want),
        "get-books" => ui.invoke_opds_paged(want),
        "apps" => ui.invoke_apps_paged(want),
        "wifi-join" => ui.set_wifi_join_page(want),
        "wifi-edit" => ui.set_wifi_known_page(want),
        "bluetooth" => ui.set_bt_page(want),
        // The zone list is Rust's own page, and the same callback the bar's
        // chevrons fire: a swipe and a chevron are one code path.
        "time-zone" => ui.invoke_zone_turned(want),
        "addapps" => ui.set_addapps_page(want),
        _ => {}
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    /// ROUND 38 ITEM 4: what opening My Library costs, arm by arm.
    ///
    /// The list is exhaustive on purpose. An arm added later and left out of
    /// it would take whichever branch it fell through to, and the one that
    /// matters - Reread - is the one that is easy to lose: it exists only
    /// because the reader's records live where the card's stamp cannot see
    /// them.
    #[test]
    fn opening_my_library_walks_the_card_only_when_it_has_moved() {
        // The card moved: a book arrived over the share, or the card went to a
        // computer and came back.
        assert_eq!(on_open(true, true, true), Open::Walk);
        assert_eq!(on_open(true, true, false), Open::Walk);
        // No card at all is always a walk, because `rescan` is also what
        // empties the shelf and says so.
        assert_eq!(on_open(false, false, true), Open::Walk);
        // The card has not moved but a book has been read since the last
        // look: the percentage and the Finished mark are what My Library
        // draws beside a title, and they are not on the card's stamp.
        assert_eq!(on_open(true, false, false), Open::Reread);
        // And the second open of a screen nothing has happened to.
        assert_eq!(on_open(true, false, true), Open::Nothing);
    }
    use crate::index::Record;

    fn book(title: &str, author: &str) -> Book {
        Book {
            path: PathBuf::from(format!("/books/{title}.epub")),
            title: title.into(),
            author: author.into(),
            series: String::new(),
            series_index: None,
            size: 1000,
            mtime: 0,
            format: "EPUB".into(),
            state: State::Unread,
            thumb: false,
            read_at: 0,
        }
    }

    fn three() -> Vec<Book> {
        let mut a = book("Beta", "Alice Fenwick");
        a.state = State::Reading(21);
        a.read_at = 300;
        a.size = 5_300_000;
        a.mtime = 30;
        let mut b = book("Alpha", "bell hooks");
        b.state = State::Finished;
        b.read_at = 200;
        b.size = 900;
        b.mtime = 20;
        b.format = "MOBI".into();
        let mut c = book("Gamma", "Carol Zeta");
        c.series = "Moorland".into();
        c.series_index = Some(2);
        c.mtime = 10;
        vec![a, b, c]
    }

    #[test]
    fn the_four_tabs_are_stocks_four_in_stocks_order() {
        let words: Vec<&str> = Tab::ALL.iter().map(|t| t.label()).collect();
        assert_eq!(words, ["Books", "Authors", "Series", "Collections"]);
    }

    #[test]
    fn the_seven_sorts_are_stocks_seven_in_stocks_order() {
        let words: Vec<&str> = Sort::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(
            words,
            ["Recent", "Date added", "Title", "Author", "Series", "File size", "File type"]
        );
    }

    #[test]
    fn the_four_filters_are_stocks_words_without_the_three_that_do_nothing() {
        let words: Vec<&str> = Filter::ALL.iter().map(|f| f.label()).collect();
        assert_eq!(words, ["All", "Unread", "Reading", "Finished"]);
    }

    #[test]
    fn the_authors_tab_offers_stocks_four_sorts() {
        let words: Vec<&str> = NameSort::ALL.iter().map(|s| s.label()).collect();
        assert_eq!(words, ["Last name", "First name", "Recent", "Number of books"]);
    }

    #[test]
    fn the_state_line_is_stocks_own_wording() {
        assert_eq!(State::Unread.line(), "Unread");
        assert_eq!(State::Reading(21).line(), "21% Read");
        assert_eq!(State::Finished.line(), "Finished");
        // A record that somehow says more than a whole book is still a whole
        // book.
        assert_eq!(State::Reading(140).line(), "100% Read");
    }

    #[test]
    fn the_right_hand_line_is_the_format_and_the_size() {
        let mut b = book("A", "B");
        b.size = 5_100_000;
        assert_eq!(b.meta_line('.'), "EPUB . 5.1 MB");
        b.format = String::new();
        assert_eq!(b.meta_line('.'), "5.1 MB");
    }

    #[test]
    fn a_book_takes_its_state_from_the_readers_own_records() {
        let mut ix = Index::default();
        ix.put(Record {
            path: "/books/a.epub".into(),
            size: 10,
            mtime: 20,
            thumb: Thumb::Plate,
            format: "EPUB".into(),
            title: "A".into(),
            author: "Alice".into(),
            series: String::new(),
            series_index: None,
        });
        let read = vec![crate::recents::Recent {
            new: false,
            stem: "x".into(),
            path: "/books/a.epub".into(),
            title: "A".into(),
            author: "Nobody".into(),
            percent: 21,
            finished: false,
            at: 999,
            thumb: None,
        }];
        let books = build(&ix, &read);
        assert_eq!(books.len(), 1);
        assert_eq!(books[0].state, State::Reading(21));
        assert_eq!(books[0].read_at, 999);
        assert!(books[0].thumb, "the record says there is a plate");
    }

    #[test]
    fn an_opened_book_below_one_percent_is_still_being_read() {
        let mut ix=Index::default();
        ix.put(Record {path:"/books/a.epub".into(),size:10,mtime:20,thumb:Thumb::NoArtwork,
            format:"EPUB".into(),title:"A".into(),author:String::new(),series:String::new(),series_index:None});
        let mut recent=crate::recents::Recent {new:false,stem:"a".into(),path:"/books/a.epub".into(),
            title:"A".into(),author:String::new(),percent:0,finished:false,at:999,thumb:None};
        let books=build(&ix,&[recent.clone()]);
        assert_eq!(books[0].state,State::Reading(0));
        assert_eq!(counts(&books),[1,0,1,0]);
        recent.new=true;
        assert_eq!(build(&ix,&[recent])[0].state,State::Unread);
    }

    #[test]
    fn a_book_the_reader_has_never_opened_is_unread() {
        let mut ix = Index::default();
        ix.put(Record {
            path: "/books/a.epub".into(),
            size: 10,
            mtime: 20,
            thumb: Thumb::NoArtwork,
            format: "EPUB".into(),
            title: String::new(),
            author: String::new(),
            series: String::new(),
            series_index: None,
        });
        let books = build(&ix, &[]);
        assert_eq!(books[0].state, State::Unread);
        // And with no title in the record it shows the file's own name.
        assert_eq!(books[0].title, "a.epub");
        assert!(!books[0].thumb, "a book with no artwork has no plate");
    }

    #[test]
    fn the_filter_counts_are_what_the_menu_puts_beside_each_row() {
        assert_eq!(counts(&three()), [3, 1, 1, 1]);
        assert_eq!(counts(&[]), [0, 0, 0, 0]);
    }

    #[test]
    fn each_filter_keeps_only_its_own_books() {
        let all = three();
        assert_eq!(arrange(&all, Filter::Reading, Sort::Title).len(), 1);
        assert_eq!(arrange(&all, Filter::Finished, Sort::Title)[0].title, "Alpha");
        assert_eq!(arrange(&all, Filter::Unread, Sort::Title)[0].title, "Gamma");
        assert_eq!(arrange(&all, Filter::All, Sort::Title).len(), 3);
    }

    #[test]
    fn the_title_sort_folds_case_and_the_path_breaks_the_last_tie() {
        let all = three();
        let t: Vec<String> =
            arrange(&all, Filter::All, Sort::Title).iter().map(|b| b.title.clone()).collect();
        assert_eq!(t, ["Alpha", "Beta", "Gamma"]);
    }

    #[test]
    fn recent_puts_the_book_you_were_last_in_at_the_top() {
        let t: Vec<String> = arrange(&three(), Filter::All, Sort::Recent)
            .iter()
            .map(|b| b.title.clone())
            .collect();
        assert_eq!(t, ["Beta", "Alpha", "Gamma"]);
    }

    #[test]
    fn date_added_is_newest_first() {
        let t: Vec<String> = arrange(&three(), Filter::All, Sort::DateAdded)
            .iter()
            .map(|b| b.title.clone())
            .collect();
        assert_eq!(t, ["Beta", "Alpha", "Gamma"]);
    }

    #[test]
    fn file_size_is_largest_first_and_file_type_is_by_name() {
        let t: Vec<String> = arrange(&three(), Filter::All, Sort::FileSize)
            .iter()
            .map(|b| b.title.clone())
            .collect();
        assert_eq!(t, ["Beta", "Gamma", "Alpha"]);
        let t: Vec<String> = arrange(&three(), Filter::All, Sort::FileType)
            .iter()
            .map(|b| b.format.clone())
            .collect();
        assert_eq!(t, ["EPUB", "EPUB", "MOBI"]);
    }

    #[test]
    fn the_author_sort_files_by_surname() {
        let t: Vec<String> = arrange(&three(), Filter::All, Sort::Author)
            .iter()
            .map(|b| b.author.clone())
            .collect();
        assert_eq!(t, ["Alice Fenwick", "bell hooks", "Carol Zeta"]);
    }

    #[test]
    fn the_series_sort_puts_the_loose_books_under_the_series() {
        let mut all = three();
        let mut second = book("Delta", "Carol Zeta");
        second.series = "Moorland".into();
        second.series_index = Some(1);
        all.push(second);
        let t: Vec<String> = arrange(&all, Filter::All, Sort::Series)
            .iter()
            .map(|b| b.title.clone())
            .collect();
        assert_eq!(t, ["Delta", "Gamma", "Alpha", "Beta"]);
    }

    #[test]
    fn the_authors_tab_counts_the_books_under_each_name() {
        let mut all = three();
        all.push(book("Delta", "Alice Fenwick"));
        let g = authors(&all, NameSort::LastName);
        assert_eq!(g.len(), 3);
        assert_eq!(g[0].name, "Alice Fenwick");
        assert_eq!(g[0].count, 2);
        assert_eq!(g[1].name, "bell hooks");
        assert_eq!(g[2].name, "Carol Zeta");
    }

    #[test]
    fn a_book_with_no_author_is_on_no_authors_row() {
        let all = vec![book("A", ""), book("B", "  ")];
        assert!(authors(&all, NameSort::LastName).is_empty());
    }

    #[test]
    fn the_four_author_sorts_each_do_what_they_say() {
        let mut all = three();
        all.push(book("Delta", "Alice Fenwick"));
        let names = |s| {
            authors(&all, s).iter().map(|g| g.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(names(NameSort::LastName), ["Alice Fenwick", "bell hooks", "Carol Zeta"]);
        assert_eq!(names(NameSort::FirstName), ["Alice Fenwick", "bell hooks", "Carol Zeta"]);
        assert_eq!(names(NameSort::Books)[0], "Alice Fenwick");
        assert_eq!(names(NameSort::Recent)[0], "Alice Fenwick");
    }

    #[test]
    fn first_name_and_last_name_really_are_different_orders() {
        let all = vec![book("A", "Zoe Adams"), book("B", "Adam Zeller")];
        let names = |s| authors(&all, s).iter().map(|g| g.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(NameSort::LastName), ["Zoe Adams", "Adam Zeller"]);
        assert_eq!(names(NameSort::FirstName), ["Adam Zeller", "Zoe Adams"]);
    }

    #[test]
    fn the_series_tab_lists_each_series_once() {
        let mut all = three();
        let mut second = book("Delta", "Carol Zeta");
        second.series = "Moorland".into();
        all.push(second);
        let g = series(&all);
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].count, 2);
    }

    #[test]
    fn an_authors_books_come_out_most_recently_read_first() {
        let mut all = three();
        let mut d = book("Delta", "Alice Fenwick");
        d.read_at = 900;
        all.push(d);
        let t: Vec<String> =
            by_author(&all, "Alice Fenwick").iter().map(|b| b.title.clone()).collect();
        assert_eq!(t, ["Delta", "Beta"]);
    }

    #[test]
    fn a_series_comes_out_in_the_series_own_order() {
        let mut all = three();
        let mut one = book("Delta", "Carol Zeta");
        one.series = "Moorland".into();
        one.series_index = Some(1);
        let mut loose = book("Epsilon", "Carol Zeta");
        loose.series = "Moorland".into();
        all.push(one);
        all.push(loose);
        let t: Vec<String> =
            in_series(&all, "Moorland").iter().map(|b| b.title.clone()).collect();
        assert_eq!(t, ["Delta", "Gamma", "Epsilon"]);
    }

    #[test]
    fn a_collection_keeps_the_order_the_books_were_added_in() {
        let all = three();
        let paths =
            vec![PathBuf::from("/books/Gamma.epub"), PathBuf::from("/books/Alpha.epub")];
        let t: Vec<String> = in_collection(&all, &paths).iter().map(|b| b.title.clone()).collect();
        assert_eq!(t, ["Gamma", "Alpha"]);
    }

    #[test]
    fn a_collection_naming_a_book_that_is_gone_simply_shows_fewer_rows() {
        let all = three();
        let paths = vec![PathBuf::from("/books/nowhere.epub")];
        assert!(in_collection(&all, &paths).is_empty());
    }

    #[test]
    fn an_empty_library_is_on_page_one_of_one() {
        assert_eq!(pages(0, LIST_ROWS), 1);
        assert_eq!(pages(1, LIST_ROWS), 1);
        assert_eq!(pages(5, LIST_ROWS), 1);
        assert_eq!(pages(6, LIST_ROWS), 2);
        assert_eq!(pages(29, LIST_ROWS), 6);
        assert_eq!(pages(29, GRID_TILES), 4);
        assert_eq!(pages(29, NAME_ROWS), 3);
        assert_eq!(pages(29, ADD_ROWS), 5);
    }

    #[test]
    fn a_page_number_past_the_end_shows_the_last_page_and_not_an_empty_one() {
        let all: Vec<usize> = (0..7).collect();
        assert_eq!(page_of(&all, 0, 5), &[0, 1, 2, 3, 4]);
        assert_eq!(page_of(&all, 1, 5), &[5, 6]);
        assert_eq!(page_of(&all, 99, 5), &[5, 6]);
        assert!(page_of::<usize>(&[], 0, 5).is_empty());
    }

    #[test]
    fn the_book_menu_is_stocks_six_rows_in_stocks_order() {
        assert_eq!(
            BOOK_MENU,
            [
                "Read now",
                "View Details",
                "Add to collection",
                "Mark as unread",
                "Mark as finished",
                "Remove"
            ]
        );
        assert_eq!(BookAction::of_row(0), Some(BookAction::Read));
        assert_eq!(BookAction::of_row(5), Some(BookAction::Remove));
        assert_eq!(BookAction::of_row(6), None);
    }

    #[test]
    fn the_overflow_offers_the_view_you_are_not_in() {
        assert_eq!(overflow(View::List), ["Cover view", "Manage books", "Get books", "Export all notes"]);
        assert_eq!(overflow(View::Cover), ["List view", "Manage books", "Get books", "Export all notes"]);
        assert_eq!(OverflowAction::of_row(0), Some(OverflowAction::SwitchView));
        assert_eq!(OverflowAction::of_row(1), Some(OverflowAction::ManageBooks));
        assert_eq!(OverflowAction::of_row(2), Some(OverflowAction::GetBooks));
        assert_eq!(OverflowAction::of_row(3), Some(OverflowAction::ExportNotes));
        assert_eq!(OverflowAction::of_row(4), None);
    }

    #[test]
    fn the_view_choice_survives_the_preferences_file() {
        assert_eq!(View::parse(View::List.as_str()), View::List);
        assert_eq!(View::parse(View::Cover.as_str()), View::Cover);
        // A word the file should not carry falls back to the list and says so.
        assert_eq!(View::parse("grid"), View::List);
    }

    #[test]
    fn a_collections_own_menu_has_three_rows() {
        assert_eq!(COLLECTION_MENU, ["Add books", "Rename", "Remove"]);
        assert_eq!(CollectionAction::of_row(1), Some(CollectionAction::Rename));
        assert_eq!(CollectionAction::of_row(3), None);
    }

    #[test]
    fn the_adding_line_is_stocks_own() {
        assert_eq!(adding_line(2, 0), "Adding: 2   Removing: 0");
    }

    #[test]
    fn every_tab_has_a_heading_and_a_sentence_for_when_it_is_empty() {
        for t in Tab::ALL {
            assert!(!empty_heading(t).is_empty());
            assert!(empty_sentence(t).ends_with('.'), "{t:?}");
        }
    }

    #[test]
    fn the_scanning_line_says_how_far_it_has_got() {
        assert_eq!(scanning_line(3, 29), "Reading the card: 3 of 29");
        // ROUND 55: and the words, in the same shape.
        assert_eq!(indexing_line(3, 29), "Looking inside your books: 3 of 29");
        assert_eq!(indexing_line(0, 0), "Looking inside your books: 0 of 0");
    }

    #[test]
    fn the_details_rows_hold_a_series_only_when_there_is_one() {
        let mut b = book("A", "Alice");
        b.size = 5_100_000;
        let plain = details_rows(&b, &[]);
        assert!(plain.iter().all(|(k, _)| k != "Series"));
        assert!(plain.iter().all(|(k, _)| k != "Collections"));
        assert_eq!(plain[0], ("Format".to_string(), "EPUB".to_string()));
        assert_eq!(plain[1].1, "5.1 MB");
        b.series = "Moorland".into();
        b.series_index = Some(2);
        let with = details_rows(&b, &["Poetry"]);
        assert!(with.iter().any(|(k, v)| k == "Series" && v == "Moorland (book 2)"));
        assert!(with.iter().any(|(k, v)| k == "Collections" && v == "Poetry"));
        // The path is last, whatever else is in the sheet.
        assert_eq!(with.last().unwrap().0, "File");
    }

    #[test]
    fn a_book_that_is_not_an_epub_says_it_carries_no_description() {
        assert_eq!(synopsis(Path::new("/books/a.mobi")), NO_SYNOPSIS);
        assert_eq!(synopsis(Path::new("/nowhere/a.epub")), NO_SYNOPSIS);
    }

    #[test]
    fn the_surname_is_the_last_word_of_the_name() {
        assert_eq!(book("A", "Alice Fenwick").surname(), "fenwick");
        assert_eq!(book("A", "bell hooks").surname(), "hooks");
        assert_eq!(book("A", "").surname(), "");
    }

    #[test]
    fn the_rail_is_one_column_in_three_files() {
        // `ui/theme.slint`'s lib-rail-track-x, this module's RAIL_X and
        // `libra2-ui/src/press.rs`'s RAIL_CX_PX are the same 1193, and the Files app
        // reads the last of the three because it does not declare this
        // module. A drift would leave a strip of the bar that pages twice for
        // one finger: once from the drag and once from the swipe.
        assert_eq!(RAIL_X as i32, crate::press::RAIL_CX_PX);
        // AND THE TRACK RUNS BETWEEN THE CHEVRONS SINCE ROUND 60b, which puts
        // this list back on stock's own 439 to 1418 band. Round 60 had it
        // spanning the rows, 319.5 to 1532, and that ran it through both
        // chevrons; the ruling of 6 September 2026 is that it never may. The
        // band is not typed into the arithmetic: it falls out of the two
        // chevrons on 371 and 1472 and stock's own paper either side of the
        // track - see
        // `listgeom::tests::stocks_own_my_books_comes_back_out_of_the_rule`.
        let r = rail(false);
        assert_eq!((r.track_y, r.track_foot()), (439.0, 1418.0));
        assert!(r.clears_the_chevrons());
        // And the rows are still the rows: the track sits inside them.
        assert!(r.track_y > LIST_TOP);
        assert!(r.track_foot() < LIST_TOP + LIST_ROWS as f32 * LIST_ROW);
    }

    #[test]
    fn a_page_of_the_rail_is_the_thumbs_own_height() {
        // The bar cuts the track into `pages` equal bands, so the middle of
        // page 0 of 2 is a quarter of the way down and page 1 of 2 is three
        // quarters. A hit test taps these, so they have to be the division the
        // bar draws with.
        let r = rail(false);
        let (x, y) = rail_page_mid(0, 2);
        assert_eq!(x, RAIL_X);
        assert_eq!(y, r.track_y + r.track_h / 4.0);
        assert_eq!(rail_page_mid(1, 2).1, r.track_y + 3.0 * r.track_h / 4.0);
        // A one page list has one band, and it is the whole track.
        assert_eq!(rail_page_mid(0, 1).1, r.track_y + r.track_h / 2.0);
        // Never a division by zero.
        assert_eq!(rail_page_mid(0, 0).1, r.track_y + r.track_h / 2.0);
    }
}
