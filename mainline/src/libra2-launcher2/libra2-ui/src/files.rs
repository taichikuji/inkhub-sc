//! My Library: the card, as a directory tree the reader can work in.
//!
//! This is the OS owning its own file management. It used to be a nav item
//! that launched KOReader at the books directory, on the argument that
//! rebuilding a book LIBRARY KOReader already has would be a second and worse
//! implementation of the best-tested part of the payload. That argument was
//! sound and it answered a different question. "Should we rebuild KOReader's
//! library" and "should this operating system be able to manage the files on
//! its own card" are not the same question, and the answer to the second is
//! yes: an OS owning its file manager is not duplication.
//!
//! Everything here is metadata only. Nothing in this module reads a single
//! byte of a file's contents, which is what makes a listing cheap on a class-4
//! card: Plato's whole scan is fast for exactly that reason. A file's identity
//! is therefore its SIZE AND MTIME, never a hash.
//!
//! The card is vfat, and three of its properties shape this module:
//!   - no permissions and no symlinks, so there is nothing to display and
//!     nothing to follow;
//!   - case-insensitive names, so `Book.epub` and `BOOK.EPUB` are one file,
//!     which is why the sort folds case rather than sorting by byte;
//!   - mtime has two-second precision, and drifts by a second when a file
//!     moves between systems. That is harmless for the freshness check below,
//!     which compares an entry against itself seconds later, and it is the
//!     reason nothing here caches an identity across sessions.

use std::path::{Path, PathBuf};

/// The label the card goes by on screen. Not the mount path: a reader owns a
/// card, not a /mnt/onboard.
///
/// Here rather than in main.rs because two things now write a breadcrumb with
/// it in: My Library's own strip, and the line under every book the search
/// page finds.
pub const CARD_LABEL: &str = "Card";

/// Is this name the card's own housekeeping rather than something the reader
/// put there?
///
/// TWO KINDS, AND BOTH ARE THE FILESYSTEM TALKING TO ITSELF.
///
/// A leading dot is the Unix convention, and on this card it is also what
/// keeps `.Trashes`, `.fseventsd` and the `._` shadow files every Mac leaves
/// behind out of a reader's way. It hides nothing anybody chose to make.
///
/// `FSCK0000.REC` and its siblings are what a vfat check leaves behind when it
/// finds a cross-linked or orphaned chain: the recovered clusters, written out
/// as files at the root so nothing is thrown away. They are named by the
/// checker, they are not books, and a reader who has just had a bad unmount
/// finds a row of them at the top of their library with no idea what they are.
/// The card is vfat and case-insensitive, so the match is too: `fsck0001.rec`
/// is the same file to this filesystem and the same non-book to a reader.
///
/// It is a PREFIX and a SUFFIX and not a whole-name pattern, because the
/// number in the middle is the checker's own counter and there is no ceiling
/// on it. A file somebody named `FSCK notes.rec` would be hidden with them,
/// which is the cost, and it is worth it: nothing here deletes anything, and
/// the file is one `ls` over USB away.
pub fn is_card_leftover(name: &str) -> bool {
    if name.starts_with('.') {
        return true;
    }
    let upper = name.to_ascii_uppercase();
    upper.starts_with("FSCK") && upper.ends_with(".REC")
}

/// One row of a listing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    /// Bytes. Zero for a directory: this never counts a directory's contents,
    /// because that is a readdir per row and the listing has to stay cheap.
    pub size: u64,
    /// Seconds since the epoch, or 0 when the filesystem would not say.
    pub mtime: i64,
}

/// What makes an entry the same entry, seconds later.
///
/// Size and mtime, per the rule at the top of this file. It is used for one
/// thing only: to check, immediately before a destructive operation, that the
/// file being deleted is still the file that was listed. It is deliberately
/// NOT persisted anywhere, which is what keeps the two-second vfat mtime
/// granularity out of the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileId {
    pub size: u64,
    pub mtime: i64,
}

impl Entry {
    pub fn id(&self) -> FileId {
        FileId { size: self.size, mtime: self.mtime }
    }

    /// The lower-case extension, without the dot, or an empty string.
    ///
    /// A leading dot is a hidden file and not an extension: `.profile` has
    /// none. Handled explicitly because `rsplit_once('.')` says otherwise.
    pub fn ext(&self) -> String {
        match self.name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
            _ => String::new(),
        }
    }
}

/// List a directory: folders first, then files, each folded-case by name.
///
/// Entries the card's own housekeeping left are not listed: dot files and the
/// `FSCK0000.REC` chains a vfat check writes out. [`is_card_leftover`] has
/// both and why. It hides nothing the reader put there themselves.
///
/// A name that is not valid UTF-8 is skipped and reported. It cannot be drawn
/// and it cannot be safely round-tripped through a Slint string, and silently
/// dropping it from a file manager would be worse than saying so.
pub fn list(dir: &Path) -> std::io::Result<Vec<Entry>> {
    list_with_hidden(dir, false)
}

/// The same listing, with the card's own housekeeping in it.
///
/// `hidden` is the Files app's `Show hidden` toggle (round 26) and NOTHING
/// else uses it: the launcher's own screens call [`list`], which is this with
/// `false`, so a dotfile is still invisible everywhere a reader has not asked
/// for one. It is a toggle rather than a setting because it is a way of
/// looking at a folder and not a thing about the device, which is the same
/// rule the browser's own sort keeps.
pub fn list_with_hidden(dir: &Path, hidden: bool) -> std::io::Result<Vec<Entry>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let e = match e {
            Ok(e) => e,
            Err(err) => {
                say!("libra2-launcher2: library: unreadable entry in {}: {err}", dir.display());
                continue;
            }
        };
        let Some(name) = e.file_name().to_str().map(|s| s.to_string()) else {
            say!(
                "libra2-launcher2: library: skipping a name in {} that is not valid UTF-8",
                dir.display()
            );
            continue;
        };
        if !hidden && is_card_leftover(&name) {
            continue;
        }
        let Ok(md) = e.metadata() else {
            say!("libra2-launcher2: library: cannot stat {name} in {}", dir.display());
            continue;
        };
        out.push(Entry {
            name,
            is_dir: md.is_dir(),
            size: if md.is_dir() { 0 } else { md.len() },
            mtime: mtime_secs(&md),
        });
    }
    sort(&mut out);
    Ok(out)
}

