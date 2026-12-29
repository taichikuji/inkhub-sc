//! Get books: catalogues over OPDS, and everything the two pages are drawn
//! from.
//!
//! Round 29. KOReader has had an OPDS browser since long before this device
//! existed and the system reader had nothing, so a reader who wanted a book
//! off Project Gutenberg had to leave the reader, open a browser on another
//! machine and copy a file across. This is that hole filled: My Library's
//! overflow gains `Get books`, which is a page of saved catalogues, and each
//! catalogue opens into the feed it serves.
//!
//! # One program does the work and does not draw
//!
//! `/usr/sbin/libra2-opds` is the only thing here that opens a socket. It
//! fetches a feed into a file and it downloads a book onto the card, and it
//! knows nothing about rows, pages or menus. This module knows what came back
//! and what it means for what is on the glass; it links no TLS library, opens
//! no socket and composes no HTTP request. That is the line `libra2-launcher/src/wifi.rs`,
//! `libra2-launcher/src/usb.rs`, `libra2-launcher/src/update.rs` and `libra2-launcher/src/share.rs` all draw, drawn again for
//! the sixth time.
//!
//! # There is no XML parser here, and that is deliberate
//!
//! `libra2-launcher/src/epub.rs` argues this at length for the package document and every word
//! of it holds for an Atom feed: a general parser would have to be right about
//! namespaces, entities, CDATA and every way a producer can spell the same
//! document, and it would be the largest thing in this launcher. What is
//! wanted is a title, an author and a handful of links out of a document whose
//! shape has been fixed by specification since 2010, so this scans for
//! elements by local name and reads attributes off their tags, exactly as
//! `epub.rs` does - and it uses `epub.rs`'s own [`crate::epub::attribute`],
//! [`crate::epub::unentity`] and [`crate::epub::strip_tags`] rather than
//! carrying a second copy of them.
//!
//! A document it cannot read yields a refusal naming what it looks like, and
//! never something wrong.
//!
//! # What of OPDS 1.2 is here
//!
//! Both feed kinds: a NAVIGATION feed, whose entries lead to other feeds, and
//! an ACQUISITION feed, whose entries are books with files behind them. Both
//! arrive as `<feed>` documents and the difference is in the entries' links,
//! which is what [`Entry::navigation`] and [`Entry::files`] read. The feed's
//! own paging links - `next`, `previous`, `first`, `last`, `start` and `up` -
//! are read and followed, and so are `opensearch:totalResults`,
//! `itemsPerPage` and `startIndex` where a catalogue publishes them. Search is
//! OpenSearch: a feed advertises it with a `rel="search"` link, which is
//! either a description document to fetch and read a template out of, or a
//! templated OPDS URL to expand directly. Both shapes are here because both
//! are in the fixtures: `fixtures/opds-gutenberg-root.xml` points at a
//! description document and so does `fixtures/opds-textos-root.xml`, and the
//! spec allows either.
//!
//! What is NOT here is the parts of OPDS this device cannot act on: indirect
//! acquisition through a DRM fulfilment server, `opds:price`, and the
//! `buy`, `borrow` and `subscribe` acquisition relations. They are RECOGNISED
//! - an entry that offers only those says so in a sentence when it is tapped -
//! because a row that could not act and was drawn grey would be the one thing
//! this UI does not do (DEVIATIONS 242).
//!
//! # Where a book lands
//!
//! `/mnt/onboard/books/<catalogue>/`, one directory per catalogue, named after
//! the catalogue with everything vfat will not take replaced. That is inside
//! the tree `files::walk_books` walks, so the index picks the book up on the
//! next scan and the reader sees it in My Library with a title and, a moment
//! later, a cover. Nothing here writes the index: the download finishes, the
//! card is walked again, and round 23's machinery does the rest.

use std::path::{Path, PathBuf};

use crate::epub::{attribute, strip_tags, unentity};

// ---------------------------------------------------------------- the shelf

/// The most catalogues this device will keep.
///
/// Eight, and the number is the page's rather than an opinion about how many
/// catalogues a person should have: My Library's name-row register is ten rows
/// of 120 px, one of which is the row that adds a catalogue, so eight is what
/// fits on one page with a row to spare. A ninth would be a page that pages,
/// for a list nobody scrolls.
pub const MAX: usize = 8;

/// The file the shelf is kept in, beside the index and the collections.
pub const FILE: &str = "catalogues.tab";

/// The five KOReader ships, in the order round 29's brief names them.
///
/// They began as KOReader's own defaults, URLs included
/// (`frontend/apps/opdsbrowser/opdsbrowser.lua`), because the point of the
/// round was that this device should be able to do what the other reader on
/// it can already do. Two of those five never answered an anonymous request
/// (docs/opds.md section 2) and shipped anyway, until the bench found them:
/// "standard ebooks doesn't work for get books", "feedbooks seems defunct
/// and acquired by cantook" (7 September 2026). So, four, all of which
/// answer today:
///
/// - Standard Ebooks' root feed is for Patrons Circle members (401, and the
///   realm says so). Its SEARCH feed answers everybody and its downloads are
///   public, and the search reads the descriptions, so the word "the" finds
///   1106 of the library's twelve hundred books, paged 48 at a time with a
///   next link: that is the address, a browse in all but name, and the
///   store's own search narrows it. Justin's "standard ebooks can be browsed
///   on browser at standardebooks.org/ebooks" is that same listing in HTML.
/// - Project Gutenberg's mobile address redirects to the main one; the main
///   one is shipped so a browse is not a redirect every time.
/// - Feedbooks' free catalogue is gone (404; the host is Cantook Market).
///
/// [`refreshed`] moves a saved shelf that still carries the old addresses.
pub const SHIPPED: [(&str, &str); 4] = [
    ("Standard Ebooks", "https://standardebooks.org/feeds/opds/all?query=the&per-page=48"),
    ("Project Gutenberg", "https://www.gutenberg.org/ebooks.opds/?format=opds"),
    ("textos.info", "https://www.textos.info/catalogo.atom"),
    ("Gallica", "https://gallica.bnf.fr/opds"),
];

/// The addresses a shelf saved before 7 September 2026 may carry, and what
/// each is now. A catalogue that is gone is dropped rather than kept as a row
/// that answers 404 for ever.
const MOVED: [(&str, Option<&str>); 4] = [
    ("https://standardebooks.org/feeds/opds", Some("https://standardebooks.org/feeds/opds/all?query=the&per-page=48")),
    ("https://standardebooks.org/feeds/opds/all?query=", Some("https://standardebooks.org/feeds/opds/all?query=the&per-page=48")),
    ("https://m.gutenberg.org/ebooks.opds/?format=opds", Some("https://www.gutenberg.org/ebooks.opds/?format=opds")),
    ("https://catalog.feedbooks.com/catalog/public_domain.atom", None),
];

/// A saved shelf with today's addresses in it. Said once when anything moved;
/// the file itself is rewritten at the next save, as every other change is.
pub fn refreshed(shelf: Vec<Catalogue>) -> Vec<Catalogue> {
    let mut out = Vec::with_capacity(shelf.len());
    let mut moved = 0;
    for c in shelf {
        match MOVED.iter().find(|(old, _)| *old == c.url) {
            Some((_, Some(new))) => {
                moved += 1;
                out.push(Catalogue { name: c.name, url: (*new).to_string() });
            }
            Some((_, None)) => moved += 1,
            None => out.push(c),
        }
    }
    if moved > 0 {
        say!(
            "libra2-launcher2: opds: {moved} saved catalogue address(es) were from before 7 \
             September 2026 and are brought up to date (Standard Ebooks searches, Gutenberg's \
             main address, Feedbooks gone)"
        );
    }
    out
}

/// One saved catalogue.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Catalogue {
    pub name: String,
    pub url: String,
}

impl Catalogue {
    pub fn new(name: &str, url: &str) -> Catalogue {
        Catalogue { name: name.to_string(), url: url.to_string() }
    }
}

/// The header the file carries, so somebody who opens it over USB can tell
/// what it is.
const HEADER: &str = "\
# libra2-linux launcher: the catalogues Get books offers.
#
# One line a catalogue, tab separated:
#
#   name  url
#
# A tab, a newline or a backslash inside a field is written \\t, \\n and \\\\.
#
# Safe to delete: this file comes back with the catalogues the device ships.
# Safe to edit with the launcher stopped; it is written whole, so an edit made
# while it is running would go with the next save.
";

/// Where the shelf lives, in the library directory beside `index.tab`.
pub fn file(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// Read the shelf out of its directory.
///
/// A MISSING FILE IS THE SHIPPED FOUR and not an empty page. Nothing is
/// written until the reader edits something, which is `libra2-ui/src/prefs.rs`'s rule
/// for the same reason: a device with no card mounted must not leave a file on
/// p1 that looks durable and is not.
pub fn load(dir: &Path) -> Vec<Catalogue> {
    let path = file(dir);
    match std::fs::read_to_string(&path) {
        Ok(text) => refreshed(parse_shelf(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => shipped(),
        Err(e) => {
            say!(
                "libra2-launcher2: opds: cannot read {}: {e}. The catalogues this device \
                 ships with are offered instead.",
                path.display()
            );
            shipped()
        }
    }
}

/// The five, as a shelf.
pub fn shipped() -> Vec<Catalogue> {
    SHIPPED.iter().map(|(n, u)| Catalogue::new(n, u)).collect()
}

/// Read the file. A line that is not two fields is reported and skipped.
///
/// AN EMPTY FILE IS AN EMPTY SHELF, which is not the same as a missing one: a
/// reader who removed every catalogue asked for a page with nothing on it, and
/// putting the five back would be the device disagreeing with them.
pub fn parse_shelf(text: &str) -> Vec<Catalogue> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((name, url)) = line.split_once('\t') else {
            say!(
                "libra2-launcher2: opds: {FILE} line {} has no tab in it, so it names no \
                 catalogue",
                n + 1
            );
            continue;
        };
        let name = unescape(name);
        let url = unescape(url);
        if name.trim().is_empty() || url.trim().is_empty() {
            say!(
                "libra2-launcher2: opds: {FILE} line {} has an empty name or address",
                n + 1
            );
            continue;
        }
        if out.len() == MAX {
            say!(
                "libra2-launcher2: opds: {FILE} carries more than {MAX} catalogues; the rest \
                 are not offered"
            );
            break;
        }
        out.push(Catalogue { name, url });
    }
    out
}

/// The file as it goes back to the card, in the order the page shows it.
pub fn render_shelf(shelf: &[Catalogue]) -> String {
    let mut out = String::from(HEADER);
    for c in shelf {
        out.push_str(&format!("{}\t{}\n", escape(&c.name), escape(&c.url)));
    }
    out
}

/// Write the shelf, whole and renamed into place. `index::Index::save`'s own
/// shape, for its own reason: a reader must not be able to catch half a file.
pub fn save(shelf: &[Catalogue], dir: &Path) -> Result<(), String> {
    if let Err(e) = std::fs::create_dir_all(dir) {
        return Err(format!("cannot make {}: {e}", dir.display()));
    }
    let path = file(dir);
    let temp = dir.join(format!("{FILE}.new"));
    std::fs::write(&temp, render_shelf(shelf).as_bytes())
        .map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
    std::fs::rename(&temp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("cannot put {} in place: {e}", path.display())
    })
}

/// A tab, a newline or a backslash written so a line survives a round trip.
/// `libra2-launcher/src/index.rs`'s own pair, which is the file format this one borrows.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            other => out.push(other),
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

// ------------------------------------------------------------------ the URL

/// What this device will fetch from.
///
/// http as well as https, and that is a decision rather than an oversight. A
/// catalogue on the public internet is https and every one of the five shipped
/// here is; a catalogue on the reader's own network - a calibre server, which
/// is round 30 - is http on a name ending in `.local`, and refusing http would
/// refuse the one catalogue that is theirs. The helper says which of the two a
/// fetch used in its own log line, so nothing is quiet about it.
pub const SCHEMES: [&str; 2] = ["https://", "http://"];

/// Is this an address this device will even try?
///
/// A NAME ENDING IN `.local` IS ACCEPTED HERE (round 28b). Resolving one is
/// the helper's job and `/usr/sbin/libra2-resolve`'s: musl's resolver speaks
/// DNS only, so a `.local` name is asked over multicast and handed to curl as
/// `--resolve`. On an image without that resolver the fetch fails with the
/// helper's own sentence naming it, which is a page that answers rather than
/// an address this page would not take.
pub fn check_url(url: &str) -> Result<(), String> {
    let url = url.trim();
    if url.is_empty() {
        return Err("A catalogue needs an address.".to_string());
    }
    if !SCHEMES.iter().any(|s| url.to_ascii_lowercase().starts_with(s)) {
        return Err(format!(
            "{url} is not an address this device can fetch. A catalogue's address begins \
             https:// or http://."
        ));
    }
    if host_of(url).is_empty() {
        return Err(format!("{url} names no host, so there is nowhere to ask."));
    }
    Ok(())
}

/// The host out of an address, with any user, port, path and query taken off.
pub fn host_of(url: &str) -> String {
    let Some(after) = url.split_once("://").map(|(_, rest)| rest) else {
        return String::new();
    };
    let authority = after
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        // Anything before an @ is a user and a password, not a host.
        .rsplit('@')
        .next()
        .unwrap_or("");
    if let Some(rest) = authority.strip_prefix('[') {
        // A bracketed literal is an IPv6 address written out.
        return rest.split(']').next().unwrap_or("").to_string();
    }
    authority.split(':').next().unwrap_or("").to_string()
}

/// The scheme and authority, which is what a root-relative href hangs off.
fn origin(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return String::new() };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    format!("{scheme}://{authority}")
}

/// One href, resolved against the feed it was found in.
///
/// Not a general RFC 3986 resolver and not trying to be: it handles the four
/// shapes a real catalogue writes - an absolute URL, a scheme-relative `//`
/// one, a root-relative `/` one and a plain relative one - because those four
/// are what the fixtures carry. Project Gutenberg writes every link
/// root-relative (`/ebooks/1342.opds`) and textos.info writes every one
/// absolute, so both shapes are exercised on real bytes rather than on
/// invented ones.
///
/// `.` and `..` segments are NOT collapsed, and that is written down rather
/// than left to be found: no feed in the fixtures uses one, a server resolves
/// them itself, and a segment walker that got it wrong would fetch the wrong
/// document silently. If a catalogue ever needs it, it belongs here with a
/// test rather than as an unremarked half-implementation.
pub fn join(base: &str, href: &str) -> String {
    let href = href.trim();
    if href.is_empty() {
        return String::new();
    }
    if href.contains("://") && !href.starts_with('/') && !href.starts_with('?') {
        return href.to_string();
    }
    if let Some(rest) = href.strip_prefix("//") {
        let scheme = base.split_once("://").map(|(s, _)| s).unwrap_or("https");
        return format!("{scheme}://{rest}");
    }
    let origin = origin(base);
    if origin.is_empty() {
        return href.to_string();
    }
    if let Some(rest) = href.strip_prefix('/') {
        return format!("{origin}/{rest}");
    }
    if href.starts_with('?') || href.starts_with('#') {
        let stem = base.split(['?', '#']).next().unwrap_or(base);
        return format!("{stem}{href}");
    }
    // A plain relative reference hangs off the directory of the base's path.
    let path = &base[origin.len()..];
    let path = path.split(['?', '#']).next().unwrap_or("");
    let dir = match path.rfind('/') {
        Some(at) => &path[..=at],
        None => "/",
    };
    format!("{origin}{dir}{href}")
}

