//! What a book says about itself, for every format on the card except EPUB.
//!
//! A library that lists file names is a list of file names. A library that
//! lists titles and authors is a library, and the difference is entirely in
//! how much of a book's own metadata the OS is willing to go and read. EPUB
//! carries its metadata in a zipped XML package and has a module of its own
//! next door; this is everything else a reader actually puts on a card: FB2,
//! the MOBI family, and the formats that carry nothing at all and leave the
//! file name as the only thing there is to go on.
//!
//! # What this deliberately is not
//!
//! It is not a parser for any of these formats. Nothing here can render a
//! book, count its pages, or find chapter one. It reads the front matter and
//! stops, because the library screen needs a row per file on a class-4 card
//! and the whole point is to touch as few bytes as possible: FB2 stops at
//! `</description>` and never looks at the body, and the MOBI reader walks
//! two headers and a table and never reaches the text records.
//!
//! It is also not an XML parser, and [`from_fb2`] must never be allowed to
//! grow into one. It scans for a handful of known element names in a known
//! block. An FB2 whose description is malformed gets whatever was legible and
//! nothing else, which is the right answer for a listing and would be the
//! wrong answer for a reader.
//!
//! # The rule about empty fields
//!
//! Every field of [`Meta`] is empty when the file did not say so itself.
//! Nothing here guesses, derives, or tidies a value into existence. An empty
//! author on the shelf is the truth about that file, and a made-up one is a
//! reader wondering why their library disagrees with the book.
//!
//! # Text encoding, plainly
//!
//! This build decodes UTF-8, and where the bytes are not valid UTF-8 it falls
//! back to a lossy UTF-8 decode. FB2 files declare `windows-1251` or `KOI8-R`
//! often enough that this matters, and those files come back here with
//! replacement characters in the non-ASCII parts of a name. That is a real
//! limitation and it is deliberate: the alternative is a transcoder and a
//! table per legacy code page, and this module exists to fill in a shelf.

/// What a book says about itself, as much of it as the file carries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub title: String,
    pub author: String,
    pub series: String,
    /// The book's place in its series, when the file gives one.
    pub series_index: Option<u32>,
}

/// An FB2 book's `<description>` block: `<book-title>`, `<author>` (first
/// name, middle name, last name joined), `<sequence name= number=>`.
///
/// FB2 is XML, and this is a scanner rather than a parser: it finds
/// `<description>`, takes the first `<title-info>` inside it, and pulls four
/// known element names out of that. It stops at `</description>`, which is
/// the reason it is cheap. An FB2 is a single uncompressed file and the body
/// of a novel can be several megabytes, none of it metadata, so reading past
/// the description would make a shelf of twenty books a several-second wait.
///
/// The `<author>` is the first one in `<title-info>`, which is the book's own
/// author. The `<author>` in `<document-info>` is the person who typed the
/// file up and is not read at all. Names join with single spaces and empty
/// parts drop out, so a two-part name comes back as two words. A record with
/// no `<last-name>` but a `<nickname>` uses the nickname, because that is how
/// FB2 records the authors who only ever had one name.
///
/// The five XML entities and numeric `&#NN;` and `&#xNN;` references are
/// decoded. Anything else is left exactly as written, since an FB2 with a
/// custom entity has a DTD this does not read and a mangled title is worse
/// than a literal one. Attributes may be in either quote style and in any
/// order.
///
/// The file may be UTF-8 or, per its XML declaration, `windows-1251` or
/// `KOI8-R`. This build decodes UTF-8 and otherwise falls back to a lossy
/// UTF-8 decode: a Cyrillic FB2 will list with replacement characters in the
/// title rather than in Cyrillic. Shipping the transcoder that would fix it
/// is a bigger thing than this module, and it is written down here so that
/// nobody later reads it as a bug in the scanner.
pub fn from_fb2(bytes: &[u8]) -> Meta {
    let text = String::from_utf8_lossy(bytes);
    let mut meta = Meta::default();

    // The description block, and nothing past it. A description that never
    // closes is read to the end of what there is, because a truncated file
    // still has legible fields at the top of it.
    let Some((_, desc_start, _)) = open_tag(&text, "description") else { return meta };
    let desc_end = match text[desc_start..].find("</description>") {
        Some(rel) => desc_start + rel,
        None => text.len(),
    };
    let desc = &text[desc_start..desc_end];

    // The book's own title-info, not the source file's `<src-title-info>`:
    // the leading `<` in the search keeps the two apart.
    let Some((_, info_start, _)) = open_tag(desc, "title-info") else { return meta };
    let info_end = match desc[info_start..].find("</title-info>") {
        Some(rel) => info_start + rel,
        None => desc.len(),
    };
    let info = &desc[info_start..info_end];

    meta.title = field(info, "book-title");

    if let Some(author) = element(info, "author") {
        let first = field(author, "first-name");
        let middle = field(author, "middle-name");
        let mut last = field(author, "last-name");
        if last.is_empty() {
            last = field(author, "nickname");
        }
        let parts = [first, middle, last];
        meta.author = parts.iter().filter(|p| !p.is_empty()).cloned().collect::<Vec<_>>().join(" ");
    }

    if let Some((tag_start, tag_end, _)) = open_tag(info, "sequence") {
        let tag = &info[tag_start..tag_end];
        meta.series = attr(tag, "name").unwrap_or_default();
        // A `number` that is not a plain whole number is no number at all.
        // Some producers write "2.5" for a novella between two books, and a
        // shelf that rounded that to 2 would put it in the wrong place.
        meta.series_index = attr(tag, "number").and_then(|n| n.trim().parse::<u32>().ok());
    }

    meta
}

