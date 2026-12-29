//! What an EPUB says about itself, out of its own package document.
//!
//! An EPUB is a zip with an XML manifest in it. `libra2-ui/src/zip.rs` gets the manifest
//! out of the zip; this gets the four things a library row needs out of the
//! manifest, and it is deliberately NOT an XML parser.
//!
//! # Why there is no XML parser here
//!
//! A general parser would have to be right about namespaces, entities,
//! CDATA, processing instructions and every way a producer can spell the same
//! document, and it would be the largest thing in this launcher by some
//! distance. What is actually wanted is four strings out of a document whose
//! shape has been fixed by specification since 2007: the package document has
//! one `<metadata>` element, and in it a `<dc:title>`, a `<dc:creator>` and, if
//! the book belongs to a series, one `<meta>` that says so.
//!
//! So this scans for an element by name, takes what is between its tags, and
//! resolves the five entities XML defines plus numeric character references.
//! It is a hundred lines rather than a library, it cannot crash on anything a
//! card can carry, and when it meets a document it does not understand it
//! returns nothing rather than something wrong. My Library then shows the
//! file's own name, which is what the file browser has always shown.
//!
//! # The four fields, and which of them are Dublin Core
//!
//! Title and creator are Dublin Core, which is what the EPUB specification
//! requires a package document to carry. Series and its number are not: there
//! is no Dublin Core term for a series, and every producer in the world writes
//! Calibre's two `<meta name="calibre:series">` elements instead. EPUB 3 added
//! its own spelling - `belongs-to-collection` with a refining
//! `group-position` - and both are read here, Calibre's first because it is
//! what is actually on people's cards.
//!
//! # The order it opens things in
//!
//! `META-INF/container.xml` says where the package document is. That
//! indirection is the specification's and it matters: the package document is
//! `OEBPS/content.opf` in most books, `content.opf` in some and
//! `EPUB/package.opf` in others, and a reader that guessed would be wrong on
//! about a fifth of a real library.

use std::path::Path;

use crate::bookmeta::Meta;
use crate::zip::Archive;

/// Where the specification puts the pointer to the package document.
const CONTAINER: &str = "META-INF/container.xml";

/// This book's title, author and series.
///
/// The error is for the caller's log and is never shown to a reader: a book
/// whose package document will not read still appears in My Library under its
/// file name, because a book you cannot see is worse than a book with a dull
/// title.
pub fn read(path: &Path) -> Result<Meta, String> {
    let opf = package(path)?;
    Ok(from_opf(&opf))
}

/// The EPUB version the package document declares: `3.0`, `2.0`, or what
/// the producer wrote. An OPF with no version attribute is `2.0` by the
/// specification's own rule, and is answered as such.
///
/// 7 September 2026: Get books can be set to EPUB 3 only, and a feed does not
/// always say which it is offering (Standard Ebooks and a calibre server
/// label nothing), so the file itself is asked once it has landed.
pub fn version(path: &Path) -> Result<String, String> {
    let opf = package(path)?;
    let tag = find_tag(&opf, "package").ok_or_else(|| "no <package> element".to_string())?;
    Ok(attribute(tag, "version").map(|v| v.trim().to_string()).unwrap_or_else(|| "2.0".to_string()))
}

/// This book's description, for the details sheet.
///
/// Read at the moment the sheet is opened rather than kept in the index, and
/// the reason is size: a synopsis runs to a couple of kilobytes, no list in
/// this UI ever shows one, and an index carrying three hundred of them would
/// be a megabyte of card read every time My Library opens. One tap costs one
/// zip read, which is what opening a sheet costs anyway.
pub fn synopsis(path: &Path) -> Result<String, String> {
    let opf = package(path)?;
    Ok(strip_tags(&element_text(&opf, "description").unwrap_or_default()))
}

/// The package document, as text.
fn package(path: &Path) -> Result<String, String> {
    let zip = Archive::open(path)?;
    let entry = zip
        .find(CONTAINER)
        .ok_or_else(|| format!("there is no {CONTAINER} in it, so it is not an EPUB"))?;
    let container = zip.read(path, entry)?;
    let container = String::from_utf8_lossy(&container).to_string();
    let opf_name = root_file(&container)
        .ok_or_else(|| format!("{CONTAINER} names no package document"))?;
    let entry = zip.find(&opf_name).ok_or_else(|| {
        format!("{CONTAINER} names {opf_name:?}, which is not in the archive")
    })?;
    let opf = zip.read(path, entry)?;
    Ok(String::from_utf8_lossy(&opf).to_string())
}