/// Percent-encoding for a search term, RFC 3986's unreserved set kept.
///
/// A space becomes `%20` and not `+`: `+` is a form encoding and this is going
/// into a URI path or query as a URI, which is what OpenSearch's template
/// substitution asks for.
pub fn percent(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(*b as char)
            }
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

// --------------------------------------------------------------- the links

/// What a link in a feed is for.
///
/// The OPDS relations are the full URIs the specification defines. They are
/// matched with their `http://opds-spec.org/` prefix taken off, so a producer
/// that writes the short form - and textos.info writes
/// `http://opds-spec.org/subsection` where Project Gutenberg writes plain
/// `subsection` - is understood either way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// A book's file, free to take.
    Acquisition,
    /// A book's file behind money, a loan or a subscription. Recognised so the
    /// row can say so, never offered.
    Held,
    /// Part of the book rather than the book.
    Sample,
    /// Another feed, deeper in.
    Navigation,
    /// A cover or its thumbnail.
    Picture,
    /// The search this catalogue offers.
    Search,
    /// The rest of the paging chain.
    Next,
    Previous,
    First,
    Last,
    Start,
    Up,
    /// Anything else, including `self`, `alternate` and `related`.
    Other,
}

/// One `<link>`, as read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub role: Role,
    /// Absolute, resolved against the feed it was found in.
    pub href: String,
    /// The media type as the producer wrote it, or empty.
    pub kind: String,
    pub title: String,
    /// The `length` attribute OPDS puts on an acquisition link, in bytes.
    pub length: Option<u64>,
    /// `thr:count`, the number of things behind a navigation link.
    pub count: Option<u64>,
}

/// An Atom link type that names a catalogue rather than a document.
fn is_catalogue_type(kind: &str) -> bool {
    let k = kind.to_ascii_lowercase();
    k.contains("application/atom+xml")
}

/// An Atom link type that names a catalogue and nothing else.
fn is_opds_catalogue_type(kind: &str) -> bool {
    let k = kind.to_ascii_lowercase();
    is_catalogue_type(&k) && k.contains("profile=opds-catalog")
}

/// Which of the roles this rel and type are.
///
/// THE TYPE DECIDES WHERE THE REL DOES NOT. `subsection` on an Atom catalogue
/// type is a feed to open; the same word on `text/html` would be a web page
/// this device has no browser for, and is not offered. That is why both are
/// read and not just the first.
pub fn role_of(rel: &str, kind: &str) -> Role {
    let rel = rel.trim();
    let short = rel.strip_prefix("http://opds-spec.org/").unwrap_or(rel);
    let short = short.strip_prefix("https://opds-spec.org/").unwrap_or(short);
    match short {
        "acquisition" | "acquisition/open-access" => return Role::Acquisition,
        "acquisition/buy" | "acquisition/borrow" | "acquisition/subscribe" => return Role::Held,
        "acquisition/sample" => return Role::Sample,
        "image" | "image/thumbnail" => return Role::Picture,
        "search" => return Role::Search,
        "next" => return Role::Next,
        "previous" | "prev" => return Role::Previous,
        "first" => return Role::First,
        "last" => return Role::Last,
        "start" => return Role::Start,
        "up" => return Role::Up,
        _ => {}
    }
    // Everything that leads to another feed. `sort/*`, `featured`,
    // `recommended`, `shelf`, `crawlable` and `new` are all OPDS's own words
    // for "there is a feed over here", and a bare rel with a catalogue type is
    // what a great many producers write instead of any of them.
    let leads_on = matches!(short, "subsection" | "collection" | "featured" | "recommended")
        || short.starts_with("sort/")
        || short == "crawlable"
        || short == "shelf"
        || short == "new"
        || short == "popular"
        || rel.is_empty();
    if leads_on && is_catalogue_type(kind) {
        return Role::Navigation;
    }
    Role::Other
}

// -------------------------------------------------- what a file can become

/// The media types this device can take, and the extension each becomes.
///
/// THE LIST IS `files::BOOK_EXTS` READ BACKWARDS, and that is the whole rule:
/// those eight extensions are what `files::walk_books` counts as a book, so a
/// file with any other one would land on the card, be invisible in My Library
/// and look to a reader like a download that failed. A catalogue offering only
/// a PDF is told about in a sentence rather than downloaded into a hole.
pub const TAKEABLE: [(&str, &str); 9] = [
    ("application/epub+zip", "epub"),
    ("application/kepub+zip", "kepub"),
    ("application/x-kepub+zip", "kepub"),
    ("application/x-mobipocket-ebook", "mobi"),
    ("application/vnd.amazon.ebook", "azw3"),
    ("application/x-fictionbook+xml", "fb2"),
    ("text/fb2+xml", "fb2"),
    ("application/vnd.comicbook+zip", "cbz"),
    ("application/vnd.comicbook-rar", "cbr"),
];

/// The extension a media type becomes, or nothing when this device cannot
/// open it.
///
/// Parameters after a semicolon are dropped: `application/epub+zip;
/// charset=utf-8` is an EPUB, and a producer is allowed to write it that way.
pub fn ext_for(kind: &str) -> Option<&'static str> {
    let base = kind.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    TAKEABLE.iter().find(|(t, _)| *t == base).map(|(_, e)| *e)
}

/// What a reader is shown for a media type this device will not take.
///
/// The type's own subtype in capitals, so "application/pdf" reads "PDF" and
/// the sentence names the thing the catalogue actually offered.
pub fn kind_word(kind: &str) -> String {
    let base = kind.split(';').next().unwrap_or("").trim();
    let sub = base.split('/').next_back().unwrap_or(base);
    let sub = sub.trim_start_matches("x-").trim_start_matches("vnd.");
    let sub = sub.split('+').next().unwrap_or(sub);
    if sub.is_empty() {
        "an unnamed format".to_string()
    } else {
        sub.to_uppercase()
    }
}

// ---------------------------------------------------------------- an entry

/// One row of a feed.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Entry {
    pub title: String,
    pub author: String,
    /// `dcterms:publisher`, where the feed gives one, and empty where it does
    /// not (round 59).
    ///
    /// It is on the row's right-hand line because two editions of one title
    /// are otherwise the same two lines: Project Gutenberg and Standard Ebooks
    /// both serve `Middlemarch` by `George Eliot`, and a reader choosing
    /// between them on the device has nothing else to choose by.
    pub publisher: String,
    /// The summary or content, with any markup out of it. One line.
    pub summary: String,
    pub links: Vec<Link>,
}

impl Entry {
    /// The feed this row leads to, if it leads to one.
    pub fn navigation(&self) -> Option<&Link> {
        self.links.iter().find(|l| l.role == Role::Navigation)
    }

    /// Every file behind this row that this device can actually open, best
    /// first.
    ///
    /// BEST IS EPUB, and then the order [`TAKEABLE`] is written in. Every
    /// reading face, every setting and every position record in this tree was
    /// built against EPUB; the other seven open, and one of them being offered
    /// ahead of an EPUB that is sitting right beside it would be this page
    /// choosing worse for no reason. Project Gutenberg offers six files for
    /// one book and two of them are EPUB, which is exactly this case.
    pub fn files(&self) -> Vec<&Link> {
        let mut out: Vec<&Link> = self
            .links
            .iter()
            .filter(|l| l.role == Role::Acquisition && ext_for(&l.kind).is_some())
            .collect();
        out.sort_by_key(|l| {
            let ext = ext_for(&l.kind).unwrap_or("");
            let rank = TAKEABLE.iter().position(|(_, e)| *e == ext).unwrap_or(TAKEABLE.len());
            // EPUB 3 BEFORE EPUB 2 where the feed says which (7 September
            // 2026, "can we ensure we only download epub3 files"): Gutenberg
            // labels its three, and the EPUB 3 one is the one this device
            // wants whatever its size. Then a smaller file of the same
            // format first: Gutenberg's "no images" EPUB is half a megabyte
            // where its illustrated one is twenty-four, and on a six inch
            // grey panel the pictures are the part a reader is least likely
            // to want at fifty times the size.
            (rank, epub_generation(l), l.length.unwrap_or(u64::MAX))
        });
        out
    }

    /// Every acquisition link at all, whether or not it can be taken. What the
    /// sentence for an entry with nothing takeable is composed from.
    pub fn offered(&self) -> Vec<&Link> {
        self.links
            .iter()
            .filter(|l| matches!(l.role, Role::Acquisition | Role::Held | Role::Sample))
            .collect()
    }

    /// Is this a book rather than a way further in?
    pub fn is_book(&self) -> bool {
        !self.offered().is_empty()
    }
}

// ----------------------------------------------------------------- a feed

/// Where the search a catalogue offers is written down.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Search {
    /// An OpenSearch description document, to be fetched and read.
    Describe(String),
    /// A URL with `{searchTerms}` in it, ready to expand.
    Template(String),
}

/// One feed, as read.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Feed {
    pub title: String,
    pub subtitle: String,
    pub entries: Vec<Entry>,
    pub next: Option<String>,
    pub previous: Option<String>,
    pub first: Option<String>,
    pub last: Option<String>,
    pub start: Option<String>,
    pub up: Option<String>,
    pub search: Option<Search>,
    /// `opensearch:totalResults`, `itemsPerPage` and `startIndex`, where the
    /// catalogue publishes them. Read and shown; nothing is computed from them,
    /// because the paging links are the truth about where the next page is and
    /// these three are a description of a result set.
    pub total: Option<u64>,
    pub per_page: Option<u64>,
    pub start_index: Option<u64>,
}

/// Read a feed, resolving every href against the address it was fetched from.
///
/// The refusal names what the document looks like instead, because the two
/// things that actually arrive in place of a feed are an HTML login page and
/// an HTML error page, and "this is not a feed" without that is a sentence
/// nobody can act on. `fixtures/opds-standardebooks-gate.xhtml` is one of
/// those, kept as it came off the wire.
pub fn parse(xml: &str, base: &str) -> Result<Feed, String> {
    let Some(open) = find_element(xml, "feed", 0) else {
        return Err(not_a_feed(xml));
    };
    let mut feed = Feed::default();

    // The entries first, so the feed's own children can be read out of what is
    // left. An `<entry>` carries `<title>` and `<link>` elements of its own and
    // a scanner that did not take them out would read the first book's title as
    // the catalogue's.
    let mut rest = String::with_capacity(xml.len());
    let mut at = open.body_at;
    let end = xml.len();
    while at < end {
        let Some(e) = find_element(xml, "entry", at) else { break };
        rest.push_str(&xml[at..e.tag_at]);
        at = e.end_at;
        if e.body_at == e.body_end {
            // A self-closing `<entry/>` is a row with nothing in it.
            continue;
        }
        feed.entries.push(read_entry(&xml[e.body_at..e.body_end], base));
    }
    rest.push_str(&xml[at..]);

    feed.title = element_text_in(&rest, "title").unwrap_or_default();
    feed.subtitle = element_text_in(&rest, "subtitle").unwrap_or_default();
    feed.total = element_text_in(&rest, "totalResults").and_then(|v| v.trim().parse().ok());
    feed.per_page = element_text_in(&rest, "itemsPerPage").and_then(|v| v.trim().parse().ok());
    feed.start_index = element_text_in(&rest, "startIndex").and_then(|v| v.trim().parse().ok());

    for link in read_links(&rest, base) {
        match link.role {
            Role::Next => feed.next.get_or_insert(link.href),
            Role::Previous => feed.previous.get_or_insert(link.href),
            Role::First => feed.first.get_or_insert(link.href),
            Role::Last => feed.last.get_or_insert(link.href),
            Role::Start => feed.start.get_or_insert(link.href),
            Role::Up => feed.up.get_or_insert(link.href),
            Role::Search => {
                if feed.search.is_none() {
                    feed.search = Some(search_of(&link));
                }
                continue;
            }
            _ => continue,
        };
    }
    Ok(feed)
}

/// Which of the two shapes a `rel="search"` link is.
///
/// A description document says so in its type. Everything else is taken as a
/// template when it has `{searchTerms}` in it, and as a description document
/// when it does not - which is the only reading that can be right, because a
/// URL with no template in it cannot carry a search term.
fn search_of(link: &Link) -> Search {
    let kind = link.kind.to_ascii_lowercase();
    if kind.contains("opensearchdescription") {
        return Search::Describe(link.href.clone());
    }
    if link.href.contains("{searchTerms}") {
        return Search::Template(link.href.clone());
    }
    Search::Describe(link.href.clone())
}

/// What the document is, when it is not a feed.
fn not_a_feed(xml: &str) -> String {
    let head = xml.trim_start();
    let head = head.strip_prefix("<?xml").map(|r| r.split_once("?>").map(|(_, t)| t).unwrap_or(r));
    let head = head.unwrap_or(xml).trim_start();
    let what = if head.is_empty() {
        "nothing came back"
    } else if head.to_ascii_lowercase().starts_with("<!doctype html")
        || head.to_ascii_lowercase().starts_with("<html")
    {
        "a web page came back"
    } else if head.starts_with('{') || head.starts_with('[') {
        "what came back is JSON"
    } else if head.starts_with('<') {
        "what came back is XML, but not an Atom feed"
    } else {
        "what came back is not XML at all"
    };
    format!("That address does not answer with a catalogue: {what}.")
}

/// One entry's own body.
fn read_entry(body: &str, base: &str) -> Entry {
    let mut e = Entry {
        title: element_text_in(body, "title").unwrap_or_default(),
        author: String::new(),
        publisher: String::new(),
        summary: String::new(),
        links: read_links(body, base),
    };
    // `dcterms:publisher`, and `dc:publisher` where a catalogue still writes
    // the old namespace. The scanner matches on the LOCAL name, so one lookup
    // answers for both.
    e.publisher = element_text_in(body, "publisher").unwrap_or_default();
    // `<author>` is a block with a `<name>` in it, and a feed can carry more
    // than one. The first is the one a row has room for.
    if let Some(a) = find_element(body, "author", 0) {
        e.author = element_text_in(&body[a.body_at..a.body_end], "name").unwrap_or_default();
    }
    // A summary if there is one, and the content if there is not. Both may be
    // HTML - Project Gutenberg writes a whole `<div>` of it - so both go
    // through the tag stripper the details sheet already uses.
    let raw = element_text_in(body, "summary")
        .filter(|s| !s.trim().is_empty())
        .or_else(|| element_text_in(body, "content"));
    e.summary = raw.map(|s| strip_tags(&s)).unwrap_or_default();
    e
}

/// Every `<link>` in this run of XML, with its href made absolute.
fn read_links(xml: &str, base: &str) -> Vec<Link> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(tag) = next_tag(xml, at) {
        at = tag.end_at;
        if !name_is(tag.body, "link") {
            continue;
        }
        let href = attribute(tag.body, "href").map(|h| unentity(&h)).unwrap_or_default();
        if href.trim().is_empty() {
            continue;
        }
        let rel = attribute(tag.body, "rel").unwrap_or_default();
        let kind = attribute(tag.body, "type").unwrap_or_default();
        out.push(Link {
            role: role_of(&rel, &kind),
            href: join(base, &href),
            kind,
            title: attribute(tag.body, "title").map(|t| unentity(&t)).unwrap_or_default(),
            length: attribute(tag.body, "length").and_then(|v| v.trim().parse().ok()),
            count: attribute(tag.body, "count").and_then(|v| v.trim().parse().ok()),
        });
    }
    out
}

// ---------------------------------------------------------- the tag scanner

/// One opening tag, found.
struct Tag<'a> {
    /// The tag's own body, without its angle brackets.
    body: &'a str,
    /// Where the `<` is.
    at: usize,
    /// One past the `>`.
    end_at: usize,
    /// Does it close itself?
    empty: bool,
}

