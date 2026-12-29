//! The notes on the card: what one is, what it is called, and how it is
//! written back (round 41c).
//!
//! # One file per note, and the format is Markdown
//!
//! The ruling of 6 September 2026 asked for a typed notes app and settled the
//! format with it: Markdown, one file per note, plain UTF-8 with the `.md`
//! extension, under `/mnt/onboard/libra2-linux/notes/` on the card. That is
//! the folder round 31's annotation export writes into, which is deliberate
//! and is the reason half of this file exists: an exported book's highlights
//! are a note like any other, they appear in this list, and they can be
//! edited.
//!
//! # Separate title and body
//!
//! New notes keep their title in a quoted YAML front-matter scalar. The
//! editor exposes only the body; the header and list use the title. A leading
//! Markdown H1 is still recognized in imported notes and annotation exports.
//! Read mode parses the body as Markdown in `notesread`, outside this module.
//!
//! # The section markers, and why this module knows about them
//!
//! Round 31's added section (6 September 2026): an export keeps its own part
//! of a file between two Markdown comment markers, rewrites only what lies
//! between them, and leaves anything typed above or below in place. This side
//! of that bargain is two rules and both are here:
//!
//!   1. A file with markers in it is a NOTE. It is `.md` under the folder and
//!      nothing about it is special to this app.
//!   2. Nothing here disturbs them. A note is written back WHOLE, out of the
//!      buffer the reader typed into, and a note the reader has not changed is
//!      not written at all - so a file this app opened and closed is the same
//!      bytes it was, markers included.
//!
//! [`is_comment_line`] is what keeps a marker out of a note's title and out of
//! the line under it, which is the only other way this app could touch them:
//! by showing a reader `<!-- ... -->` where the title of their book should be.
//!
//! # Why it is under `src/notes/` and declared by the launcher
//!
//! `libra2-ui/src/browse.rs`'s reason, said again: `libra2-launcher/src/lib.rs` declares it by
//! path and calls none of it, so the crate's ordinary `cargo test` walks the
//! slug, the title rule, the naming and the save on any machine with no app
//! built and no panel anywhere. Link-time dead code elimination takes all of
//! it back out of the shipped launcher.

use std::path::{Path, PathBuf};

/// Where the notes live, and it is round 31's own folder.
///
/// One folder for the notes a reader types and the annotations the reader
/// exports, because they are the same kind of thing and a device with two
/// notes folders on it is a device where a reader cannot find their notes.
pub const FOLDER: &str = "/mnt/onboard/libra2-linux/notes";

/// The extension, without its dot.
pub const EXT: &str = "md";

/// And with it. Named once, because the rename sheet puts it back on.
pub const DOT_EXT: &str = ".md";

/// How many characters of a slugged first line become a file name.
///
/// Forty, from the brief. It is a bound on the NAME and not on the note: the
/// first line may be as long as the reader likes and the whole of it is the
/// title in the list. What forty buys is a name that fits a listing on a
/// computer and a card that can be read by a person scrolling it.
pub const SLUG_MAX: usize = 40;

/// The markers round 31's export writes round its own section.
///
/// Declared here rather than in the reader, because THIS is the side that must
/// not disturb them and a constant in the module that only writes them would
/// be a constant this app could not be tested against. The reader takes these
/// when round 31 lands.
pub const EXPORT_BEGIN: &str = "<!-- libra2:annotations:begin -->";
pub const EXPORT_END: &str = "<!-- libra2:annotations:end -->";

/// What the list and the editor's top bar call a note with nothing in it yet.
pub const UNTITLED: &str = "Untitled note";

/// One note, as a row of the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    /// The file name, with its extension. The identity of the note.
    pub name: String,
    /// The first line, or the file name without its extension when there is
    /// no first line. Where a book's title sits.
    pub title: String,
    /// The first line of body text under it. Where a book's author sits.
    pub line: String,
    /// Seconds since the epoch, or 0 when the card would not say.
    pub mtime: i64,
    pub size: u64,
}