/// A MOBI/AZW/AZW3 file's EXTH header: record 100 (author), 503 (updated
/// title), and the PalmDOC database name as the fallback title.
///
/// The walk is PalmDB header, record table, record 0, MOBI header, EXTH: the
/// database name lives in the first 32 bytes of the file, and everything else
/// is reached by following offsets that the file itself supplies. Every one
/// of those offsets and lengths is checked against the slice before it is
/// used, so a truncated download or a file that is not a MOBI at all comes
/// back as whatever was legible before the first bad number, and never as a
/// panic. A listing that killed the launcher on one bad file would be worse
/// than a listing with one blank row.
///
/// The database name is the fallback title because it is the only title a
/// MOBI without an EXTH has. It is taken exactly as written, trimmed of the
/// NUL padding and nothing else. Producers routinely mangle it - 31 bytes,
/// spaces turned to underscores, the tail chopped - and it is left mangled,
/// because guessing which underscores used to be spaces is guessing at a real
/// title. EXTH 503 replaces it wherever the file has one.
///
/// Only two record types are read. 100 is the author and 503 is the updated
/// title, and where a file carries several 100 records the first one wins,
/// since a shelf row has space for one name. There is no series here on
/// purpose: the record numbers people use for a series title and index are
/// not agreed between producers, they collide with other meanings in files
/// from other tools, and a shelf that filed books into a series that was
/// really a publisher's imprint would be actively wrong. Series stays empty
/// for MOBI until there is a rule that holds across producers.
pub fn from_mobi(bytes: &[u8]) -> Meta {
    let mut meta = Meta::default();

    // A PalmDB whose type and creator are not BOOK/MOBI is some other
    // Palm database, and its 32-byte name is not a book title.
    if bytes.get(60..68) != Some(&b"BOOKMOBI"[..]) {
        return meta;
    }
    meta.title = database_name(bytes);

    // Record 0 holds the headers. Its offset is the first entry of the
    // record table, which starts right after the 78-byte PalmDB header.
    let Some(records) = be16(bytes, 76) else { return meta };
    if records == 0 {
        return meta;
    }
    let Some(record0) = be32(bytes, 78).map(|o| o as usize) else { return meta };

    // The PalmDOC header is the first 16 bytes of record 0; the MOBI header
    // follows it and names itself.
    let Some(mobi) = record0.checked_add(16) else { return meta };
    if bytes.get(mobi..mobi.saturating_add(4)) != Some(&b"MOBI"[..]) {
        return meta;
    }
    let Some(mobi_len) = be32(bytes, mobi + 4).map(|n| n as usize) else { return meta };

    // Bit 0x40 of the flags word is the file saying whether an EXTH follows.
    // Taken at its word: a file that says it has none is not searched for one.
    let Some(flags) = be32(bytes, mobi + 0x70) else { return meta };
    if flags & 0x40 == 0 {
        return meta;
    }

    let Some(exth) = mobi.checked_add(mobi_len) else { return meta };
    if bytes.get(exth..exth.saturating_add(4)) != Some(&b"EXTH"[..]) {
        return meta;
    }
    let Some(exth_len) = be32(bytes, exth + 4).map(|n| n as usize) else { return meta };
    let Some(count) = be32(bytes, exth + 8).map(|n| n as usize) else { return meta };

    // Two ceilings, and the lower of them wins: what the header claims and
    // what the file actually has. A length that lies stops the walk rather
    // than reading past the end of somebody else's data.
    let claimed = exth.saturating_add(exth_len);
    let limit = claimed.min(bytes.len());

    let mut at = exth + 12;
    let mut author_seen = false;
    for _ in 0..count {
        let (Some(kind), Some(len)) = (be32(bytes, at), be32(bytes, at + 4)) else { break };
        let len = len as usize;
        // The length counts its own 8-byte header, so anything under 8 is
        // nonsense and anything past the ceiling is a lie.
        if len < 8 {
            break;
        }
        let Some(end) = at.checked_add(len) else { break };
        if end > limit {
            break;
        }
        let data = &bytes[at + 8..end];
        match kind {
            100 if !author_seen => {
                meta.author = String::from_utf8_lossy(data).trim().to_string();
                author_seen = true;
            }
            503 => {
                let title = String::from_utf8_lossy(data).trim().to_string();
                if !title.is_empty() {
                    meta.title = title;
                }
            }
            _ => {}
        }
        at = end;
    }

    meta
}