/// The next tag at or after `from` that is not a comment, a declaration or a
/// closing tag.
fn next_tag(xml: &str, from: usize) -> Option<Tag<'_>> {
    let mut at = from;
    while at < xml.len() {
        let rel = xml[at..].find('<')?;
        let start = at + rel;
        // A comment can hold a `>` of its own, so it is skipped whole.
        if xml[start..].starts_with("<!--") {
            match xml[start..].find("-->") {
                Some(end) => {
                    at = start + end + 3;
                    continue;
                }
                None => return None,
            }
        }
        let close = xml[start..].find('>')?;
        let body = &xml[start + 1..start + close];
        let end_at = start + close + 1;
        at = end_at;
        if body.starts_with('/') || body.starts_with('?') || body.starts_with('!') {
            continue;
        }
        return Some(Tag { body, at: start, end_at, empty: body.ends_with('/') });
    }
    None
}

/// Does this tag body open an element with this local name? Namespace prefixes
/// are ignored, which is `epub::name_matches`'s rule and the same one applies:
/// the prefix is the producer's choice, and `dcterms:extent` and `extent` are
/// one element to a reader.
fn name_is(body: &str, local: &str) -> bool {
    let name = body.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("");
    let name = name.rsplit(':').next().unwrap_or(name);
    name.eq_ignore_ascii_case(local)
}

/// One element, found whole.
struct Element {
    /// Where its opening `<` is.
    tag_at: usize,
    /// Where its body begins, which is one past its opening `>`.
    body_at: usize,
    /// Where its body ends, which is at its closing `<`.
    body_end: usize,
    /// One past its closing `>`, or past the opening tag when it closes itself.
    end_at: usize,
}

/// The next element with this local name at or after `from`, body and all.
///
/// It counts nested elements of the same name, so a `<content>` that contains
/// a `<content>` comes back whole. Nothing in Atom nests `<entry>`, but a
/// scanner that took the first closing tag it saw would be one that a feed
/// could break by being valid.
fn find_element(xml: &str, local: &str, from: usize) -> Option<Element> {
    let mut at = from;
    loop {
        let tag = next_tag(xml, at)?;
        at = tag.end_at;
        if !name_is(tag.body, local) {
            continue;
        }
        if tag.empty {
            return Some(Element {
                tag_at: tag.at,
                body_at: tag.end_at,
                body_end: tag.end_at,
                end_at: tag.end_at,
            });
        }
        let body_at = tag.end_at;
        let mut depth = 1usize;
        let mut scan = body_at;
        while depth > 0 {
            let open = find_named_open(xml, local, scan);
            let close = find_named_close(xml, local, scan);
            let Some((close_at, close_end)) = close else { return None };
            match open {
                Some(o) if o.0 < close_at => {
                    depth += 1;
                    scan = o.1;
                }
                _ => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(Element {
                            tag_at: tag.at,
                            body_at,
                            body_end: close_at,
                            end_at: close_end,
                        });
                    }
                    scan = close_end;
                }
            }
        }
        return None;
    }
}

/// The next opening tag of this name that does not close itself: where it
/// starts and where it ends.
fn find_named_open(xml: &str, local: &str, from: usize) -> Option<(usize, usize)> {
    let mut at = from;
    loop {
        let tag = next_tag(xml, at)?;
        at = tag.end_at;
        if name_is(tag.body, local) && !tag.empty {
            return Some((tag.at, tag.end_at));
        }
    }
}

/// The next closing tag of this name: where it starts and where it ends.
fn find_named_close(xml: &str, local: &str, from: usize) -> Option<(usize, usize)> {
    let mut at = from;
    while at < xml.len() {
        let rel = xml[at..].find("</")?;
        let start = at + rel;
        let close = xml[start..].find('>')?;
        let body = &xml[start + 2..start + close];
        at = start + close + 1;
        if name_is(body, local) {
            return Some((start, at));
        }
    }
    None
}

/// The text of the first element with this local name, entities resolved and
/// the producer's indentation collapsed.
fn element_text_in(xml: &str, local: &str) -> Option<String> {
    let e = find_element(xml, local, 0)?;
    if e.body_at == e.body_end {
        return Some(String::new());
    }
    let raw = unentity(&xml[e.body_at..e.body_end]);
    Some(raw.split_whitespace().collect::<Vec<_>>().join(" "))
}

// ------------------------------------------------------------- OpenSearch

/// The template out of an OpenSearch description document.
///
/// A document offers several `<Url>` elements and this picks the one that
/// answers with a catalogue: an OPDS profile first, a plain Atom type second,
/// and nothing else at all. `text/html` would be a web page and this device
/// has no browser; `application/x-suggestions+json` is the type-ahead list,
/// which is not a search result. Project Gutenberg's document offers all three
/// and textos.info's offers three of its own, so both are exercised.
pub fn opensearch_template(xml: &str) -> Result<String, String> {
    let mut best: Option<(u8, String)> = None;
    let mut at = 0;
    while let Some(tag) = next_tag(xml, at) {
        at = tag.end_at;
        if !name_is(tag.body, "url") {
            continue;
        }
        let Some(template) = attribute(tag.body, "template").map(|t| unentity(&t)) else {
            continue;
        };
        let kind = attribute(tag.body, "type").unwrap_or_default();
        let rel = attribute(tag.body, "rel").unwrap_or_default();
        if rel.eq_ignore_ascii_case("suggestions") {
            continue;
        }
        let rank = if is_opds_catalogue_type(&kind) {
            0
        } else if is_catalogue_type(&kind) {
            1
        } else {
            continue;
        };
        match &best {
            Some((r, _)) if *r <= rank => {}
            _ => best = Some((rank, template)),
        }
    }
    match best {
        Some((_, t)) => Ok(t),
        None => Err(
            "That catalogue's search offers nothing this device can read: it answers in a \
             format this reader has no way to show."
                .to_string(),
        ),
    }
}

/// OpenSearch's own defaults for the parameters a client is expected to fill.
///
/// The specification names all four: `language` defaults to `*`, the two
/// encodings to `UTF-8`, and an index parameter to its element's `indexOffset`
/// or `pageOffset`, which default to 1. They are here so a required parameter
/// in a template is answered with the answer the specification gives rather
/// than with a guess.
///
/// AND `count`, WHICH IS THE CLIENT'S TO NAME: "the number of search results
/// per page desired by the search client". Standard Ebooks' template requires
/// it (bench, 7 September 2026: "That catalogue's search asks for something
/// this device cannot supply (count)"), and 48 is the page that catalogue's
/// own listing uses, so a search fetches four of this page's worth at a time
/// rather than twelve rows a round trip.
const OPENSEARCH_DEFAULTS: [(&str, &str); 6] = [
    ("startIndex", "1"),
    ("startPage", "1"),
    ("count", "48"),
    ("language", "*"),
    ("inputEncoding", "UTF-8"),
    ("outputEncoding", "UTF-8"),
];

/// Fill a template with what a reader typed.
///
/// THE ORDER IS: the search terms, then [`OPENSEARCH_DEFAULTS`], then the
/// question mark. A parameter the specification gives a default for is filled
/// with that default whether or not it is optional, because a value the
/// specification names is better than no value; a `{name?}` left over after
/// that is removed, which is what a client does with an optional parameter it
/// cannot fill; and a REQUIRED one it cannot fill is a refusal NAMING IT,
/// because a template silently left with a brace in it would be fetched as a
/// literal and come back as a 404 that said nothing about why.
pub fn expand(template: &str, terms: &str) -> Result<String, String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let tail = &rest[open..];
        let Some(close) = tail.find('}') else {
            out.push_str(tail);
            return Ok(out);
        };
        let raw = &tail[1..close];
        rest = &tail[close + 1..];
        let optional = raw.ends_with('?');
        let name = raw.trim_end_matches('?');
        // A namespace prefix on a parameter is the extension's, and the local
        // name is what names the parameter.
        let local = name.rsplit(':').next().unwrap_or(name);
        if local == "searchTerms" {
            out.push_str(&percent(terms));
            continue;
        }
        if let Some((_, value)) = OPENSEARCH_DEFAULTS.iter().find(|(n, _)| *n == local) {
            out.push_str(value);
            continue;
        }
        if optional {
            continue;
        }
        return Err(format!(
            "That catalogue's search asks for something this device cannot supply ({local}), \
             so it cannot be searched from here."
        ));
    }
    out.push_str(rest);
    Ok(out)
}

// ------------------------------------------------------ where a book lands

/// The directory books live in on the card.
///
/// `LIBRA2_BOOKS_DIR` in the app contract (docs/apps.md section 4), and the
/// directory round 28's file server serves. It is inside the tree
/// `files::walk_books` walks, which is what makes a downloaded book turn up in
/// My Library with no further arrangement at all.
pub const BOOKS_SUBDIR: &str = "books";

/// That directory, under whatever the card is mounted at.
pub fn books_dir(onboard: &Path) -> PathBuf {
    onboard.join(BOOKS_SUBDIR)
}

/// The books directory a catalogue's downloads go into.
///
/// One directory per catalogue, under the books directory the card already
/// has, so a reader can tell where a book came from by where it is and can
/// delete a whole catalogue's worth over USB in one gesture.
pub fn dir_for(books: &Path, catalogue: &str) -> PathBuf {
    books.join(folder(catalogue))
}

/// A name vfat will take, which may be empty.
///
/// vfat refuses `" * / : < > ? \ |` and every control character, and it treats
/// a trailing dot or space as not being there. Each of those becomes a space
/// and runs of space collapse, so `textos.info` stays `textos.info` and a
/// catalogue called `Books: new/old` becomes `Books new old`.
///
/// IT CAN COME BACK EMPTY, and the two callers answer that differently: a
/// directory has to be called something and a book's name has two halves,
/// either of which is allowed to be missing.
pub fn safe_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_control() || matches!(c, '"' | '*' | '/' | ':' | '<' | '>' | '?' | '\\' | '|') {
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
    out.trim_end_matches('.').trim().to_string()
}

/// A catalogue's name as a directory name on vfat.
///
/// A name that is nothing but forbidden characters becomes `Catalogue`, which
/// is a directory a reader can find rather than a name made of percent signs.
pub fn folder(name: &str) -> String {
    let out = safe_name(name);
    if out.is_empty() {
        "Catalogue".to_string()
    } else {
        out
    }
}

/// The longest name this writes, in bytes.
///
/// NOT AN ARBITRARY CAP: a vfat long name is 255 UTF-16 code units, and 200
/// bytes of UTF-8 cannot exceed that. It is here so a catalogue with a
/// three-line title cannot produce a name the filesystem refuses after the
/// download has already finished.
const NAME_BYTES: usize = 200;

/// What a book is called on the card.
///
/// `<title> - <author>.<ext>`, which is the shape a reader who has ever copied
/// books onto one of these by hand already writes, and which My Library's own
/// fallback for a file with no metadata splits back apart on " - "
/// (`libra2-ui/src/bookmeta.rs`). The metadata inside the book is what actually fills the
/// row; this is what the file is called.
pub fn book_name(title: &str, author: &str, ext: &str) -> String {
    let title = safe_name(title);
    let author = safe_name(author);
    let stem = if author.is_empty() || title.is_empty() {
        format!("{title}{author}")
    } else {
        format!("{title} - {author}")
    };
    let stem = if stem.trim().is_empty() { "Book".to_string() } else { stem };
    let room = NAME_BYTES.saturating_sub(ext.len() + 1);
    let mut cut = stem.len().min(room);
    while cut > 0 && !stem.is_char_boundary(cut) {
        cut -= 1;
    }
    let stem = stem[..cut].trim_end().trim_end_matches('.').to_string();
    let stem = if stem.is_empty() { "Book".to_string() } else { stem };
    format!("{stem}.{ext}")
}

/// The separator between a book's format and its size.
///
/// U+00B7 MIDDLE DOT, named here for `libra2-files/src/view.rs`'s reason: the
/// software renderer only embeds characters it can see in a .slint literal, so
/// a non-ASCII character Rust composes at run time draws as a blank gap unless
/// the .slint declares it. `ui/app.slint` carries it and the coverage test
/// walks it. It is the same glyph and the same line My Library's own rows put
/// between `EPUB` and a size, so a book that has been downloaded reads the same
/// as one that was already there.
pub const MID_DOT: char = '\u{b7}';

/// A size in bytes as a reader reads it. `update::fmt_size`, which is where
/// this UI already writes one.
pub fn fmt_size(bytes: u64) -> String {
    crate::update::fmt_size(bytes)
}

// -------------------------------------------------------------- the helper

/// The helper, and the one place its path is written down.
pub const HELPER: &str = "/usr/sbin/libra2-opds";

/// The prefix it puts on every line of its own stderr.
const PREFIX: &str = "libra2-opds: ";

/// Where a fetched feed is put before it is read.
///
/// Under the launcher's state directory on p1, which is CACHE: a feed is the
/// catalogue's answer to one question at one moment and there is nothing in it
/// a reader would be upset to lose (docs/apps.md section 4).
pub const FEED_FILE: &str = "/var/lib/libra2/launcher/opds-feed.xml";

/// The helper the launcher will actually run. Overridable in the field without
/// a rebuild, in the tradition of LIBRA2_WIFI, LIBRA2_UPDATE and LIBRA2_SHARE.
pub fn helper() -> String {
    std::env::var("LIBRA2_OPDS").unwrap_or_else(|_| HELPER.to_string())
}

/// Where the feed the helper fetched is read from.
pub fn feed_file() -> String {
    std::env::var("LIBRA2_OPDS_FEED").unwrap_or_else(|_| FEED_FILE.to_string())
}

/// The helper's own last line, which is why it refused.
pub fn reason(stderr: &str) -> String {
    if stderr.contains("curl: (7)") {
        return "Cannot connect. Check the server address, port and OPDS path.".into();
    }
    if stderr.contains("curl: (6)") {
        return "The server name could not be resolved. Check the address and Wi-Fi connection.".into();
    }
    if stderr.contains("curl: (28)") {
        return "The catalogue took too long to answer. Check the connection and try again.".into();
    }
    crate::update::last_sentence(
        stderr,
        PREFIX,
        "That catalogue could not be reached, and nothing said why.",
    )
}

/// One line off the helper's stdout while a download is running.
///
/// `progress<TAB>SOFAR<TAB>TOTAL`, where TOTAL is `-` when the far end never
/// said how big the file is - which is most of them: only Project Gutenberg
/// puts a `length` on its acquisition links out of the five shipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub so_far: u64,
    pub total: Option<u64>,
}

impl Progress {
    /// What the band says, after the book's own title.
    ///
    /// A PERCENTAGE WHEN THE SIZE IS KNOWN AND A COUNT WHEN IT IS NOT, rather
    /// than a percentage of a guess. A bar creeping towards a number nobody
    /// published is the kind of progress that is wrong at the end.
    pub fn word(&self) -> String {
        match self.total {
            Some(total) if total > 0 => {
                let pct = (self.so_far.min(total) as f64 / total as f64 * 100.0).round();
                format!("{pct:.0}%")
            }
            _ => fmt_size(self.so_far),
        }
    }
}

/// Read one `progress` line. Anything else is not one.
pub fn parse_progress(line: &str) -> Option<Progress> {
    let mut f = line.trim_end().split('\t');
    if f.next()? != "progress" {
        return None;
    }
    let so_far = f.next()?.parse().ok()?;
    let total = match f.next()? {
        "-" => None,
        n => n.parse().ok(),
    };
    Some(Progress { so_far, total })
}

// ------------------------------------------------------------- the pages

/// Which of the two pages the reader is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The catalogues, which is where Get books opens.
    Shelf,
    /// One catalogue's feed.
    Feed,
}