impl Note {
    /// What makes this the same note, seconds later.
    ///
    /// `files::FileId`, so the rename and the delete take the same
    /// stale-identity refusal every other listing on this device takes: the
    /// panel holds its last frame with no power behind it, so a list can be
    /// minutes old before it is tapped and the card can be written over USB in
    /// the meantime.
    pub fn id(&self) -> crate::files::FileId {
        crate::files::FileId { size: self.size, mtime: self.mtime }
    }

    /// The date on the right of the row, in the caps register.
    ///
    /// `files::fmt_date`, which is this device's one date formatter: a second
    /// one here would be a second answer to what day it is.
    pub fn modified(&self) -> String {
        crate::files::fmt_date(self.mtime)
    }
}

/// Is this the name of a note?
///
/// `.md`, case folded because the card is vfat and cannot tell `.MD` from
/// `.md`, and not a dot file: `list` hides those everywhere else on this
/// device and a note that could only be seen here would be a note the Files
/// app says is not there.
pub fn is_note_name(name: &str) -> bool {
    if name.starts_with('.') {
        return false;
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) => !stem.is_empty() && ext.eq_ignore_ascii_case(EXT),
        None => false,
    }
}

/// The file name without its extension.
pub fn stem_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    }
}

/// Put the extension back on a name the reader typed.
///
/// The brief's own rule: a rename keeps `.md`. A reader renaming `groceries`
/// to `shopping` has not asked for a file their computer cannot open, and a
/// reader who types the extension themselves is not given two of them.
pub fn with_ext(typed: &str) -> String {
    let typed = typed.trim();
    if is_note_name(typed) {
        typed.to_string()
    } else {
        format!("{typed}{DOT_EXT}")
    }
}

/// Is this line nothing but an HTML comment?
///
/// Round 31's two markers are, and so is anything else a Markdown writer uses
/// a comment for. Such a line is skipped when a note's title and the line
/// under it are chosen, which is the whole of what this app does about the
/// markers: it does not disturb them and it does not put them on the glass
/// where a title belongs.
pub fn is_comment_line(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 7 && t.starts_with("<!--") && t.ends_with("-->")
}

/// A line with nothing on it, or a comment. Neither is a title and neither is
/// a line of body text.
fn is_furniture(line: &str) -> bool {
    line.trim().is_empty() || is_comment_line(line)
}

/// The Markdown heading marks off the front of a line. See the header.
fn without_heading_marks(line: &str) -> &str {
    line.trim().trim_start_matches('#').trim_start()
}

/// The first line of the file that is neither blank nor a comment.
pub fn title_line(text: &str) -> Option<&str> {
    text.lines().find(|l| !is_furniture(l))
}

/// Use explicit metadata first, then an imported heading/first line, then
/// the file name. Editing body text does not rename a new InkHub note.
pub fn title_of(text: &str, file_name: &str) -> String {
    if let Some((_,_,_,title)) = metadata(text) { return title; }
    match title_line(text).map(without_heading_marks) {
        Some(t) if !t.is_empty() => t.to_string(),
        _ => stem_of(file_name).to_string(),
    }
}

/// Only our single-line YAML title scalar is interpreted. Other properties in
/// the front matter are retained byte-for-byte when that title is changed.
fn metadata(text: &str) -> Option<(usize, usize, usize, String)> {
    let mut lines = text.split_inclusive('\n');
    let first = lines.next()?;
    if first.trim_end() != "---" { return None; }
    let mut offset = first.len();
    let mut title = None;
    for line in lines {
        if line.trim_end() == "---" {
            let end = offset + line.len();
            return title.map(|(a,b,t)| (a,b,end,t));
        }
        if let Some(value) = line.trim_end().strip_prefix("title: '").and_then(|s| s.strip_suffix('\'')) {
            title = Some((offset,offset+line.len(),value.replace("''", "'")));
        }
        offset += line.len();
    }
    None
}

/// A legacy leading H1 remains a title, but is no longer shown twice.
fn heading(text: &str) -> Option<(usize, usize)> {
    let mut offset = 0;
    for line in text.split_inclusive('\n') {
        if is_furniture(line) { offset += line.len(); continue; }
        return line.trim_start().starts_with("# ").then_some((offset,offset+line.len()));
    }
    None
}

