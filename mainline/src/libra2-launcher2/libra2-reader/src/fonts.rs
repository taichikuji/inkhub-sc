//! Which faces a book can be set in, and which one it is set in when it names
//! none.
//!
//! # The problem this solves, and it is not a preference
//!
//! crengine has no font database. Fontconfig is compiled out (round 1, and the
//! option is `REQUIRED` once on, so leaving it in would have failed the
//! configure rather than degraded quietly), so the only fonts that exist are
//! the ones in the directories the engine was handed, and the only way to ask
//! for one is by the FAMILY NAME the face declares inside itself. A name the
//! tree does not carry is not an error: the engine falls back to whatever it
//! has, silently, and the page comes out in a face nobody chose.
//!
//! So the face is chosen by looking, at run time, at what is actually on the
//! device.
//!
//! # The tree, and why the walk is one level
//!
//! Reader round 10 put six open reading faces on the image, one directory per
//! family under `/usr/share/fonts/reader/` (`docs/reader/round-10-fonts.md`).
//! `cre_set_font_dir` walks the root and every directory directly under it,
//! one level and no deeper, so the reader hands the root over once; [`walk`]
//! is the same rule on this side, so the list the panel offers and the faces
//! the engine holds are read off the same tree by the same rule.
//!
//! The older tree is still read the same way, because a directory of files at
//! the top is what one level of a walk finds first: KOReader's
//! `fonts/noto`, which is what `LIBRA2_READER_FONTS` points at on an image
//! built before this round.
//!
//! # The table, and why it is a table of file names
//!
//! A TTF's family name is inside the file, and reading it means parsing the
//! name table, which is the engine's job and not this file's. What this can
//! see is the file names, and for these families the file name and the family
//! name are a known pair, checked against the files the lock pins and the
//! faces they declare (`docs/reader/round-10-fonts.md` section 2.1):
//!
//! | file stem | family | stands in for | oldstyle figures |
//! | --- | --- | --- | --- |
//! | `SourceSerif4-` | Source Serif 4 | Amasis | yes |
//! | `Cabin-` | Cabin | Avenir Next, and Gill Sans | NO |
//! | `ZillaSlab-` | Zilla Slab | Caecilia | yes |
//! | `Gelasio-` | Gelasio | Georgia | yes |
//! | `CrimsonPro-` | Crimson Pro | Malabar | yes |
//! | `Literata-` | Literata | a second serif, which stock names none of | yes |
//!
//! **That order is stock's own**, and it is the order the Aa panel's font list
//! is in. `docs/reader-survey/photos.md` IMG_2504 photographs stock's Font
//! Face dropdown, and the faces in it run alphabetically: Amasis, Avenir Next,
//! Caecilia, Georgia, Gill Sans, Malabar. Each of ours takes the place of the
//! one it stands in for, Cabin sits where the earlier of its two does, and
//! Literata comes last because there is no stock row to put it beside: it is
//! the second serif the round chose rather than a substitute for anything.
//!
//! **The list's order is not the fallback's**, and that is round 10's own
//! change to this file. Round 5 had one order for both and rested a property
//! on it - the first row under `Publisher Default` IS what `Publisher Default`
//! falls back to. Stock's order cannot carry that: it is alphabetical by a
//! Kobo face name, so what happens to be first is Amasis's stand-in. The
//! fallback is [`RANK`]'s answer instead, and it is Gelasio, because Gelasio
//! is the Georgia substitute and Georgia is the face `photos.md` 3.4 resolved
//! stock's own type to from three measured ratios. The two orders are
//! separate, both are tested, and the panel shows the fallback's name against
//! `Publisher Default` rather than relying on a row position.
//!
//! The legacy four are the KOReader tree's, and they are kept below the six
//! rather than retired: `LIBRA2_READER_FONTS` still points a bench at that
//! tree, an image built before round 10 has no `/usr/share/fonts/reader` at
//! all, and the shim's own test is handed this crate's `fonts/` directory.
//! A tree with none of them is a fault this reader states rather than papering
//! over: [`pick`] returns `None` and the caller exits with the sentence that
//! names the directory.
//!
//! # Oldstyle figures
//!
//! `photos.md` 3.4 found stock's status type is not lining figures: in
//! `4% read` the `4` sits five pixels below the baseline. Five of the six
//! carry an `onum` table and Cabin does not, which is measured off the pinned
//! files rather than assumed (`docs/reader/round-10-fonts.md` section 2), and
//! [`Family::oldstyle`] is that measurement. What this round does NOT do is
//! ask for it, and the three routes that would: see
//! `docs/reader/round-10-body.md` section 6 and DEVIATIONS 418.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason. `libra2-reader/tests/reader-pure.rs` pulls it in alone,
//! so these tests run in the crate's ordinary `cargo test`.

/// One family the reader can offer, as this file can know it: by the start of
/// its file names.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Family {
    /// The start of every file name in the family, lower case. The match is on
    /// the file name's start, case-insensitively, because a family is four
    /// files and any of them proves it is there. The engine registers all four
    /// and picks the right one per run of text; this only has to name the
    /// family.
    pub stem: &'static str,
    /// The family name the face declares inside itself, which is the only name
    /// the engine answers to and the words the Aa panel's row carries.
    pub name: &'static str,
    /// The stock face this one stands in for, empty where there is none.
    /// Reported by the tests and by nothing on the device; it is here because
    /// it is why the row is where it is.
    pub stands_in_for: &'static str,
    /// Does the face carry an `onum` table? Measured off the pinned files.
    pub oldstyle: bool,
}

/// Every family this reader knows a name for, IN THE ORDER THE PANEL LISTS
/// THEM: stock's own for the six, then the older tree's four.
pub const FACES: &[Family] = &[
    // The six reading faces, in stock's order of the faces they stand in for.
    Family { stem: "sourceserif4", name: "Source Serif 4", stands_in_for: "Amasis", oldstyle: true },
    Family { stem: "cabin", name: "Cabin", stands_in_for: "Avenir Next", oldstyle: false },
    Family { stem: "zillaslab", name: "Zilla Slab", stands_in_for: "Caecilia", oldstyle: true },
    Family { stem: "gelasio", name: "Gelasio", stands_in_for: "Georgia", oldstyle: true },
    Family { stem: "crimsonpro", name: "Crimson Pro", stands_in_for: "Malabar", oldstyle: true },
    Family { stem: "literata", name: "Literata", stands_in_for: "", oldstyle: true },
    // KOReader's tree, which is what a bench and an older image have.
    Family { stem: "notoserif", name: "Noto Serif", stands_in_for: "", oldstyle: true },
    Family { stem: "freeserif", name: "FreeSerif", stands_in_for: "", oldstyle: false },
    Family { stem: "notosans", name: "Noto Sans", stands_in_for: "", oldstyle: false },
    Family { stem: "droidsansmono", name: "Droid Sans Mono", stands_in_for: "", oldstyle: false },
];

/// The six reading faces the image carries, in the panel's own order, which is
/// stock's.
///
/// The same six [`families`] answers with when it is handed
/// `/usr/share/fonts/reader`, written out so that the two harnesses that have
/// no font tree to read - `libra2-preview/src/main.rs` and `libra2-hittest/src/main.rs` - show
/// and tap the list the device has rather than one typed into a harness. The
/// test at the foot of this file holds the two together.
pub const READING: [&str; 6] =
    ["Source Serif 4", "Cabin", "Zilla Slab", "Gelasio", "Crimson Pro", "Literata"];