/// Which end of the list a fetched feed page is joined to (round 59).
///
/// THE CATALOGUE CONTINUES rather than being replaced. From the bench, 6
/// September 2026, on Get books at max.local, By Title: "the list is cut short
/// with lots of empty space on page 4". The calibre feed holds thirty entries
/// a page and says where the next thirty are; the client used to REPLACE what
/// was on the glass with them, so three entries on page four with nothing to
/// say that more existed read as the end of the library. Now the next page is
/// fetched behind the reader and appended, and the list is one list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Join {
    /// The feed after the one in hand: its entries go on the end.
    After,
    /// The feed before it, which is what a catalogue entered part way through
    /// offers: its entries go on the front, and the page the reader is looking
    /// at moves down the list with them so the rows under their eyes do not
    /// change.
    Before,
}

/// What one run of the helper was for.
///
/// A FETCH AND A DOWNLOAD ARE TWO SLOTS AND NOT ONE, because they are two
/// different waits: a feed is a document that arrives in a second and a book is
/// a file that takes a minute, and a reader who has started a download is meant
/// to be able to keep browsing while it runs. What cannot happen is two fetches
/// at once, which would be two answers about one page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    /// A feed one step deeper: a catalogue opened, or a subsection followed.
    Enter(String),
    /// The same, for a search: one step deeper, carrying the terms so the chip
    /// over the results says what was asked for.
    Search(String, String),
    /// Another page of the list in hand, to be JOINED to it (round 59). The
    /// trail does not grow: backing out of a list a reader has read four pages
    /// of is one press, not four.
    More(String, Join),
    /// An OpenSearch description document, to be read for its template and
    /// then searched with the terms carried alongside it.
    Describe(String, String),
}

impl Job {
    /// The address this job asks for.
    pub fn url(&self) -> &str {
        match self {
            Job::Enter(u) => u,
            Job::Search(u, _) => u,
            Job::More(u, _) => u,
            Job::Describe(u, _) => u,
        }
    }

    /// What the band says while it is out.
    pub fn line(&self) -> String {
        let host = host_of(self.url());
        match self {
            Job::Describe(..) => format!("Asking {host} how it is searched."),
            // A LINE FOR THE BACKGROUND FETCH TOO (round 59). It is started
            // behind the reader rather than by a press, and it still says so:
            // this device has no other surface, the words are cleared the
            // moment the rows arrive, and the alternative is a wait with
            // nothing on the glass to explain it.
            Job::More(..) => format!("Asking {host} for more."),
            _ => format!("Asking {host}."),
        }
    }
}

/// A download in flight.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    /// The book's own title, which is what the band says.
    pub title: String,
    /// Where it is going.
    pub dest: PathBuf,
    pub progress: Progress,
}

/// The two menus a catalogue row offers.
pub const ROW_MENU: [&str; 2] = ["Edit", "Remove"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowAction {
    Edit,
    Remove,
}

impl RowAction {
    pub fn of_row(i: usize) -> Option<RowAction> {
        match i {
            0 => Some(RowAction::Edit),
            1 => Some(RowAction::Remove),
            _ => None,
        }
    }
}

/// How many rows a page of either screen holds.
///
/// NINE AND NOT TEN, which is one fewer than the Authors tab this register
/// comes from, and since round 60 it is derived rather than declared. My
/// Library puts its notice line at 1493, over the foot of a tenth row it is
/// willing to cover because a notice there is rare and a row is 120 px tall.
/// This page's band is not rare: it carries a running download's percentage
/// for as long as the download runs, and a percentage drawn across the bottom
/// of a book's title would be two things in one place for a minute at a time.
/// So the band's top is this list's FLOOR, and `libra2-ui/src/listgeom.rs::OPDS` divides the
/// paper above it by the row.
pub const ROWS: usize = crate::listgeom::OPDS.rows();

/// One feed the reader walked out of, kept whole so the back chevron costs no
/// network at all.
///
/// A URL AND A PARSED FEED, and not a URL alone. Backing out of a subsection
/// is a press a reader makes constantly and asking the catalogue again for a
/// document it has already sent would put a second's wait behind every one of
/// them. What it costs is the feeds of one browse held in memory, which for the
/// biggest page any of the five shipped catalogues serves is under a hundred
/// kilobytes each, and the trail goes with the catalogue when it is closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Crumb {
    pub url: String,
    pub feed: Feed,
    pub page: usize,
    /// What the Search chip said over this feed, so backing out of a
    /// subsection of a search result does not leave the chip claiming the rows
    /// are somebody's search when they are not.
    pub searched: String,
}

/// Everything both pages are drawn from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    pub stage: Stage,
    /// EPUB 3 only, or any format this device opens: home.conf's
    /// `books-epub3-only`, seeded by the launcher and moved by the shelf's own
    /// last row.
    pub epub3_only: bool,
    /// The saved catalogues, in the order they are shown.
    pub shelf: Vec<Catalogue>,
    /// Which catalogue is open, by name. Empty on the shelf.
    pub open: String,
    /// Where the feed on the glass was fetched from, which is what its hrefs
    /// are resolved against.
    pub url: String,
    /// The feed on the glass.
    pub feed: Feed,
    /// Where in the feed's own entries the reader is.
    pub page: usize,
    /// The feeds walked out of, outermost first. The back chevron pops one.
    pub trail: Vec<Crumb>,
    /// The run of the helper that is out, if any.
    pub running: Option<Job>,
    /// The download that is out, if any.
    pub download: Option<Download>,
    /// One line, in whoever's words it is.
    pub notice: String,
    /// Which row's menu is open, or none.
    pub menu: Option<usize>,
    /// What the sheet on top of this page is asking for, if one is up.
    pub asking: Option<Asking>,
    /// How this CATALOGUE is searched, which is not the same as how the feed
    /// on the glass is.
    ///
    /// A catalogue advertises its search on its front feed and very often on
    /// nothing else: textos.info's search results carry no `rel="search"` of
    /// their own. So this is taken from the first feed that offers one and
    /// kept for as long as the catalogue is open, and a deeper feed with a
    /// search of its own replaces it. A chip that vanished the moment a reader
    /// searched would be a control that disappeared when it was used.
    pub search: Option<Search>,
    /// The template, once a description document has been read for it. Kept
    /// alongside for as long as the catalogue is open, so a second search
    /// costs one request rather than two.
    pub template: Option<String>,
    /// What was last searched for, which is what the chip says.
    pub searched: String,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            epub3_only: false,
            stage: Stage::Shelf,
            shelf: Vec::new(),
            open: String::new(),
            url: String::new(),
            feed: Feed::default(),
            page: 0,
            trail: Vec::new(),
            running: None,
            download: None,
            notice: String::new(),
            menu: None,
            asking: None,
            search: None,
            template: None,
            searched: String::new(),
        }
    }
}

impl Page {
    pub fn new(shelf: Vec<Catalogue>) -> Page {
        Page { shelf, ..Page::default() }
    }

    /// The reader has opened Get books. Back to the shelf, whatever was on the
    /// glass last time.
    ///
    /// A VISIT STARTS AT THE SHELF and does not remember which feed was open.
    /// A feed is a document fetched over a network that may not be there any
    /// more, and a page that came back showing yesterday's rows would be
    /// offering books off a catalogue nobody had asked again.
    pub fn opened(&mut self) {
        self.stage = Stage::Shelf;
        self.close();
        self.notice.clear();
    }

    /// Put the open catalogue away, keeping the shelf and anything downloading.
    fn close(&mut self) {
        self.open.clear();
        self.url.clear();
        self.feed = Feed::default();
        self.trail.clear();
        self.page = 0;
        self.menu = None;
        self.search = None;
        self.template = None;
        self.searched.clear();
    }

    /// A feed one step deeper. What is on the glass becomes a crumb.
    ///
    /// The FIRST feed of a catalogue pushes nothing, because there is nothing
    /// on the glass yet: backing out of it is the press that leaves the
    /// catalogue for the shelf.
    pub fn enter(&mut self, url: &str, feed: Feed) {
        if !self.url.is_empty() {
            self.trail.push(Crumb {
                url: std::mem::take(&mut self.url),
                feed: std::mem::take(&mut self.feed),
                page: self.page,
                searched: std::mem::take(&mut self.searched),
            });
        }
        self.searched.clear();
        self.url = url.to_string();
        self.feed = feed;
        self.adopt_search();
        self.page = 0;
        self.stage = Stage::Feed;
    }

    /// Another page of the list already on the glass, JOINED to it (round 59).
    ///
    /// THE CATALOGUE CONTINUES. This used to be `replace`, which put the next
    /// thirty entries on the glass in place of the thirty in hand; the ruling
    /// of 6 September 2026 is that the list is one list, so the entries are
    /// appended and the rail's total grows with them. The trail does not grow
    /// either way: backing out of a list a reader has read four pages of is
    /// one press.
    ///
    /// WHAT IS TAKEN FROM THE NEW FEED IS ITS ENTRIES AND ITS OWN NEXT LINK,
    /// and nothing else. The title, the subtitle and the search stay the
    /// list's own: a catalogue that titles page two `... :: By Title (2)`
    /// would otherwise rename the page under the reader. `total` is taken when
    /// the feed in hand had none, because a catalogue that publishes it at all
    /// usually publishes it on every page.
    ///
    /// The address is NOT taken either. `self.url` is what the feed's own
    /// hrefs were resolved against and every entry's links are absolute
    /// already, so the list keeps the address it was entered at and the back
    /// chevron still lands where it went in.
    pub fn append(&mut self, feed: Feed) {
        let mut feed = feed;
        self.feed.entries.append(&mut feed.entries);
        self.feed.next = feed.next;
        if self.feed.total.is_none() {
            self.feed.total = feed.total;
        }
        self.stage = Stage::Feed;
    }

    /// The same at the other end, for a feed entered part way through.
    ///
    /// THE ROWS UNDER THE READER'S EYES DO NOT MOVE. The earlier entries go on
    /// the front of the list, so every index after them shifts; the page the
    /// reader is on is worked out again from the entry that was at the top of
    /// it, which is the only reading of "nothing moved" that survives a page
    /// of thirty entries being pushed in above.
    pub fn prepend(&mut self, feed: Feed) {
        let mut feed = feed;
        let first = self.page * ROWS;
        let n = feed.entries.len();
        feed.entries.append(&mut self.feed.entries);
        self.feed.entries = feed.entries;
        self.feed.previous = feed.previous;
        if self.feed.total.is_none() {
            self.feed.total = feed.total;
        }
        self.page = (first + n) / ROWS;
        self.stage = Stage::Feed;
    }

    /// The next feed page to fetch behind the reader, if there is one to want.
    ///
    /// ON THE LAST LOADED PAGE OR THE ONE BEFORE IT, which is the ruling's own
    /// figure. One page of warning is what a catalogue that answers in a
    /// second buys: a reader who turns onto the last page of what is loaded
    /// finds the next thirty already under it more often than not, and one who
    /// jumps to the end with the thumb waits for one fetch rather than for
    /// one per page they crossed.
    pub fn wants_more(&self) -> Option<&str> {
        if self.stage != Stage::Feed {
            return None;
        }
        let local = pages_of(self.feed.entries.len());
        if self.page + 2 < local {
            return None;
        }
        self.feed.next.as_deref()
    }

    /// And the page before the first loaded one, on the same rule.
    pub fn wants_earlier(&self) -> Option<&str> {
        if self.stage != Stage::Feed {
            return None;
        }
        if self.page > 1 {
            return None;
        }
        self.feed.previous.as_deref()
    }

    /// Take the feed's own search, if it has one, as the catalogue's.
    ///
    /// A feed that offers none leaves the last one standing rather than
    /// clearing it: see the note on [`Page::search`].
    fn adopt_search(&mut self) {
        if let Some(s) = self.feed.search.clone() {
            if Some(&s) != self.search.as_ref() {
                // A different search means a different template, so the one
                // that was read for the old link goes with it.
                self.template = None;
            }
            self.search = Some(s);
        }
    }

    /// The back chevron. Answers false when there is nothing left to pop,
    /// which is the press that leaves the catalogue for the shelf.
    pub fn back(&mut self) -> bool {
        self.menu = None;
        let Some(crumb) = self.trail.pop() else {
            return false;
        };
        self.url = crumb.url;
        self.feed = crumb.feed;
        self.page = crumb.page;
        self.searched = crumb.searched;
        true
    }

    /// The reader has left the catalogue for the shelf.
    pub fn to_shelf(&mut self) {
        self.stage = Stage::Shelf;
        self.close();
    }

    /// The entry a row of the feed is, if the row is one.
    pub fn entry(&self, row: usize) -> Option<&Entry> {
        if self.stage != Stage::Feed {
            return None;
        }
        self.feed.entries.get(self.page * ROWS + row)
    }

    /// The catalogue a row of the shelf is, if the row is one.
    pub fn catalogue(&self, row: usize) -> Option<&Catalogue> {
        if self.stage != Stage::Shelf {
            return None;
        }
        self.shelf.get(row)
    }

    /// What the page is called on the glass.
    pub fn heading(&self) -> String {
        match self.stage {
            Stage::Shelf => "Get books".to_string(),
            Stage::Feed => {
                if self.feed.title.trim().is_empty() {
                    self.open.clone()
                } else {
                    self.feed.title.clone()
                }
            }
        }
    }

    /// What the Search chip says, or nothing where there is no search to make.
    ///
    /// "This catalogue" before one has been made, which is what pressing the
    /// chip does; the terms afterwards, which is what the rows on the glass
    /// are. A chip is a control that says its current value, and those two are
    /// the honest readings of it.
    pub fn chip(&self) -> String {
        if self.stage != Stage::Feed {
            return String::new();
        }
        if self.search.is_none() && self.template.is_none() {
            return String::new();
        }
        if self.searched.is_empty() {
            "this catalogue".to_string()
        } else {
            self.searched.clone()
        }
    }

    /// The band at the foot, which can carry two things at once.
    ///
    /// A download's line FIRST and the notice under it, because the download
    /// is the thing that is still happening and the notice is what already
    /// did. Both, rather than one winning, so a refusal is not swallowed by a
    /// download that is minutes long.
    pub fn band(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        if let Some(d) = &self.download {
            lines.push(downloading_line(d));
        }
        if !self.notice.is_empty() {
            lines.push(self.notice.clone());
        }
        lines.join("\n")
    }

    /// What is said where the rows would have been, when there are none.
    pub fn empty_line(&self) -> String {
        if !self.rows().is_empty() {
            return String::new();
        }
        match self.stage {
            // The shelf is never empty: with room for another catalogue there
            // is the row that adds one, and with no room there are eight
            // catalogues. So there is nothing for this to say.
            Stage::Shelf => String::new(),
            Stage::Feed => {
                if self.running.is_some() {
                    String::new()
                } else {
                    "That catalogue answered with nothing on this page.".to_string()
                }
            }
        }
    }

    /// The rows the current page of the current screen holds.
    pub fn rows(&self) -> Vec<Row> {
        match self.stage {
            Stage::Shelf => self.shelf_rows(),
            Stage::Feed => self.feed_rows(),
        }
    }

