//! KOReader's own sidecar for a book, read and written in place.
//!
//! Round 30. The two readers on this card share a position through the sync
//! server when somebody has logged in, and through this file when nobody has:
//! a device with no network, or a reader who does not want an account, still
//! gets to put KOReader down and pick this one up.
//!
//! # What the file is
//!
//! `docs/reader-survey/koreader-as-shipped.md` says where KOReader keeps its
//! state; `frontend/docsettings.lua` says exactly what the name is. For a book
//! at `/mnt/onboard/books/Middlemarch.epub` and KOReader's default
//! `document_metadata_folder` of `doc`, the sidecar is
//!
//! ```text
//! /mnt/onboard/books/Middlemarch.sdr/metadata.epub.lua
//! ```
//!
//! and it is a Lua table written by `util.writeToFile(dump(data, nil, true),
//! path, true, true, ...)`, which is
//!
//! ```text
//! -- /mnt/onboard/books/Middlemarch.sdr/metadata.epub.lua
//! return {
//!     ["last_xpointer"] = "/body/DocFragment[7]/body/div/p[3]/text()[1].0",
//!     ["percent_finished"] = 0.3271,
//!     ["cre_dom_version"] = 20200824,
//! }
//! ```
//!
//! Two of its keys are this round's, and `ReaderRolling:onSaveSettings` writes
//! both of them: `last_xpointer`, which is the crengine xpointer this reader
//! keeps in its own `.pos`, and `percent_finished`.
//!
//! The version is obtained from the loaded engine document, not inferred from
//! a release date. An xpointer is meaningful only with its DOM version.
//! reMarkables use KOReader's private `docsettings` directory; Kobo retains
//! its adjacent sidecars. Existing private metadata takes precedence.
//!
//! # Preserve existing metadata
//!
//! That file is a reader's KOReader library: their bookmarks, their
//! highlights, their per-book typography, the page they were on, and about
//! forty other keys. This module puts two values into it and leaves every byte
//! of the rest exactly where it was, because the alternative - composing the
//! file from what we know - would throw a reader's annotations away the first
//! time they opened a book in the other reader.
//!
//! So: the file is read as TEXT, the two lines are replaced or inserted, and
//! it is written whole and renamed. A new file contains the position, DOM
//! version and document path. Existing files with an unknown or different
//! DOM version are left for KOReader to migrate. Nothing here executes Lua.
//! A top level key in that format is a line of exactly four
//! spaces, `["name"] = `, the value, and a comma; a nested one is indented
//! deeper; so the two are told apart by counting the spaces, which is a rule
//! about the writer that produced the file rather than a guess about Lua.
//!
//! **A file this cannot understand is left alone and said so.** A sidecar
//! whose shape is not the one above - somebody's hand edit, a future KOReader,
//! a half-written file - is not rewritten on a guess. The two readers then
//! share nothing through it, which is exactly where they were before this
//! round, and the log says why.
//!
//! # It imports nothing
//!
//! `libra2-reader/tests/reader-pure.rs`'s rule: std and no more, so the whole of it runs
//! under an ordinary `cargo test` with no engine, no panel and no card.

use std::path::{Path, PathBuf};

/// The position keys, and the DOM version that defines their interpretation.
pub const KEY_XPOINTER: &str = "last_xpointer";
pub const KEY_PERCENT: &str = "percent_finished";
pub const KEY_DOM_VERSION: &str = "cre_dom_version";
/// KOReader's own record of which book the sidecar is about. Written when this
/// module has to create one, and never touched in a file that has one.
pub const KEY_DOC_PATH: &str = "doc_path";

/// What one indent is in `frontend/dump.lua`: `indent_prefix = "    "`.
pub const INDENT: &str = "    ";

/// The suffix of the directory beside a book.
pub const SIDECAR_DIR_SUFFIX: &str = ".sdr";

/// The sidecar directory for a book, `DocSettings:getSidecarDir` with
/// KOReader's default location.
///
/// The Lua is `doc_path:match("(.*)%.") or doc_path`, and it is greedy: it cuts
/// at the LAST dot in the whole path, not in the file name. That is reproduced
/// rather than improved, because the point of this file is to name the
/// directory KOReader names.
pub fn sidecar_dir(book: &Path) -> PathBuf {
    let path = book.to_string_lossy();
    let stem = match path.rfind('.') {
        Some(i) => &path[..i],
        None => path.as_ref(),
    };
    PathBuf::from(format!("{stem}{SIDECAR_DIR_SUFFIX}"))
}