/// The fallback order, best first, as family names.
///
/// Gelasio first, for the reason at the head of this file. Then the other
/// three text serifs and the slab, because a book is set in a serif on every
/// e-reader there is and on the stock reading view this one is measured
/// against (`photos.md`, IMG_2490: "Serif face, generously leaded"). The sans
/// faces are below the serifs so that a tree with no serif in it still opens a
/// book rather than refusing to; the monospace is last because a book set in
/// it would be a fault, and it is there only so that the answer is never
/// "nothing".
pub const RANK: &[&str] = &[
    "Gelasio",
    "Literata",
    "Source Serif 4",
    "Crimson Pro",
    "Zilla Slab",
    "Noto Serif",
    "FreeSerif",
    "Cabin",
    "Noto Sans",
    "Droid Sans Mono",
];

/// The suffixes crengine's own font loader takes, and therefore the only files
/// worth looking at here. It is the shim's `has_font_suffix` list.
const FONT_SUFFIXES: &[&str] = &[".ttf", ".ttc", ".otf", ".pfa", ".pfb"];

/// Is this file name one the engine would register?
pub fn is_font_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    FONT_SUFFIXES.iter().any(|s| lower.ends_with(s))
}

/// Every file name the engine will be handed for this root: the files at the
/// top of it, and the files in every directory directly under it.
///
/// THE SAME RULE `cre_set_font_dir` FOLLOWS, one level and no deeper, and it
/// is one level for the shim's reason as well as this one: a full recursion
/// over KOReader's tree would name hundreds of faces the panel cannot offer.
/// A subdirectory that will not open is skipped rather than fatal, exactly as
/// the shim skips it, because one unreadable family must not cost a reader the
/// other five.
///
/// Only the FILE NAME is returned, not the path, because that is all the table
/// above matches on and a family is named the same in whichever directory it
/// sits.
/// The one directory under the font root the Aa panel does not list: the
/// engine's fallback chain (round 78). The shim spells the same name as
/// `CRE_FALLBACK_DIR`.
pub const FALLBACK_DIR: &str = "fallback";

pub fn walk(dir: &std::path::Path) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let mut subdirs = Vec::new();
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot read the font directory {}: {e}", dir.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        match entry.file_type() {
            Ok(t) if t.is_dir() => subdirs.push(entry.path()),
            Ok(_) => names.push(name),
            // A file whose type cannot be read is still a name the engine may
            // register, so it is kept rather than dropped.
            Err(_) => names.push(name),
        }
    }
    for sub in subdirs {
        // THE FALLBACK SET IS NOT OFFERED (round 78). The engine registers
        // `fallback/` like any family and puts its faces on the chain it
        // consults for a glyph the body face lacks; the Aa panel is what a
        // reader sets a book in, and Noto Serif Hebrew is not that.
        if sub.file_name().is_some_and(|n| n == FALLBACK_DIR) {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&sub) else { continue };
        for entry in entries.flatten() {
            if matches!(entry.file_type(), Ok(t) if t.is_dir()) {
                continue;
            }
            names.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    Ok(names)
}

/// The families these file names carry, in [`FACES`]'s own order.
fn present<S: AsRef<str>>(files: &[S]) -> Vec<&'static Family> {
    let lower: Vec<String> = files
        .iter()
        .map(|f| f.as_ref().to_ascii_lowercase())
        .filter(|f| is_font_file(f))
        .collect();
    FACES.iter().filter(|f| lower.iter().any(|n| n.starts_with(f.stem))).collect()
}

/// The family name to set as the default face, given the file names in the
/// font tree.
///
/// `None` means the tree holds nothing this reader knows the family name of,
/// which the caller must report rather than guess around.
pub fn pick<S: AsRef<str>>(files: &[S]) -> Option<&'static str> {
    let here = present(files);
    RANK.iter().find(|want| here.iter().any(|f| f.name == **want)).copied()
}

/// Every family in the table that this tree actually carries, in the panel's
/// own order, which is stock's.
///
/// This is the font list under `Publisher Default`, and its first row is NOT
/// necessarily what `Publisher Default` falls back to: see the head of this
/// file. The list can never be empty when a book can be opened at all, because
/// a tree with no family in it does not open one.
pub fn families<S: AsRef<str>>(files: &[S]) -> Vec<&'static str> {
    present(files).into_iter().map(|f| f.name).collect()
}

/// Is this family one the engine on this device would answer to?
///
/// A face name read back out of a saved record can name a font that has since
/// been taken off the card, and the engine's answer to a family it does not
/// have is to fall back silently. So a record naming a family this tree no
/// longer carries is treated as `Publisher Default` and said so, rather than
/// setting a page in a face nobody chose.
pub fn known<S: AsRef<str>>(files: &[S], family: &str) -> bool {
    families(files).iter().any(|f| *f == family)
}

/// Does this family carry oldstyle figures?
///
/// `false` for a family this table does not know, which is the honest answer:
/// a face whose `onum` has not been looked at is a face nothing may claim has
/// one. See the head of this file for what is and is not done with it.
pub fn oldstyle(family: &str) -> bool {
    FACES.iter().any(|f| f.name == family && f.oldstyle)
}

// ---------------------------------------------------------------------------
// THE OWNER'S OWN FONTS, OFF THE CARD (round 45)
//
// Everything above this line is about the six faces the image ships, which are
// known by the start of their file names because the image is what put them
// there. Nothing below can work that way. A reader who drops a font onto the
// card has a file this table has never heard of, and the only name the engine
// answers to is the family the face declares INSIDE itself, so the file has to
// be opened and its name table read.
//
// # Where, and why recursively
//
// `/mnt/onboard/fonts/`, which is where KOReader already reads a reader's own
// fonts from, so one folder serves both readers and a person who has been
// using KOReader on this device has nothing to move. KOReader recurses and so
// does this: a reader who unpacks a font archive gets a directory per family
// and expecting them to flatten it would be a rule nobody could guess.
//
// A SYMLINK TO A DIRECTORY IS NOT FOLLOWED, which is what makes the recursion
// safe without a depth limit: `entry.file_type()` does not follow the link, so
// a link that points at its own parent is a file this walk skips rather than a
// loop it never leaves. There is no cap on the depth or on the number of
// fonts, because there is no number that would be right.
//
// # The manifest, which is the whole of the caching
//
// A card with fifty fonts must not cost fifty file opens on every book. So the
// answer is remembered, in the doccache's spirit: one line per file, its path,
// its size and every family it turned out to declare. A file whose path and
// size are both what the manifest says is not opened at all. A file that has
// been replaced changes size almost always, and when it does not it changes on
// the next scan after its size does; the alternative is hashing every font on
// every open, which is exactly the cost this exists to avoid.
//
// A FILE THAT WILL NOT PARSE IS REMEMBERED AS SUCH, with no family on the
// line, and that is what makes "said once" once rather than once per book: the
// line is written the first time the file is opened, and no later scan opens
// it again.
//
// # A file is not a face (round 45b)
//
// Three of the faces a Kobo sets books in are TrueType COLLECTIONS: one file,
// the tag `ttcf`, and two whole fonts inside it, Georgia among them. So the
// line holds a family per FACE rather than one per file, and a collection
// whose faces declare the same family is still one name on it.

/// One family found on the card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardFamily {
    /// The family name out of the file's own name table, which is the only
    /// name the engine answers to.
    pub name: String,
    /// How many files declare it. Reported by the tests and by nothing on the
    /// device; a family with four is a family with its italics and its bold.
    /// One file counts once however many of its faces declare the family,
    /// which is what a collection of four weights is.
    pub files: usize,
}