pub fn body_offset(text: &str) -> usize {
    let mut offset = metadata(text).map(|(_,_,end,_)| end)
        .or_else(|| heading(text).map(|(_,end)| end)).unwrap_or(0);
    if offset != 0 {
        while let Some(rest) = text[offset..].strip_prefix("\r\n").or_else(|| text[offset..].strip_prefix('\n')) {
            offset = text.len() - rest.len();
        }
    }
    offset
}

pub fn body(text: &str) -> &str { &text[body_offset(text)..] }

/// Blank title metadata rather than shifting task source-line numbers.
pub fn reading_text(text: &str) -> String {
    let offset = body_offset(text);
    format!("{}{}", "\n".repeat(text[..offset].bytes().filter(|b| *b == b'\n').count()), &text[offset..])
}

pub fn with_title(text: &str, title: &str) -> Result<String, &'static str> {
    let title = title.trim();
    if title.is_empty() || title.chars().any(char::is_control) {
        return Err("Enter a title on one line.");
    }
    let scalar = title.replace('\'', "''");
    if let Some((start,end,_,_)) = metadata(text) {
        let newline = if text[start..end].ends_with("\r\n") { "\r\n" } else { "\n" };
        return Ok(format!("{}title: '{scalar}'{newline}{}", &text[..start], &text[end..]));
    }
    let content = if let Some((start,_)) = heading(text) {
        // Keep export-marker comments preceding a legacy heading.
        format!("{}{}", &text[..start], body(text))
    } else { text.to_string() };
    Ok(format!("---\ntitle: '{scalar}'\n---\n\n{content}"))
}

pub fn empty_note() -> String { with_title("", UNTITLED).expect("the default title is valid") }

/// The first line of body text under the title. Empty when there is none.
pub fn body_line(text: &str) -> String {
    if metadata(text).is_some() {
        return body(text).lines().find(|l| !is_furniture(l)).unwrap_or("").to_string();
    }
    let mut lines = text.lines().filter(|l| !is_furniture(l));
    lines.next();
    lines.next().map(|l| without_heading_marks(l).to_string()).unwrap_or_default()
}

/// The first line, slugged.
///
/// Lower case, letters and digits kept, everything else a hyphen, runs of
/// hyphens folded to one, and no hyphen at either end. At most [`SLUG_MAX`]
/// CHARACTERS, counted in characters and not in bytes: two of the keyboard's
/// six layers do nothing but produce accented letters, and a byte count would
/// cut one of them in half.
///
/// Letters are `char::is_alphanumeric` rather than ASCII, because a reader
/// whose notes are in French should get `resume` spelled with its accents and
/// not a file called `r-sum-`. vfat stores them.
pub fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut pending_hyphen = false;
    for ch in without_heading_marks(title).chars() {
        if ch.is_alphanumeric() {
            if pending_hyphen && !out.is_empty() {
                out.push('-');
            }
            pending_hyphen = false;
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            if out.chars().count() >= SLUG_MAX {
                break;
            }
        } else {
            pending_hyphen = true;
        }
    }
    // The break above can leave the count one over when a capital folds to two
    // characters, so it is trimmed here rather than trusted there.
    let out: String = out.chars().take(SLUG_MAX).collect();
    out.trim_matches('-').to_string()
}

/// What a note with no first line is called: `note-YYYY-MM-DD-HHMM`.
///
/// UTC, because this device is UTC (`files::fmt_date` says so at greater
/// length) and because a file name that changed with a timezone setting would
/// be a file that moved when a reader flew somewhere.
pub fn stamp_stem(secs: i64) -> String {
    let (y, m, d) = crate::files::civil_from_days(secs.div_euclid(86_400));
    let in_day = secs.rem_euclid(86_400);
    let (hh, mm) = (in_day / 3600, (in_day % 3600) / 60);
    format!("note-{y:04}-{m:02}-{d:02}-{hh:02}{mm:02}")
}