/// Folders first, then files, each by name with case folded.
///
/// Case is folded because the card is vfat and cannot tell `Books` from
/// `books`; sorting by byte would put every capitalised name above every
/// lower-case one, which on a card full of book titles reads as random.
pub fn sort(entries: &mut [Entry]) {
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

/// How the listing is ordered, and it is the reader's choice now rather than
/// the one order this module used to impose.
///
/// STOCK'S WORDS, MINUS THE ONE THIS FILESYSTEM CANNOT ANSWER. My Library's
/// sort menu offers Recent, Date added, Title, Author, Series, File size and
/// File type (IMG_2529). Author and Series need an index of book metadata the
/// launcher does not keep. Date added needs a creation time, and the card is
/// vfat, which records none - so a "Date added" that quietly sorted by
/// modification time would be two names for one reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Title,
    Recent,
    Size,
    Kind,
}

impl Sort {
    /// The order they are offered in, which is the order stock offers the ones
    /// it shares with us.
    pub const ALL: [Sort; 4] = [Sort::Recent, Sort::Title, Sort::Size, Sort::Kind];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Title => "Title",
            Sort::Recent => "Recent",
            Sort::Size => "File size",
            Sort::Kind => "File type",
        }
    }
}

/// Which rows are shown. Stock's are Unread, Reading, Imported and Downloaded,
/// none of which a file manager knows anything about; these are the four a
/// file manager can answer truthfully.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Filter {
    All,
    Books,
    Documents,
    Folders,
}

impl Filter {
    pub const ALL: [Filter; 4] = [Filter::All, Filter::Books, Filter::Documents, Filter::Folders];

    pub fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Books => "Books",
            Filter::Documents => "Documents",
            Filter::Folders => "Folders",
        }
    }
}

/// The extensions a book is kept in, lower case and without the dot.
///
/// A list rather than "whatever an app claims", because the filter has to mean
/// the same thing on a device with no reader installed as on one with three.
///
/// Public since round 29, and read rather than copied: `libra2-launcher/src/opds.rs` maps a
/// catalogue's media types onto this list and refuses to download anything
/// that is not on it, because a file with any other extension would land on
/// the card and never appear in My Library.
pub const BOOK_EXTS: [&str; 8] = ["epub", "kepub", "mobi", "azw", "azw3", "fb2", "cbz", "cbr"];

impl Entry {
    /// Which of the filter's three kinds this row is.
    pub fn is_book(&self) -> bool {
        !self.is_dir && BOOK_EXTS.contains(&self.ext().as_str())
    }

    /// What the right-hand column says: the type in caps and the size, the way
    /// stock writes it ("EPUB . 5.1 MB", IMG_2527).
    ///
    /// A folder has neither, so it says what it is instead. The separator is
    /// passed in because the glyph the panel can draw is declared in
    /// ui/app.slint and this module must not carry a second opinion about it.
    pub fn right_column(&self, dot: char) -> String {
        if self.is_dir {
            return "FOLDER".to_string();
        }
        let ext = self.ext();
        if ext.is_empty() {
            return fmt_size(self.size);
        }
        format!("{} {dot} {}", ext.to_uppercase(), fmt_size(self.size))
    }
}

/// How many books are on the card, counted the way [`Entry::is_book`] counts
/// one (round 21).
///
/// It is Home's `29 BOOKS`, the caps line under the My Books stack. It is
/// [`walk_books`] with the length taken, which since round 23 is also what My
/// Library itself lists: the count under the stack and the library behind it
/// are one walk with one predicate, so a reader can never count one number and
/// be shown another.
pub fn count_books(root: &Path, skip: &str) -> usize {
    walk_books(root, skip).len()
}

/// One book on the card, wherever on it the reader keeps it.
///
/// The three facts an index needs before it opens anything: where the file is,
/// how big it is and when it last changed. Size and mtime are this module's
/// own answer to "is this the same file" (see the head of this file), and the
/// index uses them for exactly that - to decide whether a record it already
/// has still describes the file under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BookFile {
    pub path: PathBuf,
    pub size: u64,
    pub mtime: i64,
}

/// Every book on the card, found by walking it.
///
/// [`count_books`] is this with the length taken, and that is deliberate: the
/// `29 BOOKS` line under Home's stack and the library's own listing have to be
/// the same set of files or a reader can count one and be shown the other. One
/// walk, one predicate, two callers.
///
/// The rules are the ones `count_books` has always had and they are unchanged:
/// it is recursive because a reader's books are in folders; it skips what the
/// card's own housekeeping left, through [`is_card_leftover`]; it skips our own
/// machinery directory, which holds the reader's records and KOReader's whole
/// library and not one book; and it follows no symlink, because p3 is vfat and
/// has none and a walk that followed one on some other filesystem could loop.
///
/// A directory that will not open is one line in the log and the rest of the
/// walk, because a reader with one unreadable folder should still get their
/// library.
///
/// THE ORDER IS THE FILESYSTEM'S and is not to be relied on. Every caller
/// sorts, because readdir order on vfat is the order the directory entries
/// happen to sit in and it changes when a file is written.
pub fn walk_books(root: &Path, skip: &str) -> Vec<BookFile> {
    let mut out = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) => {
                say!(
                    "libra2-launcher2: library: cannot walk {}: {e}",
                    dir.display()
                );
                continue;
            }
        };
        for e in entries.flatten() {
            let Some(name) = e.file_name().to_str().map(|s| s.to_string()) else { continue };
            if is_card_leftover(&name) || name == skip {
                continue;
            }
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                todo.push(e.path());
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let entry = Entry { name, is_dir: false, size: 0, mtime: 0 };
            if !entry.is_book() {
                continue;
            }
            let (size, mtime) = match e.metadata() {
                Ok(md) => (md.len(), mtime_secs(&md)),
                // A book whose stat failed is still a book, and the index will
                // treat a zero identity as "this has changed" and look again.
                Err(err) => {
                    say!(
                        "libra2-launcher2: library: cannot stat {}: {err}",
                        e.path().display()
                    );
                    (0, 0)
                }
            };
            out.push(BookFile { path: e.path(), size, mtime });
        }
    }
    out
}