/// What one scan of the card's font folder found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CardScan {
    /// The families, in the order the panel lists them, which is alphabetical:
    /// these are the owner's own and no stock order can be claimed for them.
    pub families: Vec<CardFamily>,
    /// Every directory holding at least one font file, deepest last. The
    /// engine registers a directory and one level under it, so the reader
    /// hands it each of these.
    pub dirs: Vec<std::path::PathBuf>,
    /// The manifest to write back.
    pub manifest: String,
    /// One sentence per file that was opened this scan and would not parse.
    /// Said by the caller, once each, because a file that failed is remembered
    /// as failed and is not opened again.
    pub refused: Vec<String>,
    /// How many files this scan opened, and how many the manifest answered
    /// without an open. The second is the whole point of the manifest and the
    /// tests read both.
    pub opened: usize,
    pub remembered: usize,
}

/// The suffixes a reader's own fonts may have.
///
/// Narrower than [`is_font_file`]'s list, and narrower by two rather than by
/// three since round 45b. The engine would register a `.pfa` and a `.pfb` as
/// well, and this reads neither: the two Type 1 formats have no name table at
/// all, so no family name can be read out of them, and a font this cannot NAME
/// is a font the panel cannot offer.
///
/// A `.ttc` was in that sentence with them and is not any more. A collection
/// does carry several families in one file, and [`families_in`] now reads
/// every one of them, so the reason for leaving it out went away: a card
/// carrying `Iowan.ttc` would otherwise name nothing while the same bytes
/// under the name `Iowan.ttf` named two families, which is a rule nobody could
/// guess. The engine takes a `.ttc` and has always registered every face in
/// one.
const CARD_SUFFIXES: &[&str] = &[".ttf", ".otf", ".ttc"];

/// Is this file name one the card scan opens?
pub fn is_card_font_file(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    CARD_SUFFIXES.iter().any(|s| lower.ends_with(s))
}

/// Every `.ttf`, `.otf` and `.ttc` under `root`, at any depth, with its size,
/// in path order.
///
/// A directory that will not open is skipped rather than fatal, for the shim's
/// reason: one unreadable folder must not cost a reader every other font on
/// the card. A missing root is an empty answer and not an error, because a
/// card with no `fonts/` on it is the ordinary case rather than a fault.
pub fn walk_card(root: &std::path::Path) -> Vec<(std::path::PathBuf, u64)> {
    let mut out: Vec<(std::path::PathBuf, u64)> = Vec::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            // NOT followed through a symlink: see the head of this section.
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                todo.push(entry.path());
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_card_font_file(&name) {
                continue;
            }
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            out.push((entry.path(), size));
        }
    }
    out.sort();
    out
}

/// Every family name a font file declares about itself, in the order the file
/// carries the faces.
///
/// ONE FILE CAN BE MORE THAN ONE FACE (round 45b). A TrueType collection is
/// `ttcf`, a version, a count and one offset per font, and each of those
/// offsets is an ordinary sfnt table directory with its own name table. It is
/// not an exotic shape on this device: the faces a Kobo sets books in include
/// three collections of two faces each, Georgia among them, so a reader that
/// refuses `ttcf` refuses the one family this round exists to offer.
///
/// A collection whose faces declare the SAME family is one name, not two: four
/// weights of Georgia are one row of the panel however many files or faces
/// carry them.
///
/// A face that will not parse does not cost the others their names, and a
/// collection where none of them parses is the error the last one gave, with
/// the face it came from named.
pub fn families_in(bytes: &[u8]) -> Result<Vec<String>, String> {
    let be32 = |at: usize| -> Option<u32> {
        bytes.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let magic = be32(0).ok_or_else(|| "the file is too short to be a font".to_string())?;
    if magic != 0x7474_6366 {
        return family_at(bytes, 0).map(|name| vec![name]);
    }
    let count = be32(8).ok_or_else(|| "its collection header is truncated".to_string())?;
    if count == 0 {
        return Err("it is a collection with no font in it".to_string());
    }
    let mut out: Vec<String> = Vec::new();
    let mut last = String::new();
    // No cap on the count: the file is the bound. An offset the file is too
    // short to hold is where this stops, and it says so.
    for i in 0..count as usize {
        let at = be32(12 + i * 4)
            .ok_or_else(|| format!("it says it holds {count} fonts and stops after {i}"))?
            as usize;
        match family_at(bytes, at) {
            Ok(name) => {
                if !out.iter().any(|had| *had == name) {
                    out.push(name);
                }
            }
            Err(why) => last = format!("{why} (face {i} of the collection)"),
        }
    }
    if out.is_empty() {
        return Err(last);
    }
    Ok(out)
}

/// The family name one font file declares about itself.
///
/// The first face of a collection, and the only face of anything else. See
/// [`families_in`], which is what the scan reads and what a collection needs.
pub fn family_in(bytes: &[u8]) -> Result<String, String> {
    families_in(bytes).map(|mut names| names.remove(0))
}

/// The family name the sfnt table directory at `dir` declares.
///
/// It is the `name` table, which is where every family name in an sfnt font
/// lives, and it is read here rather than guessed from the file name because
/// the file name is the owner's and the family is the type designer's:
/// `georgiaz.ttf` declares `Georgia`, and a hundred fonts on a card declare a
/// hundred names no table in this file could hold.
///
/// `dir` is 0 for a plain font and one of the collection's own offsets for a
/// face inside one. Every offset INSIDE the table directory is from the start
/// of the file rather than from `dir`, which is what makes a collection work
/// at all: its faces share the tables they have in common.
///
/// **Name 16 over name 1.** A family that ships more than four weights splits
/// itself: `Literata SemiBold` is name 1 and `Literata` is name 16, the
/// typographic family, which is the one the engine's own font manager groups
/// on and the one a reader means. Where there is no name 16, name 1 IS the
/// family.
///
/// **Windows first, then Unicode, then Macintosh**, which is the order the
/// encodings can be decoded with certainty: platform 3 and platform 0 are
/// UTF-16BE, and platform 1 encoding 0 is Mac Roman, of which only the ASCII
/// half is read - a family name outside it is left to one of the other two
/// records, which every font that has a Mac record also has.
///
/// An error is a sentence naming what was wrong, for the caller to say once.
fn family_at(bytes: &[u8], dir: usize) -> Result<String, String> {
    let be16 = |at: usize| -> Option<u16> {
        bytes.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    };
    let be32 = |at: usize| -> Option<u32> {
        bytes.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    };
    let version = be32(dir).ok_or_else(|| "the file is too short to be a font".to_string())?;
    match version {
        // TrueType outlines, PostScript outlines (OTTO), and the old Mac
        // 'true'. A 'ttcf' does not reach here: it is a collection of these
        // rather than one of them, and families_in has already unpacked it.
        0x0001_0000 | 0x4F54_544F | 0x7472_7565 => {}
        other => {
            return Err(format!(
                "its first four bytes are {other:#010x}, which is not a font this reader \
                 can read"
            ))
        }
    }
    let tables = be16(dir + 4).ok_or_else(|| "it has no table directory".to_string())?;
    let mut name_table = None;
    for i in 0..tables as usize {
        let record = dir + 12 + i * 16;
        let Some(tag) = bytes.get(record..record + 4) else { break };
        if tag == b"name" {
            let off = be32(record + 8).unwrap_or(0) as usize;
            let len = be32(record + 12).unwrap_or(0) as usize;
            name_table = Some((off, len));
            break;
        }
    }
    let (start, len) = name_table.ok_or_else(|| "it carries no name table".to_string())?;
    if bytes.len() < start + 6 || len < 6 {
        return Err("its name table is outside the file".to_string());
    }
    let count = be16(start + 2).ok_or_else(|| "its name table is truncated".to_string())?;
    let strings = start
        + be16(start + 4).ok_or_else(|| "its name table is truncated".to_string())? as usize;

    let mut best: Option<(u32, String)> = None;
    for i in 0..count as usize {
        let rec = start + 6 + i * 12;
        let (Some(platform), Some(encoding), Some(name_id), Some(length), Some(offset)) = (
            be16(rec),
            be16(rec + 2),
            be16(rec + 6),
            be16(rec + 8),
            be16(rec + 10),
        ) else {
            break;
        };
        if name_id != 1 && name_id != 16 {
            continue;
        }
        let at = strings + offset as usize;
        let Some(raw) = bytes.get(at..at + length as usize) else { continue };
        let text = match (platform, encoding) {
            (3, _) | (0, _) => utf16be(raw),
            (1, 0) => mac_roman(raw),
            _ => None,
        };
        let Some(text) = text else { continue };
        let text = text.trim().to_string();
        if text.is_empty() {
            continue;
        }
        // The score is the whole of the preference, so it can be read in one
        // place: the typographic family beats the family, and the encodings
        // that decode with certainty beat the one that does not.
        let rank = u32::from(name_id == 16) * 4
            + match platform {
                3 => 3,
                0 => 2,
                _ => 1,
            };
        if best.as_ref().is_none_or(|(had, _)| rank > *had) {
            best = Some((rank, text));
        }
    }
    best.map(|(_, name)| name).ok_or_else(|| "its name table names no family".to_string())
}

/// UTF-16BE, or none for an odd number of bytes or an unpaired surrogate.
fn utf16be(raw: &[u8]) -> Option<String> {
    if raw.len() % 2 != 0 {
        return None;
    }
    let units: Vec<u16> =
        raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
    String::from_utf16(&units).ok()
}

/// Mac Roman, of which only the ASCII half is read. See [`family_in`].
fn mac_roman(raw: &[u8]) -> Option<String> {
    if raw.iter().any(|b| *b >= 0x80) {
        return None;
    }
    String::from_utf8(raw.to_vec()).ok()
}

/// The manifest, as a map from a file's path and size to what it declared.
///
/// EVERY family, because one file can be several (round 45b): the third field
/// onwards are the names the file's faces declared, in the file's own order.
/// An empty list is a file that would not parse, which is remembered exactly
/// as firmly as a family name: the point of remembering it is that the log
/// line about it is said once. A line written before this round has one family
/// on it and reads the same way.
fn read_manifest(text: &str) -> Vec<(String, u64, Vec<String>)> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split('\t');
        let (Some(path), Some(size)) = (parts.next(), parts.next()) else { continue };
        let Ok(size) = size.parse::<u64>() else { continue };
        let families: Vec<String> =
            parts.filter(|f| !f.is_empty()).map(|f| f.to_string()).collect();
        out.push((path.to_string(), size, families));
    }
    out
}