/// A name nothing in `taken` already has, by adding `-2`, `-3` and so on.
///
/// Case folded, because the card is vfat and cannot tell `Note.md` from
/// `note.md`. There is no cap on the number: a reader with four hundred notes
/// called the same thing gets `-400`, which is a worse name than the one they
/// typed and is still their note rather than a refusal.
pub fn unique_name(stem: &str, taken: &[String]) -> String {
    let free = |candidate: &str| {
        !taken.iter().any(|t| t.eq_ignore_ascii_case(candidate))
    };
    let first = format!("{stem}{DOT_EXT}");
    if free(&first) {
        return first;
    }
    let mut n = 2u64;
    loop {
        let candidate = format!("{stem}-{n}{DOT_EXT}");
        if free(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// What a new note is called, from its own first line.
///
/// The brief's three rules in one function: the first line slugged, the
/// stamped name when there is no first line to slug, and `-2`, `-3` for a
/// clash. `now` is seconds since the epoch and `taken` is what is in the
/// folder already.
pub fn file_name_for(text: &str, now: i64, taken: &[String]) -> String {
    let stem = slug(&title_of(text, ""));
    let stem = if stem.is_empty() { stamp_stem(now) } else { stem };
    unique_name(&stem, taken)
}

/// Read one note off the card.
pub fn read(dir: &Path, name: &str) -> std::io::Result<String> {
    std::fs::read_to_string(dir.join(name))
}

/// The temporary file a save is written to before it is renamed into place.
///
/// A DOT FILE AND NOT A `.md`, so it is invisible twice over: this app lists
/// only `.md` and the Files app hides dot files, so a save interrupted by a
/// flat battery leaves nothing on the card a reader has to wonder about.
pub fn temp_name(name: &str) -> String {
    format!(".{name}.tmp")
}

/// Write a note back, whole, and rename it into place.
///
/// # Why it is written whole
///
/// A note is a page of text and there is no edit this app can make that is
/// smaller than the file: an insertion in the first paragraph moves every byte
/// after it. So there is nothing to be gained by writing part of one, and
/// writing part of one is how a file comes to hold half of two versions.
///
/// # Why it is renamed into place
///
/// `rename(2)` inside a filesystem is atomic. The card is vfat, it is pulled
/// out of a running device by hand, and this write happens on a two second
/// pause while the reader is still typing - so the file that is being replaced
/// must never be the file that is open for writing. Either the old note is
/// there or the new one is; there is no moment at which a reader's note is
/// half a note.
///
/// # And why nothing is added to it
///
/// Not a trailing newline, not a normalised line ending, nothing. The bytes
/// written are the buffer's own bytes, which is what makes round 31's markers
/// safe: a file this app opened and did not change is the file it was.
pub fn save(dir: &Path, name: &str, text: &str) -> Result<(), String> {
    let tmp = dir.join(temp_name(name));
    if let Err(e) = std::fs::write(&tmp, text.as_bytes()) {
        say!("libra2-notes: cannot write {}: {e}", tmp.display());
        return Err(format!("That note could not be saved: {e}"));
    }
    if let Err(e) = std::fs::rename(&tmp, dir.join(name)) {
        say!("libra2-notes: cannot rename {} into place: {e}", tmp.display());
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("That note could not be saved: {e}"));
    }
    Ok(())
}

/// Every note in the folder, newest first.
///
/// SORT: MODIFIED, NEWEST FIRST, which is the brief's own and is the only
/// order a notes list wants: the note a reader is looking for is nearly always
/// the one they last touched. The tie-break is the name, folded, so two notes
/// written in the same vfat two-second tick have a stable order rather than
/// whatever `readdir` said this time.
///
/// A file dropped into the folder by hand appears here, because this is a
/// directory read and not an index: that is the brief's own requirement and it
/// is true by construction rather than by a rule.
pub fn list(dir: &Path) -> std::io::Result<Vec<Note>> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir)? {
        let e = match e {
            Ok(e) => e,
            Err(err) => {
                say!("libra2-notes: unreadable entry in {}: {err}", dir.display());
                continue;
            }
        };
        let Some(name) = e.file_name().to_str().map(|s| s.to_string()) else {
            say!("libra2-notes: skipping a name in {} that is not valid UTF-8", dir.display());
            continue;
        };
        if !is_note_name(&name) {
            continue;
        }
        let Ok(md) = e.metadata() else {
            say!("libra2-notes: cannot stat {name} in {}", dir.display());
            continue;
        };
        if md.is_dir() {
            continue;
        }
        // A note that is not UTF-8 is a file somebody else wrote. It is listed
        // with its file name as its title rather than skipped, because it is
        // in the folder and a list that quietly left it out would be a list
        // that lies about the card.
        let text = std::fs::read_to_string(dir.join(&name)).unwrap_or_default();
        out.push(Note {
            title: title_of(&text, &name),
            line: body_line(&text),
            name,
            mtime: mtime_secs(&md),
            size: md.len(),
        });
    }
    sort(&mut out);
    Ok(out)
}

