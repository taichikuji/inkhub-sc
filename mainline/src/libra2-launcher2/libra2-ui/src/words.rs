//! The words of every book on the card, and how a query finds them.
//!
//! Round 55 item 2. Search has always looked at the NAMES of the files on the
//! card (`libra2-launcher/src/search.rs`); this is the other half, the words inside them, and
//! it is one file per book under `libra2-linux/index/` on the card.
//!
//! # Why a file per book, and why it is shaped like this
//!
//! The device is one Cortex-A9 core, 509 MB of RAM and a class 4 microSD. A
//! hundred books of running text is tens of megabytes, so the two obvious
//! designs are both out: holding the text in memory is out because there is no
//! memory, and reading every file at every query is out because the card
//! cannot deliver it in the time a search has.
//!
//! So a query reads a HANDFUL OF KILOBYTES per book and never the file. The
//! shape that allows it is the one StarDict uses for a dictionary and round 54
//! already reads: a table sorted by the key, and a sparse table of anchors
//! into it, so the search is two reads rather than a scan.
//!
//! ```text
//!     libra2-words 1                 the magic line
//!     book <TAB> <the book's path>   what this index is of
//!     size <TAB> <bytes>             the book's own size and modification
//!     mtime <TAB> <seconds>          time, so a stale index can be seen
//!     words <TAB> <n>                how many distinct words
//!     chunks <TAB> <n>               how many pieces the book was cut into
//!     anchors <TAB> <n>
//!     anchor-at <TAB> <10 digits>    where each of the four sections starts
//!     word-at <TAB> <10 digits>
//!     offset-at <TAB> <10 digits>
//!     chunk-at <TAB> <10 digits>
//!     <a blank line>
//!     [anchors]  every 256th word, 24 bytes of it and a 10 digit offset
//!     [words]    word <TAB> first chunk <TAB> how many times, sorted
//!     [offsets]  one 10 digit offset a chunk, so chunk n is one seek away
//!     [chunks]   position <TAB> the chunk's own text, in reading order
//! ```
//!
//! The offsets are FIXED WIDTH for one reason: the header has to name where
//! the sections begin, and a header whose own length changed with the numbers
//! in it would be a header that could not be composed in one pass.
//!
//! # What a chunk is
//!
//! One page of the book as the engine laid it out, with the xpointer of its
//! first line. A page is the right size for both jobs: it is small enough that
//! the words round a match are the words round a match, and its position is a
//! place the reader can be put down in.
//!
//! The pages MOVE when the type does and the xpointer does not, which is why
//! the position is what is stored. An index made at one font size still opens
//! the book in the right place at another.
//!
//! # Why this file imports nothing out of this crate
//!
//! `libra2-ui/src/zip.rs`'s reason, and it is the same arrangement. TWO PROGRAMS SHARE
//! IT: the reader writes these files, because the engine is the only thing in
//! this system that can turn a book into text, and the launcher reads them,
//! because Search is the launcher's page. One file has to say what the format
//! is whichever of them is asking, and it names `std::fs`, `std::io`,
//! `std::path` and nothing else, so `libra2-reader/tests/reader-pure.rs` pulls it in beside
//! `zip` and the crate's ordinary `cargo test` walks all of it.
//!
//! # The file is NAMED by its caller and this file computes no digest
//!
//! The name is the book's own digest, which is `store::digest_of` in the
//! reader, the one program that has a book to hash (`libra2-ui/src/readerface.rs` says
//! the same thing about `face.conf`). The launcher goes on computing none: it
//! reads the directory, and every file says inside itself which book it is of.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// The index's own directory, under `libra2-linux` on the card.
///
/// A sibling of `launcher/` rather than a child of it, which is the brief's
/// own placing and is right for what this is: the launcher writes none of
/// these files and the reader writes all of them.
pub const DIR: &str = "index";

/// The magic line, which is the whole of the format check.
pub const MAGIC: &str = "libra2-words 1";

/// ROUND 66: the extension on the mark a book that WOULD NOT index leaves.
///
/// An index file is named by the book's digest and carries no extension at
/// all, so an extension here is enough to tell the two apart in one `readdir`
/// and never a header read. `<digest>.failed` is the tombstone and
/// `<digest>.failed.new` is one being written.
pub const FAILED_EXT: &str = "failed";

/// The magic line of a tombstone, which is the whole of ITS format check.
pub const FAILED_MAGIC: &str = "libra2-words-failed 1";

/// How many bytes of a word an anchor carries.
///
/// Long enough that two anchors rarely share one - the longest word in an
/// English novel is about twenty letters - and short enough that the whole
/// anchor table of a long book is a couple of kilobytes and arrives in one
/// read. A word longer than this is truncated in the ANCHOR only; the word
/// table itself holds it whole, and the search reads a wider region when two
/// anchors do share a prefix, so nothing is ever missed.
pub const ANCHOR_KEY: usize = 24;
/// One anchor: the key, a ten digit offset, and the newline that makes the
/// table readable when somebody dumps it over USB.
pub const ANCHOR_REC: usize = ANCHOR_KEY + 10 + 1;
/// How many words an anchor stands for.
///
/// 256 puts a 15,000 word novel at 59 anchors, which is 2 kilobytes, and puts
/// the region a search then reads at about 4 kilobytes. Both fit in one read
/// of the card, which is the number that matters.
pub const ANCHOR_STRIDE: usize = 256;
/// One entry of the chunk offset table: ten digits and a newline, so chunk `n`
/// is at a computed seek rather than after a scan.
pub const OFFSET_REC: usize = 11;

/// The shortest thing worth looking inside a book for.
///
/// Two letters match most books ever written, so a query of one or two is a
/// query whose answer is "all of them", which is not an answer. Said here
/// rather than in the search page because it is a fact about the index.
pub const MIN_QUERY: usize = 3;

/// How much of a chunk a result quotes.
///
/// One line of the search page's small print at the width the row gives it.
/// `libra2-reader/src/sheets.rs` asks for its own count for its own row.
pub const SNIPPET: usize = 96;

// ------------------------------------------------------------- the folding

/// One character, folded: lower case, and Latin accents flattened.
///
/// It was `libra2-launcher/src/search.rs`'s and it is here now because the words INSIDE a book
/// have to fold exactly as the names of the files do: a reader looking for
/// "Les Misérables" types "miserables", and the same reader looking for a
/// phrase inside it types it the same way.
///
/// The range is the one the shipped fonts cover and a reader here is likely to
/// type: Latin-1 Supplement and Latin Extended-A. A character outside it is
/// lower-cased and left alone, which is right for everything and perfect for
/// nothing - a Greek or Cyrillic word still matches itself, letter for letter,
/// which is what a reader typing it would expect.
///
/// Returns a str rather than a char because two of them are two letters: ae
/// and oe, which is how a reader types them.
fn fold_char(c: char) -> &'static str {
    match c {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => "a",
        'æ' => "ae",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' => "d",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => "e",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ì' | 'í' | 'î' | 'ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ñ' | 'ń' | 'ņ' | 'ň' => "n",
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => "o",
        'œ' => "oe",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' => "s",
        'ß' => "ss",
        'ţ' | 'ť' | 'ŧ' => "t",
        'ù' | 'ú' | 'û' | 'ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        _ => "",
    }
}