/// Would [`walk_books`] have picked this path up (round 49)?
///
/// THE WALK'S OWN PREDICATE, ASKED OF ONE PATH, and it is here rather than
/// beside the thing that wants the answer for the reason `count_books` is
/// here: the library's listing and any question about whether a file is IN
/// that listing have to be one rule, or a launcher can index a file and then
/// deny it, or the other way round.
///
/// It answers about the PATH and touches no disk. That is deliberate and not
/// an economy: the caller has already checked the file is there, and a book on
/// a card that is momentarily on somebody's computer must still come back
/// "yes" - `recents::drop_documents` would otherwise throw away the reading
/// history of every book on a card that was not in the slot.
///
/// The three rules are [`walk_books`]'s, in its order: everything is under the
/// root, no part of the path is the card's own housekeeping or the machinery
/// directory, and the file itself is one of [`BOOK_EXTS`]. A path with `..` in
/// it is refused rather than resolved, because this module has no working
/// directory to resolve one against and a walk could never have produced one.
pub fn indexes(root: &Path, skip: &str, path: &Path) -> bool {
    let Ok(rel) = path.strip_prefix(root) else { return false };
    let mut last: Option<&str> = None;
    for part in rel.components() {
        let std::path::Component::Normal(os) = part else { return false };
        let Some(name) = os.to_str() else { return false };
        if is_card_leftover(name) || name == skip {
            return false;
        }
        last = Some(name);
    }
    match last {
        Some(name) => {
            Entry { name: name.to_string(), is_dir: false, size: 0, mtime: 0 }.is_book()
        }
        None => false,
    }
}

/// Order and cut the listing the reader is looking at.
///
/// Folders stay first under every sort, which is the one part of the old order
/// that is not a preference: a folder is where you go and a file is what you
/// open, and mixing them by size puts the way out of a directory somewhere in
/// the middle of it.
pub fn arrange(entries: &mut Vec<Entry>, sort: Sort, filter: Filter) {
    entries.retain(|e| match filter {
        Filter::All => true,
        Filter::Books => e.is_book(),
        Filter::Documents => !e.is_dir && !e.is_book(),
        Filter::Folders => e.is_dir,
    });
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| match sort {
                Sort::Title => std::cmp::Ordering::Equal,
                // Newest first, which is what "Recent" means everywhere else
                // it is offered.
                Sort::Recent => b.mtime.cmp(&a.mtime),
                // Largest first, for the same reason: the row a reader is
                // looking for a size sort to find is the big one.
                Sort::Size => b.size.cmp(&a.size),
                Sort::Kind => a.ext().cmp(&b.ext()),
            })
            // Name last under every sort, so two rows that tie anywhere above
            // still come out in a stable, readable order.
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            .then_with(|| a.name.cmp(&b.name))
    });
}

fn mtime_secs(md: &std::fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The current identity of a path, or none if it is not there any more.
pub fn id_of(path: &Path) -> Option<FileId> {
    let md = std::fs::metadata(path).ok()?;
    Some(FileId { size: if md.is_dir() { 0 } else { md.len() }, mtime: mtime_secs(&md) })
}

/// Why a delete did not happen. Every one of these is shown to the reader in
/// words: a file manager that fails silently is worse than one that refuses.
#[derive(Debug, PartialEq, Eq)]
pub enum DeleteError {
    /// It is not the file that was listed any more. Something wrote to it, or
    /// replaced it, between the listing and the tap.
    Changed,
    Gone,
    NotEmpty,
    Io(String),
}

impl DeleteError {
    /// One short line, for the row the reader is looking at.
    pub fn message(&self) -> String {
        match self {
            DeleteError::Changed => {
                "That file changed since the list was drawn. Nothing was deleted.".into()
            }
            DeleteError::Gone => "That file is no longer there.".into(),
            DeleteError::NotEmpty => "That folder still has things in it.".into(),
            DeleteError::Io(e) => format!("Could not delete it: {e}"),
        }
    }
}

/// Delete one entry, but only if it is still the entry that was listed.
///
/// The freshness check is the whole point of taking `expected`. A listing on
/// e-ink can be a minute old before anyone taps it, the panel holds its last
/// frame with no power behind it, and a card can be written over USB while the
/// device shows it. Deleting by name alone would let a stale screen destroy a
/// file the reader has never seen. There is no trash on this device and no
/// undo, so the check is not belt and braces, it is the only guard there is.
///
/// Directories are removed only when empty. A recursive delete behind one
/// confirmation, on a screen that might be stale, on a device with no undo, is
/// not something this round is going to ship.
pub fn delete(path: &Path, expected: FileId) -> Result<(), DeleteError> {
    let Some(now) = id_of(path) else { return Err(DeleteError::Gone) };
    if now != expected {
        return Err(DeleteError::Changed);
    }
    let md = std::fs::metadata(path).map_err(|_| DeleteError::Gone)?;
    let r = if md.is_dir() { std::fs::remove_dir(path) } else { std::fs::remove_file(path) };
    match r {
        Ok(()) => Ok(()),
        Err(e) if e.raw_os_error() == Some(libc::ENOTEMPTY as i32) => Err(DeleteError::NotEmpty),
        // busybox and some vfat paths report a non-empty rmdir as EEXIST.
        Err(e) if e.raw_os_error() == Some(libc::EEXIST as i32) => Err(DeleteError::NotEmpty),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(DeleteError::Gone),
        Err(e) => Err(DeleteError::Io(e.to_string())),
    }
}

/// Why a rename did not happen. Like DeleteError, every one of these is shown
/// to the reader in words, because a rename that quietly did nothing is
/// indistinguishable from a launcher that has stopped listening.
#[derive(Debug, PartialEq, Eq)]
pub enum RenameError {
    /// It is not the file that was listed any more.
    Changed,
    Gone,
    /// Nothing, or nothing but spaces.
    Empty,
    /// A leading dot. This is not a filesystem rule, it is OURS, and it is the
    /// more important of the two: `list` above hides dotfiles, so a rename to
    /// `.book.epub` would succeed and the file would vanish from the screen
    /// that did it. On a device with no shell in front of the reader, that is
    /// indistinguishable from a delete.
    Hidden,
    /// A character vfat will not store.
    Illegal(char),
    /// vfat silently strips trailing dots and spaces, so a name ending in one
    /// is not the name that would come back.
    Trailing,
    /// Something else here is already called that, folding case, because the
    /// card cannot tell `Book` from `book`.
    Exists,
    Io(String),
}

impl RenameError {
    /// One short line, for the row the reader is looking at.
    pub fn message(&self) -> String {
        match self {
            RenameError::Changed => {
                "That file changed since the list was drawn. Nothing was renamed.".into()
            }
            RenameError::Gone => "That file is no longer there.".into(),
            RenameError::Empty => "A name cannot be empty.".into(),
            RenameError::Hidden => {
                "A name starting with a dot would hide the file from this list.".into()
            }
            RenameError::Illegal(c) if c.is_control() => {
                "A name cannot contain control characters.".into()
            }
            RenameError::Illegal(c) => format!("The card cannot store a name containing {c}"),
            RenameError::Trailing => "A name cannot end with a dot or a space.".into(),
            RenameError::Exists => "There is already something here with that name.".into(),
            RenameError::Io(e) => format!("Could not rename it: {e}"),
        }
    }
}

/// The characters vfat will not store in a long file name.
///
/// Named rather than inlined so the refusal message and the check cannot
/// disagree about the set. The card is vfat and this is its rule, not a
/// policy of ours: a name containing one of these does not fail at rename
/// time on every driver, it sometimes lands as a name the reader did not ask
/// for, which is worse.
pub const VFAT_FORBIDDEN: &[char] = &['"', '*', '/', ':', '<', '>', '?', '\\', '|'];

/// Is this a name the card can hold and this list can show?
///
/// Separate from [`rename`] because it is pure: the UI could ask it about
/// every keystroke without touching the filesystem, and the tests can walk
/// every rule without a scratch directory.
pub fn check_name(name: &str) -> Result<(), RenameError> {
    if name.trim().is_empty() {
        return Err(RenameError::Empty);
    }
    if name.starts_with('.') {
        return Err(RenameError::Hidden);
    }
    if let Some(c) = name.chars().find(|c| VFAT_FORBIDDEN.contains(c) || c.is_control()) {
        return Err(RenameError::Illegal(c));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return Err(RenameError::Trailing);
    }
    Ok(())
}

/// Rename one entry, but only if it is still the entry that was listed.
///
/// The freshness check is the same one [`delete`] makes and it is here for the
/// same reason: a listing on e-ink can be minutes old before it is tapped,
/// because the panel holds its last frame with no power behind it, and the
/// card can be written over USB in the meantime. Renaming by name alone would
/// let a stale screen rename a file the reader has never seen. Rename is not
/// destructive the way delete is, but on a card with no undo it is still a
/// file nobody can find afterwards.
///
/// Renaming something to the name it already has is a no-op and not an error.
/// A reader who opens the sheet, changes their mind and presses the commit key
/// has done nothing wrong.
pub fn rename(dir: &Path, from: &str, to: &str, expected: FileId) -> Result<(), RenameError> {
    let src = dir.join(from);
    let Some(now) = id_of(&src) else { return Err(RenameError::Gone) };
    if now != expected {
        return Err(RenameError::Changed);
    }
    check_name(to)?;
    if to == from {
        return Ok(());
    }

    // Case folded, and read from the directory rather than asked of the path.
    // `Path::exists` answers with the HOST filesystem's rules, which on a
    // case-sensitive build host is not what the card would say, so a name that
    // collides on the device would pass a test that used it. Folding here
    // makes the check mean the same thing in both places.
    //
    // `from` itself is skipped, so changing only the case of a name - which is
    // a legitimate thing to want and the one rename vfat handles specially -
    // is allowed rather than refused as a collision with itself.
    let want = to.to_lowercase();
    let entries = std::fs::read_dir(dir).map_err(|e| RenameError::Io(e.to_string()))?;
    for e in entries.flatten() {
        let Some(name) = e.file_name().to_str().map(|s| s.to_string()) else { continue };
        if name == from {
            continue;
        }
        if name.to_lowercase() == want {
            return Err(RenameError::Exists);
        }
    }

    std::fs::rename(&src, dir.join(to)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => RenameError::Gone,
        _ => RenameError::Io(e.to_string()),
    })
}