/// The `full-path` of the first `<rootfile>` in `container.xml`.
pub fn root_file(container: &str) -> Option<String> {
    let tag = find_tag(container, "rootfile")?;
    attribute(tag, "full-path").map(|v| unentity(&v))
}

/// The four fields, out of a package document.
pub fn from_opf(opf: &str) -> Meta {
    let title = element_text(opf, "title").unwrap_or_default();
    let author = element_text(opf, "creator").unwrap_or_default();
    let (series, series_index) = series_of(opf);
    Meta { title: tidy(&title), author: tidy(&author), series: tidy(&series), series_index }
}

/// The series and the book's place in it, Calibre's spelling first.
///
/// Calibre's is first because it is what is on people's cards: every book
/// anybody has ever put through Calibre carries it, and EPUB 3's own spelling
/// is carried mostly by publishers who also carry Calibre's.
fn series_of(opf: &str) -> (String, Option<u32>) {
    if let Some(name) = meta_content(opf, "calibre:series") {
        let n = meta_content(opf, "calibre:series_index")
            .and_then(|v| v.trim().split('.').next().map(|s| s.to_string()))
            .and_then(|v| v.parse::<u32>().ok());
        return (name, n);
    }
    if let Some(name) = meta_property(opf, "belongs-to-collection") {
        let n = meta_property(opf, "group-position")
            .and_then(|v| v.trim().split('.').next().map(|s| s.to_string()))
            .and_then(|v| v.parse::<u32>().ok());
        return (name, n);
    }
    (String::new(), None)
}

/// The text of the first element with this local name.
///
/// The name is matched WITHOUT its namespace prefix, so `<dc:title>`,
/// `<title>` and `<opf:title>` are one element to this. That is exactly the
/// looseness a real library needs: the prefix is the producer's choice and
/// nothing in a package document but the Dublin Core terms is called `title`.
pub fn element_text(xml: &str, local: &str) -> Option<String> {
    let mut at = 0;
    while let Some(rel) = xml[at..].find('<') {
        let start = at + rel;
        let Some(close) = xml[start..].find('>') else { return None };
        let tag = &xml[start + 1..start + close];
        at = start + close + 1;
        if tag.starts_with('/') || tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if tag.ends_with('/') {
            continue;
        }
        if !name_matches(tag, local) {
            continue;
        }
        let end = xml[at..].find("</")?;
        return Some(unentity(&xml[at..at + end]));
    }
    None
}

/// The `content` of the first `<meta name="...">` with this name.
pub fn meta_content(xml: &str, name: &str) -> Option<String> {
    meta_with(xml, "name", name)
}

/// The `content` of the first `<meta property="...">`, or the text inside it
/// when the element carries its value as text, which is EPUB 3's own form.
pub fn meta_property(xml: &str, property: &str) -> Option<String> {
    if let Some(v) = meta_with(xml, "property", property) {
        if !v.trim().is_empty() {
            return Some(v);
        }
    }
    // EPUB 3 writes the value between the tags rather than in an attribute.
    let mut at = 0;
    while let Some(rel) = xml[at..].find("<meta") {
        let start = at + rel;
        let Some(close) = xml[start..].find('>') else { return None };
        let tag = &xml[start + 1..start + close];
        at = start + close + 1;
        if tag.ends_with('/') {
            continue;
        }
        if attribute(tag, "property").as_deref() != Some(property) {
            continue;
        }
        let end = xml[at..].find("</")?;
        return Some(unentity(&xml[at..at + end]));
    }
    None
}

fn meta_with(xml: &str, key: &str, want: &str) -> Option<String> {
    let mut at = 0;
    while let Some(rel) = xml[at..].find("<meta") {
        let start = at + rel;
        let Some(close) = xml[start..].find('>') else { return None };
        let tag = &xml[start + 1..start + close];
        at = start + close + 1;
        if attribute(tag, key).as_deref() == Some(want) {
            if let Some(v) = attribute(tag, "content") {
                return Some(unentity(&v));
            }
        }
    }
    None
}