/// A string, ready to be matched: lower case with the accents taken off.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        for lower in c.to_lowercase() {
            let mapped = fold_char(lower);
            if mapped.is_empty() {
                out.push(lower);
            } else {
                out.push_str(mapped);
            }
        }
    }
    out
}

/// The words of a piece of text, folded, in the order they appear.
///
/// A word is a run of letters and digits. An apostrophe ENDS one, so
/// "reader's" is `reader` and `s`: the alternative is an index in which
/// "reader" does not find "reader's", which is the more surprising of the two
/// answers. A hyphen ends one for the same reason.
pub fn words_of(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word = String::new();
    for c in fold(text).chars() {
        if c.is_alphanumeric() {
            word.push(c);
        } else if !word.is_empty() {
            out.push(std::mem::take(&mut word));
        }
    }
    if !word.is_empty() {
        out.push(word);
    }
    out
}

/// The words round a match, taken out of the text it is in.
///
/// The match is put in the MIDDLE of what is quoted where the text allows it,
/// because a result whose match has scrolled off the right of the row tells a
/// reader nothing. An ellipsis says where the quotation was cut.
///
/// Character counts and not byte counts, so a passage with an accented letter
/// in it is cut between characters. The needle is matched FOLDED, because the
/// text is the book's own spelling and the needle is what somebody typed.
pub fn snippet(text: &str, needle: &str, chars: usize) -> String {
    let text: Vec<char> = text.split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    if text.len() <= chars {
        return text.into_iter().collect();
    }
    let folded: Vec<char> = fold(&text.iter().collect::<String>()).chars().collect();
    // The fold can change a string's length - one ß becomes two letters - so
    // the position found in the folded copy is mapped back through a per
    // character fold rather than used as an index into the original.
    let mut at = 0usize;
    if !needle.is_empty() {
        let hay: String = folded.iter().collect();
        if let Some(byte) = hay.find(&fold(needle)) {
            let folded_at = hay[..byte].chars().count();
            let mut seen = 0usize;
            for (i, c) in text.iter().enumerate() {
                if seen >= folded_at {
                    at = i;
                    break;
                }
                seen += fold(&c.to_string()).chars().count();
            }
        }
    }
    let half = chars / 2;
    let start = at.saturating_sub(half.saturating_sub(needle.chars().count() / 2));
    let start = start.min(text.len().saturating_sub(chars));
    let end = (start + chars).min(text.len());
    let mut out = String::new();
    if start > 0 {
        out.push('\u{2026}');
    }
    out.extend(&text[start..end]);
    if end < text.len() {
        out.push('\u{2026}');
    }
    out
}

// -------------------------------------------------------------- the writing

/// One piece of a book: where it starts, and its words.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Chunk {
    /// The xpointer of its first line, which is what a tap goes to.
    pub position: String,
    /// Its text, as the engine gave it.
    pub text: String,
}

/// Our directory on the FAT partition.
///
/// `prefs::MACHINERY`'s own word, spelled again here for `kosync::MACHINERY`'s
/// reason and held to it by `prefs.rs`'s own test: this module is compiled by
/// the READER as well, which does not compile `libra2-ui/src/prefs.rs`, so a shared
/// constant would be a constant one of the two programs could not see.
pub const MACHINERY: &str = "libra2-linux";

/// Where the indexes live, given the card's mount point.
pub fn dir(onboard: &Path) -> PathBuf {
    onboard.join(MACHINERY).join(DIR)
}

/// One line of the header, with a tab between the key and the value.
fn line(key: &str, value: &str) -> String {
    format!("{key}\t{value}\n")
}

/// Ten digits, zero padded, so the header's own length never moves.
fn at(n: usize) -> String {
    format!("{n:010}")
}

/// Write one book's index, whole and renamed into place.
///
/// `name` is the file's name and this module does not invent it: see the head.
/// `size` and `mtime` are the book's own, so a reader of this file can tell
/// whether it still describes the file it names.
///
/// Written whole and renamed, which is the rule every other writer of a file
/// on this card keeps: a power cut during a save costs the index and never
/// leaves half of one behind for a query to read.
pub fn write(
    dir: &Path,
    name: &str,
    book: &Path,
    size: u64,
    mtime: i64,
    chunks: &[Chunk],
) -> Result<PathBuf, String> {
    let book_name = book.to_string_lossy().to_string();
    if book_name.contains('\t') || book_name.contains('\n') {
        return Err(format!(
            "{book_name:?} carries a tab or a newline in its name, which this format cannot \
             hold, so no index was written for it"
        ));
    }

    // The words, in one pass over the chunks: the first chunk each word
    // appears in, and how many times it appears in the book. A BTreeMap
    // because the table has to come out sorted and the sort is the format.
    let mut table: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (n, chunk) in chunks.iter().enumerate() {
        for word in words_of(&chunk.text) {
            let entry = table.entry(word).or_insert((n, 0));
            entry.1 += 1;
        }
    }

    // The words section, and the anchors into it as it is built.
    let mut words = Vec::new();
    let mut anchors = Vec::new();
    for (i, (word, (chunk, count))) in table.iter().enumerate() {
        if i % ANCHOR_STRIDE == 0 {
            anchors.push(anchor_record(word, words.len()));
        }
        words.extend_from_slice(format!("{word}\t{chunk}\t{count}\n").as_bytes());
    }
    let anchors: Vec<u8> = anchors.concat();

    // The chunks, in reading order, and the table of where each one starts.
    let mut body = Vec::new();
    let mut offsets = Vec::new();
    for chunk in chunks {
        offsets.extend_from_slice(at(body.len()).as_bytes());
        offsets.push(b'\n');
        let text = chunk.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let position = chunk.position.replace(['\t', '\n'], " ");
        body.extend_from_slice(format!("{position}\t{text}\n").as_bytes());
    }

    // The header. Composed once with zeros to learn its own length, and once
    // more with the real offsets, which are the same width.
    let head = |anchor_at: usize, word_at: usize, offset_at: usize, chunk_at: usize| -> String {
        let mut h = String::new();
        h.push_str(MAGIC);
        h.push('\n');
        h.push_str(&line("book", &book_name));
        h.push_str(&line("size", &size.to_string()));
        h.push_str(&line("mtime", &mtime.to_string()));
        h.push_str(&line("words", &table.len().to_string()));
        h.push_str(&line("chunks", &chunks.len().to_string()));
        h.push_str(&line("anchors", &(anchors.len() / ANCHOR_REC).to_string()));
        h.push_str(&line("anchor-at", &at(anchor_at)));
        h.push_str(&line("word-at", &at(word_at)));
        h.push_str(&line("offset-at", &at(offset_at)));
        h.push_str(&line("chunk-at", &at(chunk_at)));
        h.push('\n');
        h
    };
    let len = head(0, 0, 0, 0).len();
    let anchor_at = len;
    let word_at = anchor_at + anchors.len();
    let offset_at = word_at + words.len();
    let chunk_at = offset_at + offsets.len();
    let header = head(anchor_at, word_at, offset_at, chunk_at);
    debug_assert_eq!(header.len(), len, "the header changed length between passes");

    std::fs::create_dir_all(dir)
        .map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let path = dir.join(name);
    let temp = dir.join(format!("{name}.new"));
    let mut f = File::create(&temp)
        .map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
    let write_all = |f: &mut File, bytes: &[u8]| -> Result<(), String> {
        f.write_all(bytes).map_err(|e| format!("cannot write {}: {e}", temp.display()))
    };
    write_all(&mut f, header.as_bytes())?;
    write_all(&mut f, &anchors)?;
    write_all(&mut f, &words)?;
    write_all(&mut f, &offsets)?;
    write_all(&mut f, &body)?;
    drop(f);
    std::fs::rename(&temp, &path)
        .map_err(|e| format!("cannot put {} in place: {e}", path.display()))?;
    Ok(path)
}