    /// The shelf, and the row that adds to it.
    ///
    /// The add row is drawn in ink and takes a press exactly like every other
    /// row, and it is NOT drawn when the shelf is full: a row that could not
    /// act is not drawn at all, which is this UI's rule since round 23. The
    /// band says why it is not there.
    fn shelf_rows(&self) -> Vec<Row> {
        let mut out: Vec<Row> = self
            .shelf
            .iter()
            .map(|c| Row {
                title: c.name.clone(),
                // A CATALOGUE HAS NO SECOND LINE. Its host is what it is, and
                // that is already the right-hand column.
                sub: String::new(),
                detail: host_of(&c.url),
                has_menu: true,
                kind: RowKind::Catalogue,
            })
            .collect();
        if self.shelf.len() < MAX {
            out.push(Row {
                title: "Add a catalogue".to_string(),
                sub: String::new(),
                detail: String::new(),
                has_menu: false,
                kind: RowKind::Add,
            });
        }
        out.push(Row {
            title: "Download".to_string(),
            sub: String::new(),
            detail: format_word(self.epub3_only).to_string(),
            has_menu: false,
            kind: RowKind::Format,
        });
        out
    }

    /// One page of the open feed's entries.
    fn feed_rows(&self) -> Vec<Row> {
        let from = self.page * ROWS;
        self.feed
            .entries
            .iter()
            .skip(from)
            .take(ROWS)
            .map(|e| Row {
                title: if e.title.trim().is_empty() {
                    "Untitled".to_string()
                } else {
                    e.title.clone()
                },
                // THE ROW SAYS THE AUTHOR (round 59), on the line My
                // Library's own rows put one on. A way further in has none and
                // draws one line, which is what a name row is.
                sub: if e.is_book() { e.author.trim().to_string() } else { String::new() },
                detail: entry_detail(e),
                has_menu: false,
                kind: if e.is_book() { RowKind::Book } else { RowKind::Deeper },
            })
            .collect()
    }

    /// How many pages the bar shows, and where the reader is on it.
    ///
    /// THE BAR SPANS THE WHOLE CHAIN AND NOT JUST WHAT IS IN HAND. A feed page
    /// carries as many entries as the catalogue chose to put in it - fifty on
    /// textos.info, twenty-five on Project Gutenberg - and the feed says
    /// whether there is another page either side of it. So the bar gets one
    /// extra position for a `previous` that exists and one for a `next`, and a
    /// press on either end fetches that page rather than doing nothing. The
    /// thumb is then honest about there being more in both directions, which is
    /// the thing a reader is actually asking the bar.
    pub fn paging(&self) -> (usize, usize) {
        match self.stage {
            Stage::Shelf => (0, 1),
            Stage::Feed => {
                let local = pages_of(self.feed.entries.len());
                let before = usize::from(self.feed.previous.is_some());
                let after = usize::from(self.feed.next.is_some());
                // WHAT IS LOADED PLUS ONE while a next link remains (round
                // 59), which is what the extra position has always been - and
                // what it means has changed: a press on it used to REPLACE the
                // list with the next feed page and now it joins that page to
                // the end of it, so the position stops being an extra page and
                // becomes the page the reader was already asking for.
                //
                // AND THE WHOLE SET WHERE THE CATALOGUE SAYS HOW BIG IT IS.
                // `opensearch:totalResults` is a count of the entries the
                // search or the listing has, so the pages it makes are known
                // before they are fetched and the thumb can be honest about
                // where in the whole the reader is rather than about where in
                // what has arrived. It is never allowed to be SMALLER than
                // what is loaded: a catalogue whose count is stale must not
                // hide rows that are on the glass.
                let known = self
                    .feed
                    .total
                    .map(|t| pages_of(t as usize))
                    .filter(|_| before == 0)
                    .map(|t| t.max(local));
                let pages = known.unwrap_or(local + after);
                (self.page + before, pages + before)
            }
        }
    }

    /// `30 of 128`, or nothing where the catalogue does not say how many there
    /// are.
    ///
    /// ENTRIES AND NOT PAGES, because the number a catalogue publishes is a
    /// count of books and a reader comparing "30" against a page of rows can
    /// see what it means. It goes in the head's caps sub-line, under the
    /// feed's own title.
    pub fn count_line(&self) -> String {
        if self.stage != Stage::Feed {
            return String::new();
        }
        let Some(total) = self.feed.total else { return String::new() };
        if total == 0 {
            return String::new();
        }
        format!("{} of {}", self.feed.entries.len(), total)
    }

    /// What a press on the bar means.
    ///
    /// A press past what is loaded asks the catalogue for the next page and
    /// JOINS it to the list (round 59), so the reader stays where they are
    /// until the rows arrive rather than being taken to a page that is not
    /// there yet. Most presses never reach that position at all, because
    /// [`Page::wants_more`] has already fetched it.
    pub fn paged(&self, to: usize) -> Paged {
        if self.stage != Stage::Feed {
            return Paged::Nothing;
        }
        let local = pages_of(self.feed.entries.len());
        let before = usize::from(self.feed.previous.is_some());
        if before == 1 && to == 0 {
            return Paged::Previous;
        }
        let want = to - before;
        if want >= local {
            return if self.feed.next.is_some() { Paged::Next } else { Paged::Nothing };
        }
        Paged::Local(want)
    }

    /// The two halves of the page head: the feed's own name, and the crumb
    /// under or beside it (round 59).
    ///
    /// CATALOGUES WRITE A PATH INTO THE TITLE. calibre's feed for the By Title
    /// listing is titled `calibre Library :: By Title`, and drawing that
    /// verbatim in a page head puts a separator nothing else on this device
    /// uses at the top of the screen. So the title is split at the `::` the
    /// catalogue put there: the first part is the library's name and the rest
    /// is where in it the reader is, which is exactly what a crumb is.
    ///
    /// A SEARCH'S CRUMB IS THE WORDS, because the rows are the answer to them
    /// and the feed's own title for a result set is usually the query repeated
    /// back in the catalogue's phrasing rather than in the reader's.
    pub fn head(&self) -> (String, String) {
        if self.stage != Stage::Feed {
            return (self.heading(), String::new());
        }
        let whole = self.heading();
        let mut parts = whole.split("::").map(|p| p.trim()).filter(|p| !p.is_empty());
        let title = parts.next().unwrap_or_default().to_string();
        // A catalogue two levels down writes two of them, and the crumb keeps
        // both with the separator every other caps line on this device uses.
        let crumb = parts.collect::<Vec<_>>().join(DOT);
        if !self.searched.is_empty() {
            return (title, self.searched.clone());
        }
        (title, crumb)
    }
}

/// What the paging bar was asking for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paged {
    Local(usize),
    Next,
    Previous,
    Nothing,
}

/// Where this page's rows begin on the glass, which is `Theme.opds-top`.
///
/// IT MOVED IN ROUND 59, from under the tab rule to under the page head Manage
/// books draws, so it is read off `listgeom` rather than off My Library's
/// `NAME_TOP`: the two lists are the same row in the same register and they
/// are no longer at the same height.
pub fn top() -> f32 {
    crate::listgeom::px(crate::listgeom::OPDS.top)
}

/// The Search chip's own row on this page.
///
/// UNDER THE PAGE HEAD'S HAIRLINE since round 59, where it was under the tab
/// rule. `listgeom::OPDS.head` is the chip row's own FLOOR - it is what the
/// rail's up chevron may not be drawn above - so the box is that less the
/// chip's height, and `Theme.opds-chip-y` is the same arithmetic for the
/// screen.
pub fn chip_y() -> f32 {
    crate::listgeom::px(crate::listgeom::OPDS.head) - crate::library::CHIP_H
}

/// The middle of row `i` of this page, and the ellipsis at the end of it. Both
/// harnesses and the menu's own placing read these, so a list that moved
/// cannot be tapped where it used to be.
pub fn row_mid(i: usize) -> (f32, f32) {
    crate::library::name_row_mid_from(top(), i)
}

pub fn row_dots(i: usize) -> (f32, f32) {
    crate::library::name_row_dots_from(top(), i)
}

/// The separator a caps line on this device joins two things with: U+00B7 with
/// a space either side, which is `weather::CARD_DOT` and the middle dot the
/// build label and the file listing's size line use.
pub const DOT: &str = " \u{b7} ";

/// How many pages of [`ROWS`] a list of this length takes.
pub fn pages_of(items: usize) -> usize {
    if items == 0 {
        1
    } else {
        items.div_ceil(ROWS)
    }
}

/// What kind of thing a row is, which is what a press on it does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    Catalogue,
    Add,
    /// The shelf's last row: what Get books downloads, EPUB 3 only or any
    /// format this device opens (7 September 2026). Tapping it changes it.
    Format,
    Deeper,
    Book,
}

/// One row of either page, before it becomes a `LibraryRow`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub title: String,
    /// The second line, under the title, where My Library's own rows put the
    /// author (round 59). The entry's author on a feed row, and empty on the
    /// shelf, where a row is a catalogue and has none.
    pub sub: String,
    pub detail: String,
    pub has_menu: bool,
    pub kind: RowKind,
}

/// The right-hand column of a feed row.
///
/// A book says what it is and how big it is, in the format and size line My
/// Library already writes. A way further in says what the catalogue said about
/// it - the author, a count, or the entry's own sentence - because those are
/// all a reader has to tell one row from another: Project Gutenberg's listing
/// of popular books is twenty-five rows of a title with the author in the
/// entry's `content` and nowhere else.
pub fn entry_detail(e: &Entry) -> String {
    if let Some(file) = e.files().first() {
        let ext = ext_for(&file.kind).unwrap_or("").to_uppercase();
        let mut out = match file.length {
            Some(n) => format!("{ext} {MID_DOT} {}", fmt_size(n)),
            None => ext,
        };
        // AND THE PUBLISHER WHERE THE FEED GIVES ONE (round 59), so two
        // editions of one title can be told apart on the device.
        //
        // LAST, and it is the part that gives way. The column is 480 px wide
        // and the format and the size are what the ruling says to KEEP, so a
        // publisher too long to fit elides where a format that elided would
        // leave a row saying nothing about what it would download.
        let publisher = e.publisher.trim();
        if !publisher.is_empty() {
            out.push_str(&format!(" {MID_DOT} {publisher}"));
        }
        return out;
    }
    if e.is_book() {
        // Offered, and not in anything this device opens.
        let words: Vec<String> =
            e.offered().iter().map(|l| kind_word(&l.kind)).collect::<Vec<_>>();
        let mut seen: Vec<String> = Vec::new();
        for w in words {
            if !seen.contains(&w) {
                seen.push(w);
            }
        }
        return seen.join(", ");
    }
    // A way further in says whatever the catalogue said about it: the author
    // where there is one, and otherwise the entry's own sentence, which is
    // what Project Gutenberg's listings put the author in. It is elided by the
    // column rather than cut here, because how much fits is the column's
    // question and not this module's.
    if !e.author.trim().is_empty() {
        return e.author.clone();
    }
    if let Some(n) = e.navigation().and_then(|l| l.count) {
        return format!("{n}");
    }
    e.summary.clone()
}

/// What a book row says when it is pressed and there is nothing takeable.
pub fn nothing_takeable(e: &Entry) -> String {
    let offered = e.offered();
    if offered.is_empty() {
        return format!("{} carries no file this device can fetch.", title_of(e));
    }
    if offered.iter().all(|l| l.role == Role::Held) {
        return format!(
            "{} is offered for sale or on loan rather than as a file to take, so it cannot be \
             downloaded here.",
            title_of(e)
        );
    }
    let mut kinds: Vec<String> = Vec::new();
    for l in &offered {
        let w = kind_word(&l.kind);
        if !kinds.contains(&w) {
            kinds.push(w);
        }
    }
    format!(
        "{} is offered as {} and this reader opens EPUB, KEPUB, MOBI, AZW3, FB2, CBZ and CBR.",
        title_of(e),
        kinds.join(", ")
    )
}

/// A title a sentence can use.
fn title_of(e: &Entry) -> String {
    if e.title.trim().is_empty() {
        "This book".to_string()
    } else {
        e.title.clone()
    }
}

/// The sentence the band carries while a book is coming down.
pub fn downloading_line(d: &Download) -> String {
    format!("{}   {}", d.title, d.progress.word())
}

/// Where a link's own words put it: 0 for one that says EPUB 3, 2 for one
/// that says it is for older readers (Gutenberg's word for EPUB 2), 1 for one
/// that says nothing, which is most feeds.
pub fn epub_generation(l: &Link) -> u8 {
    if ext_for(&l.kind) != Some("epub") {
        return 1;
    }
    let title = l.title.to_ascii_lowercase();
    let href = l.href.to_ascii_lowercase();
    if title.contains("epub3") || title.contains("epub 3") || href.contains("epub3") {
        0
    } else if title.contains("older") {
        2
    } else {
        1
    }
}

/// A link the feed itself marks as EPUB 2.
pub fn marked_epub2(l: &Link) -> bool {
    epub_generation(l) == 2
}

/// The shelf's last row's value.
pub fn format_word(epub3_only: bool) -> &'static str {
    if epub3_only { "EPUB 3 only" } else { "Any format" }
}

/// What the band says when a book is offered only as EPUB 2 and this device
/// is set to EPUB 3 only.
pub fn epub2_refusal(title: &str) -> String {
    format!(
        "{title} is offered only as EPUB 2, and Get books is set to EPUB 3 only. The Download \
         row on the catalogues page changes that."
    )
}

/// What the band says when a book turned out to be EPUB 2 after it landed.
pub fn epub2_landed(title: &str) -> String {
    format!(
        "{title} turned out to be an EPUB 2 file, and Get books is set to EPUB 3 only, so it was \
         not kept."
    )
}

/// The sentence the band carries when a book has landed.
pub fn arrived_line(title: &str, dir: &Path, version: Option<&str>) -> String {
    match version {
        Some(v) => format!("{title} is in {} (EPUB {v}). It is in My Library now.", dir.display()),
        None => format!("{title} is in {}. It is in My Library now.", dir.display()),
    }
}

/// What the shelf's band says when it is full.
pub fn shelf_full() -> String {
    format!("This device keeps {MAX} catalogues. Remove one to make room for another.")
}

/// Prepare a catalogue change only after its response has parsed as a feed.
/// Errors leave the caller's existing shelf untouched, including edited rows.
pub fn validated_shelf(shelf: &[Catalogue], row: Option<usize>, url: &str, text: &str) -> Result<Vec<Catalogue>,String> {
    check_url(url)?;
    parse(text,url)?;
    let mut next=shelf.to_vec();
    let catalogue=Catalogue::new(&name_for(url),url);
    match row {
        Some(i) if i<next.len()=>next[i]=catalogue,
        Some(_)=>return Err("That catalogue no longer exists. Close this form and try again.".into()),
        None if next.len()<MAX=>next.push(catalogue),
        None=>return Err(shelf_full()),
    }
    Ok(next)
}

/// What the one sheet this page raises is asking for.
///
/// TWO QUESTIONS AND ONE SHEET, because a box with a question, a field and two
/// buttons is what both want. Which one is up decides what the commit does, so
/// it is written down here rather than inferred from which page is behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    /// A catalogue's address: a row being edited, or none for a new one.
    Address(Option<usize>),
    /// Terms to search the open catalogue for.
    Search,
}

impl Asking {
    /// The question at the top of the box.
    pub fn title(&self) -> &'static str {
        match self {
            Asking::Address(_) => "The catalogue's address?",
            Asking::Search => "Search for what?",
        }
    }

    /// The word on the button that commits it, and on the key that does the
    /// same thing.
    pub fn commit(&self) -> &'static str {
        match self {
            Asking::Address(_) => "Add",
            Asking::Search => "Search",
        }
    }
}