/// `DocSettings.getSidecarFilename`: `metadata.<suffix>.lua`, where the suffix
/// is everything after the last dot in the whole path, or `_` when there is
/// none.
pub fn sidecar_name(book: &Path) -> String {
    let path = book.to_string_lossy();
    let suffix = match path.rfind('.') {
        Some(i) if i + 1 < path.len() => &path[i + 1..],
        _ => "_",
    };
    format!("metadata.{suffix}.lua")
}

/// The sidecar itself.
pub fn sidecar_file(book: &Path) -> PathBuf {
    let root = std::env::var_os("INKHUB_REMARKABLE_ROOT").map(PathBuf::from);
    sidecar_file_in(book, root.as_deref())
}

fn sidecar_file_in(book: &Path, root: Option<&Path>) -> PathBuf {
    let adjacent = sidecar_dir(book).join(sidecar_name(book));
    // Match KOReader's private 'dir' policy on the reMarkables. Read an
    // existing adjacent record until the private one exists; never create
    // two competing records on a new book. Kobo keeps its card policy.
    if let (Some(root), Ok(relative)) = (root, adjacent.strip_prefix("/")) {
        let private = root.join("data/apps/koreader/docsettings").join(relative);
        if private.exists() || !adjacent.exists() { return private; }
    }
    adjacent
}

/// What KOReader last recorded about a book, as far as this round cares.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Sidecar {
    pub xpointer: Option<String>,
    pub percent: Option<f64>,
}

impl Sidecar {
    pub fn is_empty(&self) -> bool {
        self.xpointer.is_none() && self.percent.is_none()
    }
}

/// Read the two keys out of a sidecar's text.
pub fn parse(text: &str) -> Sidecar {
    let mut out = Sidecar::default();
    for line in text.lines() {
        let Some((key, value)) = top_level_pair(line) else { continue };
        if key == KEY_XPOINTER {
            out.xpointer = lua_string(value);
        } else if key == KEY_PERCENT {
            out.percent = value.trim_end_matches(',').trim().parse::<f64>().ok();
        }
    }
    out
}

/// A top level `["key"] = value,` line, split into the two halves.
///
/// EXACTLY ONE INDENT, which is what makes it top level: a `["page"]` inside
/// somebody's bookmark list is indented deeper and is about a bookmark, not
/// about the book.
fn top_level_pair(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(INDENT)?;
    if rest.starts_with(' ') || rest.starts_with('\t') {
        return None;
    }
    let rest = rest.strip_prefix("[\"")?;
    let end = rest.find("\"]")?;
    let key = &rest[..end];
    let value = rest[end + 2..].trim_start().strip_prefix('=')?.trim();
    Some((key, value))
}

/// A Lua string literal as `string.format("%q", s)` writes it, read back.
///
/// `%q` escapes a backslash, a double quote and a newline (as a backslash and
/// a real newline) and leaves everything else alone. Neither an xpointer nor
/// anything else this round reads has a newline in it, so a value that runs
/// off the end of its line is not one of ours and is refused rather than
/// guessed at.
fn lua_string(value: &str) -> Option<String> {
    let value = value.trim_end_matches(',').trim();
    let inner = value.strip_prefix('"')?;
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    loop {
        let c = chars.next()?;
        match c {
            '"' => {
                // The closing quote. Anything after it is Lua we do not read.
                return Some(out);
            }
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '\\' => out.push('\\'),
                '"' => out.push('"'),
                '\n' => out.push('\n'),
                other => {
                    out.push('\\');
                    out.push(other);
                }
            },
            other => out.push(other),
        }
    }
}

/// A value written the way `dump.lua` writes it.
fn lua_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// A number written the way Lua writes one: no exponent for anything this
/// round produces, and no trailing zeros.
fn lua_number(v: f64) -> String {
    if !v.is_finite() {
        return "0".to_string();
    }
    let s = format!("{v}");
    // Rust prints the shortest form that round trips, which for every
    // percentage this round produces is a plain decimal. An exponent would be
    // valid Lua too, but nothing here can make one.
    s
}

/// Read a book's sidecar. `None` when there is not one.
pub fn read(book: &Path) -> Option<Sidecar> {
    read_file(&sidecar_file(book))
}