/// The UTF-8 offset of the end of `name`'s stem.
///
/// Where the caret goes when the rename sheet opens, and it is a small
/// kindness with a real cost behind it. Put the caret at the end of the whole
/// name and the first thing a reader who wants to retitle a book does is
/// backspace through `.epub`, five keystrokes at a couple of hundred
/// milliseconds each, and then type it back. The extension is almost never
/// the part being changed.
///
/// BYTES, not characters, and that is not an internal detail: Slint's
/// `TextInput.set-selection-offsets` is documented as taking UTF-8 offsets,
/// and this number is passed straight to it. A count of characters would put
/// the caret in the wrong place in any name with an accent in it, and two of
/// the keyboard's six layers do nothing but produce those.
///
/// A leading dot is not an extension, and a name with no dot has none, which
/// is the same rule [`Entry::ext`] follows.
pub fn stem_bytes(name: &str) -> usize {
    match name.rfind('.') {
        Some(i) if i > 0 => i,
        _ => name.len(),
    }
}

/// Is `path` inside `root`, after both have been resolved?
///
/// The guard on every navigation. My Library is the CARD, and a `..` that
/// walked out of it would put the system partition in front of someone with a
/// delete button. Resolved with canonicalize rather than by string prefix, so
/// a path cannot be talked out of the root by spelling.
pub fn is_within(root: &Path, path: &Path) -> bool {
    let (Ok(root), Ok(path)) = (root.canonicalize(), path.canonicalize()) else {
        return false;
    };
    path.starts_with(&root)
}

/// Step into a child of `here`, refusing anything that leaves `root`.
pub fn enter(root: &Path, here: &Path, child: &str) -> Option<PathBuf> {
    let next = here.join(child);
    if !next.is_dir() || !is_within(root, &next) {
        return None;
    }
    Some(next)
}

/// The parent of `here`, or none when `here` is the root itself.
pub fn parent(root: &Path, here: &Path) -> Option<PathBuf> {
    if here == root {
        return None;
    }
    let up = here.parent()?.to_path_buf();
    if is_within(root, &up) {
        Some(up)
    } else {
        None
    }
}

/// The path as the reader should read it: the card, then where they are in it.
pub fn breadcrumb(root: &Path, here: &Path, root_label: &str) -> String {
    match here.strip_prefix(root) {
        Ok(rest) if rest.as_os_str().is_empty() => root_label.to_string(),
        Ok(rest) => format!("{root_label}/{}", rest.to_string_lossy()),
        Err(_) => here.to_string_lossy().to_string(),
    }
}