/// Newest first, then by name.
pub fn sort(notes: &mut [Note]) {
    notes.sort_by(|a, b| {
        b.mtime.cmp(&a.mtime).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
}

/// Seconds since the epoch out of a `Metadata`, or 0 when it would not say.
///
/// `libra2-ui/src/files.rs`'s own, written here because that one is private to it and a
/// two-line helper is not worth widening another module's surface for.
fn mtime_secs(md: &std::fs::Metadata) -> i64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// The folder, made if it is not there.
///
/// Loud on failure and not fatal: a card that will not take the folder is a
/// card with nothing on it to list, and the page says so rather than the app
/// refusing to open.
pub fn ensure_folder(dir: &Path) -> Result<(), String> {
    if dir.is_dir() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|e| {
        say!("libra2-notes: cannot make {}: {e}", dir.display());
        format!("The notes folder could not be made: {e}")
    })
}

/// Where the notes are, from the contract's variable when it is set.
///
/// `LIBRA2_NOTES_DIR` lets device ports and test harnesses select their storage.
/// Reader annotation exports use the same folder.
pub fn folder() -> PathBuf {
    libra2_ui::annotexport::folder()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_is_a_dot_md_that_is_not_a_dot_file() {
        assert!(is_note_name("groceries.md"));
        assert!(is_note_name("The Riddle of the Sands - Erskine Childers.MD"));
        assert!(!is_note_name(".hidden.md"), "a dot file is hidden everywhere else too");
        assert!(!is_note_name("groceries.txt"));
        assert!(!is_note_name("groceries"));
        assert!(!is_note_name(".md"), "an extension with no stem is not a name");
        // The temporary file a save writes is invisible twice over.
        assert!(!is_note_name(&temp_name("groceries.md")));
    }

    #[test]
    fn the_title_is_the_first_line_and_the_file_name_when_there_is_none() {
        assert_eq!(title_of("Milk, bread, tea\nand jam\n", "groceries.md"), "Milk, bread, tea");
        assert_eq!(title_of("", "groceries.md"), "groceries");
        assert_eq!(title_of("\n\n\n", "groceries.md"), "groceries");
        // One character of Markdown, and only for the title. See the header.
        assert_eq!(title_of("# The Riddle of the Sands\n", "x.md"), "The Riddle of the Sands");
        assert_eq!(title_of("### Chapter three\n", "x.md"), "Chapter three");
        assert_eq!(title_of("###\n", "x.md"), "x", "marks alone are not a title");
    }

    #[test]
    fn the_line_under_it_is_the_first_line_of_body_text() {
        assert_eq!(body_line("Milk, bread, tea\nand jam\n"), "and jam");
        assert_eq!(body_line("Milk, bread, tea\n\n\nand jam\n"), "and jam");
        assert_eq!(body_line("Milk, bread, tea\n"), "", "a note of one line has none");
        assert_eq!(body_line(""), "");
    }

    #[test]
    fn round_31_s_markers_are_never_the_title_and_never_the_line_under_it() {
        // The whole of what this app does about the export's markers, as an
        // assertion: a reader must never be shown `<!-- ... -->` where the
        // title of their book should be.
        let exported = format!(
            "{EXPORT_BEGIN}\n# The Riddle of the Sands\nErskine Childers\n\
             \n> A chapter one highlight.\n{EXPORT_END}\n"
        );
        assert!(is_comment_line(EXPORT_BEGIN));
        assert!(is_comment_line(EXPORT_END));
        assert!(is_comment_line("  <!-- anything at all -->  "));
        assert!(!is_comment_line("<!-- an unclosed comment"));
        assert!(!is_comment_line("Milk, bread, tea"));
        assert_eq!(title_of(&exported, "riddle.md"), "The Riddle of the Sands");
        assert_eq!(body_line(&exported), "Erskine Childers");
    }

    #[test]
    fn the_slug_is_the_first_line_in_lower_case_with_hyphens_between_the_words() {
        assert_eq!(slug("Milk, bread and tea"), "milk-bread-and-tea");
        assert_eq!(slug("# The Riddle of the Sands"), "the-riddle-of-the-sands");
        assert_eq!(slug("   spaces   everywhere   "), "spaces-everywhere");
        assert_eq!(slug("!!!"), "", "a line with no letters in it slugs to nothing");
        assert_eq!(slug(""), "");
        assert_eq!(slug("Résumé, corrigé"), "résumé-corrigé", "vfat stores them");
        assert_eq!(slug("2048 and 12 + 3"), "2048-and-12-3");
    }

    #[test]
    fn a_slug_is_at_most_forty_characters_and_never_ends_on_a_hyphen() {
        let long = "The quick brown fox jumps over the lazy dog and keeps going";
        let s = slug(long);
        assert!(s.chars().count() <= SLUG_MAX, "{s:?} is {} characters", s.chars().count());
        assert!(!s.ends_with('-'), "{s:?}");
        assert!(!s.starts_with('-'), "{s:?}");
        assert_eq!(s, "the-quick-brown-fox-jumps-over-the-lazy");
        // Counted in CHARACTERS, so an accented line is not cut mid-letter.
        let accented = "ÉÉÉÉÉÉÉÉÉÉ ÉÉÉÉÉÉÉÉÉÉ ÉÉÉÉÉÉÉÉÉÉ ÉÉÉÉÉÉÉÉÉÉ ÉÉÉÉ";
        let s = slug(accented);
        assert!(s.chars().count() <= SLUG_MAX, "{s:?} is {} characters", s.chars().count());
    }

    #[test]
    fn a_note_with_no_first_line_is_named_after_the_minute_it_was_made() {
        // 2026-09-06T14:35:00Z.
        assert_eq!(stamp_stem(1_788_705_300), "note-2026-09-06-1435");
        assert_eq!(file_name_for("", 1_788_705_300, &[]), "note-2026-09-06-1435.md");
        assert_eq!(file_name_for("\n\n", 1_788_705_300, &[]), "note-2026-09-06-1435.md");
        // And a file that is nothing but the export's markers, which is a real
        // shape: it has no line of its own, so it is stamped.
        let markers = format!("{EXPORT_BEGIN}\n{EXPORT_END}\n");
        assert_eq!(file_name_for(&markers, 1_788_705_300, &[]), "note-2026-09-06-1435.md");
    }

    #[test]
    fn a_clash_gets_two_then_three_and_there_is_no_cap_on_it() {
        let taken: Vec<String> = vec!["groceries.md".into(), "groceries-2.md".into()];
        assert_eq!(unique_name("groceries", &taken), "groceries-3.md");
        assert_eq!(unique_name("shopping", &taken), "shopping.md");
        // Case folded, because the card is vfat.
        let taken: Vec<String> = vec!["GROCERIES.MD".into()];
        assert_eq!(unique_name("groceries", &taken), "groceries-2.md");
        // A hundred of them, which is a bound nothing here imposes.
        let taken: Vec<String> = std::iter::once("n.md".to_string())
            .chain((2..=100).map(|i| format!("n-{i}.md")))
            .collect();
        assert_eq!(unique_name("n", &taken), "n-101.md");
    }

    #[test]
    fn the_name_of_a_new_note_is_its_own_first_line() {
        assert_eq!(file_name_for("Milk, bread and tea\n", 0, &[]), "milk-bread-and-tea.md");
        let taken = vec!["milk-bread-and-tea.md".to_string()];
        assert_eq!(file_name_for("Milk, bread and tea\n", 0, &taken), "milk-bread-and-tea-2.md");
    }

    #[test]
    fn a_rename_keeps_the_extension_and_never_doubles_it() {
        assert_eq!(with_ext("shopping"), "shopping.md");
        assert_eq!(with_ext("shopping.md"), "shopping.md");
        assert_eq!(with_ext("shopping.MD"), "shopping.MD");
        assert_eq!(with_ext("  shopping  "), "shopping.md");
        assert_eq!(with_ext("notes.for.later"), "notes.for.later.md");
    }

    #[test]
    fn the_list_is_newest_first_with_the_name_as_the_tie_break() {
        let note = |name: &str, mtime: i64| Note {
            name: name.to_string(),
            title: name.to_string(),
            line: String::new(),
            mtime,
            size: 0,
        };
        let mut v = vec![note("b.md", 10), note("c.md", 30), note("a.md", 10)];
        sort(&mut v);
        let names: Vec<&str> = v.iter().map(|n| n.name.as_str()).collect();
        assert_eq!(names, ["c.md", "a.md", "b.md"]);
    }

    // --- the round trip, on a scratch directory ------------------------------

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-notes-test-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch");
            Scratch(p)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reader_exports_open_in_notes_and_keep_user_additions() {
        let s = Scratch::new("reader-export");
        let id = "a".repeat(64);
        let path = libra2_ui::annotexport::write(&s.0, &id, "Book", "Author", &[]).unwrap();
        let name = path.file_name().unwrap().to_str().unwrap();
        let text = read(&s.0, name).unwrap();
        assert_eq!(title_of(&text, name), "Book");
        assert_eq!(body_line(&text), "Author");
        let edited = format!("{text}\nMy own thoughts.\n");
        save(&s.0, name, &edited).unwrap();
        assert_eq!(libra2_ui::annotexport::write(&s.0, &id, "Book", "Author", &[]).unwrap(), path);
        assert!(read(&s.0, name).unwrap().ends_with("\nMy own thoughts.\n"));
    }

    #[test]
    fn a_note_is_written_whole_and_renamed_into_place() {
        let s = Scratch::new("save");
        let body = "Milk, bread and tea\nand jam\n";
        save(&s.0, "groceries.md", body).expect("the save");
        assert_eq!(read(&s.0, "groceries.md").expect("the read"), body);
        // And nothing is left behind: the temporary file was renamed, not
        // copied, so there is no half a note on the card.
        assert!(!s.0.join(temp_name("groceries.md")).exists());
        let left: Vec<String> = std::fs::read_dir(&s.0)
            .expect("the folder")
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(|n| n.to_string()))
            .collect();
        assert_eq!(left, vec!["groceries.md".to_string()]);
    }

    #[test]
    fn a_file_with_the_export_s_markers_in_it_survives_a_round_trip_byte_for_byte() {
        // Round 31's own bargain, from this side: a note the reader opened and
        // did not change is the file it was. The bytes are asserted rather
        // than the shape, because "did not disturb the markers" means exactly
        // that.
        let s = Scratch::new("markers");
        let text = format!(
            "My own words above the export.\n\n{EXPORT_BEGIN}\n# The Riddle of the Sands\n\
             Erskine Childers\n\n> A chapter one highlight.\n{EXPORT_END}\nAnd below it.\n"
        );
        std::fs::write(s.0.join("riddle.md"), text.as_bytes()).expect("the fixture");
        let read_back = read(&s.0, "riddle.md").expect("the read");
        assert_eq!(read_back, text);
        save(&s.0, "riddle.md", &read_back).expect("the save");
        let after = std::fs::read(s.0.join("riddle.md")).expect("the bytes");
        assert_eq!(after, text.as_bytes(), "the markers were disturbed");

        // And an edit ABOVE the markers leaves everything between them alone,
        // which is the other half of the bargain.
        let edited = read_back.replace("My own words above the export.", "Mine, edited.");
        save(&s.0, "riddle.md", &edited).expect("the second save");
        let after = read(&s.0, "riddle.md").expect("the read");
        let section = |t: &str| {
            let a = t.find(EXPORT_BEGIN).expect("the begin marker");
            let b = t.find(EXPORT_END).expect("the end marker") + EXPORT_END.len();
            t[a..b].to_string()
        };
        assert_eq!(section(&after), section(&text));
        assert!(after.contains("Mine, edited."));
        assert!(after.ends_with("And below it.\n"));
    }

    #[test]
    fn a_file_dropped_in_by_hand_appears_in_the_list() {
        // The brief's own requirement, and it is true by construction: this is
        // a directory read and not an index, so there is nothing to notice a
        // new file.
        let s = Scratch::new("dropped");
        std::fs::write(s.0.join("dropped.md"), b"Dropped in over USB\nby hand\n").expect("write");
        std::fs::write(s.0.join("not-a-note.txt"), b"ignored").expect("write");
        std::fs::write(s.0.join(".hidden.md"), b"ignored").expect("write");
        let notes = list(&s.0).expect("the listing");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert_eq!(notes[0].name, "dropped.md");
        assert_eq!(notes[0].title, "Dropped in over USB");
        assert_eq!(notes[0].line, "by hand");
        assert!(notes[0].size > 0);
    }

    #[test]
    fn the_folder_is_made_when_it_is_not_there_and_saying_so_costs_nothing() {
        let s = Scratch::new("folder");
        let sub = s.0.join("notes");
        assert!(!sub.is_dir());
        ensure_folder(&sub).expect("the folder");
        assert!(sub.is_dir());
        ensure_folder(&sub).expect("and again, which is a no-op");
    }
}