pub fn read_file(path: &Path) -> Option<Sidecar> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            say!("libra2-reader: cannot read {}: {e}", path.display());
            return None;
        }
    };
    let s = parse(&text);
    if s.is_empty() {
        return None;
    }
    Some(s)
}

/// When KOReader last wrote that sidecar, in seconds since the epoch.
///
/// This is the whole of "when its own record is older": the reader compares it
/// with the modification time of its own `.pos`. A time neither filesystem
/// will give up is 0, which reads as "older than anything" and therefore never
/// wins - a sidecar that cannot be dated must not be allowed to move a page.
pub fn modified(path: &Path) -> i64 {
    let Ok(meta) = std::fs::metadata(path) else { return 0 };
    let Ok(time) = meta.modified() else { return 0 };
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(_) => 0,
    }
}

/// What a write did, so the caller can say so once and not guess.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrote {
    /// The two values went into a file KOReader had already written.
    Updated,
    /// There was no sidecar, so one was made with the two values in it.
    Created,
    /// The file is there and is not the shape this module understands, so it
    /// was left exactly as it was.
    LeftAlone,
}

/// Put this reader's position into KOReader's sidecar for the same book.
///
/// Written whole to a neighbour and renamed, which is this tree's rule for
/// every file on the card and is the rule KOReader's own writer keeps too: a
/// reader who pulls the power out mid-write finds one whole file or the other
/// and never half of either.
pub fn write(book: &Path, xpointer: &str, percent: f64, dom_version: u32) -> Result<Wrote, String> {
    write_file(&sidecar_file(book), book, xpointer, percent, dom_version)
}