/// A file size as a person reads it.
///
/// Decimal, like sysfs::fmt_size and like the way the card was sold, and it
/// goes all the way down to bytes because a file manager lists things that are
/// genuinely small. "0 KB" for a 40-byte file is the sort of rounding that
/// makes someone think a file is empty.
pub fn fmt_size(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1_000_000.0)
    } else if bytes >= 1_000 {
        format!("{} KB", bytes / 1_000)
    } else if bytes == 1 {
        "1 byte".into()
    } else {
        format!("{bytes} bytes")
    }
}

/// A modification date, as `2026-08-31`.
///
/// No time of day: mtime on vfat is good to two seconds and drifts a second
/// when a file crosses between systems, so a minute is the finest thing here
/// that would not sometimes be wrong. No timezone either, because this device
/// has no timezone: everything on it is UTC.
///
/// An mtime of zero means the filesystem would not say, and that is drawn as
/// nothing rather than as 1970, on the same rule the clock follows.
pub fn fmt_date(mtime: i64) -> String {
    if mtime <= 0 {
        return String::new();
    }
    let days = mtime.div_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Days since 1970-01-01 to a calendar date.
///
/// Howard Hinnant's civil_from_days, which is the standard branch-free form
/// and is correct for every date this device can hold. Written out rather than
/// pulled in: the launcher has three dependencies and a date crate would be a
/// fourth for eleven lines of arithmetic.
///
/// PUBLIC since round 41c, for one caller: a note whose first line is empty is
/// named after the minute it was made, and a second copy of this arithmetic in
/// the Notes app would be a second answer to what day it is.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-files-test-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch");
            Scratch(p)
        }
        fn file(&self, rel: &str, body: &[u8]) -> PathBuf {
            let p = self.0.join(rel);
            if let Some(d) = p.parent() {
                std::fs::create_dir_all(d).expect("dirs");
            }
            let mut f = std::fs::File::create(&p).expect("create");
            f.write_all(body).expect("write");
            p
        }
        fn dir(&self, rel: &str) -> PathBuf {
            let p = self.0.join(rel);
            std::fs::create_dir_all(&p).expect("dir");
            p
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn folders_come_first_and_names_sort_with_case_folded() {
        // Byte order would put every capital above every lower-case letter,
        // which on a card full of book titles reads as no order at all. And
        // the card cannot tell Book from book in the first place.
        let mut v = vec![
            Entry { name: "zebra.epub".into(), is_dir: false, size: 1, mtime: 0 },
            Entry { name: "Books".into(), is_dir: true, size: 0, mtime: 0 },
            Entry { name: "apple.epub".into(), is_dir: false, size: 1, mtime: 0 },
            Entry { name: "art".into(), is_dir: true, size: 0, mtime: 0 },
            Entry { name: "Banana.pdf".into(), is_dir: false, size: 1, mtime: 0 },
        ];
        sort(&mut v);
        let names: Vec<&str> = v.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["art", "Books", "apple.epub", "Banana.pdf", "zebra.epub"]);
    }

    #[test]
    fn a_listing_hides_the_dot_files_a_mac_leaves_on_the_card() {
        let s = Scratch::new("hidden");
        s.file("book.epub", b"x");
        s.file("._book.epub", b"x");
        s.dir(".Trashes");
        s.dir("Books");
        let got = list(&s.0).expect("list");
        let names: Vec<&str> = got.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["Books", "book.epub"]);
    }

    /// Round 22. A bad unmount leaves a row of these at the root of a vfat
    /// card, and a reader opening My Library finds them above their books with
    /// no idea what they are. They are the checker's recovered clusters, not
    /// files anybody made.
    #[test]
    fn a_listing_hides_what_a_vfat_check_left_behind() {
        let s = Scratch::new("fsck");
        s.file("FSCK0000.REC", b"x");
        s.file("FSCK0001.REC", b"x");
        // The card is case-insensitive, so the match is too.
        s.file("fsck0002.rec", b"x");
        s.file("Fsck0003.Rec", b"x");
        s.file("book.epub", b"x");
        // And a book whose name merely starts the same way is a book.
        s.file("Fsckham Palace.epub", b"x");
        s.dir("FSCK0004.REC.d");
        let got = list(&s.0).expect("list");
        let names: Vec<&str> = got.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["FSCK0004.REC.d", "book.epub", "Fsckham Palace.epub"]);

        // The predicate itself, either side of every edge it has.
        assert!(is_card_leftover("FSCK0000.REC"));
        assert!(is_card_leftover("fsck9999.rec"));
        assert!(is_card_leftover("FSCK.REC"), "no number is still the checker's");
        assert!(is_card_leftover(".fseventsd"));
        assert!(is_card_leftover("._book.epub"));
        assert!(!is_card_leftover("book.epub"));
        assert!(!is_card_leftover("FSCK0000.epub"), "the suffix has to match too");
        assert!(!is_card_leftover("notes.rec"), "and so does the prefix");
    }

    /// The count under My Books and the listing hide the same things, which is
    /// what one predicate buys: a card whose root is half recovered clusters
    /// says how many books it has, not how many files.
    #[test]
    fn the_count_under_my_books_hides_what_the_listing_hides() {
        let s = Scratch::new("count");
        s.file("one.epub", b"x");
        s.file("FSCK0000.REC", b"x");
        s.file("._two.epub", b"x");
        s.file("two.epub", b"x");
        s.dir("Fiction");
        s.file("Fiction/three.epub", b"x");
        s.file("Fiction/FSCK0001.REC", b"x");
        s.file("Fiction/._four.epub", b"x");
        // Our own machinery directory is skipped by name, as it always was.
        s.dir("libra2-linux");
        s.file("libra2-linux/five.epub", b"x");
        // And a recovered chain that a checker put in a folder rather than at
        // the root is the same thing in a different place.
        s.dir(".Trashes");
        s.file(".Trashes/six.epub", b"x");
        assert_eq!(count_books(&s.0, "libra2-linux"), 3);

        // ROUND 49: AND `indexes` ANSWERS FOR EVERY ONE OF THEM THE SAME WAY.
        // The walk and the one-path question are one predicate, so what the
        // walk found is exactly what this says yes to. Held over the same
        // fixture rather than over a list of its own, which is what makes it a
        // check and not a second opinion.
        let found = walk_books(&s.0, "libra2-linux");
        for book in &found {
            assert!(indexes(&s.0, "libra2-linux", &book.path), "{:?}", book.path);
        }
        for gone in [
            "FSCK0000.REC",
            "._two.epub",
            "Fiction/FSCK0001.REC",
            "Fiction/._four.epub",
            "libra2-linux/five.epub",
            ".Trashes/six.epub",
        ] {
            assert!(!indexes(&s.0, "libra2-linux", &s.0.join(gone)), "{gone}");
        }
    }

    /// ROUND 49: what a document is, said as a path.
    ///
    /// The bench opened a `.txt` from Files and it became the current read.
    /// This is the half of the answer that is about the file: the library
    /// indexes book formats under the card, and nothing else, wherever the
    /// reader tapped it.
    #[test]
    fn the_library_indexes_book_formats_under_the_card_and_nothing_else() {
        let root = Path::new("/mnt/onboard");
        let skip = "libra2-linux";
        let yes = |p: &str| indexes(root, skip, Path::new(p));
        // A book, at the root and in a folder of the reader's own.
        assert!(yes("/mnt/onboard/regime-change.epub"));
        assert!(yes("/mnt/onboard/Books/regime-change.epub"));
        assert!(yes("/mnt/onboard/Books/Fiction/A Book.KEPUB"), "the match is case-blind");
        // Not a book format, wherever it is.
        assert!(!yes("/mnt/onboard/report.txt"));
        assert!(!yes("/mnt/onboard/Books/page.html"));
        assert!(!yes("/mnt/onboard/Books/scan.pdf"), "stock indexes PDFs and we do not");
        assert!(!yes("/mnt/onboard/notes.md"));
        // A book format the library's own walk never sees: our machinery
        // directory, and the card's own housekeeping.
        assert!(!yes("/mnt/onboard/libra2-linux/notes/an-export.epub"));
        assert!(!yes("/mnt/onboard/.Trashes/thrown-away.epub"));
        assert!(!yes("/mnt/onboard/._regime-change.epub"));
        // And off the card altogether: p1, which is where the installer's own
        // report lives.
        assert!(!yes("/var/lib/libra2/reader/report.txt"));
        assert!(!yes("/usr/share/libra2-linux/manual.epub"));
        // A path that climbs out of the root is refused rather than resolved.
        assert!(!yes("/mnt/onboard/../onboard/regime-change.epub"));
    }

    #[test]
    fn an_extension_is_what_comes_after_the_last_dot_and_a_dotfile_has_none() {
        let e = |n: &str| Entry { name: n.into(), is_dir: false, size: 0, mtime: 0 };
        assert_eq!(e("book.EPUB").ext(), "epub");
        assert_eq!(e("a.tar.gz").ext(), "gz");
        assert_eq!(e("README").ext(), "");
        assert_eq!(e(".profile").ext(), "");
        assert_eq!(e("notes.").ext(), "");
    }

    #[test]
    fn a_delete_refuses_a_file_that_changed_since_the_screen_was_drawn() {
        // The e-ink case this exists for: the panel holds the last frame with
        // no power behind it, so a listing can be minutes old when it is
        // tapped, and the card can be written over USB in the meantime. There
        // is no trash and no undo on this device.
        let s = Scratch::new("stale");
        let f = s.file("book.epub", b"original");
        let stale = id_of(&f).expect("id");
        std::fs::write(&f, b"a different book entirely").expect("rewrite");
        assert_eq!(delete(&f, stale), Err(DeleteError::Changed));
        assert!(f.exists(), "nothing may be deleted on a stale identity");
        // With the current identity it goes.
        let fresh = id_of(&f).expect("id");
        assert_eq!(delete(&f, fresh), Ok(()));
        assert!(!f.exists());
    }

    #[test]
    fn deleting_something_that_is_already_gone_says_so() {
        let s = Scratch::new("gone");
        let f = s.file("book.epub", b"x");
        let id = id_of(&f).expect("id");
        std::fs::remove_file(&f).expect("remove");
        assert_eq!(delete(&f, id), Err(DeleteError::Gone));
    }

    #[test]
    fn an_empty_folder_goes_and_a_full_one_is_refused() {
        let s = Scratch::new("dirs");
        let empty = s.dir("empty");
        let full = s.dir("full");
        s.file("full/book.epub", b"x");
        assert_eq!(delete(&empty, id_of(&empty).expect("id")), Ok(()));
        assert_eq!(delete(&full, id_of(&full).expect("id")), Err(DeleteError::NotEmpty));
        assert!(full.exists(), "a folder with things in it must survive");
    }

    #[test]
    fn a_rename_lands_and_the_old_name_is_gone() {
        // The whole round trip the keyboard exists to make possible, on a
        // real filesystem: a file is listed, a new name is typed, and what is
        // on disk afterwards is the new name and nothing else.
        let s = Scratch::new("rename-ok");
        let f = s.file("book.epub", b"contents");
        let id = id_of(&f).expect("id");
        assert_eq!(rename(&s.0, "book.epub", "The Left Hand of Darkness.epub", id), Ok(()));
        assert!(!f.exists(), "the old name is gone");
        let moved = s.0.join("The Left Hand of Darkness.epub");
        assert!(moved.exists(), "and the new one is there");
        assert_eq!(std::fs::read(&moved).expect("read"), b"contents");
        // And the listing shows it, which is what the reader actually sees.
        let names: Vec<String> = list(&s.0).expect("list").into_iter().map(|e| e.name).collect();
        assert_eq!(names, vec!["The Left Hand of Darkness.epub"]);
    }

    #[test]
    fn a_folder_renames_too() {
        let s = Scratch::new("rename-dir");
        let d = s.dir("Fiction");
        s.file("Fiction/a.epub", b"x");
        let id = id_of(&d).expect("id");
        assert_eq!(rename(&s.0, "Fiction", "Novels", id), Ok(()));
        assert!(s.0.join("Novels/a.epub").exists(), "with what was inside it");
    }

    #[test]
    fn a_rename_refuses_a_file_that_changed_since_the_screen_was_drawn() {
        // The same guard delete has, for the same reason: the panel holds its
        // last frame with no power behind it, so a listing can be minutes old
        // when it is tapped, and the card can be written over USB meanwhile.
        let s = Scratch::new("rename-stale");
        let f = s.file("book.epub", b"original");
        let stale = id_of(&f).expect("id");
        std::fs::write(&f, b"a different book entirely").expect("rewrite");
        assert_eq!(rename(&s.0, "book.epub", "other.epub", stale), Err(RenameError::Changed));
        assert!(f.exists(), "nothing may be renamed on a stale identity");
    }

    #[test]
    fn renaming_something_that_is_already_gone_says_so() {
        let s = Scratch::new("rename-gone");
        let f = s.file("book.epub", b"x");
        let id = id_of(&f).expect("id");
        std::fs::remove_file(&f).expect("remove");
        assert_eq!(rename(&s.0, "book.epub", "other.epub", id), Err(RenameError::Gone));
    }

    #[test]
    fn a_rename_onto_an_existing_name_is_refused_with_case_folded() {
        // The card is vfat and cannot tell Book from book, so a check that
        // only compared bytes would let one file quietly replace another.
        let s = Scratch::new("rename-clash");
        let f = s.file("book.epub", b"one");
        s.file("Other.epub", b"two");
        let id = id_of(&f).expect("id");
        assert_eq!(rename(&s.0, "book.epub", "Other.epub", id), Err(RenameError::Exists));
        assert_eq!(rename(&s.0, "book.epub", "other.EPUB", id), Err(RenameError::Exists));
        assert_eq!(std::fs::read(s.0.join("Other.epub")).expect("read"), b"two");
    }

    #[test]
    fn changing_only_the_case_of_a_name_is_allowed() {
        // The one rename vfat handles specially, and the one a fold-and-refuse
        // collision check would wrongly read as a clash with itself.
        let s = Scratch::new("rename-case");
        let f = s.file("book.epub", b"x");
        let id = id_of(&f).expect("id");
        assert_eq!(rename(&s.0, "book.epub", "Book.epub", id), Ok(()));
    }

    #[test]
    fn renaming_to_the_same_name_does_nothing_and_is_not_an_error() {
        let s = Scratch::new("rename-same");
        let f = s.file("book.epub", b"x");
        let id = id_of(&f).expect("id");
        assert_eq!(rename(&s.0, "book.epub", "book.epub", id), Ok(()));
        assert!(f.exists());
    }

    #[test]
    fn a_name_the_card_cannot_hold_is_refused_before_anything_moves() {
        let s = Scratch::new("rename-bad");
        let f = s.file("book.epub", b"x");
        let id = id_of(&f).expect("id");
        for bad in ["", "   ", ".hidden", "a/b.epub", "a:b.epub", "what?.epub", "a|b", "trail.", "trail "] {
            let got = rename(&s.0, "book.epub", bad, id);
            assert!(got.is_err(), "{bad:?} was accepted and it should not have been");
            assert!(f.exists(), "{bad:?} moved something before failing");
        }
    }

    #[test]
    fn the_name_rules_say_which_rule_was_broken() {
        // The reader is told which one, so the refusal is actionable rather
        // than a shrug.
        assert_eq!(check_name(""), Err(RenameError::Empty));
        assert_eq!(check_name("   "), Err(RenameError::Empty));
        assert_eq!(check_name(".profile"), Err(RenameError::Hidden));
        assert_eq!(check_name("a/b"), Err(RenameError::Illegal('/')));
        assert_eq!(check_name("a\u{7}b"), Err(RenameError::Illegal('\u{7}')));
        assert_eq!(check_name("book."), Err(RenameError::Trailing));
        assert_eq!(check_name("book "), Err(RenameError::Trailing));
        // And the things that are fine, including the dots an extension needs
        // and the accents two whole layers of the keyboard can type.
        assert_eq!(check_name("book.epub"), Ok(()));
        assert_eq!(check_name("a.tar.gz"), Ok(()));
        assert_eq!(check_name("Caf\u{e9} soci\u{e9}t\u{e9}.epub"), Ok(()));
        assert_eq!(check_name("Notes (2026) #1.txt"), Ok(()));
    }

    #[test]
    fn a_hidden_name_is_refused_because_this_list_would_swallow_the_file() {
        // Not a vfat rule, ours, and the more important of the two: `list`
        // hides dotfiles, so this rename would succeed and the file would
        // disappear off the screen that did it.
        let s = Scratch::new("rename-hide");
        let f = s.file("book.epub", b"x");
        let id = id_of(&f).expect("id");
        assert_eq!(rename(&s.0, "book.epub", ".book.epub", id), Err(RenameError::Hidden));
        assert!(f.exists());
        // The rule and the listing agree, which is the half worth proving.
        std::fs::rename(&f, s.0.join(".book.epub")).expect("force it past the guard");
        assert!(list(&s.0).expect("list").is_empty(), "a dotfile really does vanish");
    }

    #[test]
    fn the_caret_opens_at_the_end_of_the_stem_and_not_the_extension() {
        // Five backspaces at a couple of hundred milliseconds each is what
        // this saves, every time somebody retitles a book.
        assert_eq!(stem_bytes("book.epub"), 4);
        assert_eq!(stem_bytes("a.tar.gz"), 5);
        assert_eq!(stem_bytes("READTHIS"), 8);
        assert_eq!(stem_bytes(".profile"), 8, "a leading dot is not an extension");
        // BYTES, because that is what Slint's set-selection-offsets takes.
        // "caf\u{e9}" is four characters and five bytes, and a caret placed at
        // four would land inside the e-acute.
        assert_eq!(stem_bytes("caf\u{e9}.epub"), 5);
        assert_eq!("caf\u{e9}".chars().count(), 4, "which is not the same number");
        // And the offset really is on a character boundary, which is what
        // makes it safe to hand to a text input.
        assert!("caf\u{e9}.epub".is_char_boundary(stem_bytes("caf\u{e9}.epub")));
    }

    #[test]
    fn navigation_cannot_walk_off_the_card() {
        // My Library is the card. A `..` that reached the system partition
        // would put p1 in front of someone holding a delete button.
        let s = Scratch::new("escape");
        let root = s.dir("onboard");
        s.dir("onboard/books");
        s.dir("elsewhere");
        assert!(enter(&root, &root, "books").is_some());
        assert!(enter(&root, &root, "..").is_none());
        assert!(enter(&root, &root, "../elsewhere").is_none());
        assert_eq!(parent(&root, &root), None, "the root has no up");
        assert_eq!(parent(&root, &root.join("books")), Some(root.clone()));
    }

    #[test]
    fn the_breadcrumb_says_the_card_then_where_you_are_in_it() {
        let root = Path::new("/mnt/onboard");
        assert_eq!(breadcrumb(root, root, "Card"), "Card");
        assert_eq!(breadcrumb(root, &root.join("books"), "Card"), "Card/books");
        assert_eq!(
            breadcrumb(root, &root.join("books/sf"), "Card"),
            "Card/books/sf"
        );
    }

    #[test]
    fn sizes_read_the_way_a_person_reads_them() {
        // The rounding that matters: a 40-byte file must not read as empty.
        assert_eq!(fmt_size(0), "0 bytes");
        assert_eq!(fmt_size(1), "1 byte");
        assert_eq!(fmt_size(40), "40 bytes");
        assert_eq!(fmt_size(999), "999 bytes");
        assert_eq!(fmt_size(1_000), "1 KB");
        assert_eq!(fmt_size(999_999), "999 KB");
        assert_eq!(fmt_size(1_500_000), "1.5 MB");
        assert_eq!(fmt_size(4_600_000_000), "4.6 GB");
    }

    #[test]
    fn dates_come_out_as_the_day_they_happened() {
        assert_eq!(fmt_date(0), "", "no mtime is drawn as nothing, never as 1970");
        assert_eq!(fmt_date(-1), "");
        assert_eq!(fmt_date(1), "1970-01-01");
        assert_eq!(fmt_date(1_756_684_800), "2025-09-01");
        // A leap day, which is where a hand-written calendar goes wrong.
        assert_eq!(fmt_date(1_709_164_800), "2024-02-29");
        assert_eq!(fmt_date(951_782_400), "2000-02-29");
        // And a century that is not a leap year.
        assert_eq!(fmt_date(4_107_542_400), "2100-03-01");
    }

    // --- the reader's own order, round 9e -----------------------------------

    fn listing() -> Vec<Entry> {
        vec![
            Entry { name: "sf".into(), is_dir: true, size: 0, mtime: 100 },
            Entry { name: "Zoo.epub".into(), is_dir: false, size: 5_000_000, mtime: 900 },
            Entry { name: "apple.pdf".into(), is_dir: false, size: 300, mtime: 500 },
            Entry { name: "notes.txt".into(), is_dir: false, size: 12, mtime: 700 },
            Entry { name: "Anna.mobi".into(), is_dir: false, size: 900_000, mtime: 200 },
        ]
    }

    fn names(v: &[Entry]) -> Vec<String> {
        v.iter().map(|e| e.name.clone()).collect()
    }

    #[test]
    fn every_sort_puts_folders_first() {
        for sort in Sort::ALL {
            let mut v = listing();
            arrange(&mut v, sort, Filter::All);
            assert_eq!(v[0].name, "sf", "{sort:?} moved the way out of the directory");
        }
    }

    #[test]
    fn title_is_the_old_order_and_is_not_case_sensitive() {
        let mut v = listing();
        arrange(&mut v, Sort::Title, Filter::All);
        assert_eq!(names(&v), ["sf", "Anna.mobi", "apple.pdf", "notes.txt", "Zoo.epub"]);
    }

    #[test]
    fn recent_is_newest_first() {
        let mut v = listing();
        arrange(&mut v, Sort::Recent, Filter::All);
        assert_eq!(names(&v), ["sf", "Zoo.epub", "notes.txt", "apple.pdf", "Anna.mobi"]);
    }

    #[test]
    fn size_is_largest_first() {
        let mut v = listing();
        arrange(&mut v, Sort::Size, Filter::All);
        assert_eq!(names(&v), ["sf", "Zoo.epub", "Anna.mobi", "apple.pdf", "notes.txt"]);
    }

    #[test]
    fn file_type_groups_by_extension() {
        let mut v = listing();
        arrange(&mut v, Sort::Kind, Filter::All);
        assert_eq!(names(&v), ["sf", "Zoo.epub", "Anna.mobi", "apple.pdf", "notes.txt"]);
    }

    #[test]
    fn books_are_the_book_extensions_and_never_a_folder() {
        let mut v = listing();
        arrange(&mut v, Sort::Title, Filter::Books);
        assert_eq!(names(&v), ["Anna.mobi", "Zoo.epub"]);
    }

    #[test]
    fn documents_are_everything_else_that_is_a_file() {
        let mut v = listing();
        arrange(&mut v, Sort::Title, Filter::Documents);
        assert_eq!(names(&v), ["apple.pdf", "notes.txt"]);
    }

    #[test]
    fn folders_is_only_folders() {
        let mut v = listing();
        arrange(&mut v, Sort::Title, Filter::Folders);
        assert_eq!(names(&v), ["sf"]);
    }

    #[test]
    fn the_right_column_is_the_type_in_caps_and_the_size() {
        let v = listing();
        assert_eq!(v[1].right_column('.'), "EPUB . 5.0 MB");
        assert_eq!(v[0].right_column('.'), "FOLDER");
        let bare = Entry { name: "README".into(), is_dir: false, size: 40, mtime: 1 };
        assert_eq!(bare.right_column('.'), "40 bytes");
    }

    /// Round 21: Home's `29 BOOKS`, and the four things the walk skips.
    #[test]
    fn the_book_count_walks_the_card_and_skips_what_is_not_a_book() {
        let mut root = std::env::temp_dir();
        root.push(format!("libra2-count-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let make = |p: &Path| {
            std::fs::create_dir_all(p.parent().expect("a parent")).expect("a folder");
            std::fs::write(p, b"x").expect("a file");
        };
        make(&root.join("one.epub"));
        make(&root.join("Fiction/two.epub"));
        make(&root.join("Fiction/Long/three.cbz"));
        // Not books: a document, a folder that is one, our own machinery, and
        // everything a Mac leaves behind.
        make(&root.join("notes.txt"));
        std::fs::create_dir_all(root.join("four.epub-folder")).expect("a folder");
        make(&root.join("libra2-linux/reader/deadbeef.home"));
        make(&root.join("libra2-linux/koreader/history.lua"));
        make(&root.join(".Trashes/gone.epub"));

        assert_eq!(count_books(&root, "libra2-linux"), 3);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn every_sort_and_filter_has_a_word_on_the_glass() {
        for sort in Sort::ALL {
            assert!(!sort.label().is_empty());
        }
        for filter in Filter::ALL {
            assert!(!filter.label().is_empty());
        }
        assert_eq!(Filter::ALL[0].label(), "All");
        assert_eq!(Sort::ALL[0].label(), "Recent");
    }
}