/// One anchor: the word's first [`ANCHOR_KEY`] bytes, padded with spaces, and
/// where its line starts inside the words section.
///
/// SPACES, and that is the whole trick: no word can contain one, and a space
/// is below every letter and digit in the byte order, so a short word padded
/// out still sorts before a longer word that begins with it. The table stays
/// in the same order as the words themselves, which is what a binary search
/// over it needs.
fn anchor_record(word: &str, offset: usize) -> Vec<u8> {
    let mut key = word.as_bytes().to_vec();
    key.truncate(ANCHOR_KEY);
    key.resize(ANCHOR_KEY, b' ');
    let mut out = key;
    out.extend_from_slice(at(offset).as_bytes());
    out.push(b'\n');
    out
}

/// A needle, cut and padded the way an anchor's key is, so the two compare.
fn anchor_key(word: &str) -> Vec<u8> {
    let mut key = word.as_bytes().to_vec();
    key.truncate(ANCHOR_KEY);
    key.resize(ANCHOR_KEY, b' ');
    key
}

// -------------------------------------------------------------- the reading

/// What the head of an index file says about itself.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Head {
    /// The book it is of.
    pub book: PathBuf,
    /// The book's size and modification time when the index was made.
    pub size: u64,
    pub mtime: i64,
    pub words: usize,
    pub chunks: usize,
    pub anchors: usize,
    pub anchor_at: usize,
    pub word_at: usize,
    pub offset_at: usize,
    pub chunk_at: usize,
}

impl Head {
    /// Does this index still describe the file it names?
    ///
    /// Size and modification time together, which is `libra2-ui/src/files.rs`'s own
    /// answer to "is this the same file" and `libra2-launcher/src/index.rs`'s. A book that has
    /// been rewritten under its index gets a new one.
    pub fn describes(&self, size: u64, mtime: i64) -> bool {
        self.size == size && self.mtime == mtime
    }

    /// Read the header, and nothing else, out of an index file.
    pub fn read(path: &Path) -> Result<Head, String> {
        let mut f = File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Head::parse(&head_bytes(&mut f, path)?, path)
    }

    fn parse(text: &str, path: &Path) -> Result<Head, String> {
        let mut lines = text.lines();
        match lines.next() {
            Some(MAGIC) => {}
            other => {
                return Err(format!(
                    "{} does not begin {MAGIC:?} but {:?}, so it is not an index this build \
                     wrote",
                    path.display(),
                    other.unwrap_or_default()
                ))
            }
        }
        let mut h = Head::default();
        for l in lines {
            if l.is_empty() {
                break;
            }
            let Some((key, value)) = l.split_once('\t') else {
                return Err(format!("{}: {l:?} is not a key and a value", path.display()));
            };
            let number = |what: &str| -> Result<usize, String> {
                value
                    .parse::<usize>()
                    .map_err(|_| format!("{}: {what} is {value:?} and not a number", path.display()))
            };
            match key {
                "book" => h.book = PathBuf::from(value),
                "size" => {
                    h.size = value.parse::<u64>().map_err(|_| {
                        format!("{}: size is {value:?} and not a number", path.display())
                    })?
                }
                "mtime" => {
                    h.mtime = value.parse::<i64>().map_err(|_| {
                        format!("{}: mtime is {value:?} and not a number", path.display())
                    })?
                }
                "words" => h.words = number("words")?,
                "chunks" => h.chunks = number("chunks")?,
                "anchors" => h.anchors = number("anchors")?,
                "anchor-at" => h.anchor_at = number("anchor-at")?,
                "word-at" => h.word_at = number("word-at")?,
                "offset-at" => h.offset_at = number("offset-at")?,
                "chunk-at" => h.chunk_at = number("chunk-at")?,
                // A key a later build wrote is stepped over, which is every
                // other flat file this system reads.
                _ => {}
            }
        }
        if h.book.as_os_str().is_empty() {
            return Err(format!("{} names no book", path.display()));
        }
        if h.anchor_at == 0 || h.word_at < h.anchor_at || h.chunk_at < h.offset_at {
            return Err(format!("{}: the sections are out of order", path.display()));
        }
        Ok(h)
    }
}

/// How much of the front of the file the header is read out of.
///
/// A book's path is at most a couple of hundred bytes on this filesystem and
/// the ten other lines are fixed, so 4 kilobytes is the header several times
/// over. It is a READ SIZE and not a limit: the header ends at its blank line
/// wherever that falls inside it.
const HEAD_BYTES: usize = 4096;

fn head_bytes(f: &mut File, path: &Path) -> Result<String, String> {
    let mut buf = vec![0u8; HEAD_BYTES];
    let n = read_upto(f, 0, &mut buf).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    buf.truncate(n);
    // The header is ASCII but the path in it is the book's own name, so it is
    // read lossily rather than refused: a book whose name is not UTF-8 still
    // has an index, and what is lost is a character in a log line.
    Ok(String::from_utf8_lossy(&buf).to_string())
}

/// Read up to `buf.len()` bytes from `at`, returning how many arrived.
fn read_upto(f: &mut File, at: usize, buf: &mut [u8]) -> std::io::Result<usize> {
    f.seek(SeekFrom::Start(at as u64))?;
    let mut got = 0;
    while got < buf.len() {
        match f.read(&mut buf[got..])? {
            0 => break,
            n => got += n,
        }
    }
    Ok(got)
}

/// What a query found in one book.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Hit {
    /// Where the passage is, which is what a tap goes to.
    pub position: String,
    /// The passage itself, whole. The row quotes [`snippet`] of it.
    pub text: String,
    /// The word the passage was found for, which is the rarest of the words
    /// asked for. It is what the snippet is centred on.
    pub word: String,
    /// How many times that word is in the book.
    pub count: usize,
}

/// One book's index, open.
pub struct Book {
    file: File,
    path: PathBuf,
    head: Head,
    anchors: Vec<u8>,
}

impl Book {
    pub fn open(path: &Path) -> Result<Book, String> {
        let mut file =
            File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let head = Head::parse(&head_bytes(&mut file, path)?, path)?;
        let mut anchors = vec![0u8; head.anchors * ANCHOR_REC];
        let got = read_upto(&mut file, head.anchor_at, &mut anchors)
            .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        if got != anchors.len() {
            return Err(format!(
                "{}: the header says {} anchors and the file holds {got} bytes of them",
                path.display(),
                head.anchors
            ));
        }
        Ok(Book { file, path: path.to_path_buf(), head, anchors })
    }

    pub fn head(&self) -> &Head {
        &self.head
    }