pub fn write_file(
    path: &Path,
    book: &Path,
    xpointer: &str,
    percent: f64,
    dom_version: u32,
) -> Result<Wrote, String> {
    if dom_version == 0 { return Err("the engine supplied no position version".into()); }
    let existing = match std::fs::read_to_string(path) {
        Ok(t) => Some(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };

    let (body, what) = match existing {
        Some(text) => match edit_versioned(&text, xpointer, percent, dom_version) {
            Some(body) => (body, Wrote::Updated),
            None => {
                say!(
                    "libra2-reader: {} has an unknown or incompatible position format; \
                     left unchanged to protect KOReader's annotations. Let KOReader migrate it first.",
                    path.display()
                );
                return Ok(Wrote::LeftAlone);
            }
        },
        None => (stamp_version(fresh(path, book, xpointer, percent), dom_version), Wrote::Created),
    };

    let Some(parent) = path.parent() else {
        return Err(format!("{} has no directory to write into", path.display()));
    };
    std::fs::create_dir_all(parent)
        .map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
    let temp = parent.join(format!(".{}.new", file_name(path)));
    std::fs::write(&temp, body.as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("cannot put {} in place: {e}", path.display())
    })?;
    Ok(what)
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

fn stamp_version(text: String, version: u32) -> String {
    text.replacen("return {\n", &format!("return {{\n{INDENT}[\"{KEY_DOM_VERSION}\"] = {version},\n"), 1)
}

fn edit_versioned(text: &str, xpointer: &str, percent: f64, version: u32) -> Option<String> {
    let versions: Vec<_> = text.lines().filter_map(top_level_pair)
        .filter(|(key, _)| *key == KEY_DOM_VERSION).collect();
    if !versions.is_empty() {
        // Never put our new position into an old DOM's bookmarks/highlights,
        // and never relabel all of those annotations with our version.
        if versions.len() != 1 || versions[0].1.trim().trim_end_matches(',').trim().parse::<u32>().ok() != Some(version) {
            return None;
        }
        return edit(text, xpointer, percent);
    }
    None
}

/// The two lines, replaced where they are and inserted where they are not.
///
/// `None` when the text is not the shape `dump.lua` writes - no `return {`
/// line, or no closing brace - because a file this cannot find its way around
/// is a file it must not rewrite.
pub fn edit(text: &str, xpointer: &str, percent: f64) -> Option<String> {
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let open = lines.iter().position(|l| l.trim_end() == "return {")?;
    // The table has to close, or this is a half written file.
    lines.iter().rposition(|l| l.trim() == "}")?;

    let ends_with_newline = text.ends_with('\n');
    let want: [(&str, String); 2] = [
        (KEY_XPOINTER, lua_quote(xpointer)),
        (KEY_PERCENT, lua_number(percent)),
    ];

    for (key, value) in want {
        let line = format!("{INDENT}[\"{key}\"] = {value},");
        match lines.iter().position(|l| top_level_pair(l).map(|(k, _)| k) == Some(key)) {
            Some(at) => lines[at] = line,
            // Straight after the opening brace, which is where a reader
            // looking at this file over USB will find them, and which cannot
            // land inside a nested table.
            None => lines.insert(open + 1, line),
        }
    }

    let mut out = lines.join("\n");
    if ends_with_newline {
        out.push('\n');
    }
    Some(out)
}

/// A sidecar with nothing in it but this round's two keys and the book's path.
///
/// The header comment and the `return` are `util.writeToFile`'s own, with
/// `lua_dofile_ready` true: `{ "-- ", filepath, "\nreturn ", data, "\n" }`. So
/// a file this device creates is one KOReader's own loader reads without
/// noticing anything different about it.
pub fn fresh(path: &Path, book: &Path, xpointer: &str, percent: f64) -> String {
    format!(
        "-- {}\nreturn {{\n{INDENT}[\"{KEY_DOC_PATH}\"] = {},\n\
         {INDENT}[\"{KEY_XPOINTER}\"] = {},\n{INDENT}[\"{KEY_PERCENT}\"] = {},\n}}\n",
        path.display(),
        lua_quote(&book.to_string_lossy()),
        lua_quote(xpointer),
        lua_number(percent),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const REAL: &str = r#"-- /mnt/onboard/books/Middlemarch.sdr/metadata.epub.lua
return {
    ["annotations"] = {
        [1] = {
            ["datetime"] = "2026-09-01 21:14:07",
            ["page"] = "/body/DocFragment[7]/body/div/p[3]/text()[1].0",
            ["text"] = "a note",
        },
    },
    ["doc_path"] = "/mnt/onboard/books/Middlemarch.epub",
    ["doc_props"] = {
        ["authors"] = "George Eliot",
        ["title"] = "Middlemarch",
    },
    ["last_xpointer"] = "/body/DocFragment[7]/body/div/p[3]/text()[1].0",
    ["partial_md5_checksum"] = "8c6e1c5eb3e0159034eea8c5b32daf2e",
    ["percent_finished"] = 0.3271,
    ["show_overlap_enable"] = false,
}
"#;

    #[test]
    fn the_sidecar_is_named_the_way_koreader_names_it() {
        let book = Path::new("/mnt/onboard/books/Middlemarch.epub");
        assert_eq!(
            sidecar_dir(book),
            Path::new("/mnt/onboard/books/Middlemarch.sdr")
        );
        assert_eq!(sidecar_name(book), "metadata.epub.lua");
        assert_eq!(
            sidecar_file(book),
            Path::new("/mnt/onboard/books/Middlemarch.sdr/metadata.epub.lua")
        );
    }

    #[test]
    fn a_name_with_dots_in_it_cuts_at_the_last_one() {
        let book = Path::new("/mnt/onboard/books/Vol.1 - Middlemarch.kepub.epub");
        assert_eq!(
            sidecar_dir(book),
            Path::new("/mnt/onboard/books/Vol.1 - Middlemarch.kepub.sdr")
        );
        assert_eq!(sidecar_name(book), "metadata.epub.lua");
    }

    /// KOReader's own pattern cuts at the last dot in the WHOLE path, which
    /// for a file with no extension means it cuts in a directory name. It is
    /// reproduced rather than corrected: the job of this file is to name the
    /// file KOReader names.
    #[test]
    fn a_book_with_no_extension_is_koreaders_own_odd_case() {
        let book = Path::new("/mnt/on.board/books/plain");
        assert_eq!(sidecar_dir(book), Path::new("/mnt/on.sdr"));
        assert_eq!(sidecar_name(book), "metadata.board/books/plain.lua");
    }

    #[test]
    fn a_path_with_no_dot_at_all_gets_the_underscore() {
        let book = Path::new("/books/plain");
        assert_eq!(sidecar_dir(book), Path::new("/books/plain.sdr"));
        assert_eq!(sidecar_name(book), "metadata._.lua");
    }

    #[test]
    fn the_two_keys_are_read_out_of_a_real_sidecar() {
        let s = parse(REAL);
        assert_eq!(
            s.xpointer.as_deref(),
            Some("/body/DocFragment[7]/body/div/p[3]/text()[1].0")
        );
        assert_eq!(s.percent, Some(0.3271));
    }

    /// A `["page"]` inside somebody's annotations is about a bookmark and not
    /// about the book, and it is deeper than one indent. This is the test that
    /// says the depth rule is doing the work.
    #[test]
    fn a_key_inside_a_nested_table_is_not_read() {
        let text = "return {\n        [\"percent_finished\"] = 0.9,\n}\n";
        assert_eq!(parse(text).percent, None);
    }

    #[test]
    fn a_file_with_neither_key_is_nothing_rather_than_a_failure() {
        assert!(parse("return {\n    [\"x\"] = 1,\n}\n").is_empty());
        assert!(parse("").is_empty());
    }

    #[test]
    fn a_quoted_value_comes_back_whole() {
        assert_eq!(lua_string("\"plain\""), Some("plain".to_string()));
        assert_eq!(lua_string("\"a\\\"b\","), Some("a\"b".to_string()));
        assert_eq!(lua_string("\"a\\\\b\""), Some("a\\b".to_string()));
        assert_eq!(lua_string("\"tab\\there\""), Some("tab\there".to_string()));
        // Not a string at all, and not something to guess about.
        assert_eq!(lua_string("false"), None);
        assert_eq!(lua_string("\"unterminated"), None);
    }

    #[test]
    fn an_edit_replaces_the_two_lines_and_moves_nothing_else() {
        let out = edit(REAL, "/body/DocFragment[9]/text()[1].42", 0.5).unwrap();
        let s = parse(&out);
        assert_eq!(s.xpointer.as_deref(), Some("/body/DocFragment[9]/text()[1].42"));
        assert_eq!(s.percent, Some(0.5));
        // Everything a reader would be upset to lose is still there, byte for
        // byte, including the note inside the nested table.
        assert!(out.contains("[\"annotations\"]"));
        assert!(out.contains("\"a note\""));
        assert!(out.contains("[\"partial_md5_checksum\"] = \"8c6e1c5eb3e0159034eea8c5b32daf2e\""));
        assert!(out.contains("[\"doc_props\"]"));
        assert!(out.contains("[\"title\"] = \"Middlemarch\""));
        assert!(out.contains("[\"show_overlap_enable\"] = false"));
        // And it is still one table with one header line.
        assert_eq!(out.lines().filter(|l| l.trim_end() == "return {").count(), 1);
        assert_eq!(out.lines().filter(|l| l.starts_with("-- ")).count(), 1);
        // Exactly one of each key, and not a second copy appended.
        assert_eq!(count_key(&out, KEY_XPOINTER), 1);
        assert_eq!(count_key(&out, KEY_PERCENT), 1);
        assert!(out.ends_with('\n'));
    }

    fn count_key(text: &str, key: &str) -> usize {
        text.lines().filter(|l| top_level_pair(l).map(|(k, _)| k) == Some(key)).count()
    }

    #[test]
    fn an_edit_inserts_a_key_the_file_has_never_had() {
        let text = "-- x\nreturn {\n    [\"doc_path\"] = \"/b.epub\",\n}\n";
        let out = edit(text, "/x", 0.25).unwrap();
        assert_eq!(parse(&out).xpointer.as_deref(), Some("/x"));
        assert_eq!(parse(&out).percent, Some(0.25));
        assert!(out.contains("[\"doc_path\"] = \"/b.epub\""));
        assert_eq!(count_key(&out, KEY_XPOINTER), 1);
    }

    #[test]
    fn a_file_that_is_not_that_shape_is_refused_rather_than_rewritten() {
        assert_eq!(edit("nonsense", "/x", 0.5), None);
        assert_eq!(edit("return {\n    [\"a\"] = 1,\n", "/x", 0.5), None, "no close");
        assert_eq!(edit("", "/x", 0.5), None);
    }

    #[test]
    fn a_position_with_quotes_and_backslashes_survives_a_round_trip() {
        let awkward = "/body/\"Doc\"\\Fragment[2]/text()[1].0";
        let out = edit(REAL, awkward, 0.75).unwrap();
        assert_eq!(parse(&out).xpointer.as_deref(), Some(awkward));
    }

    #[test]
    fn a_fresh_sidecar_is_the_shape_koreaders_loader_reads() {
        let path = Path::new("/mnt/onboard/books/New.sdr/metadata.epub.lua");
        let book = Path::new("/mnt/onboard/books/New.epub");
        let text = fresh(path, book, "/body/DocFragment[1]", 0.0625);
        assert!(text.starts_with("-- /mnt/onboard/books/New.sdr/metadata.epub.lua\nreturn {\n"));
        assert!(text.ends_with("}\n"));
        let s = parse(&text);
        assert_eq!(s.xpointer.as_deref(), Some("/body/DocFragment[1]"));
        assert_eq!(s.percent, Some(0.0625));
        assert!(text.contains("[\"doc_path\"] = \"/mnt/onboard/books/New.epub\""));
        // And an edit of what we just made is still a well formed file.
        assert!(edit(&text, "/other", 0.5).is_some());
    }

    fn scratch(tag: &str) -> PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-kosidecar-{}-{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).expect("scratch");
        p
    }

    #[test]
    fn the_round_trip_on_disk() {
        let dir = scratch("trip");
        let book = dir.join("Middlemarch.epub");
        std::fs::write(&book, b"not really a book").unwrap();

        // Nothing there yet.
        assert_eq!(read(&book), None);

        // The first write makes the directory and the file.
        assert_eq!(write(&book, "/body/DocFragment[2]", 0.125, 20200824).unwrap(), Wrote::Created);
        assert!(std::fs::read_to_string(sidecar_file(&book)).unwrap().contains("[\"cre_dom_version\"] = 20200824,"));
        let got = read(&book).unwrap();
        assert_eq!(got.xpointer.as_deref(), Some("/body/DocFragment[2]"));
        assert_eq!(got.percent, Some(0.125));
        assert!(dir.join("Middlemarch.sdr").is_dir());

        // The second is an edit of the first.
        assert_eq!(write(&book, "/body/DocFragment[3]", 0.5, 20200824).unwrap(), Wrote::Updated);
        assert_eq!(read(&book).unwrap().xpointer.as_deref(), Some("/body/DocFragment[3]"));

        // And a file that is not ours is left alone.
        std::fs::write(sidecar_file(&book), b"-- somebody's own thing\n").unwrap();
        assert_eq!(write(&book, "/x", 0.9, 20200824).unwrap(), Wrote::LeftAlone);
        assert_eq!(
            std::fs::read_to_string(sidecar_file(&book)).unwrap(),
            "-- somebody's own thing\n"
        );
        assert_eq!(read(&book), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn nothing_of_the_temporary_file_is_left_behind() {
        let dir = scratch("temp");
        let book = dir.join("B.epub");
        write(&book, "/x", 0.1, 20200824).unwrap();
        let left: Vec<String> = std::fs::read_dir(dir.join("B.sdr"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(left, vec!["metadata.epub.lua".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn positions_are_never_mixed_with_an_unknown_or_different_dom() {
        let old = REAL.to_owned();
        assert_eq!(edit_versioned(&old, "/new", 0.5, 20200824), None);
        let legacy = stamp_version(old.clone(), 20171225);
        assert_eq!(edit_versioned(&legacy, "/new", 0.5, 20200824), None);
        let current = stamp_version(old, 20200824);
        let updated = edit_versioned(&current, "/new", 0.5, 20200824).unwrap();
        assert_eq!(updated, edit(&current, "/new", 0.5).unwrap());
        assert_eq!(count_key(&updated, KEY_DOM_VERSION), 1);
    }

    #[test]
    fn private_tree_uses_koreaders_central_metadata_without_forking_kobo() {
        let dir = scratch("central");
        let book = dir.join("Novel.epub");
        let adjacent = sidecar_dir(&book).join(sidecar_name(&book));
        let private = dir.join("data/apps/koreader/docsettings").join(adjacent.strip_prefix("/").unwrap());
        assert_eq!(sidecar_file_in(&book, None), adjacent);
        assert_eq!(sidecar_file_in(&book, Some(&dir)), private);
        std::fs::create_dir_all(adjacent.parent().unwrap()).unwrap();
        std::fs::write(&adjacent, "legacy").unwrap();
        assert_eq!(sidecar_file_in(&book, Some(&dir)), adjacent);
        std::fs::create_dir_all(private.parent().unwrap()).unwrap();
        std::fs::write(&private, "current").unwrap();
        assert_eq!(sidecar_file_in(&book, Some(&dir)), private);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_sidecar_that_cannot_be_dated_never_wins() {
        let dir = scratch("dated");
        assert_eq!(modified(&dir.join("nothing")), 0);
        let f = dir.join("something");
        std::fs::write(&f, b"x").unwrap();
        assert!(modified(&f) > 1_600_000_000, "a real file has a real time");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