/// The first `<name ...>` tag's body, without its angle brackets.
fn find_tag<'a>(xml: &'a str, local: &str) -> Option<&'a str> {
    let mut at = 0;
    while let Some(rel) = xml[at..].find('<') {
        let start = at + rel;
        let close = xml[start..].find('>')?;
        let tag = &xml[start + 1..start + close];
        at = start + close + 1;
        if tag.starts_with('/') || tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        if name_matches(tag, local) {
            return Some(tag);
        }
    }
    None
}

/// Does this tag body open an element with this local name?
fn name_matches(tag: &str, local: &str) -> bool {
    let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
    let name = name.rsplit(':').next().unwrap_or(name);
    name.eq_ignore_ascii_case(local)
}

/// One attribute out of a tag body, in either quote style.
pub fn attribute(tag: &str, key: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut at = 0;
    while at < tag.len() {
        let rel = tag[at..].find(key)?;
        let start = at + rel;
        at = start + key.len();
        // The name has to stand on its own: `name` must not match inside
        // `file-name`, and it must be followed by an equals sign.
        let before_ok = start == 0 || !is_name_char(bytes[start - 1]);
        let mut i = at;
        while i < tag.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if !before_ok || i >= tag.len() || bytes[i] != b'=' {
            continue;
        }
        i += 1;
        while i < tag.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= tag.len() {
            return None;
        }
        let quote = bytes[i];
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        i += 1;
        let end = tag[i..].find(quote as char)?;
        return Some(tag[i..i + end].to_string());
    }
    None
}

fn is_name_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b':' || b == b'.'
}