    /// The region of the words section one word can be in.
    ///
    /// The last anchor BELOW the word and the first anchor above it. Below and
    /// above rather than at or below, because an anchor's key is a truncated
    /// word: two anchors can carry the same key, and the word wanted can be on
    /// either side of them. Taking the whole run costs a longer read on the
    /// one book in a thousand that has two anchors alike, and never misses.
    fn region(&self, key: &[u8]) -> (usize, usize) {
        let at = |i: usize| -> &[u8] { &self.anchors[i * ANCHOR_REC..i * ANCHOR_REC + ANCHOR_KEY] };
        let offset = |i: usize| -> usize {
            let s = &self.anchors[i * ANCHOR_REC + ANCHOR_KEY..i * ANCHOR_REC + ANCHOR_KEY + 10];
            String::from_utf8_lossy(s).parse::<usize>().unwrap_or(0)
        };
        let n = self.head.anchors;
        let mut lo = 0;
        let mut hi = n;
        while lo < hi {
            let mid = (lo + hi) / 2;
            if at(mid) < key {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        // `lo` is the first anchor whose key is not below the word, so the
        // region starts at the one before it.
        let start = if lo == 0 { 0 } else { offset(lo - 1) };
        let mut above = lo;
        while above < n && at(above) <= key {
            above += 1;
        }
        let end = if above >= n {
            self.head.offset_at.saturating_sub(self.head.word_at)
        } else {
            offset(above)
        };
        (start, end.max(start))
    }

    /// Where one word first appears and how often, or `None` when the book
    /// does not hold it.
    pub fn find(&mut self, word: &str) -> Result<Option<(usize, usize)>, String> {
        if word.is_empty() || self.head.words == 0 {
            return Ok(None);
        }
        let (start, end) = self.region(&anchor_key(word));
        let mut buf = vec![0u8; end - start];
        let got = read_upto(&mut self.file, self.head.word_at + start, &mut buf)
            .map_err(|e| format!("cannot read {}: {e}", self.path.display()))?;
        buf.truncate(got);
        for l in String::from_utf8_lossy(&buf).lines() {
            let mut f = l.split('\t');
            let (Some(w), Some(chunk), Some(count)) = (f.next(), f.next(), f.next()) else {
                continue;
            };
            if w == word {
                let chunk = chunk.parse::<usize>().map_err(|_| {
                    format!("{}: {chunk:?} is not a chunk number", self.path.display())
                })?;
                let count = count.parse::<usize>().map_err(|_| {
                    format!("{}: {count:?} is not a count", self.path.display())
                })?;
                return Ok(Some((chunk, count)));
            }
            // The table is sorted, so a line past the word ends the search.
            if w > word {
                break;
            }
        }
        Ok(None)
    }

    /// One chunk, by its number: two seeks, and neither reads the file.
    pub fn chunk(&mut self, n: usize) -> Result<Chunk, String> {
        if n >= self.head.chunks {
            return Err(format!(
                "{}: chunk {n} of {}",
                self.path.display(),
                self.head.chunks
            ));
        }
        let mut digits = [0u8; OFFSET_REC];
        let got = read_upto(&mut self.file, self.head.offset_at + n * OFFSET_REC, &mut digits)
            .map_err(|e| format!("cannot read {}: {e}", self.path.display()))?;
        if got != OFFSET_REC {
            return Err(format!("{}: the offset table is short", self.path.display()));
        }
        let offset = String::from_utf8_lossy(&digits[..10])
            .parse::<usize>()
            .map_err(|_| format!("{}: chunk {n} has no offset", self.path.display()))?;
        // A chunk is a page of a book, which is a couple of kilobytes at the
        // most. Read that much and take the line.
        let mut buf = vec![0u8; CHUNK_BYTES];
        let got = read_upto(&mut self.file, self.head.chunk_at + offset, &mut buf)
            .map_err(|e| format!("cannot read {}: {e}", self.path.display()))?;
        buf.truncate(got);
        let text = String::from_utf8_lossy(&buf).to_string();
        let l = text.lines().next().unwrap_or_default();
        let (position, body) = l.split_once('\t').unwrap_or((l, ""));
        Ok(Chunk { position: position.to_string(), text: body.to_string() })
    }
}

/// How much of a chunk is read to quote it.
///
/// A page of a book at this reader's own type is about two thousand
/// characters, so four kilobytes is a page and then some. A chunk longer than
/// this is quoted from its front, which is what a snippet is anyway.
const CHUNK_BYTES: usize = 4096;

/// Look one query up in one book's index.
///
/// EVERY WORD MUST BE THERE. A reader who typed two words meant both of them,
/// and a book holding one of them is not what they asked for.
///
/// The passage comes back for the RAREST of the words: with one word that is
/// the word, and with several it is the one that made the book a match rather
/// than the one that made it a book. "the tariff of 1890" quotes the tariff.
pub fn look_up(path: &Path, asked: &[String]) -> Result<Option<Hit>, String> {
    if asked.is_empty() {
        return Ok(None);
    }
    let mut book = Book::open(path)?;
    let mut best: Option<(usize, usize, String)> = None;
    for word in asked {
        match book.find(word)? {
            None => return Ok(None),
            Some((chunk, count)) => {
                if best.as_ref().is_none_or(|(_, seen, _)| count < *seen) {
                    best = Some((chunk, count, word.clone()));
                }
            }
        }
    }
    let Some((chunk, count, word)) = best else { return Ok(None) };
    let piece = book.chunk(chunk)?;
    Ok(Some(Hit { position: piece.position, text: piece.text, word, count }))
}

// --------------------------------------------------------------- the shelf

/// One index file, as the directory shows it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    /// The index file itself.
    pub file: PathBuf,
    /// The book it is of, out of its own header.
    pub book: PathBuf,
    /// The book's size and modification time when it was made.
    pub size: u64,
    pub mtime: i64,
    /// How big the index is, which is what the budget is spent in.
    pub bytes: u64,
    /// When the index was written, which is what eviction sorts on.
    pub made: i64,
    pub words: usize,
}

/// The whole directory, as the launcher holds it.
///
/// It is read ONCE per card and kept, because reading it is one `readdir` and
/// one small read per book and there is no reason to pay that twice.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Shelf {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    /// What could not be read, said once rather than once a query.
    pub faults: Vec<String>,
}

/// How much of the card the index may take.
///
/// DERIVED FROM A MEASUREMENT and not a round number somebody liked.
/// `docs/reader/round-55-contents-search.md` carries the figure and
/// `tests/89c-reader.sh` takes it again on every run: the fixture book is
/// 16,816 bytes of EPUB and indexes to 37,108, which is a little over twice
/// its own size, because an EPUB is compressed and the index holds the book's
/// text once uncompressed - in reading order, so that a result can quote the
/// passage it found - plus a table of its distinct words.
///
/// So AN INDEX IS ABOUT TWICE THE LIBRARY IT IS OF. The brief asks the query to
/// answer over a hundred books, an EPUB novel is half a megabyte to one, and a
/// hundred of those index to something like 150 MB. 192 is that with room for
/// the long ones, and it is small beside a card that is holding the hundred
/// books in the first place.
///
/// It is not a cap on the library: a card with more books than this holds
/// indexes for as many as fit, in the order the card is walked, and says so.
pub const BUDGET: u64 = 192 * 1024 * 1024;