/// The file name, for the formats that carry no metadata at all: TXT, HTML,
/// CBZ, CBR. `"The Wind on the Moor - Alice Fenwick.epub"` yields both halves;
/// a name with no separator is all title.
///
/// The extension goes first, then underscores become spaces and runs of
/// whitespace collapse, because a name that came off a download or out of a
/// zip is usually punctuated for a filesystem rather than for a person.
///
/// The split is on the first " - ", space hyphen space, and the left half is
/// the title. A file name cannot tell you which way round it is: "Title -
/// Author" and "Author - Title" are both common, both are written by real
/// tools, and no amount of looking at the string settles it. This build takes
/// the commoner of the two rather than pretending to know, and a hyphen with
/// no spaces around it is not a separator at all, so "Twenty-One Days" stays
/// one title.
pub fn from_name(name: &str) -> Meta {
    let stem = match name.rsplit_once('.') {
        Some((stem, _)) => stem,
        None => name,
    };
    let tidy_name = tidy(&stem.replace('_', " "));

    match tidy_name.split_once(" - ") {
        Some((title, author)) => Meta {
            title: title.trim().to_string(),
            author: author.trim().to_string(),
            ..Meta::default()
        },
        None => Meta { title: tidy_name, ..Meta::default() },
    }
}

/// The PalmDB database name: 32 bytes at the very start, NUL padded.
fn database_name(bytes: &[u8]) -> String {
    let head = bytes.get(0..32).unwrap_or(bytes);
    let end = head.iter().position(|&b| b == 0).unwrap_or(head.len());
    String::from_utf8_lossy(&head[..end]).trim().to_string()
}

/// A big-endian `u16` at `at`, or nothing if the slice is shorter than that.
fn be16(bytes: &[u8], at: usize) -> Option<u16> {
    let b = bytes.get(at..at.checked_add(2)?)?;
    Some(u16::from_be_bytes([b[0], b[1]]))
}

/// A big-endian `u32` at `at`, or nothing if the slice is shorter than that.
fn be32(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at.checked_add(4)?)?;
    Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// Where an element's opening tag starts, where its content starts, and
/// whether the tag closed itself.
///
/// The name has to be the whole name: the character after it must be `>`, `/`
/// or whitespace, which is what keeps `<sequence>` from matching inside
/// `<sequence-x>` and `<title-info>` apart from `<src-title-info>`. A tag
/// that never closes its `>` is not a tag, and the scan gives up rather than
/// guessing where it would have ended.
fn open_tag(hay: &str, name: &str) -> Option<(usize, usize, bool)> {
    let bytes = hay.as_bytes();
    let mut from = 0;
    while let Some(rel) = hay[from..].find('<') {
        let start = from + rel;
        let after = start + 1;
        if hay[after..].starts_with(name) {
            let tail = after + name.len();
            let whole = match bytes.get(tail) {
                Some(&b'>') | Some(&b'/') => true,
                Some(c) => c.is_ascii_whitespace(),
                None => false,
            };
            if whole {
                let rel_gt = hay[tail..].find('>')?;
                let end = tail + rel_gt + 1;
                let closed = hay[tail..tail + rel_gt].ends_with('/');
                return Some((start, end, closed));
            }
        }
        from = after;
    }
    None
}