/// One scan of the card's font folder, with a manifest to lean on.
///
/// `manifest` is what the last scan wrote, or an empty string on a device that
/// has never scanned. What comes back carries the manifest to write for next
/// time, whether or not anything changed: writing it unconditionally is one
/// small file per reader start and is what keeps a device that has just had
/// its cache wiped from opening every font twice.
pub fn scan_card(root: &std::path::Path, manifest: &str) -> CardScan {
    let known = read_manifest(manifest);
    let mut scan = CardScan::default();
    let mut lines = String::from("# libra2-reader: the fonts on the card, as they were read\n");
    // Family name to how many files declare it, and the order they were first
    // seen in, so a family is one row however many faces it has.
    let mut families: Vec<(String, usize)> = Vec::new();
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();

    for (path, size) in walk_card(root) {
        let key = path.to_string_lossy().into_owned();
        let remembered = known
            .iter()
            .find(|(p, s, _)| *p == key && *s == size)
            .map(|(_, _, names)| names.clone());
        let declared = match remembered {
            Some(names) => {
                scan.remembered += 1;
                names
            }
            None => {
                scan.opened += 1;
                match std::fs::read(&path) {
                    Ok(bytes) => match families_in(&bytes) {
                        Ok(names) => names,
                        Err(why) => {
                            scan.refused.push(format!("{}: {why}", path.display()));
                            Vec::new()
                        }
                    },
                    Err(e) => {
                        scan.refused.push(format!("{}: {e}", path.display()));
                        Vec::new()
                    }
                }
            }
        };
        lines.push_str(&key);
        lines.push('\t');
        lines.push_str(&size.to_string());
        for name in &declared {
            lines.push('\t');
            lines.push_str(name);
        }
        lines.push('\n');
        if declared.is_empty() {
            continue;
        }
        for name in declared {
            match families.iter_mut().find(|(had, _)| *had == name) {
                Some((_, n)) => *n += 1,
                None => families.push((name, 1)),
            }
        }
        if let Some(dir) = path.parent() {
            if !dirs.iter().any(|d| d == dir) {
                dirs.push(dir.to_path_buf());
            }
        }
    }

    families.sort_by(|a, b| a.0.cmp(&b.0));
    scan.families = families.into_iter().map(|(name, files)| CardFamily { name, files }).collect();
    dirs.sort();
    scan.dirs = dirs;
    scan.manifest = lines;
    scan
}

/// The whole font list the panel offers: the shipped families this tree
/// carries, in stock's order, then the owner's own off the card.
///
/// THE SHIPPED SIX FIRST AND THE CARD'S BELOW THEM, which is stock's own
/// arrangement of the same idea: its Font Face dropdown lists the faces the
/// device came with and then the ones a reader put on it. A card family whose
/// name is one the image already carries is not listed twice; the shipped row
/// stands, because a book set in it is set in the file the image pins.
pub fn offered<S: AsRef<str>>(files: &[S], card: &[CardFamily]) -> Vec<String> {
    let mut out: Vec<String> = families(files).into_iter().map(|f| f.to_string()).collect();
    for family in card {
        if !out.iter().any(|had| *had == family.name) {
            out.push(family.name.clone());
        }
    }
    out
}

/// The family name `Publisher Default` falls back to, with the card's own
/// families in the reckoning.
///
/// **GEORGIA WINS WHEN IT IS THERE** (round 45 item 3). Gelasio is Georgia's
/// metric clone and is the shipped default for exactly one reason: Georgia is
/// the face `docs/reader-survey/photos.md` 3.4 resolved stock's own type to,
/// and it could not be shipped because it is Microsoft's. A device that came
/// from stock carries the real files and its owner holds the licence for them
/// on that device, so when the installer has moved them from one partition of
/// the owner's device to another, the page is set in the face stock set it in
/// rather than in the clone of it.
///
/// This is the DEFAULT and not a decision taken away from anybody: a reader who
/// has chosen a face has chosen it, and `libra2-ui/src/typography.rs` is where
/// that choice beats this one.
///
/// Any other card family is below every shipped one, because [`RANK`] is a
/// measured order over faces somebody has looked at and a font off a card is a
/// font nobody here has seen.
pub fn pick_offered<S: AsRef<str>>(files: &[S], card: &[CardFamily]) -> Option<String> {
    if let Some(georgia) = card.iter().find(|f| f.name == GEORGIA) {
        return Some(georgia.name.clone());
    }
    if let Some(shipped) = pick(files) {
        return Some(shipped.to_string());
    }
    card.first().map(|f| f.name.clone())
}