impl Shelf {
    /// Read the directory: every file's header, and nothing else of it.
    pub fn read(dir: &Path) -> Shelf {
        let mut shelf = Shelf { dir: dir.to_path_buf(), ..Shelf::default() };
        let listing = match std::fs::read_dir(dir) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return shelf,
            Err(e) => {
                shelf.faults.push(format!("cannot read {}: {e}", dir.display()));
                return shelf;
            }
        };
        let mut names: Vec<PathBuf> = Vec::new();
        for e in listing.flatten() {
            let path = e.path();
            if !an_index(&path) {
                continue;
            }
            if path.is_file() {
                names.push(path);
            }
        }
        names.sort();
        for path in names {
            match Shelf::entry(&path) {
                Ok(entry) => shelf.entries.push(entry),
                Err(why) => shelf.faults.push(why),
            }
        }
        shelf
    }

    fn entry(path: &Path) -> Result<Entry, String> {
        let head = Head::read(path)?;
        let meta = std::fs::metadata(path)
            .map_err(|e| format!("cannot measure {}: {e}", path.display()))?;
        Ok(Entry {
            file: path.to_path_buf(),
            book: head.book,
            size: head.size,
            mtime: head.mtime,
            bytes: meta.len(),
            made: modified(&meta),
            words: head.words,
        })
    }

    /// Take whatever a finished run left into the shelf.
    ///
    /// The launcher does not know what the reader called the file - it
    /// computes no digest - so what it does is look at the directory for names
    /// and sizes it has not seen.
    ///
    /// A HEADER IS ONLY READ WHEN IT HAS TO BE. One `readdir` and one `stat` a
    /// file is cheap; opening and reading a hundred headers after every one of
    /// a hundred books is five thousand reads over a scan, on a class 4 card,
    /// for an answer that changed in one place. So an entry whose file is
    /// still the same length and still has the same time is kept as it stands,
    /// and only a new file or a REWRITTEN one - which is what indexing a book
    /// that changed leaves - is read again.
    ///
    /// Returns how many entries the shelf gained.
    pub fn take_new(&mut self) -> usize {
        let before = self.entries.len();
        let listing = match std::fs::read_dir(&self.dir) {
            Ok(l) => l,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                self.entries.clear();
                return 0;
            }
            Err(e) => {
                self.faults.push(format!("cannot read {}: {e}", self.dir.display()));
                return 0;
            }
        };
        let mut seen: Vec<(PathBuf, u64, i64)> = Vec::new();
        for e in listing.flatten() {
            let path = e.path();
            if !an_index(&path) {
                continue;
            }
            match std::fs::metadata(&path) {
                Ok(m) if m.is_file() => seen.push((path, m.len(), modified(&m))),
                Ok(_) => {}
                Err(e) => self.faults.push(format!("cannot measure {}: {e}", path.display())),
            }
        }
        seen.sort();
        let mut left = Vec::with_capacity(seen.len());
        for (path, bytes, made) in seen {
            let held = self
                .entries
                .iter()
                .find(|e| e.file == path && e.bytes == bytes && e.made == made)
                .cloned();
            match held {
                Some(entry) => left.push(entry),
                None => match Shelf::entry(&path) {
                    Ok(entry) => left.push(entry),
                    Err(why) => self.faults.push(why),
                },
            }
        }
        self.entries = left;
        self.entries.len().saturating_sub(before)
    }

    /// The index of this book, if there is one.
    pub fn of(&self, book: &Path) -> Option<&Entry> {
        self.entries.iter().find(|e| e.book == book)
    }

    /// Is this book indexed, and does the index still describe the file?
    pub fn current(&self, book: &Path, size: u64, mtime: i64) -> bool {
        self.of(book).is_some_and(|e| e.size == size && e.mtime == mtime)
    }

    /// How much of the budget is spent.
    pub fn bytes(&self) -> u64 {
        self.entries.iter().map(|e| e.bytes).sum()
    }

    /// Is there room for another book's index?
    pub fn has_room(&self) -> bool {
        self.bytes() < BUDGET
    }

    /// Drop indexes, oldest first, until the shelf is inside the budget.
    ///
    /// OLDEST BY WHEN THE INDEX WAS MADE and not by when the book was: the
    /// budget is about this directory, and the file that has sat here longest
    /// unused is the one worth losing. A book whose index goes is a book that
    /// is indexed again when there is room, which is why nothing here records
    /// that it was evicted.
    pub fn evict_to(&mut self, budget: u64) -> Vec<PathBuf> {
        let mut gone = Vec::new();
        if self.bytes() <= budget {
            return gone;
        }
        let mut order: Vec<usize> = (0..self.entries.len()).collect();
        order.sort_by_key(|i| (self.entries[*i].made, self.entries[*i].file.clone()));
        let mut spent = self.bytes();
        let mut dropped = vec![false; self.entries.len()];
        for i in order {
            if spent <= budget {
                break;
            }
            let entry = &self.entries[i];
            match std::fs::remove_file(&entry.file) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    self.faults.push(format!("cannot remove {}: {e}", entry.file.display()));
                    continue;
                }
            }
            spent -= entry.bytes;
            dropped[i] = true;
            gone.push(entry.file.clone());
        }
        let mut left = Vec::with_capacity(self.entries.len() - gone.len());
        for (i, entry) in self.entries.drain(..).enumerate() {
            if !dropped[i] {
                left.push(entry);
            }
        }
        self.entries = left;
        gone
    }

    /// Drop the indexes of books that are no longer on the card.
    ///
    /// `on_card` is every book the walk found. An index of something that has
    /// gone is spending the budget on nothing.
    pub fn retain(&mut self, on_card: &[PathBuf]) -> Vec<PathBuf> {
        let mut gone = Vec::new();
        let mut dropped = Vec::new();
        for entry in &self.entries {
            if !on_card.iter().any(|b| *b == entry.book) {
                match std::fs::remove_file(&entry.file) {
                    Ok(()) | Err(_) => {}
                }
                gone.push(entry.file.clone());
                dropped.push(entry.book.clone());
            }
        }
        self.entries.retain(|e| !dropped.contains(&e.book));
        gone
    }
}

// ---------------------------------------------------- the tombstones (66)

/// Is this one of the index files, rather than something beside them?
///
/// A half written index is a `.new` and is nobody's business but the writer's;
/// a `<digest>.failed` is round 66's tombstone and is not an index either. An
/// index file itself has no extension at all, so this is one string comparison
/// and never a file read.
fn an_index(path: &Path) -> bool {
    match path.extension().and_then(|x| x.to_str()) {
        None => true,
        Some("new") | Some(FAILED_EXT) => false,
        // Anything else in this directory is not ours and is left alone by
        // name rather than by opening it.
        Some(_) => false,
    }
}

/// ROUND 66: a book the engine would not index, and WHY it would not.
///
/// # The fault this exists for
///
/// One book on the bench device failed to index and was tried again on every
/// idle pass for ever: six runs of the engine over a 2.8 MB novel in one log,
/// each of them a child process at nice 19 that could never succeed. The
/// scanner's memory of a failure was a `Vec<PathBuf>` in RAM, so every start
/// began the loop again.
///
/// The memory is now a file, beside the indexes, named by the same digest the
/// index would have had. It carries the book it is of, the size and time of
/// the file it was made from, and the engine's own last word, so that a person
/// reading the card over USB can see what happened without a log at all:
///
/// ```text
///     libra2-words-failed 1
///     book <TAB> /mnt/onboard/Books/Anna Karenina - Leo Tolstoy.epub
///     size <TAB> 2815719
///     mtime <TAB> 1757112900
///     why  <TAB> libra2-reader: the engine would not say where page 2 starts
///     <a blank line>
///     everything the run wrote to its standard error, whole
/// ```
///
/// **The book's own size and time are what lift it.** A book that is replaced
/// or rewritten is a different file and gets one more try; a book that has not
/// changed is not asked again, because the answer would be the same answer.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Failed {
    pub book: PathBuf,
    pub size: u64,
    pub mtime: i64,
    /// The engine's own last word, in one line.
    pub why: String,
}