/// The text between an element's tags, or nothing where it has no closing tag.
///
/// A description truncated mid-element reads as absent rather than as half a
/// value. Half a title on a shelf looks like a title, and a reader has no way
/// to tell that the file was cut short.
fn element<'a>(hay: &'a str, name: &str) -> Option<&'a str> {
    let (_, start, closed) = open_tag(hay, name)?;
    if closed {
        return Some("");
    }
    let close = format!("</{name}>");
    let rel = hay[start..].find(&close)?;
    Some(&hay[start..start + rel])
}

/// One element's text, ready to put on a shelf, or an empty string.
fn field(hay: &str, name: &str) -> String {
    element(hay, name).map(decode).unwrap_or_default()
}

/// An attribute's value out of an opening tag, in either quote style.
///
/// The name has to stand on its own - whitespace before it, an `=` after it -
/// so that `name` does not match the tail of some other producer's
/// `xml:name`, and so the order attributes were written in does not matter.
fn attr(tag: &str, name: &str) -> Option<String> {
    let bytes = tag.as_bytes();
    let mut from = 0;
    while let Some(rel) = tag[from..].find(name) {
        let at = from + rel;
        let standalone = at > 0 && bytes[at - 1].is_ascii_whitespace();
        let mut i = at + name.len();
        while matches!(bytes.get(i), Some(c) if c.is_ascii_whitespace()) {
            i += 1;
        }
        if standalone && bytes.get(i) == Some(&b'=') {
            i += 1;
            while matches!(bytes.get(i), Some(c) if c.is_ascii_whitespace()) {
                i += 1;
            }
            let quote = match bytes.get(i) {
                Some(&q) if q == b'"' || q == b'\'' => q as char,
                _ => return None,
            };
            let value_start = i + 1;
            let rel_end = tag[value_start..].find(quote)?;
            return Some(decode(&tag[value_start..value_start + rel_end]));
        }
        from = at + name.len();
    }
    None
}

/// A run of element text as a reader should see it: markup out, entities in,
/// whitespace tidied.
///
/// Tags come out first so that an `<emphasis>` inside a title leaves the word
/// and not the angle brackets, and entities are decoded afterwards so that an
/// escaped `&lt;b&gt;` in somebody's title survives as the text it was
/// written to be.
fn decode(s: &str) -> String {
    tidy(&decode_entities(&strip_tags(s)))
}

/// Everything outside the angle brackets.
fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut inside = 0usize;
    for c in s.chars() {
        match c {
            '<' => inside += 1,
            '>' if inside > 0 => inside -= 1,
            _ if inside == 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// The five XML entities and numeric character references, and nothing else.
///
/// An `&` that begins something this does not recognise is copied through as
/// an `&`. Titles have ampersands in them, half of the FB2 files in the wild
/// have an unescaped one, and a scanner that swallowed the rest of the line
/// looking for a `;` would eat the title with it.
fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        let mut taken = false;
        // A reference is short. Anything longer than this is prose with an
        // ampersand in it and a semicolon somewhere later in the sentence.
        if let Some(end) = tail.find(';').filter(|e| *e <= 12) {
            let body = &tail[1..end];
            let decoded = match body {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ => numeric_entity(body),
            };
            if let Some(c) = decoded {
                out.push(c);
                rest = &tail[end + 1..];
                taken = true;
            }
        }
        if !taken {
            out.push('&');
            rest = &tail[1..];
        }
    }
    out.push_str(rest);
    out
}

/// `#NN` or `#xNN` as the character it names, where it names one at all.
fn numeric_entity(body: &str) -> Option<char> {
    let digits = body.strip_prefix('#')?;
    let code = match digits.strip_prefix('x').or_else(|| digits.strip_prefix('X')) {
        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
        None => digits.parse::<u32>().ok()?,
    };
    char::from_u32(code)
}