/// The five entities XML defines, and numeric character references.
///
/// Anything else is left exactly as it is, ampersand and all, because a
/// producer's private entity is not this launcher's to guess at and a title
/// with a stray `&` in it is better than a title with a hole.
pub fn unentity(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let Some(end) = tail.find(';') else {
            out.push_str(tail);
            return out;
        };
        let name = &tail[1..end];
        let replaced = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n if n.starts_with("#x") || n.starts_with("#X") => {
                u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32)
            }
            n if n.starts_with('#') => n[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match replaced {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Markup out of a run of text, for the one field that is allowed to carry
/// any: a synopsis is very often a paragraph of HTML.
pub fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = 0usize;
    for c in s.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth = depth.saturating_sub(1),
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    tidy(&out)
}

/// One line of it, with the runs of space a producer's indentation leaves
/// collapsed. A title in a package document is very often spread over three
/// lines of pretty-printed XML.
fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPF: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:uuid:1</dc:identifier>
    <dc:title>The Wind on the Moor</dc:title>
    <dc:creator>Alice Fenwick</dc:creator>
    <dc:language>en-GB</dc:language>
    <meta name="calibre:series" content="Moorland"/>
    <meta name="calibre:series_index" content="2"/>
  </metadata>
</package>"#;

    fn fixture() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/library/sample.epub")
    }

    #[test]
    fn the_four_fields_come_out_of_a_package_document() {
        let m = from_opf(OPF);
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
        assert_eq!(m.series, "Moorland");
        assert_eq!(m.series_index, Some(2));
    }

    #[test]
    fn a_prefix_is_not_part_of_the_name() {
        let plain = OPF.replace("dc:title", "title").replace("dc:creator", "creator");
        assert_eq!(from_opf(&plain).title, "The Wind on the Moor");
    }

    #[test]
    fn a_title_pretty_printed_over_three_lines_comes_back_as_one() {
        let opf = "<metadata><dc:title>\n   The Wind\n   on the Moor\n  </dc:title></metadata>";
        assert_eq!(from_opf(opf).title, "The Wind on the Moor");
    }

    #[test]
    fn the_five_entities_and_the_numeric_ones_are_resolved() {
        assert_eq!(unentity("Salt &amp; Pepper"), "Salt & Pepper");
        assert_eq!(unentity("&lt;i&gt;"), "<i>");
        assert_eq!(unentity("&quot;quoted&quot;"), "\"quoted\"");
        assert_eq!(unentity("it&apos;s"), "it's");
        assert_eq!(unentity("caf&#233;"), "café");
        assert_eq!(unentity("caf&#xe9;"), "café");
    }

    #[test]
    fn an_entity_this_build_does_not_know_is_left_exactly_as_it_is() {
        assert_eq!(unentity("A &mdash; B"), "A &mdash; B");
        assert_eq!(unentity("unterminated & here"), "unterminated & here");
    }

    #[test]
    fn attributes_are_read_in_either_quote_style_and_any_order() {
        let tag = "rootfile media-type='application/oebps-package+xml' full-path='OEBPS/x.opf'";
        assert_eq!(attribute(tag, "full-path").as_deref(), Some("OEBPS/x.opf"));
        let tag = "rootfile full-path = \"a.opf\"";
        assert_eq!(attribute(tag, "full-path").as_deref(), Some("a.opf"));
    }

    #[test]
    fn an_attribute_name_does_not_match_inside_a_longer_one() {
        // `name` must not be found inside `file-name`.
        let tag = "meta file-name=\"wrong\" name=\"calibre:series\" content=\"Moorland\"";
        assert_eq!(attribute(tag, "name").as_deref(), Some("calibre:series"));
    }

    #[test]
    fn the_container_names_the_package_document() {
        let c = r#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
        assert_eq!(root_file(c).as_deref(), Some("OEBPS/content.opf"));
    }

    #[test]
    fn a_container_with_no_rootfile_names_nothing() {
        assert_eq!(root_file("<container></container>"), None);
    }

    #[test]
    fn epub_threes_own_spelling_of_a_series_is_read_too() {
        let opf = r##"<metadata>
  <dc:title>Second Light</dc:title>
  <meta property="belongs-to-collection" id="c1">Moorland</meta>
  <meta refines="#c1" property="group-position">3</meta>
</metadata>"##;
        let m = from_opf(opf);
        assert_eq!(m.series, "Moorland");
        assert_eq!(m.series_index, Some(3));
    }

    #[test]
    fn calibres_spelling_wins_when_a_book_carries_both() {
        let opf = r#"<metadata>
  <meta name="calibre:series" content="Calibre"/>
  <meta name="calibre:series_index" content="1"/>
  <meta property="belongs-to-collection">Other</meta>
</metadata>"#;
        assert_eq!(from_opf(opf).series, "Calibre");
    }

    #[test]
    fn a_series_index_with_a_decimal_point_keeps_its_whole_number() {
        let opf = "<metadata><meta name=\"calibre:series\" content=\"M\"/>\
                   <meta name=\"calibre:series_index\" content=\"2.0\"/></metadata>";
        assert_eq!(from_opf(opf).series_index, Some(2));
    }

    #[test]
    fn a_book_with_no_series_says_so_by_saying_nothing() {
        let opf = "<metadata><dc:title>Alone</dc:title></metadata>";
        let m = from_opf(opf);
        assert_eq!(m.series, "");
        assert_eq!(m.series_index, None);
    }

    #[test]
    fn a_document_with_nothing_in_it_yields_nothing_rather_than_something_wrong() {
        assert_eq!(from_opf(""), Meta::default());
        assert_eq!(from_opf("<package/>"), Meta::default());
        assert_eq!(from_opf("<<<<"), Meta::default());
    }

    #[test]
    fn an_unclosed_element_yields_nothing_and_does_not_hang() {
        assert_eq!(from_opf("<metadata><dc:title>Half a ti"), Meta::default());
    }

    #[test]
    fn a_self_closing_element_is_not_mistaken_for_one_with_text() {
        assert_eq!(element_text("<title/><b>x</b>", "title"), None);
    }

    #[test]
    fn a_synopsis_comes_out_without_its_markup() {
        let s = strip_tags("<p>A <i>riveting</i> account.</p>\n<p>Of a moor.</p>");
        assert_eq!(s, "A riveting account. Of a moor.");
    }

    #[test]
    fn the_fixture_reads_its_own_metadata() {
        let m = read(&fixture()).expect("the checked-in EPUB is an EPUB");
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
        assert_eq!(m.series, "Moorland");
        assert_eq!(m.series_index, Some(2));
    }

    #[test]
    fn a_file_that_is_not_a_zip_says_so_rather_than_panicking() {
        let path = std::env::temp_dir().join(format!("libra2-epub-{}.epub", std::process::id()));
        std::fs::write(&path, b"this is not a zip at all").unwrap();
        let e = read(&path).unwrap_err();
        assert!(!e.is_empty(), "the failure has to be sayable in a log");
        let _ = std::fs::remove_file(&path);
    }
}