impl Failed {
    /// The tombstone for `name`, which is the name the index would have had.
    pub fn file_in(dir: &Path, name: &str) -> PathBuf {
        dir.join(format!("{name}.{FAILED_EXT}"))
    }

    /// The tombstone being written: the file a run's own standard error goes
    /// into while it runs, renamed into place only if the run failed.
    ///
    /// It is a `.new`, so [`Shelf::read`] and [`take_new`](Shelf::take_new)
    /// pass over it under the rule they already had for a half written index.
    pub fn part_in(dir: &Path, name: &str) -> PathBuf {
        dir.join(format!("{name}.{FAILED_EXT}.new"))
    }

    /// Does this mark still describe the file on the card?
    ///
    /// `index::Record::describes`'s own rule and for its own reason: size and
    /// modification time together are this tree's answer to "is this the same
    /// file", and a book that has changed under a tombstone deserves the try
    /// the change earned it.
    pub fn describes(&self, size: u64, mtime: i64) -> bool {
        self.size == size && self.mtime == mtime
    }

    /// The header, ready to have the run's own output written after it.
    pub fn render(&self) -> String {
        format!(
            "{FAILED_MAGIC}\n{}{}{}{}\n",
            line("book", &one_line(&self.book.to_string_lossy())),
            line("size", &self.size.to_string()),
            line("mtime", &self.mtime.to_string()),
            line("why", &one_line(&self.why)),
        )
    }

    /// Read one back. Anything that is not a tombstone this build wrote is an
    /// error and not an empty answer: a file in this directory that cannot be
    /// accounted for is worth saying out loud once.
    pub fn parse(text: &str, path: &Path) -> Result<Failed, String> {
        let mut lines = text.lines();
        match lines.next() {
            Some(FAILED_MAGIC) => {}
            other => {
                return Err(format!(
                    "{} does not begin {FAILED_MAGIC:?} but {:?}, so it is not a mark this \
                     build wrote",
                    path.display(),
                    other.unwrap_or_default()
                ))
            }
        }
        let mut out = Failed::default();
        for l in lines {
            if l.is_empty() {
                break;
            }
            let Some((key, value)) = l.split_once('\t') else {
                return Err(format!("{}: {l:?} is not a key and a value", path.display()));
            };
            match key {
                "book" => out.book = PathBuf::from(value),
                "size" => {
                    out.size = value.parse::<u64>().map_err(|_| {
                        format!("{}: size is {value:?} and not a number", path.display())
                    })?
                }
                "mtime" => {
                    out.mtime = value.parse::<i64>().map_err(|_| {
                        format!("{}: mtime is {value:?} and not a number", path.display())
                    })?
                }
                "why" => out.why = value.to_string(),
                // A key a later build writes is not a reason to throw the mark
                // away, exactly as it is not in an index header.
                _ => {}
            }
        }
        if out.book.as_os_str().is_empty() {
            return Err(format!("{}: says no book, so it marks nothing", path.display()));
        }
        Ok(out)
    }

    /// Read the tombstone at this path.
    pub fn read(path: &Path) -> Result<Failed, String> {
        let mut f = File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Failed::parse(&head_bytes(&mut f, path)?, path)
    }
}

/// Every tombstone in the directory, and what could not be read.
///
/// One `readdir` at start, beside [`Shelf::read`]'s own, and the header of
/// each mark: there are none on a card where everything indexes, and one or
/// two on a card where something does not.
pub fn failures(dir: &Path) -> (Vec<Failed>, Vec<String>) {
    let mut marks = Vec::new();
    let mut faults = Vec::new();
    let listing = match std::fs::read_dir(dir) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (marks, faults),
        Err(e) => {
            faults.push(format!("cannot read {}: {e}", dir.display()));
            return (marks, faults);
        }
    };
    let mut names: Vec<PathBuf> = Vec::new();
    for e in listing.flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) == Some(FAILED_EXT) && path.is_file() {
            names.push(path);
        }
    }
    names.sort();
    for path in names {
        match Failed::read(&path) {
            Ok(mark) => marks.push(mark),
            Err(why) => faults.push(why),
        }
    }
    (marks, faults)
}