/// The face stock sets its own body text in, by name.
///
/// Spelled once, here, because three things ask about it: the fallback above,
/// the log line that says which face a page is being set in, and the tests.
pub const GEORGIA: &str = "Georgia";

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree the image carries after reader round 10, as the walk sees it:
    /// six families of four faces each, with a licence beside each.
    const READER: &[&str] = &[
        "Gelasio-Regular.ttf",
        "Gelasio-Italic.ttf",
        "Gelasio-Bold.ttf",
        "Gelasio-BoldItalic.ttf",
        "OFL.txt",
        "Literata-Regular.ttf",
        "Literata-Italic.ttf",
        "Literata-Bold.ttf",
        "Literata-BoldItalic.ttf",
        "Cabin-Regular.ttf",
        "Cabin-Italic.ttf",
        "Cabin-Bold.ttf",
        "Cabin-BoldItalic.ttf",
        "ZillaSlab-Regular.ttf",
        "ZillaSlab-Italic.ttf",
        "ZillaSlab-Bold.ttf",
        "ZillaSlab-BoldItalic.ttf",
        "SourceSerif4-Regular.ttf",
        "SourceSerif4-It.ttf",
        "SourceSerif4-Bold.ttf",
        "SourceSerif4-BoldIt.ttf",
        "LICENSE.md",
        "CrimsonPro-Regular.ttf",
        "CrimsonPro-Italic.ttf",
        "CrimsonPro-Bold.ttf",
        "CrimsonPro-BoldItalic.ttf",
    ];

    /// KOReader's own, at /apps/koreader/koreader/fonts/noto, which is what a
    /// bench and an image built before round 10 have.
    const NOTO: &[&str] = &[
        "LICENSE",
        "NotoNaskhArabic-Bold.ttf",
        "NotoNaskhArabic-Regular.ttf",
        "NotoSans-Bold.ttf",
        "NotoSans-BoldItalic.ttf",
        "NotoSans-Italic.ttf",
        "NotoSans-Regular.ttf",
        "NotoSansCJKsc-Regular.otf",
        "NotoSerif-Bold.ttf",
        "NotoSerif-BoldItalic.ttf",
        "NotoSerif-Italic.ttf",
        "NotoSerif-Regular.ttf",
    ];

    /// THE FONT LIST, and it is stock's order (photos.md IMG_2504): Amasis,
    /// Avenir Next, Caecilia, Georgia, Gill Sans, Malabar, each replaced by
    /// the open face that stands in for it, with Literata last because no
    /// stock row belongs to it.
    #[test]
    fn the_list_is_stocks_order_of_the_faces_they_stand_in_for() {
        assert_eq!(families(READER), READING.to_vec());
        // Written out once more, here, because READING is what the harnesses
        // draw and a table that agreed with itself would prove nothing.
        assert_eq!(
            READING,
            ["Source Serif 4", "Cabin", "Zilla Slab", "Gelasio", "Crimson Pro", "Literata"]
        );
        // The order does not follow the directory's.
        let mut reversed: Vec<&str> = READER.to_vec();
        reversed.reverse();
        assert_eq!(families(&reversed), families(READER));
        // Six rows for six families, and Cabin appears once although it
        // stands in for two of stock's.
        assert_eq!(families(READER).len(), 6);
        assert_eq!(
            FACES.iter().filter(|f| f.stands_in_for == "Avenir Next").count(),
            1,
            "Cabin covers Avenir Next and Gill Sans and is one row"
        );
    }

    /// AND THE FALLBACK IS NOT THE FIRST ROW, which is round 10's change: the
    /// list is stock's alphabetical order and the fallback is the face the
    /// measurements point at.
    #[test]
    fn publisher_default_falls_back_to_gelasio_and_not_to_the_first_row() {
        assert_eq!(pick(READER), Some("Gelasio"));
        assert_ne!(families(READER).first().copied(), pick(READER));
        // Whatever order the directory came back in.
        let mut reversed: Vec<&str> = READER.to_vec();
        reversed.reverse();
        assert_eq!(pick(&reversed), Some("Gelasio"));
        // With Gelasio gone it is the next serif on the rank and not the
        // first row either.
        let no_gelasio: Vec<&str> =
            READER.iter().filter(|f| !f.starts_with("Gelasio")).copied().collect();
        assert_eq!(pick(&no_gelasio), Some("Literata"));
        // And with every serif gone, the sans rather than nothing.
        let sans: Vec<&str> = READER
            .iter()
            .filter(|f| f.starts_with("Cabin") || f.ends_with(".txt"))
            .copied()
            .collect();
        assert_eq!(pick(&sans), Some("Cabin"));
    }

    #[test]
    fn the_older_tree_is_answered_exactly_as_it_was() {
        assert_eq!(pick(NOTO), Some("Noto Serif"));
        assert_eq!(families(NOTO), vec!["Noto Serif", "Noto Sans"]);
        // A serif beats a sans whatever order the directory came back in.
        let mut reversed: Vec<&str> = NOTO.to_vec();
        reversed.reverse();
        assert_eq!(pick(&reversed), Some("Noto Serif"));
        let sans: Vec<&str> =
            NOTO.iter().filter(|f| !f.starts_with("NotoSerif")).copied().collect();
        assert_eq!(pick(&sans), Some("Noto Sans"));
        assert_eq!(pick(&["COPYING", "FreeSans.ttf", "FreeSerif.ttf"]), Some("FreeSerif"));
        assert_eq!(pick(&["DroidSansMono.ttf", "NOTICE"]), Some("Droid Sans Mono"));
        // And urw/, which is every bit of it .cff: the engine registers none
        // of it, so neither does this.
        assert_eq!(
            pick(&["NimbusRomNo9L-Reg.cff", "NimbusSanL-Reg.cff", "COPYING"]),
            None
        );
    }

    #[test]
    fn a_directory_with_no_font_in_it_is_an_answer_of_none() {
        // The failure this is here to make loud: a font ROOT that holds only
        // subdirectories, a README and a patch. The walk is what finds the
        // faces under it now; a list with none in it is still None.
        assert_eq!(pick(&["README.md", "freefont-build-tweaks.patch"]), None);
        assert_eq!(pick::<&str>(&[]), None);
        assert!(families(&["README.md"]).is_empty());
    }

    #[test]
    fn a_font_this_table_does_not_know_is_not_guessed_at() {
        // A file whose family name cannot be read from its name is not a face
        // this can offer, even though the engine would register it.
        assert!(is_font_file("SomeoneElsesFace.ttf"));
        assert_eq!(pick(&["SomeoneElsesFace.ttf"]), None);
        // And a name that is not on the device is not offered.
        assert!(known(READER, "Gelasio"));
        assert!(!known(READER, "Georgia"));
        assert!(!known(READER, ""));
    }

    #[test]
    fn only_the_suffixes_the_engine_takes_are_looked_at() {
        for good in ["a.ttf", "a.TTC", "a.otf", "a.pfa", "a.pfb"] {
            assert!(is_font_file(good), "{good}");
        }
        for bad in ["NOTICE", "a.txt", "a.ttf.bak", "a.cff", "gelasio-regular.png"] {
            assert!(!is_font_file(bad), "{bad}");
        }
        // And the filter really is applied: a PNG named after a family is not
        // a font, and neither is the licence beside it.
        assert_eq!(pick(&["gelasio-regular.png"]), None);
        assert_eq!(pick(&["OFL.txt", "LICENSE.md"]), None);
    }

    /// FIVE OF THE SIX CARRY OLDSTYLE FIGURES AND CABIN DOES NOT, measured off
    /// the pinned files (`docs/reader/round-10-fonts.md` section 2).
    #[test]
    fn cabin_is_the_one_reading_face_with_no_oldstyle_set() {
        for family in ["Source Serif 4", "Zilla Slab", "Gelasio", "Crimson Pro", "Literata"] {
            assert!(oldstyle(family), "{family} carries onum and this says it does not");
        }
        assert!(!oldstyle("Cabin"));
        // A family nobody has measured is not claimed to have one.
        assert!(!oldstyle("Georgia"));
        assert!(!oldstyle(""));
        // And the six reading faces are five yes and one no, so the count
        // cannot drift without this failing.
        let six = families(READER);
        assert_eq!(six.iter().filter(|f| oldstyle(f)).count(), 5);
    }

    // --- round 45: the owner's own fonts ---------------------------------

    /// A font with nothing in it but a name table, built here so that a test
    /// can ask for a family by name rather than hoping a real file declares
    /// one. Platform 3, encoding 1, UTF-16BE, which is what every font on a
    /// Windows-era Kobo carries.
    fn a_font(names: &[(u16, &str)]) -> Vec<u8> {
        a_font_at(names, 0)
    }

    /// The same face, to be laid down at `base` in a file rather than at the
    /// start of one. Every offset in an sfnt table directory is from the start
    /// of the FILE, which is the whole reason a collection can share tables,
    /// so the name table's offset carries the base and the header does not.
    fn a_font_at(names: &[(u16, &str)], base: u32) -> Vec<u8> {
        let mut records: Vec<u8> = Vec::new();
        let mut strings: Vec<u8> = Vec::new();
        for (id, text) in names {
            let bytes: Vec<u8> =
                text.encode_utf16().flat_map(|u| u.to_be_bytes()).collect();
            records.extend_from_slice(&3u16.to_be_bytes());
            records.extend_from_slice(&1u16.to_be_bytes());
            records.extend_from_slice(&0x0409u16.to_be_bytes());
            records.extend_from_slice(&id.to_be_bytes());
            records.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
            records.extend_from_slice(&(strings.len() as u16).to_be_bytes());
            strings.extend_from_slice(&bytes);
        }
        let mut name_table: Vec<u8> = Vec::new();
        name_table.extend_from_slice(&0u16.to_be_bytes());
        name_table.extend_from_slice(&(names.len() as u16).to_be_bytes());
        name_table.extend_from_slice(&(6 + records.len() as u16).to_be_bytes());
        name_table.extend_from_slice(&records);
        name_table.extend_from_slice(&strings);

        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&1u16.to_be_bytes());
        out.extend_from_slice(&[0; 6]);
        out.extend_from_slice(b"name");
        out.extend_from_slice(&0u32.to_be_bytes());
        out.extend_from_slice(&(base + 28).to_be_bytes());
        out.extend_from_slice(&(name_table.len() as u32).to_be_bytes());
        out.extend_from_slice(&name_table);
        out
    }

    /// A TrueType COLLECTION: the tag `ttcf`, a version, the count, one offset
    /// per font, and then the faces themselves. The shape three of the faces a
    /// Kobo sets books in are actually in, Georgia among them.
    fn a_collection(faces: &[&[(u16, &str)]]) -> Vec<u8> {
        let header = 12 + 4 * faces.len() as u32;
        let mut blobs: Vec<Vec<u8>> = Vec::new();
        let mut at = header;
        for face in faces {
            let blob = a_font_at(face, at);
            at += blob.len() as u32;
            blobs.push(blob);
        }
        let mut out: Vec<u8> = Vec::new();
        out.extend_from_slice(b"ttcf");
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&(faces.len() as u32).to_be_bytes());
        let mut off = header;
        for blob in &blobs {
            out.extend_from_slice(&off.to_be_bytes());
            off += blob.len() as u32;
        }
        for blob in &blobs {
            out.extend_from_slice(blob);
        }
        out
    }

    struct Scratch(std::path::PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn scratch(name: &str) -> Scratch {
        let mut root = std::env::temp_dir();
        root.push(format!("libra2-cardfonts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch");
        Scratch(root)
    }

    /// THE NAME COMES OUT OF THE FILE, and it comes out of two real ones that
    /// this repository already ships for its own atlases, so the parser is
    /// held against fonts nobody wrote for it.
    #[test]
    fn a_real_font_is_named_by_its_own_name_table() {
        let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fonts");
        let serif = std::fs::read(here.join("NotoSerif-Regular.ttf")).expect("the serif");
        assert_eq!(family_in(&serif).as_deref(), Ok("Noto Serif"));
        let mono = std::fs::read(here.join("DroidSansMono.ttf")).expect("the mono");
        assert_eq!(family_in(&mono).as_deref(), Ok("Droid Sans Mono"));
    }

    /// AND THE TYPOGRAPHIC FAMILY BEATS THE FAMILY, which is what keeps a
    /// family that ships six weights from appearing as six rows.
    #[test]
    fn name_sixteen_is_the_family_when_there_is_one() {
        let both = a_font(&[(1, "Literata SemiBold"), (16, "Literata")]);
        assert_eq!(family_in(&both).as_deref(), Ok("Literata"));
        // Whichever order the records are in.
        let swapped = a_font(&[(16, "Literata"), (1, "Literata SemiBold")]);
        assert_eq!(family_in(&swapped).as_deref(), Ok("Literata"));
        // With no name 16, name 1 IS the family.
        let one = a_font(&[(1, "Georgia")]);
        assert_eq!(family_in(&one).as_deref(), Ok(GEORGIA));
        // And a name that is not a family name at all is not read as one.
        let neither = a_font(&[(4, "Georgia Bold Italic")]);
        assert!(family_in(&neither).is_err());
    }

    /// A FILE THAT IS NOT A FONT IS A SENTENCE, not a panic and not a guess.
    #[test]
    fn a_file_that_will_not_parse_says_why() {
        for (bytes, expect) in [
            (b"not a font at all".to_vec(), "not a font this reader can read"),
            (b"OT".to_vec(), "too short to be a font"),
        ] {
            let e = family_in(&bytes).expect_err("this is not a font");
            assert!(e.contains(expect), "{e}");
        }
        // A real sfnt with no name table in it.
        let mut headless = 0x0001_0000u32.to_be_bytes().to_vec();
        headless.extend_from_slice(&0u16.to_be_bytes());
        headless.extend_from_slice(&[0; 6]);
        let e = family_in(&headless).expect_err("no name table");
        assert!(e.contains("no name table"), "{e}");
        // And a truncated one, which is the shape a half-copied file has.
        let whole = a_font(&[(1, "Georgia")]);
        let cut = whole[..whole.len() - 8].to_vec();
        assert!(family_in(&cut).is_err());
    }

    /// THE SCAN, on a real tree: two fonts, a file that will not parse, and a
    /// family in a folder two levels down.
    #[test]
    fn the_card_scan_reads_two_fonts_a_broken_file_and_a_nested_folder() {
        let s = scratch("scan");
        std::fs::write(s.0.join("georgia.ttf"), a_font(&[(1, "Georgia")])).unwrap();
        std::fs::write(s.0.join("georgiab.ttf"), a_font(&[(1, "Georgia")])).unwrap();
        std::fs::write(s.0.join("broken.otf"), b"this is not a font").unwrap();
        // Not a font at all, and not opened: the walk takes two suffixes.
        std::fs::write(s.0.join("README.txt"), b"drop fonts here").unwrap();
        std::fs::write(s.0.join("Amasis.pfb"), b"nor is this").unwrap();
        // Two levels down, which the shipped tree's one-level walk would miss
        // and this one must not.
        let deep = s.0.join("my fonts").join("Iowan");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("iowan.otf"), a_font(&[(16, "Iowan Old Style")])).unwrap();

        let scan = scan_card(&s.0, "");
        assert_eq!(
            scan.families,
            vec![
                CardFamily { name: GEORGIA.to_string(), files: 2 },
                CardFamily { name: "Iowan Old Style".to_string(), files: 1 },
            ]
        );
        let mut want_dirs = vec![deep.clone(), s.0.clone()];
        want_dirs.sort();
        assert_eq!(scan.dirs, want_dirs);
        assert_eq!(scan.opened, 4, "two Georgias, the broken file and the nested one");
        assert_eq!(scan.remembered, 0);
        assert_eq!(scan.refused.len(), 1, "said once, for the one file that would not parse");
        assert!(scan.refused[0].contains("broken.otf"), "{:?}", scan.refused);

        // AND THE SECOND SCAN OPENS NOTHING. The manifest answers every file,
        // including the one that failed, which is what keeps its line to once.
        let again = scan_card(&s.0, &scan.manifest);
        assert_eq!(again.families, scan.families);
        assert_eq!(again.opened, 0);
        assert_eq!(again.remembered, 4);
        assert!(again.refused.is_empty(), "the broken file is not said twice");
        assert_eq!(again.manifest, scan.manifest);

        // A FILE THAT HAS CHANGED SIZE IS READ AGAIN, which is the whole of
        // what the manifest keys on.
        std::fs::write(s.0.join("georgia.ttf"), a_font(&[(1, "Iowan Old Style")])).unwrap();
        let third = scan_card(&s.0, &scan.manifest);
        assert_eq!(third.opened, 1);
        assert_eq!(third.remembered, 3);
        assert_eq!(
            third.families,
            vec![
                CardFamily { name: GEORGIA.to_string(), files: 1 },
                CardFamily { name: "Iowan Old Style".to_string(), files: 2 },
            ]
        );
    }

    /// A card with no font folder at all is the ordinary case: an empty answer
    /// and not an error.
    #[test]
    fn a_card_with_no_fonts_folder_is_an_empty_scan() {
        let s = scratch("empty");
        let scan = scan_card(&s.0.join("nowhere"), "");
        assert!(scan.families.is_empty());
        assert!(scan.dirs.is_empty());
        assert!(scan.refused.is_empty());
        assert_eq!((scan.opened, scan.remembered), (0, 0));
        // And a folder with nothing in it but a README.
        std::fs::write(s.0.join("README.txt"), b"drop fonts here").unwrap();
        assert!(scan_card(&s.0, "").families.is_empty());
    }

    /// GEORGIA IS THE DEFAULT WHEN THE OWNER HAS IT, and Gelasio is when they
    /// do not (round 45 item 3).
    #[test]
    fn georgia_on_the_card_is_the_default_and_gelasio_is_without_it() {
        let none: Vec<CardFamily> = Vec::new();
        assert_eq!(pick_offered(READER, &none).as_deref(), Some("Gelasio"));

        let georgia = vec![CardFamily { name: GEORGIA.to_string(), files: 4 }];
        assert_eq!(pick_offered(READER, &georgia).as_deref(), Some(GEORGIA));

        // Any OTHER card family is below every shipped one: this round makes
        // Georgia the default and does not hand the default to whatever a
        // reader happened to drop on the card.
        let someone_else = vec![CardFamily { name: "Comic Neue".to_string(), files: 2 }];
        assert_eq!(pick_offered(READER, &someone_else).as_deref(), Some("Gelasio"));

        // With nothing shipped at all - which is a bench pointing
        // LIBRA2_READER_FONTS at an empty tree - the card is better than
        // nothing.
        assert_eq!(pick_offered::<&str>(&[], &someone_else).as_deref(), Some("Comic Neue"));
        assert_eq!(pick_offered::<&str>(&[], &none), None);
    }

    // --- round 45b: a collection is faces, not a file --------------------

    /// A COLLECTION IS READ FACE BY FACE, and each face is named by its own
    /// name table. Georgia off a stock Kobo is exactly this: one file called
    /// `georgia.ttf` with `ttcf` at the front of it and two fonts inside.
    #[test]
    fn every_face_of_a_collection_is_named_by_its_own_name_table() {
        let two = a_collection(&[&[(1, "Georgia")], &[(16, "Iowan Old Style")]]);
        assert_eq!(
            families_in(&two),
            Ok(vec!["Georgia".to_string(), "Iowan Old Style".to_string()])
        );
        // The file's own order, and family_in is the first of them.
        assert_eq!(family_in(&two).as_deref(), Ok(GEORGIA));

        // TWO FACES OF ONE FAMILY ARE ONE NAME. Four weights of Georgia in one
        // file are one row of the panel, not four.
        let weights = a_collection(&[&[(1, "Georgia")], &[(1, "Georgia"), (16, "Georgia")]]);
        assert_eq!(families_in(&weights), Ok(vec![GEORGIA.to_string()]));

        // A plain font is still one family and reads exactly as it did.
        let plain = a_font(&[(1, "Georgia")]);
        assert_eq!(families_in(&plain), Ok(vec![GEORGIA.to_string()]));

        // ONE BROKEN FACE DOES NOT COST THE OTHER ITS NAME.
        let mut half = a_collection(&[&[(1, "Georgia")], &[(1, "Iowan Old Style")]]);
        // Point the second font's offset at the middle of the file, where
        // there is no table directory.
        half[16..20].copy_from_slice(&30u32.to_be_bytes());
        assert_eq!(families_in(&half), Ok(vec![GEORGIA.to_string()]));

        // AND A COLLECTION WITH NOTHING READABLE IN IT IS A SENTENCE, with the
        // face it came from named, not a panic and not an empty list.
        let mut none = a_collection(&[&[(1, "Georgia")]]);
        none[12..16].copy_from_slice(&40u32.to_be_bytes());
        let e = families_in(&none).expect_err("nothing in it parses");
        assert!(e.contains("face 0 of the collection"), "{e}");

        // A header that says more fonts than the file holds offsets for. The
        // file is the bound on the count and there is no cap of this file's
        // own invention.
        let mut lying: Vec<u8> = Vec::new();
        lying.extend_from_slice(b"ttcf");
        lying.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        lying.extend_from_slice(&9u32.to_be_bytes());
        let e = families_in(&lying).expect_err("it says nine and holds no offsets at all");
        assert!(e.contains("9 fonts"), "{e}");

        // And a file that is only the tag.
        let e = families_in(b"ttcf").expect_err("a collection header and no more");
        assert!(e.contains("collection header is truncated"), "{e}");
    }

    /// THE SCAN LISTS EVERY FACE OF A COLLECTION, and remembers every one of
    /// them, so the second open costs nothing.
    #[test]
    fn the_card_scan_lists_the_families_inside_a_collection() {
        let s = scratch("collection");
        // Named .ttf and holding a collection, which is what a Kobo's own
        // georgia.ttf is once it is out of its container.
        std::fs::write(
            s.0.join("georgia.ttf"),
            a_collection(&[&[(1, "Georgia")], &[(1, "Georgia"), (16, "Georgia")]]),
        )
        .unwrap();
        // And one under the suffix a collection usually carries, with two
        // families in it.
        std::fs::write(
            s.0.join("two.ttc"),
            a_collection(&[&[(16, "Iowan Old Style")], &[(1, "Comic Neue")]]),
        )
        .unwrap();

        let scan = scan_card(&s.0, "");
        assert_eq!(
            scan.families,
            vec![
                CardFamily { name: "Comic Neue".to_string(), files: 1 },
                CardFamily { name: GEORGIA.to_string(), files: 1 },
                CardFamily { name: "Iowan Old Style".to_string(), files: 1 },
            ]
        );
        assert_eq!((scan.opened, scan.remembered), (2, 0));
        assert!(scan.refused.is_empty(), "{:?}", scan.refused);
        // The line for the two-family file carries both names.
        let line = scan
            .manifest
            .lines()
            .find(|l| l.contains("two.ttc"))
            .expect("a line for the collection");
        assert!(line.ends_with("\tIowan Old Style\tComic Neue"), "{line}");

        // And the manifest answers the second scan for both files.
        let again = scan_card(&s.0, &scan.manifest);
        assert_eq!(again.families, scan.families);
        assert_eq!((again.opened, again.remembered), (0, 2));
        assert_eq!(again.manifest, scan.manifest);
    }

    /// GEORGIA IN A COLLECTION IS STILL THE BODY FACE (round 45b item 3),
    /// which is the whole point of the round: on a device that has been
    /// through the installer, `georgia.ttf` on the card is a collection, and
    /// round 45's default has to hold through it.
    #[test]
    fn a_collection_named_georgia_is_the_default_face() {
        let s = scratch("georgia-collection");
        std::fs::write(
            s.0.join("georgia.ttf"),
            a_collection(&[&[(1, "Georgia")], &[(1, "Georgia"), (16, "Georgia")]]),
        )
        .unwrap();
        let scan = scan_card(&s.0, "");
        assert_eq!(scan.families, vec![CardFamily { name: GEORGIA.to_string(), files: 1 }]);
        assert_eq!(pick_offered(READER, &scan.families).as_deref(), Some(GEORGIA));
        assert!(offered(READER, &scan.families).iter().any(|f| f == GEORGIA));
        // And the engine is handed the directory it sits in.
        assert_eq!(scan.dirs, vec![s.0.clone()]);
    }

    /// THE LIST IS THE SHIPPED SIX AND THEN THE OWNER'S OWN, and a card family
    /// with a shipped name is not a second row.
    #[test]
    fn the_font_list_puts_the_cards_families_under_the_shipped_ones() {
        let card = vec![
            CardFamily { name: GEORGIA.to_string(), files: 4 },
            CardFamily { name: "Comic Neue".to_string(), files: 2 },
        ];
        assert_eq!(
            offered(READER, &card),
            vec![
                "Source Serif 4",
                "Cabin",
                "Zilla Slab",
                "Gelasio",
                "Crimson Pro",
                "Literata",
                GEORGIA,
                "Comic Neue",
            ]
        );
        // A card carrying a family the image already ships is one row and it
        // is the shipped one, because a book set in it is set in the file the
        // image pins.
        let clash = vec![CardFamily { name: "Gelasio".to_string(), files: 4 }];
        assert_eq!(offered(READER, &clash), READING.to_vec());
        // And the list a book's saved face is checked against is this one, so
        // a family off the card is a face a record may name.
        assert!(offered(READER, &card).iter().any(|f| f == GEORGIA));
        assert!(!offered(READER, &[]).iter().any(|f| f == GEORGIA));
    }

    /// The three suffixes a family can be read out of are opened off the card
    /// and the Type 1 pair are not: they have no name table at all, so no
    /// family name can be read out of either. The `.ttc` joined the three in
    /// round 45b, when a collection became a file this can name.
    #[test]
    fn the_card_scan_opens_only_the_suffixes_a_family_can_be_read_from() {
        for good in ["a.ttf", "a.OTF", "Georgia.ttf", "Iowan.ttc", "a.TTC"] {
            assert!(is_card_font_file(good), "{good}");
        }
        for bad in ["a.pfa", "a.pfb", "a.txt", "README", "a.ttf.bak"] {
            assert!(!is_card_font_file(bad), "{bad}");
        }
        // The engine's own list is wider still, and that has not moved.
        assert!(is_font_file("a.ttc"));
        assert!(is_font_file("a.pfb"));
    }

    /// Every row of the table is reachable and no two rows are one family.
    #[test]
    fn the_table_and_the_rank_name_the_same_families(){
        for f in FACES {
            assert!(
                RANK.contains(&f.name),
                "{} is offered by the list and has no place in the fallback order",
                f.name
            );
            assert_eq!(f.stem, f.stem.to_ascii_lowercase(), "{} matches on a lower case stem", f.name);
        }
        assert_eq!(RANK.len(), FACES.len());
        for (i, f) in FACES.iter().enumerate() {
            for g in FACES.iter().skip(i + 1) {
                assert_ne!(f.name, g.name, "{} is two rows", f.name);
                assert_ne!(f.stem, g.stem, "{} is two stems", f.name);
            }
        }
    }

    /// THE WALK, on a real tree: one level down and no deeper, which is the
    /// rule `cre_set_font_dir` follows.
    #[test]
    fn the_walk_finds_a_family_one_level_down_and_stops_there() {
        struct Scratch(std::path::PathBuf);
        impl Drop for Scratch {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let mut root = std::env::temp_dir();
        root.push(format!("libra2-fonts-walk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch");
        let scratch = Scratch(root.clone());

        // The shape the image has: a family per directory, a licence beside
        // each, and nothing at the top.
        for (dir, file) in [
            ("Gelasio", "Gelasio-Regular.ttf"),
            ("Cabin", "Cabin-Regular.ttf"),
        ] {
            let d = scratch.0.join(dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join(file), b"not really a font").unwrap();
            std::fs::write(d.join("OFL.txt"), b"a licence").unwrap();
        }
        // A file at the top, which one level also finds.
        std::fs::write(scratch.0.join("NotoSerif-Regular.ttf"), b"nor is this").unwrap();
        // And one two levels down, which it must NOT.
        let deep = scratch.0.join("Cabin").join("static");
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("Literata-Regular.ttf"), b"too deep").unwrap();
        // AND THE FALLBACK SET (round 78), one level down where the walk
        // would find it, and left out on purpose: the engine's chain, not a
        // choice.
        let fallback = scratch.0.join(FALLBACK_DIR);
        std::fs::create_dir_all(&fallback).unwrap();
        std::fs::write(fallback.join("NotoSerifHebrew.ttf"), b"not offered").unwrap();
        std::fs::write(fallback.join("OFL.txt"), b"a licence").unwrap();

        let mut found = walk(&scratch.0).expect("the walk read the tree");
        found.sort();
        assert_eq!(
            found,
            vec![
                "Cabin-Regular.ttf",
                "Gelasio-Regular.ttf",
                "NotoSerif-Regular.ttf",
                "OFL.txt",
                "OFL.txt",
            ]
        );
        assert_eq!(families(&found), vec!["Cabin", "Gelasio", "Noto Serif"]);
        assert_eq!(pick(&found), Some("Gelasio"));
        // Two levels down is not offered, which is what "one level" means.
        assert!(!found.iter().any(|f| f.starts_with("Literata")));

        // A root that is not there at all is a sentence, not a panic.
        let missing = scratch.0.join("nowhere");
        let e = walk(&missing).expect_err("a missing root is an error");
        assert!(e.contains("nowhere"), "{e}");
    }
}