#[cfg(test)]
mod title_edit_tests {
    use super::*;
    #[test]
    fn changing_a_title_preserves_prose_and_export_markers() {
        let body = "A first paragraph\n\n<!-- libra2:annotations:begin -->\n- a highlight\n<!-- libra2:annotations:end -->\n";
        let titled = with_title(body, "A separate title").unwrap();
        assert_eq!(titled, format!("---\ntitle: 'A separate title'\n---\n\n{body}"));
        let renamed = with_title(&titled, "Café 123").unwrap();
        assert_eq!(renamed, format!("---\ntitle: 'Café 123'\n---\n\n{body}"));
        assert_eq!(title_of(&renamed, "old-filename.md"), "Café 123");
        assert!(with_title(body, " ").is_err());
        assert!(with_title(body, "one\ntwo").is_err());
        assert_eq!(with_title("# Old\r\nBody\r\n", "New").unwrap(), "---\ntitle: 'New'\n---\n\nBody\r\n");
    }
}

#[cfg(test)]
mod document_tests {
    use super::*;
    #[test]
    fn title_metadata_is_separate_from_body_and_quotes_round_trip() {
        let text=with_title("Body 123\n- [ ] Keep task\n", "Ada's: notes").unwrap();
        assert_eq!(title_of(&text,""),"Ada's: notes");
        assert_eq!(body(&text),"Body 123\n- [ ] Keep task\n");
        assert_eq!(body_line(&text),"Body 123");
        assert_eq!(text.lines().count(),reading_text(&text).lines().count());
        assert!(!reading_text(&text).contains("Ada"));
        let extra=text.replacen("---\n", "---\ntags: [work]\n",1);
        assert!(with_title(&extra,"Changed").unwrap().contains("tags: [work]"));
        assert_eq!(body(&with_title(&extra,"Changed").unwrap()),body(&extra));
    }
    #[test]
    fn legacy_heading_can_be_hidden_without_modifying_the_file() {
        let text="<!-- export -->\r\n# Old title\r\n\r\nParagraph\r\n";
        let offset=body_offset(text);
        assert_eq!(body(text),"Paragraph\r\n");
        assert_eq!(format!("{}{}",&text[..offset],body(text)),text);
        let changed=with_title(text,"Separate").unwrap();
        assert!(changed.contains("<!-- export -->"));
        assert!(!changed.contains("# Old title"));
    }
}