/// What a catalogue's address is typed as, and what a name is taken from.
///
/// ONE FIELD AND NOT TWO. A catalogue has a name and an address, and asking for
/// both would be two sheets and two commits on a panel where every keystroke
/// costs a repaint. The address is the thing that cannot be guessed, so it is
/// the thing that is typed, and the name is the host with any `www.` off the
/// front: `max.local`, `standardebooks.org`. That is what a reader would have
/// called it, it is stable, and it is what the download directory is named
/// after, so it must not change under a book that is coming down.
///
/// The five this device ships with carry the names KOReader gives them, which
/// are better than their hosts, and nothing here overwrites one.
pub fn name_for(url: &str) -> String {
    let host = host_of(url);
    if host.is_empty() {
        url.trim().to_string()
    } else {
        host.trim_start_matches("www.").to_string()
    }
}

// ------------------------------------------------------------- the drawing

/// Push both pages at the UI.
///
/// The publishing lives here and not in `libra2-launcher/src/lib.rs` for the reason every
/// other page's does: the preview harness and the hit test call THIS function,
/// so the screen a harness draws is the screen the device draws. A harness
/// with its own publisher would be showing the owner a page composed by code
/// the device does not run.
pub fn publish(ui: &crate::MainWindow, p: &Page) {
    let rows: Vec<crate::LibraryRow> = p
        .rows()
        .iter()
        .map(|r| crate::LibraryRow {
            title: r.title.clone().into(),
            // THE AUTHOR, on the line My Library's own rows put one on (round
            // 59).
            sub: r.sub.clone().into(),
            state: r.detail.clone().into(),
            meta: Default::default(),
            cover: slint::Image::default(),
            has_cover: false,
            // A catalogue row is a list row and draws no plate.
            cover_w: crate::library::COVER_W,
            is_book: r.has_menu,
            ticked: false,
        })
        .collect();
    ui.set_opds_rows(slint::ModelRc::new(slint::VecModel::from(rows)));
    // THE PAGE HEAD (round 59): the feed's own name, the crumb beside or under
    // it, and the count where the catalogue says how many there are. Three
    // strings rather than one composed line, because whether the crumb fits on
    // the title's line is a question only the .slint can answer - it is the
    // one thing here that can measure a string in a face.
    let (title, crumb) = p.head();
    ui.set_opds_heading(title.into());
    ui.set_opds_crumb(crumb.into());
    ui.set_opds_count(p.count_line().into());
    ui.set_opds_search(p.chip().into());
    ui.set_opds_note(p.band().into());
    ui.set_opds_empty_line(p.empty_line().into());
    let (page, pages) = p.paging();
    ui.set_opds_page(page as i32);
    ui.set_opds_pages(pages as i32);

    match p.menu {
        Some(row) => {
            let menu: Vec<crate::MenuRow> =
                ROW_MENU.iter().map(|l| crate::library::menu_row(l, "", false)).collect();
            // The box hangs off the row's own ellipsis, exactly as a
            // collection's menu does in My Library, and `menu_at` is the same
            // function so the two cannot come to sit differently.
            let (x, y) = row_dots(row);
            let at = crate::library::menu_at(x, y, menu.len(), crate::library::MENU_W);
            ui.set_opds_menu("row".into());
            ui.set_opds_menu_rows(slint::ModelRc::new(slint::VecModel::from(menu)));
            ui.set_opds_menu_x(at.x);
            ui.set_opds_menu_y(at.y);
            ui.set_opds_menu_w(at.w);
            ui.set_opds_menu_notch(at.notch);
            ui.set_opds_menu_notch_at(at.notch_at);
        }
        None => {
            ui.set_opds_menu("".into());
            ui.set_opds_menu_rows(slint::ModelRc::new(slint::VecModel::from(Vec::<
                crate::MenuRow,
            >::new(
            ))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_validation_is_transactional() {
        let url="http://max.local:8083/opds";
        let original=vec![Catalogue::new("old","https://example.org/opds")];
        assert!(validated_shelf(&original,None,url,"<html>Website</html>").is_err());
        assert!(validated_shelf(&original,Some(0),url,"bad response").is_err());
        assert_eq!(original[0].name,"old");
        let xml="<feed xmlns=\"http://www.w3.org/2005/Atom\"><title>Empty library</title></feed>";
        let added=validated_shelf(&original,None,url,xml).unwrap();
        assert_eq!(added.len(),2);
        assert_eq!(added[1].url,url);
        let edited=validated_shelf(&original,Some(0),url,xml).unwrap();
        assert_eq!(edited.len(),1);
        assert_eq!(edited[0].url,url);
        assert!(validated_shelf(&original,Some(8),url,xml).is_err());
    }

    #[test]
    fn catalogue_connection_errors_keep_the_specific_cause() {
        assert!(reason("curl: (7) Failed to connect\nlibra2-opds: That catalogue could not be reached.").contains("port"));
        assert!(reason("curl: (6) Could not resolve host").contains("resolved"));
        assert!(reason("curl: (28) Operation timed out").contains("too long"));
    }

    /// 7 SEPTEMBER 2026: EPUB 3 before EPUB 2 where the feed says which,
    /// whatever the sizes; the size decides only between unlabelled ones.
    #[test]
    fn a_labelled_epub_3_comes_before_a_smaller_epub_2() {
        let link = |title: &str, href: &str, length: u64| Link {
            role: Role::Acquisition,
            href: href.to_string(),
            kind: "application/epub+zip".to_string(),
            title: title.to_string(),
            length: Some(length),
            count: None,
        };
        let e = Entry {
            links: vec![
                link("EPUB (no images, older E-readers)", "https://x/1.epub.noimages", 500_000),
                link("EPUB (older E-readers)", "https://x/1.epub.images", 24_000_000),
                link("EPUB3 (E-readers incl. Send-to-Kindle)", "https://x/1.epub3.images", 25_000_000),
            ],
            ..Default::default()
        };
        let files = e.files();
        assert_eq!(files[0].title, "EPUB3 (E-readers incl. Send-to-Kindle)");
        assert!(marked_epub2(files[1]) && marked_epub2(files[2]));
        assert!(!marked_epub2(files[0]));
        // Unlabelled links (Standard Ebooks, calibre) are neither, and the
        // smaller one still leads.
        let e = Entry {
            links: vec![
                link("Recommended compatible epub", "https://x/a.epub", 1_000_000),
                link("Advanced epub", "https://x/a_advanced.epub", 900_000),
            ],
            ..Default::default()
        };
        assert_eq!(e.files()[0].title, "Advanced epub");
        assert_eq!(epub_generation(e.files()[0]), 1);
        assert_eq!(format_word(true), "EPUB 3 only");
    }


    /// 7 SEPTEMBER 2026: the addresses that stopped answering, moved on load.
    #[test]
    fn a_shelf_from_before_the_seventh_is_brought_up_to_date() {
        let old = vec![
            Catalogue::new("Standard Ebooks", "https://standardebooks.org/feeds/opds"),
            Catalogue::new("Project Gutenberg", "https://m.gutenberg.org/ebooks.opds/?format=opds"),
            Catalogue::new("Feedbooks", "https://catalog.feedbooks.com/catalog/public_domain.atom"),
            Catalogue::new("Mine", "http://max.local:8083/opds"),
        ];
        let now = refreshed(old);
        assert_eq!(now.len(), 3, "Feedbooks is gone, not kept as a 404");
        assert_eq!(now[0].url, "https://standardebooks.org/feeds/opds/all?query=the&per-page=48");
        assert_eq!(now[0].name, "Standard Ebooks", "the name the owner saw stays");
        assert_eq!(now[1].url, "https://www.gutenberg.org/ebooks.opds/?format=opds");
        assert_eq!(now[2].url, "http://max.local:8083/opds", "an owner's own is untouched");
        // Today's shelf is already today's.
        assert_eq!(refreshed(shipped()), shipped());
    }


    fn fixture(name: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures").join(name);
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()))
    }

    const GUTENBERG: &str = "https://m.gutenberg.org/ebooks.opds/?format=opds";

    // --- the shelf ----------------------------------------------------------

    #[test]
    fn a_missing_file_is_the_four_catalogues_this_device_ships() {
        let dir = tempdir();
        let shelf = load(&dir.0);
        assert_eq!(shelf.len(), 4, "Feedbooks went on 7 September 2026");
        assert_eq!(shelf[0].name, "Standard Ebooks");
        assert_eq!(shelf[3].name, "Gallica");
    }

    #[test]
    fn an_empty_file_is_an_empty_shelf_and_not_the_four() {
        let dir = tempdir();
        save(&[], &dir.0).expect("write");
        assert!(load(&dir.0).is_empty());
    }

    #[test]
    fn a_shelf_round_trips_through_the_file_with_a_tab_in_a_name() {
        let dir = tempdir();
        let shelf = vec![
            Catalogue::new("A\tname", "https://example.invalid/opds"),
            Catalogue::new("Second", "http://max.local:8080/opds"),
        ];
        save(&shelf, &dir.0).expect("write");
        assert_eq!(load(&dir.0), shelf);
    }

    #[test]
    fn a_line_with_no_tab_is_skipped_and_the_rest_of_the_file_is_kept() {
        let shelf = parse_shelf("Only a name\nGood\thttps://example.invalid/opds\n");
        assert_eq!(shelf, vec![Catalogue::new("Good", "https://example.invalid/opds")]);
    }

    #[test]
    fn a_file_with_more_than_eight_catalogues_offers_eight() {
        let mut text = String::new();
        for i in 0..12 {
            text.push_str(&format!("Cat {i}\thttps://example.invalid/{i}\n"));
        }
        assert_eq!(parse_shelf(&text).len(), MAX);
    }

    // --- the address --------------------------------------------------------

    #[test]
    fn an_address_has_to_be_http_or_https_and_has_to_name_a_host() {
        assert!(check_url("https://standardebooks.org/feeds/opds").is_ok());
        assert!(check_url("http://max.local/opds").is_ok());
        assert!(check_url("ftp://example.invalid/opds").is_err());
        assert!(check_url("standardebooks.org/feeds/opds").is_err());
        assert!(check_url("https://").is_err());
        assert!(check_url("  ").is_err());
    }

    #[test]
    fn a_local_name_is_accepted_now_and_resolved_by_the_helper() {
        assert!(check_url("http://max.local:8080/opds").is_ok());
        assert_eq!(host_of("http://max.local:8080/opds"), "max.local");
    }

    #[test]
    fn a_host_comes_out_from_under_a_user_a_port_and_a_path() {
        assert_eq!(host_of("https://who:what@example.invalid:8443/a/b?c=d"), "example.invalid");
        assert_eq!(host_of("https://[2001:db8::1]/opds"), "2001:db8::1");
        assert_eq!(host_of("nonsense"), "");
    }

    #[test]
    fn the_four_shapes_of_href_a_real_catalogue_writes_all_resolve() {
        let base = "https://www.gutenberg.org/ebooks/search.opds/?query=dickens";
        // Root-relative, which is every link Project Gutenberg writes.
        assert_eq!(
            join(base, "/ebooks/1342.opds"),
            "https://www.gutenberg.org/ebooks/1342.opds"
        );
        // Absolute, which is every link textos.info writes.
        assert_eq!(
            join(base, "https://www.textos.info/x"),
            "https://www.textos.info/x"
        );
        // Scheme-relative.
        assert_eq!(join(base, "//other.invalid/x"), "https://other.invalid/x");
        // Plain relative, off the directory of the base's path.
        assert_eq!(
            join(base, "next.atom"),
            "https://www.gutenberg.org/ebooks/search.opds/next.atom"
        );
        // A query of its own replaces the base's.
        assert_eq!(
            join(base, "?query=austen"),
            "https://www.gutenberg.org/ebooks/search.opds/?query=austen"
        );
    }

    #[test]
    fn a_search_term_is_percent_encoded_and_a_space_is_not_a_plus() {
        assert_eq!(percent("jane austen"), "jane%20austen");
        assert_eq!(percent("don quijote & co"), "don%20quijote%20%26%20co");
        assert_eq!(percent("Émile"), "%C3%89mile");
        assert_eq!(percent("a-b_c.d~e"), "a-b_c.d~e");
    }

    // --- the navigation feed ------------------------------------------------

    #[test]
    fn project_gutenbergs_root_is_a_navigation_feed_with_a_search_and_a_start() {
        let feed = parse(&fixture("opds-gutenberg-root.xml"), GUTENBERG).expect("a feed");
        assert_eq!(feed.title, "Project Gutenberg");
        assert_eq!(feed.subtitle, "Free eBooks since 1971.");
        assert_eq!(feed.per_page, Some(25));
        assert_eq!(feed.start_index, Some(1));
        assert_eq!(
            feed.start.as_deref(),
            Some("https://m.gutenberg.org/ebooks.opds/")
        );
        assert_eq!(
            feed.search,
            Some(Search::Describe(
                "https://www.gutenberg.org/catalog/osd-books.xml".to_string()
            ))
        );
        assert!(feed.next.is_none());
        // Every entry leads somewhere and none of them is a book.
        assert!(!feed.entries.is_empty());
        assert!(feed.entries.iter().all(|e| e.navigation().is_some()));
        assert!(feed.entries.iter().all(|e| !e.is_book()));
        assert_eq!(feed.entries[0].title, "Popular");
        assert_eq!(feed.entries[0].summary, "Our most popular books.");
        assert_eq!(
            feed.entries[0].navigation().map(|l| l.href.as_str()),
            Some("https://m.gutenberg.org/ebooks/search.opds/?sort_order=downloads")
        );
    }

    #[test]
    fn the_feeds_title_is_the_catalogues_and_not_the_first_books() {
        // The scanner takes the entries out before it reads the feed's own
        // children, which is the whole reason this passes.
        let feed = parse(&fixture("opds-textos-search.xml"), "https://www.textos.info/")
            .expect("a feed");
        assert!(feed.title.starts_with("Búsqueda de"));
        assert_ne!(feed.title, feed.entries[0].title);
    }

    #[test]
    fn textos_info_writes_its_navigation_rels_out_in_full_and_they_still_read() {
        let feed = parse(&fixture("opds-textos-root.xml"), "https://www.textos.info/catalogo.atom")
            .expect("a feed");
        assert_eq!(feed.title, "textos.info");
        assert!(!feed.entries.is_empty());
        assert!(feed.entries.iter().all(|e| e.navigation().is_some()));
        assert_eq!(
            feed.search,
            Some(Search::Describe("https://www.textos.info/opensearch.xml".to_string()))
        );
    }

    // --- the acquisition feed -----------------------------------------------

    #[test]
    fn a_search_result_is_an_acquisition_feed_of_books_with_files() {
        let feed = parse(&fixture("opds-textos-search.xml"), "https://www.textos.info/")
            .expect("a feed");
        assert_eq!(feed.entries.len(), 12);
        assert!(feed.entries.iter().all(|e| e.is_book()));
        let first = &feed.entries[0];
        assert!(!first.author.is_empty());
        let files = first.files();
        // EPUB and MOBI are takeable; the PDF beside them is not.
        assert_eq!(files.len(), 2);
        assert_eq!(ext_for(&files[0].kind), Some("epub"));
        assert_eq!(ext_for(&files[1].kind), Some("mobi"));
        assert!(files[0].href.starts_with("https://www.textos.info/"));
        assert!(first.offered().len() >= 3);
    }

    #[test]
    fn the_epub_is_offered_first_even_when_a_smaller_file_sits_beside_it() {
        let feed = parse(
            &fixture("opds-gutenberg-book.xml"),
            "https://www.gutenberg.org/ebooks/1342.opds",
        )
        .expect("a feed");
        // TWO ENTRIES, and that is Project Gutenberg's own shape rather than a
        // parse fault: it publishes the pictureless edition and the
        // illustrated one as two rows of one book's feed, both called Pride
        // and Prejudice.
        assert_eq!(feed.entries.len(), 2);
        assert!(feed.entries.iter().all(|e| e.title == "Pride and Prejudice"));

        // The first: one EPUB at 558 kB and one Kindle file at 540 kB. The
        // EPUB is offered first even though it is the bigger of the two,
        // because the format rank comes before the size.
        let files = feed.entries[0].files();
        assert_eq!(files.len(), 2);
        assert_eq!(ext_for(&files[0].kind), Some("epub"));
        assert_eq!(files[0].length, Some(558_381));
        assert_eq!(files[0].title, "EPUB (no images, older E-readers)");
        assert_eq!(ext_for(&files[1].kind), Some("mobi"));
        assert_eq!(files[1].length, Some(540_013));

        // The second: two EPUBs and two Kindle files, and the smaller EPUB is
        // the one at the top.
        let files = feed.entries[1].files();
        let exts: Vec<&str> = files.iter().map(|l| ext_for(&l.kind).unwrap()).collect();
        assert_eq!(exts, ["epub", "epub", "mobi", "mobi"]);
        assert_eq!(files[0].length, Some(24_835_578));
        assert_eq!(files[1].length, Some(24_846_132));
        assert!(files[2].length < files[3].length);
    }

    #[test]
    fn a_related_link_of_a_catalogue_type_is_not_a_way_further_in() {
        // Gutenberg's per-book feed carries twenty-eight rel="related" links
        // of an Atom catalogue type. A scanner that read every catalogue type
        // as navigation would show one book as twenty-nine rows.
        let feed = parse(
            &fixture("opds-gutenberg-book.xml"),
            "https://www.gutenberg.org/ebooks/1342.opds",
        )
        .expect("a feed");
        assert!(feed.entries[0].navigation().is_none());
        assert!(feed.entries[0].is_book());
    }

    // --- paging -------------------------------------------------------------

    #[test]
    fn the_second_page_of_a_search_carries_the_whole_paging_chain() {
        let feed = parse(
            &fixture("opds-gutenberg-page-2.xml"),
            "https://www.gutenberg.org/ebooks/search.opds/?query=dickens&start_index=26",
        )
        .expect("a feed");
        assert_eq!(
            feed.previous.as_deref(),
            Some("https://www.gutenberg.org/ebooks/search.opds/?query=dickens")
        );
        assert_eq!(
            feed.first.as_deref(),
            Some("https://www.gutenberg.org/ebooks/search.opds/?query=dickens")
        );
        assert_eq!(
            feed.next.as_deref(),
            Some("https://www.gutenberg.org/ebooks/search.opds/?query=dickens&start_index=51")
        );
        assert_eq!(feed.start_index, Some(26));
        assert_eq!(feed.per_page, Some(25));
    }

    #[test]
    fn the_bar_gains_a_position_at_each_end_the_feed_says_is_there() {
        let mut p = Page::default();
        p.stage = Stage::Feed;
        p.feed.entries = vec![Entry::default(); 25];
        // 25 entries on this page's own row count, and the count is arithmetic
        // since round 60 rather than a number, so the pages are said in terms
        // of it.
        let local = pages_of(25);
        assert_eq!(p.paging(), (0, local));
        p.feed.next = Some("https://example.invalid/2".into());
        assert_eq!(p.paging(), (0, local + 1));
        assert_eq!(p.paged(local), Paged::Next);
        assert_eq!(p.paged(1), Paged::Local(1));

        p.feed.previous = Some("https://example.invalid/0".into());
        // One position at each end now, and the reader is at position one.
        assert_eq!(p.paging(), (1, local + 2));
        assert_eq!(p.paged(0), Paged::Previous);
        assert_eq!(p.paged(local + 1), Paged::Next);
        assert_eq!(p.paged(2), Paged::Local(1));
    }

    // --- round 59: the catalogue continues ----------------------------------

    /// The address the two calibre fixtures were served from.
    const CALIBRE: &str = "https://max.local:8083/opds/navcatalog/4e6577657374";

    fn calibre(page: u8) -> Feed {
        let name = format!("opds-calibre-page-{page}.xml");
        parse(&fixture(&name), CALIBRE).expect("a feed")
    }

    /// The list is one list, and the rail's total says how long it is.
    #[test]
    fn the_next_feed_page_is_appended_and_the_list_grows_by_it() {
        let mut p = Page::new(shipped());
        p.enter(CALIBRE, calibre(1));
        assert_eq!(p.feed.entries.len(), 4);
        assert_eq!(p.feed.next.as_deref(), Some("https://max.local:8083/opds/navcatalog/4e6577657374?offset=4"));

        // The reader is on the last loaded page, so the next one is wanted.
        let want = p.wants_more().map(str::to_string).expect("the next page is wanted");
        assert_eq!(want, p.feed.next.clone().unwrap());

        p.append(calibre(2));
        assert_eq!(p.feed.entries.len(), 9, "the four and the five are one list");
        assert_eq!(p.feed.entries[0].title, "Alice\u{2019}s Adventures in Wonderland");
        assert_eq!(p.feed.entries[8].title, "Wuthering Heights");
        // The last page's own next link is what the list carries now, and it
        // has none: there is nothing more to fetch and nothing left to want.
        assert_eq!(p.feed.next, None);
        assert_eq!(p.wants_more(), None);
        // THE NAME DOES NOT CHANGE UNDER THE READER. Page two carries the same
        // title as page one on this server and a catalogue that renamed itself
        // half way down a list would still not be allowed to.
        assert_eq!(p.head().0, "calibre Library");
        assert_eq!(p.head().1, "By Title");
        assert_eq!(p.url, CALIBRE, "the list keeps the address it was entered at");
    }

    /// The count the catalogue publishes, and the rail's total taken from it.
    #[test]
    fn a_catalogue_that_says_how_many_there_are_is_believed_about_the_total() {
        let mut p = Page::new(shipped());
        p.enter(CALIBRE, calibre(1));
        assert_eq!(p.count_line(), "4 of 9");
        // NINE ENTRIES IS WHAT THE BAR DIVIDES, not the four in hand: the
        // thumb says where in the whole listing the reader is before the rest
        // of it has arrived.
        assert_eq!(p.paging(), (0, pages_of(9)));
        p.append(calibre(2));
        assert_eq!(p.count_line(), "9 of 9");
        assert_eq!(p.paging(), (0, pages_of(9)));

        // AND A COUNT THAT IS SMALLER THAN WHAT IS LOADED IS NOT BELIEVED
        // ABOUT THE PAGES. A stale total must not hide rows that are on the
        // glass.
        p.feed.total = Some(1);
        assert_eq!(p.paging(), (0, pages_of(p.feed.entries.len())));

        // A catalogue that publishes none says nothing, and the bar keeps the
        // one extra position a next link earns it.
        let mut q = Page::new(shipped());
        let mut feed = calibre(1);
        feed.total = None;
        q.enter(CALIBRE, feed);
        assert_eq!(q.count_line(), "");
        assert_eq!(q.paging(), (0, pages_of(4) + 1));
    }

    /// A feed entered part way through pulls the page before it on to the
    /// front, and the rows under the reader do not move.
    #[test]
    fn the_previous_page_is_prepended_and_the_reader_stays_on_their_own_rows() {
        let mut p = Page::new(shipped());
        p.enter(CALIBRE, calibre(2));
        assert_eq!(p.feed.entries.len(), 5);
        assert_eq!(p.wants_earlier().map(str::to_string), p.feed.previous.clone());
        let first = p.rows()[0].title.clone();
        p.prepend(calibre(1));
        assert_eq!(p.feed.entries.len(), 9);
        assert_eq!(p.feed.entries[0].title, "Alice\u{2019}s Adventures in Wonderland");
        // Page one carried four entries and a page holds more than that, so
        // the reader's own first row is still the first row of the page they
        // are on when the page is a whole one; what must hold in every case is
        // that the row is still ON the glass.
        assert!(
            p.rows().iter().any(|r| r.title == first),
            "the rows the reader was looking at left the page"
        );
        assert_eq!(p.feed.previous, None, "there is nothing before the first page");
        assert_eq!(p.wants_earlier(), None);
    }

    /// A fetch that fails says so and the list stays.
    #[test]
    fn a_page_that_does_not_arrive_leaves_the_rows_that_did() {
        let mut p = Page::new(shipped());
        p.enter(CALIBRE, calibre(1));
        let before = p.feed.entries.clone();
        // What actually arrives in place of a feed is an HTML page: a login
        // gate or an error page. `fixtures/opds-standardebooks-gate.xhtml` is
        // one of those, kept as it came off the wire, and it is what
        // `libra2-launcher/src/lib.rs` hands to `parse` before it decides whether to append.
        let answer = parse(&fixture("opds-standardebooks-gate.xhtml"), CALIBRE);
        let why = answer.expect_err("an HTML gate is not a feed");
        p.notice = why;
        assert!(!p.notice.is_empty(), "the band says what happened");
        assert_eq!(p.feed.entries, before, "the rows on the glass are the rows that were");
        assert_eq!(p.feed.next.is_some(), true, "and the next page can be asked for again");
    }

    /// The head is a name and a crumb, and the `::` a catalogue writes into
    /// its title is not drawn.
    #[test]
    fn the_head_splits_the_catalogues_own_title_into_a_name_and_a_crumb() {
        let mut p = Page::new(shipped());
        p.enter(CALIBRE, calibre(1));
        assert_eq!(p.head(), ("calibre Library".to_string(), "By Title".to_string()));

        // Two levels down is two crumbs, joined by the dot every caps line on
        // this device is joined by rather than by the separator the server
        // used.
        let mut deep = calibre(1);
        deep.title = "calibre Library :: By Author :: Eliot, George".into();
        p.enter(CALIBRE, deep);
        assert_eq!(p.head().1, format!("By Author{DOT}Eliot, George"));

        // A feed with no path in its title has a name and no crumb.
        let mut plain = calibre(1);
        plain.title = "Standard Ebooks".into();
        p.enter(CALIBRE, plain);
        assert_eq!(p.head(), ("Standard Ebooks".to_string(), String::new()));

        // AND A SEARCH'S CRUMB IS THE READER'S OWN WORDS, because the rows are
        // the answer to them.
        p.searched = "eliot".into();
        assert_eq!(p.head(), ("Standard Ebooks".to_string(), "eliot".to_string()));

        // The shelf is the shelf, and it has no crumb at all.
        let shelf = Page::new(shipped());
        assert_eq!(shelf.head(), ("Get books".to_string(), String::new()));
    }

    /// The row says the author, and its right-hand line says the publisher.
    #[test]
    fn a_catalogue_row_says_the_author_and_the_publisher() {
        let mut p = Page::new(shipped());
        p.enter(CALIBRE, calibre(1));
        p.append(calibre(2));
        let rows = p.rows();
        assert_eq!(rows[0].title, "Alice\u{2019}s Adventures in Wonderland");
        assert_eq!(rows[0].sub, "Lewis Carroll");
        assert_eq!(rows[0].detail, format!("EPUB {MID_DOT} 265 kB {MID_DOT} Macmillan"));
        // TWO EDITIONS OF ONE TITLE, which is what the publisher is on the row
        // for: the same book by the same author from two catalogues is two
        // rows that were otherwise identical.
        let persuasions: Vec<&Row> = rows.iter().filter(|r| r.title == "Persuasion").collect();
        assert_eq!(persuasions.len(), 2, "both editions are on this page of rows");
        assert_ne!(persuasions[0].detail, persuasions[1].detail);
        assert!(persuasions[0].detail.ends_with("Standard Ebooks"));
        assert!(persuasions[1].detail.ends_with("Project Gutenberg"));
        // A feed with no publisher keeps the format and the size it always had.
        let marner = rows.iter().find(|r| r.title == "Silas Marner").expect("a row");
        assert_eq!(marner.detail, format!("EPUB {MID_DOT} 256 kB"));
        // And a row that is a way further in has no second line: it is a name
        // row, not a book.
        let mut q = Page::new(shipped());
        q.enter(
            "https://m.gutenberg.org/ebooks.opds/?format=opds",
            parse(&fixture("opds-gutenberg-root.xml"), GUTENBERG).expect("a feed"),
        );
        assert_eq!(q.rows()[0].sub, "");
    }

    #[test]
    fn a_feed_with_nothing_either_side_pages_only_what_it_holds() {
        let mut p = Page::default();
        p.stage = Stage::Feed;
        p.feed.entries = vec![Entry::default(); 4];
        assert_eq!(p.paging(), (0, 1));
        assert_eq!(p.paged(0), Paged::Local(0));
        assert_eq!(p.paged(1), Paged::Nothing);
    }

    // --- OpenSearch ---------------------------------------------------------

    #[test]
    fn gutenbergs_description_gives_the_atom_url_and_not_the_html_or_the_suggestions() {
        let t = opensearch_template(&fixture("opds-opensearch-gutenberg.xml")).expect("a template");
        assert_eq!(t, "http://m.gutenberg.org/ebooks/search.opds/?query={searchTerms}");
        assert_eq!(
            expand(&t, "jane austen").unwrap(),
            "http://m.gutenberg.org/ebooks/search.opds/?query=jane%20austen"
        );
    }

    #[test]
    fn textos_description_prefers_the_one_with_the_opds_profile_on_it() {
        let t = opensearch_template(&fixture("opds-opensearch-textos.xml")).expect("a template");
        // Its three Url elements are text/html, application/atom+xml and the
        // OPDS acquisition profile. The last is the one to ask.
        assert_eq!(t, "https://www.textos.info/busqueda.atom&query={searchTerms}");
        assert_eq!(
            expand(&t, "quijote").unwrap(),
            "https://www.textos.info/busqueda.atom&query=quijote"
        );
    }

    #[test]
    fn a_description_with_nothing_this_device_can_read_refuses_rather_than_guessing() {
        let doc = r#"<OpenSearchDescription xmlns="http://a9.com/-/spec/opensearch/1.1/">
            <Url type="text/html" template="https://x.invalid/s?q={searchTerms}"/>
        </OpenSearchDescription>"#;
        assert!(opensearch_template(doc).is_err());
    }

    #[test]
    fn an_optional_parameter_is_removed_and_a_known_required_one_is_filled() {
        // Nothing this device can answer, and optional, so it goes.
        assert_eq!(
            expand("https://x.invalid/s?q={searchTerms}&u={atom:updated?}", "hop").unwrap(),
            "https://x.invalid/s?q=hop&u="
        );
        // Required, and the specification names the answer.
        assert_eq!(
            expand("https://x.invalid/s?q={searchTerms}&i={startIndex}", "hop").unwrap(),
            "https://x.invalid/s?q=hop&i=1"
        );
        // Standard Ebooks' own template, which requires count and startPage.
        assert_eq!(
            expand(
                "https://standardebooks.org/feeds/opds/all?query={searchTerms}&per-page={count}&page={startPage}",
                "dickens"
            )
            .unwrap(),
            "https://standardebooks.org/feeds/opds/all?query=dickens&per-page=48&page=1"
        );
        // Optional AND named, so it is filled rather than dropped.
        assert_eq!(
            expand("https://x.invalid/s?q={searchTerms}&p={startPage?}", "hop").unwrap(),
            "https://x.invalid/s?q=hop&p=1"
        );
        assert_eq!(
            expand("https://x.invalid/s?q={os:searchTerms}", "hop").unwrap(),
            "https://x.invalid/s?q=hop"
        );
    }

    #[test]
    fn a_required_parameter_this_device_cannot_answer_is_a_refusal_naming_it() {
        // `count` used to be the example here; since 7 September 2026 it is
        // answered (48). A geographic box is a parameter no reader can type.
        let e = expand("https://x.invalid/s?q={searchTerms}&b={geo:box}", "hop").unwrap_err();
        assert!(e.contains("box"), "{e}");
    }

    // --- what is not a feed -------------------------------------------------

    #[test]
    fn the_standard_ebooks_gate_is_refused_as_a_web_page_and_not_read_as_a_feed() {
        let e = parse(&fixture("opds-standardebooks-gate.xhtml"), "https://standardebooks.org/")
            .unwrap_err();
        assert!(e.contains("web page"), "{e}");
    }

    #[test]
    fn json_an_empty_body_and_nonsense_are_each_refused_in_their_own_words() {
        assert!(parse("{\"error\":1}", "https://x.invalid/").unwrap_err().contains("JSON"));
        assert!(parse("", "https://x.invalid/").unwrap_err().contains("nothing came back"));
        assert!(parse("not xml", "https://x.invalid/").unwrap_err().contains("not XML"));
        assert!(parse("<rss><channel/></rss>", "https://x.invalid/")
            .unwrap_err()
            .contains("not an Atom feed"));
    }

    #[test]
    fn nothing_a_catalogue_can_send_makes_the_scanner_panic() {
        // Every prefix of a real feed, which is what a truncated response is.
        let whole = fixture("opds-textos-search.xml");
        for cut in (0..whole.len()).step_by(97) {
            let mut at = cut;
            while at < whole.len() && !whole.is_char_boundary(at) {
                at += 1;
            }
            let _ = parse(&whole[..at], "https://www.textos.info/");
        }
        // And a document that is all opening tags and no closes.
        let _ = parse(&"<feed><entry><title>".repeat(200), "https://x.invalid/");
    }

    // --- what a file becomes ------------------------------------------------

    #[test]
    fn the_media_types_this_device_takes_are_the_extensions_my_library_counts() {
        for (_, ext) in TAKEABLE {
            assert!(
                crate::files::BOOK_EXTS.contains(&ext),
                "{ext} would land on the card and never appear in My Library"
            );
        }
        assert_eq!(ext_for("application/epub+zip"), Some("epub"));
        assert_eq!(ext_for("application/epub+zip; charset=utf-8"), Some("epub"));
        assert_eq!(ext_for("APPLICATION/EPUB+ZIP"), Some("epub"));
        assert_eq!(ext_for("application/pdf"), None);
        assert_eq!(ext_for("text/plain"), None);
    }

    #[test]
    fn a_format_this_device_will_not_take_is_named_in_the_sentence() {
        assert_eq!(kind_word("application/pdf"), "PDF");
        assert_eq!(kind_word("text/plain"), "PLAIN");
        assert_eq!(kind_word("application/x-mobipocket-ebook"), "MOBIPOCKET-EBOOK");
        let e = Entry {
            title: "A Book".into(),
            links: vec![Link {
                role: Role::Acquisition,
                href: "https://x.invalid/a.pdf".into(),
                kind: "application/pdf".into(),
                title: String::new(),
                length: None,
                count: None,
            }],
            ..Entry::default()
        };
        assert!(e.files().is_empty());
        assert!(e.is_book());
        let line = nothing_takeable(&e);
        assert!(line.contains("A Book") && line.contains("PDF"), "{line}");
    }

    #[test]
    fn a_book_for_sale_says_so_rather_than_saying_it_is_the_wrong_format() {
        let e = Entry {
            title: "A Book".into(),
            links: vec![Link {
                role: Role::Held,
                href: "https://x.invalid/buy".into(),
                kind: "application/epub+zip".into(),
                title: String::new(),
                length: None,
                count: None,
            }],
            ..Entry::default()
        };
        assert!(nothing_takeable(&e).contains("sale or on loan"));
    }

    // --- where it lands -----------------------------------------------------

    #[test]
    fn a_catalogue_becomes_a_directory_vfat_will_take() {
        assert_eq!(folder("Standard Ebooks"), "Standard Ebooks");
        assert_eq!(folder("textos.info"), "textos.info");
        assert_eq!(folder("Books: new/old"), "Books new old");
        assert_eq!(folder("  spaced  out  "), "spaced out");
        assert_eq!(folder("trailing."), "trailing");
        assert_eq!(folder("///"), "Catalogue");
        assert_eq!(folder(""), "Catalogue");
        assert_eq!(
            dir_for(Path::new("/mnt/onboard/books"), "Project Gutenberg"),
            Path::new("/mnt/onboard/books/Project Gutenberg")
        );
    }

    #[test]
    fn a_book_is_named_the_way_a_reader_would_have_named_it() {
        assert_eq!(
            book_name("Pride and Prejudice", "Jane Austen", "epub"),
            "Pride and Prejudice - Jane Austen.epub"
        );
        assert_eq!(book_name("Untitled", "", "mobi"), "Untitled.mobi");
        assert_eq!(book_name("", "", "epub"), "Book.epub");
        assert_eq!(book_name("A/B: C", "D|E", "epub"), "A B C - D E.epub");
        // And it splits back apart the way libra2-ui/src/bookmeta.rs splits a file name.
        let named = book_name("The Wind on the Moor", "Alice Fenwick", "epub");
        assert_eq!(
            named.trim_end_matches(".epub").split_once(" - "),
            Some(("The Wind on the Moor", "Alice Fenwick"))
        );
    }

    #[test]
    fn a_very_long_title_is_cut_to_a_name_vfat_will_take() {
        let long = "Ünnervattenslandskap ".repeat(40);
        let name = book_name(&long, "Somebody", "epub");
        assert!(name.len() <= NAME_BYTES, "{} bytes", name.len());
        assert!(name.ends_with(".epub"));
        // Cut on a character boundary and not through one.
        assert!(name.chars().count() > 0);
    }

    // --- the helper's lines -------------------------------------------------

    #[test]
    fn a_progress_line_reads_and_a_percentage_needs_a_total() {
        assert_eq!(
            parse_progress("progress\t1000\t4000"),
            Some(Progress { so_far: 1000, total: Some(4000) })
        );
        assert_eq!(
            parse_progress("progress\t1000\t-"),
            Some(Progress { so_far: 1000, total: None })
        );
        assert_eq!(parse_progress("done\t4000"), None);
        assert_eq!(parse_progress("nonsense"), None);
        assert_eq!(Progress { so_far: 1000, total: Some(4000) }.word(), "25%");
        assert_eq!(Progress { so_far: 4000, total: Some(4000) }.word(), "100%");
        // No total, so what is said is what is known.
        assert_eq!(Progress { so_far: 1_048_576, total: None }.word(), fmt_size(1_048_576));
        // And a total of zero is not divided by.
        assert_eq!(Progress { so_far: 0, total: Some(0) }.word(), fmt_size(0));
    }

    #[test]
    fn the_helpers_own_last_line_is_what_a_refusal_says() {
        let said = "libra2-opds: fetching https://x.invalid/opds\n\
                    libra2-opds: max.local could not be found on this network\n";
        assert_eq!(reason(said), "Max.local could not be found on this network.");
        assert!(reason("").contains("nothing said why"));
    }

    // --- the two pages ------------------------------------------------------

    #[test]
    fn the_shelf_offers_a_row_that_adds_until_it_is_full() {
        let mut p = Page::new(shipped());
        assert_eq!(p.rows().len(), 6, "four catalogues, Add, and the Download row");
        assert_eq!(p.rows()[4].kind, RowKind::Add);
        assert_eq!(p.rows()[5].kind, RowKind::Format);
        assert_eq!(p.rows()[5].detail, "Any format");
        assert_eq!(p.rows()[0].detail, "standardebooks.org");
        while p.shelf.len() < MAX {
            p.shelf.push(Catalogue::new("More", "https://x.invalid/opds"));
        }
        assert_eq!(p.rows().len(), MAX + 1, "the catalogues and the Download row");
        assert!(p.rows()[..MAX].iter().all(|r| r.kind == RowKind::Catalogue));
        assert_eq!(p.rows()[MAX].kind, RowKind::Format, "and no Add row on a full shelf");
        assert!(shelf_full().contains("Remove one"));
    }

    #[test]
    fn opening_get_books_starts_at_the_shelf_and_forgets_the_last_feed() {
        let mut p = Page::new(shipped());
        p.open = "Project Gutenberg".into();
        let mut feed = Feed::default();
        feed.entries = vec![Entry::default(); 4];
        p.enter("https://x.invalid/opds", feed);
        p.enter("https://x.invalid/opds/deeper", Feed::default());
        assert_eq!(p.trail.len(), 1);
        p.page = 3;
        p.opened();
        assert_eq!(p.stage, Stage::Shelf);
        assert!(p.trail.is_empty());
        assert!(p.feed.entries.is_empty());
        assert!(p.url.is_empty());
        assert_eq!(p.page, 0);
    }

    #[test]
    fn walking_in_and_backing_out_costs_no_second_fetch() {
        let root = parse(&fixture("opds-gutenberg-root.xml"), GUTENBERG).expect("a feed");
        let books = parse(&fixture("opds-textos-search.xml"), "https://www.textos.info/")
            .expect("a feed");
        let mut p = Page::new(shipped());
        p.open = "Project Gutenberg".into();
        p.enter(GUTENBERG, root);
        p.page = 1;
        p.enter("https://www.textos.info/busqueda.atom", books);
        assert_eq!(p.stage, Stage::Feed);
        assert_eq!(p.feed.entries.len(), 12);
        assert_eq!(p.page, 0);

        // Out again, and the page the reader was on comes back with the feed.
        assert!(p.back());
        assert_eq!(p.url, GUTENBERG);
        assert_eq!(p.page, 1);
        assert_eq!(p.heading(), "Project Gutenberg");

        // And one more press leaves the catalogue rather than popping nothing.
        assert!(!p.back());
        p.to_shelf();
        assert_eq!(p.stage, Stage::Shelf);
        assert_eq!(p.heading(), "Get books");
    }

    #[test]
    fn a_search_replaces_the_feed_rather_than_going_one_deeper() {
        let root = parse(&fixture("opds-textos-root.xml"), "https://www.textos.info/catalogo.atom")
            .expect("a feed");
        let hits = parse(&fixture("opds-textos-search.xml"), "https://www.textos.info/")
            .expect("a feed");
        let mut p = Page::new(shipped());
        p.open = "textos.info".into();
        p.enter("https://www.textos.info/catalogo.atom", root);
        assert_eq!(p.chip(), "this catalogue");
        assert!(p.trail.is_empty(), "the first feed of a catalogue is not a crumb");

        // A search goes one deeper, so the chevron out of it lands on the
        // catalogue rather than on the shelf.
        p.enter("https://www.textos.info/busqueda.atom&query=quijote", hits);
        p.searched = "quijote".into();
        assert_eq!(p.chip(), "quijote");
        assert_eq!(p.trail.len(), 1);
        assert!(p.back());
        assert_eq!(p.chip(), "this catalogue");
        assert_eq!(p.url, "https://www.textos.info/catalogo.atom");

        // And one more press is the one that leaves the catalogue.
        assert!(!p.back());
    }

    #[test]
    fn paging_does_not_grow_the_trail_and_a_search_under_it_still_backs_out_once() {
        let root = parse(&fixture("opds-gutenberg-root.xml"), GUTENBERG).expect("a feed");
        let hits = parse(
            &fixture("opds-gutenberg-page-2.xml"),
            "https://www.gutenberg.org/ebooks/search.opds/?query=dickens&start_index=26",
        )
        .expect("a feed");
        let mut p = Page::new(shipped());
        p.enter(GUTENBERG, root);
        p.enter("https://www.gutenberg.org/ebooks/search.opds/?query=dickens", hits.clone());
        p.searched = "dickens".into();
        assert_eq!(p.trail.len(), 1);

        // Three pages of the same result set JOINED to it (round 59), and the
        // trail does not move.
        let entries = p.feed.entries.len();
        p.append(hits.clone());
        p.append(hits);
        assert_eq!(p.trail.len(), 1);
        assert_eq!(
            p.feed.entries.len(),
            3 * entries,
            "the pages are joined to the list rather than put on the glass in place of it"
        );
        assert_eq!(p.chip(), "dickens");
        assert!(p.back());
        assert_eq!(p.url, GUTENBERG);
        assert_eq!(p.chip(), "this catalogue");
    }

    #[test]
    fn the_chip_is_not_drawn_where_the_feed_advertises_no_search() {
        let mut p = Page::new(shipped());
        p.enter("https://x.invalid/opds", Feed::default());
        assert_eq!(p.chip(), "");
    }

    #[test]
    fn the_band_carries_a_download_and_a_refusal_at_once() {
        let mut p = Page::new(shipped());
        assert_eq!(p.band(), "");
        p.notice = "That catalogue could not be reached.".into();
        assert_eq!(p.band(), "That catalogue could not be reached.");
        p.download = Some(Download {
            title: "Emma".into(),
            dest: PathBuf::from("/mnt/onboard/books/x/Emma.epub"),
            progress: Progress { so_far: 1, total: Some(4) },
        });
        assert_eq!(p.band(), "Emma   25%\nThat catalogue could not be reached.");
    }

    #[test]
    fn a_feeds_rows_are_a_pages_worth_at_a_time_and_say_what_each_one_is() {
        let feed = parse(&fixture("opds-textos-search.xml"), "https://www.textos.info/")
            .expect("a feed");
        let mut p = Page::new(shipped());
        p.stage = Stage::Feed;
        p.feed = feed;
        let rows = p.rows();
        assert_eq!(rows.len(), ROWS);
        assert!(rows.iter().all(|r| r.kind == RowKind::Book));
        assert!(rows[0].detail.starts_with("EPUB"));
        p.page = 1;
        // Twelve entries, so the second page holds whatever the first left.
        assert_eq!(p.rows().len(), 12 - ROWS);
    }

    #[test]
    fn a_navigation_rows_right_hand_column_is_its_own_words() {
        let feed = parse(&fixture("opds-gutenberg-root.xml"), GUTENBERG).expect("a feed");
        let mut p = Page::new(shipped());
        p.stage = Stage::Feed;
        p.feed = feed;
        let rows = p.rows();
        assert_eq!(rows[0].title, "Popular");
        assert_eq!(rows[0].kind, RowKind::Deeper);
        assert!(!rows[0].has_menu);
    }

    #[test]
    fn the_bands_lines_name_the_book_and_where_it_went() {
        let d = Download {
            title: "Pride and Prejudice".into(),
            dest: PathBuf::from("/mnt/onboard/books/Project Gutenberg/x.epub"),
            progress: Progress { so_far: 500, total: Some(1000) },
        };
        assert_eq!(downloading_line(&d), "Pride and Prejudice   50%");
        let line = arrived_line(
            "Pride and Prejudice",
            Path::new("/mnt/onboard/books/Project Gutenberg"),
            None,
        );
        assert!(line.contains("Project Gutenberg") && line.contains("My Library"), "{line}");
        let line = arrived_line("Emma", Path::new("/mnt/onboard/books/x"), Some("3.0"));
        assert!(line.contains("(EPUB 3.0)"), "{line}");
    }

    #[test]
    fn the_two_rows_of_a_catalogues_own_menu_are_the_two_things_you_can_do_to_one() {
        assert_eq!(ROW_MENU, ["Edit", "Remove"]);
        assert_eq!(RowAction::of_row(0), Some(RowAction::Edit));
        assert_eq!(RowAction::of_row(1), Some(RowAction::Remove));
        assert_eq!(RowAction::of_row(2), None);
    }

    // A directory that goes away when the test does. `libra2-ui/src/prefs.rs`'s own.
    struct Temp(PathBuf);

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn tempdir() -> Temp {
        let base = std::env::temp_dir().join(format!(
            "libra2-opds-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("temp dir");
        Temp(base)
    }
}