/// A tab or a newline inside a value would be a header this could not read
/// back, so both become a space. The engine writes neither; a path could.
fn one_line(s: &str) -> String {
    s.chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

/// A file's modification time in whole seconds, or zero when the filesystem
/// will not say.
fn modified(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(what: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join(format!("libra2-words-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A book of `n` chunks whose words are known: every chunk carries its own
    /// number spelled out, plus one word that is in exactly one chunk.
    fn book(n: usize) -> Vec<Chunk> {
        (0..n)
            .map(|i| Chunk {
                position: format!("/body/DocFragment[{}]/body/p[1]", i + 1),
                text: format!(
                    "page {i} of the fixture, and the word here is marker{i:04}. \
                     Every page carries the common word tariff as well."
                ),
            })
            .collect()
    }

    #[test]
    fn a_string_folds_to_what_a_reader_would_type() {
        assert_eq!(fold("Les Misérables"), "les miserables");
        assert_eq!(fold("CAFÉ"), "cafe");
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("Encyclopædia"), "encyclopaedia");
        // Outside the table a character is lower-cased and left alone.
        assert_eq!(fold("Война"), "война");
    }

    #[test]
    fn text_becomes_the_words_a_query_can_find() {
        assert_eq!(words_of("The tariff, and the Bill."), vec!["the", "tariff", "and", "the", "bill"]);
        // An apostrophe and a hyphen end a word, so `reader` finds `reader's`.
        assert_eq!(words_of("a reader's half-life"), vec!["a", "reader", "s", "half", "life"]);
        // Digits are words: a reader looking for 1890 should find it.
        assert_eq!(words_of("in 1890"), vec!["in", "1890"]);
        assert!(words_of("   \n\t ").is_empty());
        // And the accents come off on the way in, so the index holds what a
        // reader will type.
        assert_eq!(words_of("Café Society"), vec!["cafe", "society"]);
    }

    /// The whole round trip: write an index, ask it for a word, get the
    /// passage back.
    #[test]
    fn a_book_is_written_and_one_word_finds_its_passage() {
        let dir = work("round-trip");
        let chunks = book(700);
        let path = write(&dir, "abc123", Path::new("/mnt/onboard/fixture.epub"), 4096, 1_788_000_000, &chunks)
            .unwrap();
        assert_eq!(path, dir.join("abc123"));

        let head = Head::read(&path).unwrap();
        assert_eq!(head.book, Path::new("/mnt/onboard/fixture.epub"));
        assert_eq!(head.chunks, 700);
        assert!(head.describes(4096, 1_788_000_000));
        assert!(!head.describes(4097, 1_788_000_000), "a book that changed size");
        assert!(!head.describes(4096, 1_788_000_001), "a book that was rewritten");
        // 700 distinct markers plus the handful of common words.
        assert!(head.words > 700, "{} words", head.words);
        assert_eq!(head.anchors, head.words.div_ceil(ANCHOR_STRIDE));

        // A word that is in exactly one chunk comes back with that chunk's own
        // position and text, whichever end of the table it is at.
        for i in [0usize, 1, 255, 256, 257, 500, 699] {
            let hit = look_up(&path, &[format!("marker{i:04}")]).unwrap().unwrap();
            assert_eq!(hit.count, 1, "marker{i:04}");
            assert_eq!(hit.position, format!("/body/DocFragment[{}]/body/p[1]", i + 1));
            assert!(hit.text.contains(&format!("marker{i:04}")), "{}", hit.text);
        }
        // A word that is in every chunk comes back with the FIRST one.
        let common = look_up(&path, &["tariff".to_string()]).unwrap().unwrap();
        assert_eq!(common.count, 700);
        assert_eq!(common.position, "/body/DocFragment[1]/body/p[1]");
        // A word the book does not hold is nothing at all rather than a
        // failure, which is what a search page acts on.
        assert_eq!(look_up(&path, &["aardvark".to_string()]).unwrap(), None);
        assert_eq!(look_up(&path, &[]).unwrap(), None);
        // Before the first word and after the last one, which are the two ends
        // the anchor search has to get right.
        assert_eq!(look_up(&path, &["aaaa".to_string()]).unwrap(), None);
        assert_eq!(look_up(&path, &["zzzz".to_string()]).unwrap(), None);

        // EVERY WORD MUST BE THERE, and the passage is the rarest one's.
        let both = look_up(&path, &["tariff".to_string(), "marker0500".to_string()])
            .unwrap()
            .unwrap();
        assert_eq!(both.word, "marker0500", "the rarest word is the one worth quoting");
        assert_eq!(both.position, "/body/DocFragment[501]/body/p[1]");
        assert_eq!(
            look_up(&path, &["tariff".to_string(), "aardvark".to_string()]).unwrap(),
            None,
            "one word missing is a book that does not match"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The anchor table is a truncation, and a word longer than one is the
    /// case that would break a search that trusted it.
    #[test]
    fn words_longer_than_an_anchor_are_still_found() {
        let dir = work("long");
        // Enough words sharing their first ANCHOR_KEY bytes that several
        // anchors carry the same key, which is the case `region` widens for.
        let mut text = String::new();
        for i in 0..600 {
            text.push_str(&format!("internationalisationness{i:04} "));
        }
        let chunks = vec![Chunk { position: "/body/p[1]".to_string(), text }];
        let path = write(&dir, "long", Path::new("/b.epub"), 1, 1, &chunks).unwrap();
        assert!(Head::read(&path).unwrap().anchors > 1);
        for i in [0usize, 300, 599] {
            let want = format!("internationalisationness{i:04}");
            let hit = look_up(&path, &[want.clone()]).unwrap();
            assert!(hit.is_some(), "{want} was not found");
        }
        // And a word that shares the whole anchor key with them and is not
        // there is still a miss.
        assert_eq!(look_up(&path, &["internationalisationness9999".to_string()]).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }


    /// THE BRIEF'S OWN BUDGET: a hundred books answered in under 200 ms.
    ///
    /// A HUNDRED FILES AND A HUNDRED OPENS is what a query costs, and that is
    /// the number this measures: each book is opened, its header and its
    /// anchor table read, one region of its word table read, and one chunk
    /// seeked to. The books here are short because the SIZE of a book is not
    /// what a query pays for - it never reads the file - and a fixture of a
    /// hundred novels would be sixty megabytes of temporary directory on
    /// somebody's build host.
    ///
    /// It is a build host's figure and says so. The device has one Cortex-A9
    /// and a class 4 card, so what this holds is the shape of the cost - two
    /// small reads a book and no scan - rather than the seconds.
    #[test]
    fn a_hundred_books_answer_inside_the_budget() {
        let dir = work("hundred");
        let books = 100usize;
        for n in 0..books {
            // Every book holds the common word and exactly one of them holds
            // the rare one, so the query below is the ordinary case: ninety
            // nine misses and one hit.
            let mut chunks = book(40);
            if n == books - 1 {
                chunks.push(Chunk {
                    position: "/body/DocFragment[41]/body/p[1]".to_string(),
                    text: "The needle is in the last book on the card.".to_string(),
                });
            }
            write(&dir, &format!("{n:04}"), &PathBuf::from(format!("/card/{n}.epub")), 1, 1, &chunks)
                .unwrap();
        }
        let shelf = Shelf::read(&dir);
        assert_eq!(shelf.entries.len(), books);

        let started = std::time::Instant::now();
        let mut found = 0;
        for entry in &shelf.entries {
            if look_up(&entry.file, &["needle".to_string()]).unwrap().is_some() {
                found += 1;
            }
        }
        let took = started.elapsed();
        assert_eq!(found, 1, "the needle is in exactly one book");
        println!(
            "  a hundred books answered in {} ms, {} bytes of index between them",
            took.as_millis(),
            shelf.bytes()
        );
        assert!(
            took.as_millis() < 200,
            "a hundred books took {} ms, and the budget is 200",
            took.as_millis()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_that_is_not_one_of_ours_says_so_rather_than_being_read() {
        let dir = work("bad");
        std::fs::write(dir.join("nonsense"), b"this is not an index\n").unwrap();
        let why = Head::read(&dir.join("nonsense")).unwrap_err();
        assert!(why.contains("libra2-words 1"), "{why}");
        // And the shelf keeps going: one fault said, no entry.
        let shelf = Shelf::read(&dir);
        assert!(shelf.entries.is_empty());
        assert_eq!(shelf.faults.len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_shelf_knows_which_books_are_indexed_and_what_it_is_spending() {
        let dir = work("shelf");
        write(&dir, "aaa", Path::new("/card/one.epub"), 10, 100, &book(3)).unwrap();
        write(&dir, "bbb", Path::new("/card/two.epub"), 20, 200, &book(3)).unwrap();
        // A half written file is nobody's business but the writer's.
        std::fs::write(dir.join("ccc.new"), b"half\n").unwrap();

        let shelf = Shelf::read(&dir);
        assert_eq!(shelf.entries.len(), 2, "{:?}", shelf.faults);
        assert!(shelf.faults.is_empty());
        assert!(shelf.current(Path::new("/card/one.epub"), 10, 100));
        assert!(!shelf.current(Path::new("/card/one.epub"), 11, 100), "the book changed");
        assert!(!shelf.current(Path::new("/card/three.epub"), 1, 1), "never indexed");
        assert!(shelf.bytes() > 0);
        assert!(shelf.has_room(), "two little books do not fill 64 MB");
        let _ = std::fs::remove_dir_all(&dir);
    }


    /// ROUND 55: what a finished run leaves, taken into the shelf without
    /// reading the whole directory again.
    #[test]
    fn a_finished_run_is_taken_in_and_a_rewritten_index_is_read_again() {
        let dir = work("take-new");
        write(&dir, "aaa", Path::new("/card/one.epub"), 10, 100, &book(3)).unwrap();
        let mut shelf = Shelf::read(&dir);
        assert_eq!(shelf.entries.len(), 1);
        let first = shelf.entries[0].clone();

        // A second book's run finishes. The launcher does not know what the
        // reader called it, so it looks for the name it has not seen.
        write(&dir, "bbb", Path::new("/card/two.epub"), 20, 200, &book(3)).unwrap();
        assert_eq!(shelf.take_new(), 1);
        assert_eq!(shelf.entries.len(), 2);
        assert!(shelf.current(Path::new("/card/two.epub"), 20, 200));
        // The one that did not move is the entry it already had.
        assert_eq!(shelf.entries[0], first);

        // AND A BOOK THAT CHANGED UNDER ITS INDEX is rewritten into the same
        // name, so what tells the shelf is the file's own length: the entry is
        // read again and now describes the new book.
        write(&dir, "aaa", Path::new("/card/one.epub"), 11, 101, &book(40)).unwrap();
        shelf.take_new();
        assert_eq!(shelf.entries.len(), 2, "no entry was gained or lost");
        assert!(shelf.current(Path::new("/card/one.epub"), 11, 101));
        assert!(!shelf.current(Path::new("/card/one.epub"), 10, 100), "the old one is gone");
        assert!(shelf.entries.iter().any(|e| e.bytes > first.bytes));

        // A file that went away between two runs is dropped rather than kept
        // as an entry pointing at nothing.
        std::fs::remove_file(dir.join("bbb")).unwrap();
        shelf.take_new();
        assert_eq!(shelf.entries.len(), 1);
        assert!(shelf.faults.is_empty(), "{:?}", shelf.faults);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_oldest_index_is_the_one_that_goes_when_the_budget_is_full() {
        let dir = work("evict");
        write(&dir, "aaa", Path::new("/card/one.epub"), 10, 100, &book(40)).unwrap();
        write(&dir, "bbb", Path::new("/card/two.epub"), 20, 200, &book(40)).unwrap();
        let mut shelf = Shelf::read(&dir);
        assert_eq!(shelf.entries.len(), 2);
        // The two were written in this order, so with room for one the first
        // is the one that goes. Their own modification times can land in the
        // same second on a coarse clock, so the file name breaks the tie the
        // same way the sort does.
        let older = shelf.entries.iter().map(|e| e.bytes).min().unwrap();
        let gone = shelf.evict_to(shelf.bytes() - older);
        assert_eq!(gone.len(), 1, "one index made the room");
        assert_eq!(shelf.entries.len(), 1);
        assert!(!gone[0].exists(), "the file is off the card");
        assert_eq!(Shelf::read(&dir).entries.len(), 1, "and the directory agrees");
        // Nothing to do is nothing done.
        assert!(shelf.evict_to(BUDGET).is_empty());

        // A book that has left the card takes its index with it.
        let left = shelf.retain(&[]);
        assert_eq!(left.len(), 1);
        assert!(shelf.entries.is_empty());
        assert!(Shelf::read(&dir).entries.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_result_quotes_the_words_round_the_match() {
        let short = "Mr. Bennet replied that he had not.";
        assert_eq!(snippet(short, "Bennet", 96), short, "a short passage is quoted whole");

        let long = format!("{} allure {}", "a ".repeat(200), "b ".repeat(200));
        let cut = snippet(&long, "allure", 96);
        assert!(cut.chars().count() <= 96 + 2, "{}", cut.chars().count());
        assert!(cut.contains("allure"), "{cut}");
        assert!(cut.starts_with('\u{2026}') && cut.ends_with('\u{2026}'));

        // A match at the very start is not pushed off the front, runs of
        // whitespace become one space, and a needle that is not there still
        // gives the head of the passage.
        let start = format!("allure {}", "c ".repeat(300));
        assert!(snippet(&start, "allure", 96).starts_with("allure"));
        assert_eq!(snippet("one\n  two\tthree", "two", 96), "one two three");
        let miss = snippet(&"d ".repeat(300), "nothing", 96);
        assert!(miss.ends_with('\u{2026}') && !miss.starts_with('\u{2026}'));
        // The needle is matched FOLDED against the book's own spelling, which
        // is the whole point of an index a reader types into.
        let accented = format!("{} Misérables {}", "e ".repeat(200), "f ".repeat(200));
        assert!(snippet(&accented, "miserables", 96).contains("Misérables"));
    }

    #[test]
    fn the_directory_is_beside_the_launchers_and_not_inside_it() {
        assert_eq!(dir(Path::new("/mnt/onboard")), Path::new("/mnt/onboard/libra2-linux/index"));
    }

    /// ROUND 66: the tombstone's own format, and the one thing it is for.
    #[test]
    fn a_mark_says_which_book_it_is_of_and_why_that_book_would_not_index() {
        let dir = work("failed");
        let name = "a".repeat(64);
        let mark = Failed {
            book: PathBuf::from("/mnt/onboard/Books/Anna Karenina - Leo Tolstoy.epub"),
            size: 2_815_719,
            mtime: 1_757_112_900,
            why: "libra2-reader: the engine would not say where page 2 starts \
                  (cre_get_position: the engine has no position for this page \
                  (CRE_ERR_NOTFOUND, -6))."
                .into(),
        };
        // It is written with the run's own output under the header, exactly as
        // the scanner writes it, and it reads back whole.
        let file = Failed::file_in(&dir, &name);
        assert_eq!(file, dir.join(format!("{name}.failed")));
        assert_eq!(Failed::part_in(&dir, &name), dir.join(format!("{name}.failed.new")));
        std::fs::write(&file, format!("{}\neverything the run said\n", mark.render())).unwrap();
        assert_eq!(Failed::read(&file).unwrap(), mark);

        // THE FILE IS NOT AN INDEX and nothing counts it as one, so a card
        // with a mark on it reads as a card with no faults.
        let shelf = Shelf::read(&dir);
        assert!(shelf.entries.is_empty());
        assert!(shelf.faults.is_empty(), "{:?}", shelf.faults);
        assert!(!an_index(&file));
        assert!(!an_index(&Failed::part_in(&dir, &name)));
        assert!(an_index(&dir.join(&name)), "an index has no extension at all");

        // And the marks come back off the directory in one pass.
        let (marks, faults) = failures(&dir);
        assert_eq!(marks, vec![mark.clone()]);
        assert!(faults.is_empty(), "{faults:?}");

        // The book's own size and time are what lift it.
        assert!(mark.describes(2_815_719, 1_757_112_900));
        assert!(!mark.describes(2_815_719, 1_757_200_000));
        assert!(!mark.describes(9_000_000, 1_757_112_900));

        // A FILE THAT IS NOT ONE OF OURS IS SAID OUT LOUD rather than passed
        // over: something is in this directory that should not be.
        let odd = Failed::file_in(&dir, &"b".repeat(64));
        std::fs::write(&odd, "libra2-words 1\nbook\t/a.epub\n").unwrap();
        let (marks, faults) = failures(&dir);
        assert_eq!(marks.len(), 1);
        assert_eq!(faults.len(), 1);
        assert!(faults[0].contains("is not a mark this build wrote"), "{}", faults[0]);
        // And so is one that names no book at all.
        std::fs::write(&odd, format!("{FAILED_MAGIC}\nsize\t12\n")).unwrap();
        assert!(failures(&dir).1[0].contains("marks nothing"));

        // A tab in a path cannot make a header that will not read back.
        let awkward = Failed {
            book: PathBuf::from("/mnt/onboard/od\td.epub"),
            size: 1,
            mtime: 2,
            why: "libra2-reader: no".into(),
        };
        let rough = dir.join("c.failed");
        std::fs::write(&rough, awkward.render()).unwrap();
        assert_eq!(Failed::read(&rough).unwrap().book, PathBuf::from("/mnt/onboard/od d.epub"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