/// Runs of whitespace as single spaces, with none at either end.
///
/// XML wraps its lines wherever it likes and a title split across two of them
/// would otherwise arrive on the shelf with a newline in the middle of it.
fn tidy(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut pending = false;
    for c in s.chars() {
        if c.is_whitespace() {
            pending = !out.is_empty();
        } else {
            if pending {
                out.push(' ');
                pending = false;
            }
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- FB2 ------------------------------------------------------------

    /// A whole description, of the shape a real FB2 converter writes.
    fn fb2(title_info: &str) -> Vec<u8> {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <FictionBook>\n<description>\n<title-info>\n{title_info}\n</title-info>\n\
             <document-info><author><nickname>typist</nickname></author></document-info>\n\
             </description>\n<body><section><p>Text.</p></section></body>\n</FictionBook>"
        )
        .into_bytes()
    }

    #[test]
    fn fb2_full_author_and_sequence() {
        let m = from_fb2(&fb2(
            "<author><first-name>Alice</first-name><middle-name>M</middle-name>\
             <last-name>Fenwick</last-name></author>\
             <book-title>The Wind on the Moor</book-title>\
             <sequence name=\"Moorland\" number=\"2\"/>",
        ));
        assert_eq!(
            m,
            Meta {
                title: "The Wind on the Moor".into(),
                author: "Alice M Fenwick".into(),
                series: "Moorland".into(),
                series_index: Some(2),
            }
        );
    }

    #[test]
    fn fb2_with_only_a_book_title() {
        let m = from_fb2(&fb2("<book-title>The Wind on the Moor</book-title>"));
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "");
        assert_eq!(m.series, "");
        assert_eq!(m.series_index, None);
    }

    #[test]
    fn fb2_entities_in_the_title() {
        let m = from_fb2(&fb2(
            "<book-title>Cats &amp; Dogs &lt;a play&gt; &quot;abridged&apos;</book-title>",
        ));
        assert_eq!(m.title, "Cats & Dogs <a play> \"abridged'");
    }

    #[test]
    fn fb2_numeric_entities_in_either_base() {
        let m = from_fb2(&fb2("<book-title>Caf&#233; Verdi&#x2019;s, and back</book-title>"));
        assert_eq!(m.title, "Café Verdi\u{2019}s, and back");
    }

    #[test]
    fn fb2_an_ampersand_that_is_not_an_entity_survives() {
        // Unescaped ampersands are everywhere in converted files, and the
        // title has to come through them intact.
        let m = from_fb2(&fb2("<book-title>Fish & Chips; a life</book-title>"));
        assert_eq!(m.title, "Fish & Chips; a life");
    }

    #[test]
    fn fb2_single_quoted_attributes_in_reverse_order() {
        let m = from_fb2(&fb2(
            "<book-title>The Wind on the Moor</book-title>\
             <sequence number='7' name='Moorland'></sequence>",
        ));
        assert_eq!(m.series, "Moorland");
        assert_eq!(m.series_index, Some(7));
    }

    #[test]
    fn fb2_a_sequence_number_that_is_not_a_whole_number_is_no_number() {
        let m = from_fb2(&fb2(
            "<book-title>A Moorland Novella</book-title>\
             <sequence name=\"Moorland\" number=\"2.5\"/>",
        ));
        assert_eq!(m.series, "Moorland");
        assert_eq!(m.series_index, None, "2.5 must not round onto book two's shelf");
    }

    #[test]
    fn fb2_a_nickname_stands_in_for_a_missing_last_name() {
        let m = from_fb2(&fb2(
            "<author><nickname>Saki</nickname></author><book-title>Beasts</book-title>",
        ));
        assert_eq!(m.author, "Saki");
    }

    #[test]
    fn fb2_a_last_name_beats_a_nickname() {
        let m = from_fb2(&fb2(
            "<author><first-name>Alice</first-name><last-name>Fenwick</last-name>\
             <nickname>moorwalker</nickname></author><book-title>Beasts</book-title>",
        ));
        assert_eq!(m.author, "Alice Fenwick");
    }

    #[test]
    fn fb2_the_typists_name_in_document_info_is_not_the_authors() {
        // The fixture's document-info carries a nickname of its own, and it
        // must never reach the shelf.
        let m = from_fb2(&fb2("<book-title>The Wind on the Moor</book-title>"));
        assert_eq!(m.author, "");
    }

    #[test]
    fn fb2_a_wrapped_title_arrives_on_one_line() {
        let m = from_fb2(&fb2("<book-title>\n  The Wind\n  on the Moor\n</book-title>"));
        assert_eq!(m.title, "The Wind on the Moor");
    }

    #[test]
    fn fb2_markup_inside_a_title_leaves_only_the_words() {
        let m =
            from_fb2(&fb2("<book-title>The <emphasis>Wind</emphasis> on the Moor</book-title>"));
        assert_eq!(m.title, "The Wind on the Moor");
    }

    #[test]
    fn fb2_truncated_mid_tag() {
        // The file stops in the middle of the author. The title closed before
        // the cut and comes back; the author did not and stays empty.
        let raw = b"<FictionBook><description><title-info>\
                    <book-title>The Wind on the Moor</book-title>\
                    <author><first-na";
        let m = from_fb2(raw);
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "");
        assert_eq!(m.series_index, None);
    }

    #[test]
    fn fb2_with_no_description_at_all() {
        let raw = b"<FictionBook><body><section><p>No front matter.</p></section></body>\
                    </FictionBook>";
        assert_eq!(from_fb2(raw), Meta::default());
    }

    #[test]
    fn fb2_the_body_is_never_read() {
        // A body with its own title-info in it, which a scanner that ran past
        // the description would happily pick up.
        let raw = b"<FictionBook><description><title-info>\
                    <book-title>The Wind on the Moor</book-title></title-info></description>\
                    <body><title-info><book-title>Not This One</book-title></title-info></body>\
                    </FictionBook>";
        assert_eq!(from_fb2(raw).title, "The Wind on the Moor");
    }

    #[test]
    fn fb2_that_is_not_utf8_still_lists() {
        // A windows-1251 title. It comes back with replacement characters
        // rather than in Cyrillic, which is this build's stated limitation,
        // and the shelf still gets a row instead of a panic.
        let mut raw = b"<FictionBook><description><title-info><book-title>".to_vec();
        raw.extend_from_slice(&[0xcc, 0xee, 0xf0, 0xe5]);
        raw.extend_from_slice(b"</book-title></title-info></description></FictionBook>");
        let m = from_fb2(&raw);
        assert!(!m.title.is_empty(), "a title that cannot be decoded is still a title");
        assert_eq!(m.author, "");
    }

    #[test]
    fn fb2_an_empty_slice_is_empty_metadata() {
        assert_eq!(from_fb2(b""), Meta::default());
    }

    // ---- MOBI -----------------------------------------------------------

    /// The EXTH block for a set of records, with the lengths told truthfully.
    fn exth_block(records: &[(u32, &str)]) -> Vec<u8> {
        let mut body = Vec::new();
        for (kind, value) in records {
            let len = 8 + value.len() as u32;
            body.extend_from_slice(&kind.to_be_bytes());
            body.extend_from_slice(&len.to_be_bytes());
            body.extend_from_slice(value.as_bytes());
        }
        let mut out = b"EXTH".to_vec();
        out.extend_from_slice(&(12 + body.len() as u32).to_be_bytes());
        out.extend_from_slice(&(records.len() as u32).to_be_bytes());
        out.extend_from_slice(&body);
        out
    }

    /// Record 0: a PalmDOC header, a 232-byte MOBI header, and an EXTH where
    /// one is given. The flag word is set to match what is actually there.
    fn record0(exth: Option<&[u8]>) -> Vec<u8> {
        let mut out = vec![0u8; 16]; // PalmDOC header
        let mut mobi = vec![0u8; 232];
        mobi[0..4].copy_from_slice(b"MOBI");
        mobi[4..8].copy_from_slice(&232u32.to_be_bytes());
        let flags: u32 = if exth.is_some() { 0x50 } else { 0x10 };
        mobi[0x70..0x74].copy_from_slice(&flags.to_be_bytes());
        out.extend_from_slice(&mobi);
        if let Some(e) = exth {
            out.extend_from_slice(e);
        }
        out
    }

    /// A whole PalmDB file around one record.
    fn palmdb(name: &str, type_creator: &[u8; 8], record: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; 78];
        let bytes = name.as_bytes();
        let n = bytes.len().min(31);
        out[0..n].copy_from_slice(&bytes[..n]);
        out[60..68].copy_from_slice(type_creator);
        out[76..78].copy_from_slice(&1u16.to_be_bytes()); // one record
        let offset = 78u32 + 8; // the record table has one entry
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]); // attributes and unique id
        out.extend_from_slice(record);
        out
    }

    fn mobi_file(name: &str, records: Option<&[(u32, &str)]>) -> Vec<u8> {
        let exth = records.map(exth_block);
        palmdb(name, b"BOOKMOBI", &record0(exth.as_deref()))
    }

    #[test]
    fn mobi_exth_author_and_updated_title() {
        let file = mobi_file(
            "The_Wind_on_the_Moor",
            Some(&[(100, "Alice Fenwick"), (503, "The Wind on the Moor")]),
        );
        let m = from_mobi(&file);
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
        assert_eq!(m.series, "");
        assert_eq!(m.series_index, None);
    }

    #[test]
    fn mobi_without_an_exth_falls_back_to_the_database_name() {
        let file = mobi_file("The_Wind_on_the_Moor", None);
        let m = from_mobi(&file);
        assert_eq!(m.title, "The_Wind_on_the_Moor", "taken as written, underscores and all");
        assert_eq!(m.author, "");
    }

    #[test]
    fn mobi_with_an_exth_that_has_no_title_keeps_the_database_name() {
        let file = mobi_file("The_Wind_on_the_Moor", Some(&[(100, "Alice Fenwick")]));
        let m = from_mobi(&file);
        assert_eq!(m.title, "The_Wind_on_the_Moor");
        assert_eq!(m.author, "Alice Fenwick");
    }

    #[test]
    fn mobi_with_an_exth_record_length_that_lies() {
        // A 503 record claiming four gigabytes of title, in a file of a few
        // hundred bytes. The walk has to stop at it, keep what it read before
        // it, and not read a byte past the end of the slice.
        let mut exth = b"EXTH".to_vec();
        let mut body = Vec::new();
        body.extend_from_slice(&100u32.to_be_bytes());
        body.extend_from_slice(&(8u32 + 13).to_be_bytes());
        body.extend_from_slice(b"Alice Fenwick");
        body.extend_from_slice(&503u32.to_be_bytes());
        body.extend_from_slice(&0xffff_fff0u32.to_be_bytes()); // the lie
        body.extend_from_slice(b"The Wind on the Moor");
        exth.extend_from_slice(&(12 + body.len() as u32).to_be_bytes());
        exth.extend_from_slice(&2u32.to_be_bytes());
        exth.extend_from_slice(&body);

        let file = palmdb("Moor", b"BOOKMOBI", &record0(Some(&exth[..])));
        let m = from_mobi(&file);
        assert_eq!(m.author, "Alice Fenwick", "what was read before the lie is kept");
        assert_eq!(m.title, "Moor", "and the title falls back to the database name");
    }

    #[test]
    fn mobi_with_an_exth_record_shorter_than_its_own_header() {
        let mut exth = b"EXTH".to_vec();
        let mut body = Vec::new();
        body.extend_from_slice(&503u32.to_be_bytes());
        body.extend_from_slice(&3u32.to_be_bytes()); // shorter than the 8 it must be
        body.extend_from_slice(b"xyz");
        exth.extend_from_slice(&(12 + body.len() as u32).to_be_bytes());
        exth.extend_from_slice(&1u32.to_be_bytes());
        exth.extend_from_slice(&body);

        let file = palmdb("Moor", b"BOOKMOBI", &record0(Some(&exth[..])));
        assert_eq!(from_mobi(&file).title, "Moor");
    }

    #[test]
    fn mobi_that_says_it_has_no_exth_is_believed() {
        // The block is there, the flag is not set, and the flag wins.
        let exth = exth_block(&[(503, "Not To Be Read")]);
        let mut rec = record0(None);
        rec.extend_from_slice(&exth);
        let file = palmdb("Moor", b"BOOKMOBI", &rec);
        assert_eq!(from_mobi(&file).title, "Moor");
    }

    #[test]
    fn a_file_that_is_not_a_mobi_at_all() {
        // A PalmDB, but somebody's address book rather than a book.
        let file = palmdb("Addresses", b"DATAaddr", &record0(None));
        assert_eq!(from_mobi(&file), Meta::default());
        // And something that is not a Palm database in the first place.
        assert_eq!(from_mobi(b"PK\x03\x04 this is a zip"), Meta::default());
        assert_eq!(from_mobi(b""), Meta::default());
    }

    #[test]
    fn a_mobi_truncated_after_its_palmdb_header() {
        let full = mobi_file("The_Wind_on_the_Moor", Some(&[(100, "Alice Fenwick")]));
        let m = from_mobi(&full[..90]);
        assert_eq!(m.title, "The_Wind_on_the_Moor", "the name is in the first 32 bytes");
        assert_eq!(m.author, "", "and nothing past the cut is invented");
    }

    #[test]
    fn a_mobi_truncated_at_every_length_never_panics() {
        // The whole point of the bounds checks, stated as one assertion: no
        // prefix of a real file may take the launcher down.
        let full = mobi_file("The_Wind_on_the_Moor", Some(&[(100, "Alice Fenwick")]));
        for n in 0..full.len() {
            let _ = from_mobi(&full[..n]);
        }
    }

    #[test]
    fn mobi_never_reports_a_series() {
        // Stated rather than assumed: no record type read here fills these in.
        let file = mobi_file("Moor", Some(&[(100, "Alice Fenwick"), (503, "The Wind")]));
        let m = from_mobi(&file);
        assert_eq!(m.series, "");
        assert_eq!(m.series_index, None);
    }

    #[test]
    fn mobi_takes_the_first_of_several_authors() {
        let file = mobi_file("Moor", Some(&[(100, "Alice Fenwick"), (100, "Bertie Hale")]));
        assert_eq!(from_mobi(&file).author, "Alice Fenwick");
    }

    // ---- File names -----------------------------------------------------

    #[test]
    fn name_with_a_separator_gives_both_halves() {
        let m = from_name("The Wind on the Moor - Alice Fenwick.epub");
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
        assert_eq!(m.series, "");
        assert_eq!(m.series_index, None);
    }

    #[test]
    fn name_without_a_separator_is_all_title() {
        assert_eq!(from_name("The Wind on the Moor.txt").title, "The Wind on the Moor");
        assert_eq!(from_name("The Wind on the Moor.txt").author, "");
    }

    #[test]
    fn name_with_a_hyphen_but_no_spaces_is_not_split() {
        let m = from_name("Twenty-One Days.cbz");
        assert_eq!(m.title, "Twenty-One Days");
        assert_eq!(m.author, "");
    }

    #[test]
    fn name_underscores_and_whitespace_tidy_up() {
        let m = from_name("The__Wind_on_the_Moor_-_Alice   Fenwick.html");
        assert_eq!(m.title, "The Wind on the Moor");
        assert_eq!(m.author, "Alice Fenwick");
    }

    #[test]
    fn name_splits_only_once() {
        let m = from_name("The Wind - on the Moor - Alice Fenwick.cbr");
        assert_eq!(m.title, "The Wind");
        assert_eq!(m.author, "on the Moor - Alice Fenwick");
    }

    #[test]
    fn name_that_is_all_extension_has_no_title() {
        assert_eq!(from_name(".epub"), Meta::default());
        assert_eq!(from_name(""), Meta::default());
    }

    #[test]
    fn name_with_no_extension_keeps_every_word() {
        assert_eq!(from_name("The Wind on the Moor").title, "The Wind on the Moor");
    }

    #[test]
    fn name_keeps_the_dots_that_are_not_the_extension() {
        let m = from_name("Vol.2 - A. Fenwick.txt");
        assert_eq!(m.title, "Vol.2");
        assert_eq!(m.author, "A. Fenwick");
    }

    // ---- The fixtures on disk -------------------------------------------

    #[test]
    fn the_fb2_fixture_reads_back() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/library/sample.fb2");
        let bytes = std::fs::read(path).expect("fixtures/library/sample.fb2");
        assert_eq!(
            from_fb2(&bytes),
            Meta {
                title: "The Wind on the Moor".into(),
                author: "Alice Fenwick".into(),
                series: "Moorland".into(),
                series_index: Some(2),
            }
        );
    }

    #[test]
    fn the_mobi_fixture_reads_back() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/library/sample.mobi");
        let bytes = std::fs::read(path).expect("fixtures/library/sample.mobi");
        assert_eq!(
            from_mobi(&bytes),
            Meta {
                title: "The Wind on the Moor".into(),
                author: "Alice Fenwick".into(),
                series: String::new(),
                series_index: None,
            }
        );
    }
}
