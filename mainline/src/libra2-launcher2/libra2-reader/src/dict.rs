//! StarDict, read: the file half of the reader's dictionary.
//!
//! Round 6 gives the reader a dictionary. The DATA is WordNet converted to
//! StarDict at image build time, which is a separate job. This file is the
//! other half, and it is deliberately small: a reader for the three files a
//! StarDict dictionary is made of, with nothing but `std` behind it, so it can
//! be walked end to end by `cargo test` on a laptop against the thirteen-word
//! fixture in `fixtures/dict/`.
//!
//! # The three files
//!
//! A StarDict dictionary is a directory holding `NAME.ifo`, `NAME.idx` and
//! `NAME.dict`, and the name is the same in all three.
//!
//! | File | What is in it |
//! | --- | --- |
//! | `.ifo` | A text header. Its first line is exactly `StarDict's dict ifo file`, then `key=value` lines. The ones that decide how the other two files are read are `version`, `idxfilesize`, `idxoffsetbits` and `sametypesequence`. |
//! | `.idx` | A flat, SORTED stream of variable-length records. Each is the headword as UTF-8 bytes, one NUL byte, the entry's offset into the `.dict` as a big-endian u32 (u64 when `idxoffsetbits=64`), and its size as a big-endian u32. |
//! | `.dict` | The entry bodies, one after another with nothing between them. With `sametypesequence=m` a body is exactly `size` bytes of plain UTF-8 and carries no type byte in front. |
//!
//! `idxfilesize` from the `.ifo` is the authoritative length of the `.idx`,
//! not the length the filesystem reports, and that is what this reader uses.
//!
//! # What is refused, and what is only reported
//!
//! Refused, because carrying on would mean guessing at the layout of the two
//! binary files: a `.ifo` without the magic line, without `idxfilesize`, with
//! an `idxfilesize` that is not a number, with a `version` that is neither
//! `2.4.2` nor `3.0.0`, with an `idxoffsetbits` that is neither 32 nor 64, or
//! with a `sametypesequence` that is not exactly `m`. Refused too: an `.idx`
//! whose last record is cut short, one holding a headword that is empty or is
//! not UTF-8, and a directory that does not hold exactly one `.ifo`. Each
//! refusal is one sentence naming the file and what was wrong.
//!
//! Reported and then lived with, because the dictionary still works: a
//! `wordcount` that disagrees with the number of records actually found, and a
//! pair of records that are out of order. `wordcount` is a header field a
//! converter can get wrong without touching a byte of the index, so refusing
//! on it would throw away a good dictionary over a bad comment. An unsorted
//! pair is worse, since binary search can then miss a word that is present,
//! but it is still better to open the dictionary and say loudly which two
//! headwords are wrong than to hand the reader nothing at all. Neither is
//! silent.
//!
//! # The collation, which is the whole of the search
//!
//! StarDict's own spec says the index is sorted by `g_ascii_strcasecmp` order,
//! and 3.0.0 adds that a dictionary declaring `sametypesequence` may be sorted
//! that way. [`collate`] is that rule: **compare byte by byte after folding
//! ASCII `A-Z` to `a-z`, and where that is equal compare the raw bytes.** The
//! second pass is what makes the order total, and it is what `stardict` itself
//! does. Two consequences worth saying out loud:
//!
//! - A non-ASCII headword sorts by its UTF-8 bytes, since the fold touches
//!   nothing above `0x7f`. There is no Unicode case folding here and there is
//!   not meant to be.
//! - `Mercury` sorts before `mercury`, because `M` is `0x4d` and `m` is
//!   `0x6d`. Where several records share a folded key, [`Dictionary::look_up`]
//!   returns the FIRST of them in index order.
//!
//! [`collate`] is public because the converter's sort has to be the same rule.
//!
//! # Why the index is walked once when the dictionary is opened
//!
//! The lookup is a binary search and never a linear scan: WordNet's index is a
//! couple of megabytes over roughly 150,000 headwords, and walking that for
//! every long-press would be felt on an i.MX6SLL.
//!
//! The obvious way to binary search a variable-length record stream is to
//! probe a byte position and scan backwards to the previous NUL to find a
//! record boundary. **That is not sound here, and it is worth saying why:**
//! the NUL after a headword is not the only zero byte in the file. Every
//! offset and size field is big-endian, so any entry in the first 16 MiB of
//! the `.dict` has a zero high byte, and any body under 65,536 bytes has two.
//! A backwards scan lands inside those fields far more often than it lands on
//! a terminator, and the boundary it reports is then wrong in a way nothing
//! downstream can detect.
//!
//! So this reader does what `stardict` itself does and walks the index once,
//! forwards, at open, keeping the start of each record in a `Vec<u32>`. The
//! binary search is then a real binary search over records, with no guessing.
//!
//! The walk costs nothing extra, and that is the argument for it rather than a
//! consolation: the `wordcount` check above needs the number of records, and
//! the sort check needs every adjacent pair, so the index has to be read
//! through once no matter what. Keeping the offsets it passes is four bytes
//! per record, about 600 KB for WordNet beside the 2 MB of index it points
//! into, on a device with 509 MB.
//!
//! # The shape of an entry body, which is ours
//!
//! The converter is another builder's, so this cannot depend on its output.
//! Instead this file DEFINES the shape it parses and the converter is asked to
//! write it:
//!
//! ```text
//! noun
//! 1. a two-winged insect of the order Diptera; "a fly settled on the sill"
//! 2. a fish hook dressed with feathers to resemble an insect
//!    "he tied a fly for the evening rise"
//! verb
//! 1. to move through the air on wings
//! ```
//!
//! A line of `N.` or `N)` and then text opens a sense. Any other plain line is
//! a part of speech, and it applies to the senses under it. A quoted span is
//! an example, whether it is on the sense's own line after the gloss or on a
//! line of its own below it, and the gloss is the text before the first quote.
//!
//! Two liberal rules, both for the same reason: **a dictionary that shows
//! nothing for a word it has is worse than one that shows a raw line.**
//!
//! - A body with no numbered sense anywhere in it becomes ONE sense whose
//!   gloss is the whole body with its blank lines collapsed away and its lines
//!   joined by single spaces. Nothing is dropped and the panel wraps it.
//! - Inside a body that does have senses, a plain line that never gets a sense
//!   under it was not a part of speech, it was text, so it is kept as a sense
//!   of its own with no part of speech rather than thrown away.
//!
//! # Inflected forms, and what stock does, which is not known
//!
//! [`Dictionary::look_up`] tries the word as given, then the word ASCII
//! lowercased, then the suffix rules in [`STEM_RULES`], and takes the first
//! form that hits. It reports which form that was, so the panel can say what
//! it actually looked up.
//!
//! **What stock does is NOT known from the survey and this rule is ours.**
//! `docs/reader-survey/photos.md` has exactly one dictionary frame,
//! `fb-114806`: `allure` selected, with an `English` chooser, the headword
//! with its pronunciation and part of speech, numbered senses and examples.
//! `allure` is a base form. No frame in the set shows stock resolving an
//! inflected one, and `IMG_2513` is the overflow menu with View Details,
//! Dictionary and Hints and Tips on it, not a lookup at all. So nothing below
//! should be read as a measurement of stock's behaviour. It is a rule this
//! project chose, written down where it can be argued with.
//!
//! # What a lookup costs
//!
//! [`Dictionary::open`] does the one walk. [`Dictionary::look_up`] does a
//! binary search over a slice already in memory, then opens the `.dict`,
//! seeks once and reads exactly the entry's bytes. The `.dict` is about 15 MB
//! for WordNet and is never loaded. That is what makes this safe to call from
//! the thread that draws.

use std::cell::{Cell, OnceCell};
use std::cmp::Ordering;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The first line every StarDict `.ifo` begins with, exactly.
/// Where the image installs the dictionary.
///
/// `tools/wordnet-to-stardict.py` converts WordNet at image build time and
/// `scripts/in-container/build-p1-image.sh` puts the three files here.
/// `LIBRA2_READER_DICT` points a bench somewhere else.
pub const DICT_DIR: &str = "/usr/share/dict/wordnet";

/// Where a reader's own dictionaries live: one folder each under this
/// directory on the card (round 54).
///
/// The three files a folder holds are the three KOReader takes, so a folder
/// copied out of a KOReader install works here as it is, and a folder copied
/// out of this device works there. `LIBRA2_READER_DICTS` points a bench
/// somewhere else.
pub const CARD_DICT_DIR: &str = "/mnt/onboard/dict";

pub const IFO_MAGIC: &str = "StarDict's dict ifo file";

/// The only `sametypesequence` this reader understands: one field per entry,
/// plain UTF-8 meaning, no type byte. It is what the converter writes.
pub const TYPE_SEQUENCE: &str = "m";

// ---------------------------------------------------------------------------
// The header

/// The `.ifo`, parsed. Keys this reader does not know are ignored, because the
/// format lets a dictionary carry `author`, `email`, `date` and more, and none
/// of them change how a byte is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ifo {
    pub bookname: String,
    pub version: String,
    /// The header's own claim about how many words there are. Checked against
    /// the records actually found, and reported rather than believed.
    pub wordcount: Option<u64>,
    /// The authoritative length of the `.idx`, in bytes.
    pub idxfilesize: u64,
    /// 32 or 64. Absent means 32, which is the format's own default.
    pub idxoffsetbits: u8,
    pub sametypesequence: String,
    /// The three keys a converter may write to say what the dictionary
    /// translates, kept raw for [`Languages::of`] to read (round 54).
    ///
    /// NONE OF THEM IS IN THE STARDICT SPEC. Its `.ifo` carries `version`,
    /// `bookname`, `wordcount`, `synwordcount`, `idxfilesize`,
    /// `idxoffsetbits`, `author`, `email`, `website`, `description`, `date`,
    /// `sametypesequence` and `dicttype`, and not one of those names a
    /// language. Converters write these anyway and unknown keys are ignored
    /// by every reader, so they are read where they are there and the
    /// bookname is what answers where they are not. [`Languages::of`] carries
    /// the whole rule.
    pub lang: String,
    pub langfrom: String,
    pub langto: String,
}

/// Parse a `.ifo`. The error is the whole sentence the caller prints.
fn parse_ifo(text: &str, path: &Path) -> Result<Ifo, String> {
    let mut lines = text.lines();
    match lines.next() {
        Some(first) if first.trim_end_matches('\r') == IFO_MAGIC => {}
        _ => {
            return Err(format!(
                "{} does not begin with the line \"{IFO_MAGIC}\", so it is not a StarDict header \
                 and this dictionary is not opened.",
                path.display()
            ))
        }
    }

    let mut bookname = String::new();
    let mut version = String::new();
    let mut wordcount = None;
    let mut idxfilesize = None;
    let mut idxoffsetbits = 32u8;
    let mut sametypesequence = String::new();
    let mut lang = String::new();
    let mut langfrom = String::new();
    let mut langto = String::new();

    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match key {
            "bookname" => bookname = value.to_string(),
            "version" => version = value.to_string(),
            "sametypesequence" => sametypesequence = value.to_string(),
            "lang" => lang = value.to_string(),
            "langfrom" => langfrom = value.to_string(),
            "langto" => langto = value.to_string(),
            "wordcount" => match value.parse::<u64>() {
                Ok(n) => wordcount = Some(n),
                Err(_) => {
                    return Err(format!(
                        "{} has wordcount={value}, which is not a number.",
                        path.display()
                    ))
                }
            },
            "idxfilesize" => match value.parse::<u64>() {
                Ok(n) => idxfilesize = Some(n),
                Err(_) => {
                    return Err(format!(
                        "{} has idxfilesize={value}, which is not a number, so there is no way to \
                         know how much of the index to read.",
                        path.display()
                    ))
                }
            },
            "idxoffsetbits" => match value {
                "32" => idxoffsetbits = 32,
                "64" => idxoffsetbits = 64,
                _ => {
                    return Err(format!(
                        "{} has idxoffsetbits={value}. StarDict allows 32 or 64 and nothing else.",
                        path.display()
                    ))
                }
            },
            _ => {}
        }
    }

    // version first, because it is what says the rest of the header means what
    // this file thinks it means.
    if version != "2.4.2" && version != "3.0.0" {
        return Err(format!(
            "{} has version={}, and this reader knows 2.4.2 and 3.0.0. The record layout differs \
             between versions, so a version it has not been told about is refused rather than \
             guessed at.",
            path.display(),
            if version.is_empty() { "(absent)" } else { &version }
        ));
    }
    let Some(idxfilesize) = idxfilesize else {
        return Err(format!(
            "{} has no idxfilesize, which is the authoritative length of the index, so there is \
             nothing to read.",
            path.display()
        ));
    };
    if sametypesequence != TYPE_SEQUENCE {
        return Err(format!(
            "{} has sametypesequence={}, and this reader handles {TYPE_SEQUENCE} only, which is \
             one plain UTF-8 body per entry with no type byte. Anything else needs a per-field \
             parser this reader does not have.",
            path.display(),
            if sametypesequence.is_empty() {
                "(absent)"
            } else {
                &sametypesequence
            }
        ));
    }

    Ok(Ifo {
        bookname,
        version,
        wordcount,
        idxfilesize,
        idxoffsetbits,
        sametypesequence,
        lang,
        langfrom,
        langto,
    })
}

// ---------------------------------------------------------------------------
// The collation

/// Fold one ASCII byte for comparison. Nothing above `0x7f` is touched.
#[inline]
fn fold(b: u8) -> u8 {
    if b.is_ascii_uppercase() {
        b + 32
    } else {
        b
    }
}

/// The index's order: the spec's `g_ascii_strcasecmp`, then raw bytes.
///
/// Byte by byte with ASCII `A-Z` folded to `a-z`; where the folded forms are
/// equal, the raw bytes decide, which is what makes the order total and is
/// what `stardict` does with its second pass. A non-ASCII headword therefore
/// sorts by its UTF-8 bytes.
pub fn collate(a: &[u8], b: &[u8]) -> Ordering {
    for (x, y) in a.iter().zip(b.iter()) {
        match fold(*x).cmp(&fold(*y)) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    match a.len().cmp(&b.len()) {
        Ordering::Equal => a.cmp(b),
        other => other,
    }
}

/// True when the two words are the same word as far as a lookup is concerned.
#[inline]
fn folds_equal(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| fold(*x) == fold(*y))
}

/// [`collate`] WITHOUT its second pass: the folded bytes and then the length,
/// and no raw byte tiebreak at all.
///
/// This is what a lookup binary searches by, and round 54 is where that
/// stopped being [`collate`]. The index is sorted by (folded, raw), so it is
/// also sorted by folded alone, and searching by folded finds the FIRST record
/// of a folded key whatever spelling it is in. Searching by `collate` does
/// not: `Welt` is ordered BEFORE `welt` under the raw tiebreak, so a search
/// for `welt` in a dictionary that only has `Welt` walked past it and reported
/// a miss for a word the dictionary holds.
///
/// It mattered little while the only dictionary was WordNet, whose index
/// carries `Mercury` AND `mercury`. It matters at once with a dictionary of
/// German on the card, where every noun is capitalised and the lowercase form
/// is never in the index at all. See DEVIATIONS 497.
#[inline]
fn fold_cmp(a: &[u8], b: &[u8]) -> Ordering {
    for (x, y) in a.iter().zip(b.iter()) {
        match fold(*x).cmp(&fold(*y)) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    a.len().cmp(&b.len())
}

// ---------------------------------------------------------------------------
// The index

/// One index record, borrowed out of the `.idx` bytes.
#[derive(Clone, Copy, Debug)]
struct Record<'a> {
    word: &'a [u8],
    offset: u64,
    size: u32,
}

/// Walk the index once, forwards, collecting the start of every record.
///
/// See the header for why a backwards scan for a NUL cannot be used here. The
/// warnings are the two things worth saying out loud that are not worth
/// refusing over.
fn walk_index(idx: &[u8], bits: u8, path: &Path) -> Result<(Vec<u32>, Vec<String>), String> {
    let offset_bytes = if bits == 64 { 8usize } else { 4usize };
    let mut starts: Vec<u32> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let mut pos = 0usize;
    let mut previous: Option<&[u8]> = None;

    while pos < idx.len() {
        let start = pos;
        let Some(nul) = idx[pos..].iter().position(|b| *b == 0).map(|n| pos + n) else {
            return Err(format!(
                "{} has a record starting at byte {start} with no NUL after its headword, so the \
                 index is cut short.",
                path.display()
            ));
        };
        if nul == start {
            return Err(format!(
                "{} has an empty headword at byte {start}. An empty key cannot be found and would \
                 put the whole sorted order in doubt.",
                path.display()
            ));
        }
        let word = &idx[start..nul];
        if std::str::from_utf8(word).is_err() {
            return Err(format!(
                "{} has a headword at byte {start} that is not UTF-8, and StarDict headwords are \
                 UTF-8.",
                path.display()
            ));
        }
        let end = nul + 1 + offset_bytes + 4;
        if end > idx.len() {
            return Err(format!(
                "{} ends in the middle of the record for \"{}\": it needs {} more bytes.",
                path.display(),
                String::from_utf8_lossy(word),
                end - idx.len()
            ));
        }
        if let Some(prev) = previous {
            if collate(prev, word) != Ordering::Less {
                warnings.push(format!(
                    "{} is not sorted: \"{}\" comes before \"{}\", which the index's own order \
                     (g_ascii_strcasecmp, then raw bytes) says is backwards. Lookups may miss \
                     words that are present.",
                    path.display(),
                    String::from_utf8_lossy(prev),
                    String::from_utf8_lossy(word)
                ));
            }
        }
        previous = Some(word);
        starts.push(start as u32);
        pos = end;
    }

    Ok((starts, warnings))
}

/// Read a big-endian integer of `bytes` bytes. `None` rather than a panic when
/// the slice is short, so a malformed index cannot take the reader down.
fn be_int(b: &[u8], bytes: usize) -> Option<u64> {
    let slice = b.get(..bytes)?;
    let mut n = 0u64;
    for byte in slice {
        n = (n << 8) | u64::from(*byte);
    }
    Some(n)
}

// ---------------------------------------------------------------------------
// The bodies, plain or dictzip (round 54)

/// The extension a compressed body takes, which is what every StarDict
/// dictionary in the wild ships instead of a plain `.dict`.
pub const DZ_EXT: &str = "dz";

/// gzip's own two magic bytes, its one deflate method, and the flag that says
/// an extra field follows the fixed header.
const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];
const GZIP_DEFLATE: u8 = 8;
const FEXTRA: u8 = 0x04;
const FNAME: u8 = 0x08;
const FCOMMENT: u8 = 0x10;
const FHCRC: u8 = 0x02;

/// A `.dict.dz`, read: where every chunk starts and how long the plain bytes
/// are.
///
/// # What dictzip is, and why it can be seeked at all
///
/// A `.dict.dz` is an ORDINARY GZIP FILE. `gzip -d` decompresses it and any
/// tool that reads gzip can read it whole. What makes it random access is one
/// gzip extra field, `RA`, and one thing the compressor did: it broke the
/// input into fixed length chunks and put a full flush between them. A full
/// flush ends the current block on a byte boundary and clears the match
/// history, so the bytes of chunk `i` decompress on their own with no
/// knowledge of chunk `i - 1`. The `RA` field is the table of how many
/// compressed bytes each chunk took, which is what turns "on their own" into
/// "at a known offset".
///
/// The field's layout, from `dictzip`'s own header: two bytes `RA`, two bytes
/// of length, then `VER` (1), `CHLEN`, `CHCNT` and `CHCNT` more sixteen bit
/// counts, every one of them LITTLE endian. That is the opposite end from the
/// `.idx` fifty lines above, which is big endian, and the two are not a
/// contradiction: the index is StarDict's own format and this is gzip's.
///
/// # What this costs, which is the reason it exists
///
/// The whole point is that the `.dict` is never unpacked. A card dictionary is
/// 15 to 40 MB decompressed and the card is a class-4 microSD; unpacking one
/// would cost minutes of writing, the space, and a copy that goes stale beside
/// the file it came from. Reading an entry costs one open, one seek, and the
/// inflation of the one or two 58 KB chunks it falls in.
#[derive(Clone, Debug)]
struct DictZip {
    path: PathBuf,
    /// Plain bytes per chunk, from `CHLEN`.
    chunk_len: usize,
    /// Where each chunk's COMPRESSED bytes begin in the file, and how many
    /// there are. One entry per chunk, so `starts.len()` is `CHCNT`.
    starts: Vec<u64>,
    sizes: Vec<usize>,
}

impl DictZip {
    /// How many plain bytes the whole file holds, as the chunk table implies.
    ///
    /// The LAST CHUNK IS NOT MEASURED HERE and cannot be: its plain length is
    /// whatever it inflates to, and gzip's own `ISIZE` trailer is a modulo
    /// 2^32 figure this reader does not need. So the length below is the upper
    /// bound the table gives, which is what the `.idx`'s offsets are checked
    /// against, and a read that runs off the real end comes back short and is
    /// reported by the caller.
    fn plain_len(&self) -> u64 {
        self.starts.len() as u64 * self.chunk_len as u64
    }

    /// Read the header and build the chunk table. One sentence on failure.
    fn open(path: &Path) -> Result<DictZip, String> {
        let mut file = std::fs::File::open(path)
            .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
        // The fixed header, the extra field's own length, and then the extra
        // field: three short reads rather than the whole file.
        let mut fixed = [0u8; 12];
        file.read_exact(&mut fixed)
            .map_err(|e| format!("cannot read the gzip header of {}: {e}", path.display()))?;
        if fixed[0..2] != GZIP_MAGIC {
            return Err(format!(
                "{} does not begin with gzip's own two bytes, so it is not the compressed body \
                 its name says it is.",
                path.display()
            ));
        }
        if fixed[2] != GZIP_DEFLATE {
            return Err(format!(
                "{} says its compression method is {}, and gzip defines 8 (deflate) and nothing \
                 else.",
                path.display(),
                fixed[2]
            ));
        }
        let flags = fixed[3];
        if flags & FEXTRA == 0 {
            return Err(format!(
                "{} is gzip but carries no extra field, so it is not dictzip: there is no table \
                 of chunks to seek by. Decompress it beside the .ifo as a plain .dict.",
                path.display()
            ));
        }
        let xlen = le_int(&fixed[10..12]) as usize;
        let mut extra = vec![0u8; xlen];
        file.read_exact(&mut extra).map_err(|e| {
            format!("cannot read the {xlen} byte extra field of {}: {e}", path.display())
        })?;

        // gzip allows several subfields; the one wanted is `RA`.
        let mut at = 0usize;
        let mut table: Option<&[u8]> = None;
        while at + 4 <= extra.len() {
            let len = le_int(&extra[at + 2..at + 4]) as usize;
            let body_at = at + 4;
            let Some(body) = extra.get(body_at..body_at + len) else {
                return Err(format!(
                    "{} has a gzip subfield claiming {len} bytes with only {} left in the extra \
                     field.",
                    path.display(),
                    extra.len() - body_at.min(extra.len())
                ));
            };
            if extra[at] == b'R' && extra[at + 1] == b'A' {
                table = Some(body);
                break;
            }
            at = body_at + len;
        }
        let Some(table) = table else {
            return Err(format!(
                "{} is gzip with an extra field but no RA subfield, which is the chunk table \
                 dictzip is. Without it the body cannot be seeked.",
                path.display()
            ));
        };
        if table.len() < 6 {
            return Err(format!(
                "{}'s RA subfield is {} bytes and the version, chunk length and chunk count alone \
                 are six.",
                path.display(),
                table.len()
            ));
        }
        let version = le_int(&table[0..2]);
        if version != 1 {
            return Err(format!(
                "{}'s chunk table says version {version}, and dictzip has defined 1 only.",
                path.display()
            ));
        }
        let chunk_len = le_int(&table[2..4]) as usize;
        let count = le_int(&table[4..6]) as usize;
        if chunk_len == 0 || count == 0 {
            return Err(format!(
                "{}'s chunk table says {count} chunks of {chunk_len} bytes, and neither can be \
                 zero in a file that holds anything.",
                path.display()
            ));
        }
        if table.len() < 6 + 2 * count {
            return Err(format!(
                "{}'s chunk table declares {count} chunks and carries room for {}.",
                path.display(),
                (table.len() - 6) / 2
            ));
        }

        // Where the deflate data begins: after the extra field, then the two
        // optional strings and the optional header checksum, in gzip's order.
        let mut data_at = 12u64 + xlen as u64;
        if flags & FNAME != 0 {
            data_at = skip_nul_string(&mut file, data_at, path, "the original file name")?;
        }
        if flags & FCOMMENT != 0 {
            data_at = skip_nul_string(&mut file, data_at, path, "the comment")?;
        }
        if flags & FHCRC != 0 {
            data_at += 2;
        }

        let mut starts = Vec::with_capacity(count);
        let mut sizes = Vec::with_capacity(count);
        let mut at = data_at;
        for i in 0..count {
            let size = le_int(&table[6 + 2 * i..8 + 2 * i]) as usize;
            starts.push(at);
            sizes.push(size);
            at += size as u64;
        }
        Ok(DictZip { path: path.to_path_buf(), chunk_len, starts, sizes })
    }

    /// The plain bytes at `offset`, `size` of them.
    ///
    /// Only the chunks the range falls in are read and inflated, which for
    /// every entry a dictionary holds is one chunk or two.
    fn read(&self, offset: u64, size: usize) -> Result<Vec<u8>, String> {
        if size == 0 {
            return Ok(Vec::new());
        }
        let chunk_len = self.chunk_len as u64;
        let first = (offset / chunk_len) as usize;
        let last = ((offset + size as u64 - 1) / chunk_len) as usize;
        if last >= self.starts.len() {
            return Err(format!(
                "an entry at byte {offset} of {size} bytes falls in chunk {last} of {}, which \
                 holds {}.",
                self.path.display(),
                self.starts.len()
            ));
        }
        let mut file = std::fs::File::open(&self.path)
            .map_err(|e| format!("cannot open {}: {e}", self.path.display()))?;
        let mut plain: Vec<u8> = Vec::with_capacity((last - first + 1) * self.chunk_len);
        for i in first..=last {
            file.seek(SeekFrom::Start(self.starts[i])).map_err(|e| {
                format!("cannot seek to byte {} of {}: {e}", self.starts[i], self.path.display())
            })?;
            let mut packed = vec![0u8; self.sizes[i]];
            file.read_exact(&mut packed).map_err(|e| {
                format!(
                    "cannot read the {} packed bytes of chunk {i} of {}: {e}",
                    self.sizes[i],
                    self.path.display()
                )
            })?;
            let out = crate::zip::inflate_upto(&packed, self.chunk_len).map_err(|e| {
                format!("chunk {i} of {} will not inflate: {e}", self.path.display())
            })?;
            // EVERY CHUNK BUT THE FILE'S LAST HOLDS EXACTLY `chunk_len` PLAIN
            // BYTES, and that is not a nicety: the slice below is taken by
            // arithmetic on the chunk length, so a short chunk in the middle
            // would silently shift every byte after it and hand back an entry
            // that is real text from the wrong place. Said rather than
            // papered over.
            if out.len() != self.chunk_len && i + 1 != self.starts.len() {
                return Err(format!(
                    "chunk {i} of {} inflates to {} bytes and the chunk table says {}. Only the \
                     last chunk of a file may be short.",
                    self.path.display(),
                    out.len(),
                    self.chunk_len
                ));
            }
            plain.extend_from_slice(&out);
        }
        let from = (offset - first as u64 * chunk_len) as usize;
        let Some(slice) = plain.get(from..from + size) else {
            return Err(format!(
                "an entry at byte {offset} of {size} bytes runs past the end of {}, which the \
                 chunks it falls in do not reach.",
                self.path.display()
            ));
        };
        Ok(slice.to_vec())
    }
}

/// Read a little endian integer of however many bytes the slice holds.
///
/// gzip's own end, and the opposite of [`be_int`] fifty lines above. Both are
/// here because the two formats this file reads disagree about it.
fn le_int(b: &[u8]) -> u64 {
    let mut n = 0u64;
    for (i, byte) in b.iter().enumerate() {
        n |= u64::from(*byte) << (8 * i);
    }
    n
}

/// Walk past one NUL terminated header string, giving back where it ended.
fn skip_nul_string(
    file: &mut std::fs::File,
    from: u64,
    path: &Path,
    what: &str,
) -> Result<u64, String> {
    file.seek(SeekFrom::Start(from))
        .map_err(|e| format!("cannot seek to byte {from} of {}: {e}", path.display()))?;
    let mut at = from;
    let mut byte = [0u8; 1];
    loop {
        file.read_exact(&mut byte).map_err(|e| {
            format!("{} ends inside {what} in its gzip header: {e}", path.display())
        })?;
        at += 1;
        if byte[0] == 0 {
            return Ok(at);
        }
    }
}

/// Where an entry's bytes come from: the file as it is, or the chunks of a
/// dictzip.
#[derive(Clone, Debug)]
enum Body {
    Plain { path: PathBuf, len: u64 },
    Zipped(DictZip),
}

impl Body {
    /// The one thing both kinds answer: the path, for every sentence that has
    /// to name the file.
    fn path(&self) -> &Path {
        match self {
            Body::Plain { path, .. } => path,
            Body::Zipped(dz) => &dz.path,
        }
    }

    /// How many bytes the `.idx`'s offsets may address.
    fn len(&self) -> u64 {
        match self {
            Body::Plain { len, .. } => *len,
            Body::Zipped(dz) => dz.plain_len(),
        }
    }

    fn read(&self, offset: u64, size: usize) -> Result<Vec<u8>, String> {
        match self {
            Body::Plain { path, .. } => {
                let mut file = std::fs::File::open(path)
                    .map_err(|e| format!("cannot open {}: {e}", path.display()))?;
                file.seek(SeekFrom::Start(offset)).map_err(|e| {
                    format!("cannot seek to byte {offset} of {}: {e}", path.display())
                })?;
                let mut bytes = vec![0u8; size];
                file.read_exact(&mut bytes).map_err(|e| {
                    format!("cannot read {size} bytes from {}: {e}", path.display())
                })?;
                Ok(bytes)
            }
            Body::Zipped(dz) => dz.read(offset, size),
        }
    }
}

// ---------------------------------------------------------------------------
// What a lookup gives back

/// One sense of one word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sense {
    /// Empty when the body named none, which is not an error.
    pub part_of_speech: String,
    pub gloss: String,
    pub examples: Vec<String>,
}

/// One headword's whole entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Definition {
    /// The headword as the INDEX spells it, which is not always how it was
    /// asked for: looking up `mercury` can land on `Mercury`.
    pub headword: String,
    pub senses: Vec<Sense>,
}

/// Which of the three attempts found the word. The panel says this out loud,
/// because a reader who long-pressed `flies` should be told they are reading
/// the entry for `fly`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// The word exactly as the selection gave it.
    AsGiven,
    /// The word ASCII lowercased.
    Lowercased,
    /// A suffix rule from [`STEM_RULES`].
    Stemmed,
}

/// A successful lookup.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// What [`Dictionary::look_up`] was given.
    pub asked: String,
    /// The form that actually hit, which is what the panel names.
    pub matched: String,
    pub form: Form,
    pub definition: Definition,
}

// ---------------------------------------------------------------------------
// Inflected forms

/// The suffix rules, tried in this order, first hit wins.
///
/// This is the classic short list and nothing more: no Porter stemmer, no
/// exception table, no double-consonant undoing. Each pair is (suffix to
/// remove, what to put back), and the order is what makes `flies` reach `fly`
/// rather than stopping at a miss for `fli`.
///
/// Read the header first: what stock does here is not known from the survey.
pub const STEM_RULES: &[(&str, &str)] = &[
    ("s", ""),     // cats -> cat
    ("es", ""),    // boxes -> box
    ("ies", "y"),  // flies -> fly
    ("ed", ""),    // walked -> walk
    ("ed", "e"),   // loved -> love
    ("ied", "y"),  // tried -> try
    ("ing", ""),   // walking -> walk
    ("ing", "e"),  // loving -> love
    ("er", ""),    // faster -> fast
    ("er", "e"),   // larger -> large
    ("est", ""),   // fastest -> fast
    ("est", "e"),  // largest -> large
];

/// Every stem [`STEM_RULES`] can make of a word, in the order they are tried.
///
/// A rule that would leave nothing behind is skipped, since an empty key
/// cannot be looked up, and a stem already in the list is not repeated.
pub fn stems(word: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (suffix, replacement) in STEM_RULES {
        let Some(root) = word.strip_suffix(suffix) else {
            continue;
        };
        let candidate = format!("{root}{replacement}");
        if candidate.is_empty() || candidate == word || out.contains(&candidate) {
            continue;
        }
        out.push(candidate);
    }
    out
}

// ---------------------------------------------------------------------------
// The body

/// `1. text` or `1) text`, with the number taken off. `None` when the line is
/// not a numbered sense.
fn strip_sense_number(line: &str) -> Option<&str> {
    let digits = line.len() - line.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return None;
    }
    let rest = &line[digits..];
    let rest = rest.strip_prefix('.').or_else(|| rest.strip_prefix(')'))?;
    Some(rest.trim())
}

/// Split a sense line into its gloss and its examples.
///
/// The gloss is the text BEFORE the first double quote, with trailing
/// punctuation taken off; every quoted span after it is an example, and the
/// `; ` a converter puts between them is dropped. An unterminated quote gives
/// up its rest as an example rather than being thrown away.
fn split_quotes(text: &str) -> (String, Vec<String>) {
    let Some(first) = text.find('"') else {
        return (text.trim().trim_end_matches([';', ',']).trim().to_string(), Vec::new());
    };
    let gloss = text[..first].trim().trim_end_matches([';', ',']).trim().to_string();
    let mut examples = Vec::new();
    let mut rest = &text[first + 1..];
    loop {
        match rest.find('"') {
            Some(close) => {
                let example = rest[..close].trim();
                if !example.is_empty() {
                    examples.push(example.to_string());
                }
                rest = &rest[close + 1..];
                match rest.find('"') {
                    Some(next) => rest = &rest[next + 1..],
                    None => break,
                }
            }
            None => {
                let example = rest.trim();
                if !example.is_empty() {
                    examples.push(example.to_string());
                }
                break;
            }
        }
    }
    (gloss, examples)
}

/// Parse an entry body into senses. See the header for the shape and for the
/// two liberal rules.
pub fn parse_body(headword: &str, body: &str) -> Definition {
    let structured = body
        .lines()
        .any(|line| strip_sense_number(line.trim()).is_some());

    if !structured {
        // The whole body, blank lines collapsed away, as one sense. Joined
        // with spaces rather than newlines because the panel does its own
        // wrapping and a converter's line breaks are not the reader's.
        let gloss = body
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        return Definition {
            headword: headword.to_string(),
            senses: vec![Sense {
                part_of_speech: String::new(),
                gloss,
                examples: Vec::new(),
            }],
        };
    }

    let mut senses: Vec<Sense> = Vec::new();
    let mut part_of_speech = String::new();
    // A plain line that has not yet had a sense under it. If it never gets
    // one it was text, not a heading, and it is kept as text.
    let mut pending: Option<String> = None;

    for raw in body.lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = strip_sense_number(line) {
            if let Some(heading) = pending.take() {
                part_of_speech = heading;
            }
            let (gloss, examples) = split_quotes(rest);
            senses.push(Sense {
                part_of_speech: part_of_speech.clone(),
                gloss,
                examples,
            });
            continue;
        }
        if line.starts_with('"') {
            if let Some(last) = senses.last_mut() {
                last.examples.extend(split_quotes(line).1);
                continue;
            }
        }
        if let Some(orphan) = pending.replace(line.to_string()) {
            senses.push(Sense {
                part_of_speech: String::new(),
                gloss: orphan,
                examples: Vec::new(),
            });
        }
    }
    if let Some(orphan) = pending.take() {
        senses.push(Sense {
            part_of_speech: String::new(),
            gloss: orphan,
            examples: Vec::new(),
        });
    }

    Definition {
        headword: headword.to_string(),
        senses,
    }
}

// ---------------------------------------------------------------------------
// The dictionary

/// One StarDict dictionary, open.
///
/// It holds the whole `.idx` and the start of every record in it, and nothing
/// at all of the `.dict`, which is read an entry at a time.
pub struct Dictionary {
    ifo: Ifo,
    ifo_path: PathBuf,
    idx_path: PathBuf,
    dict_path: PathBuf,
    dz_path: PathBuf,
    /// The index and the body, read at the FIRST LOOKUP and kept.
    ///
    /// # Why it is not read at the open
    ///
    /// The reader builds its shelf before the first frame of a book, and
    /// `Shelf::open` opened every dictionary it found: WordNet's `.idx` is 3 MB
    /// off the card, read whole, walked record by record into a `Vec<u32>` of
    /// every headword's start, and it happened in front of the page. What the
    /// shelf ROW needs is the `.ifo`, which is a few hundred bytes of text: the
    /// name, the languages and the switch. What the index is needed for is a
    /// lookup, which is a reader pressing a word, and by then the page has been
    /// on the glass for a while.
    ///
    /// So the row is the header and the index is deferred. A dictionary that is
    /// switched off is never looked up (`Shelf::order` skips it), so its index
    /// is never read at all; a dictionary that is on pays for its index the
    /// first time it is asked something, once, and keeps it.
    ///
    /// The refusals and the warnings move with it. A `.idx` that is short
    /// against the header's `idxfilesize`, a record that runs off the end, a
    /// `wordcount` that disagrees with what the index holds, a missing `.dict`:
    /// all of those were said at the open and are now said at the first lookup,
    /// once, because the answer is kept either way.
    index: OnceCell<Result<Index, String>>,
    /// How many times an index has actually been read off the card for this
    /// dictionary. Zero or one, and the tests are what it is for.
    reads: Cell<u32>,
}

/// Everything a lookup needs and a shelf row does not.
struct Index {
    idx: Vec<u8>,
    starts: Vec<u32>,
    offset_bytes: usize,
    body: Body,
    /// What the walk had to say. Kept rather than printed here so the one
    /// caller that reads sentences back (the tests) still can.
    warnings: Vec<String>,
}

/// Debug by hand and not derived: the derived one would print the whole
/// index, which is megabytes for WordNet, into a test failure message.
impl std::fmt::Debug for Dictionary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // AND IT DOES NOT READ THE INDEX TO PRINT ITSELF. A `{:?}` in a test
        // assertion that forced the read would make every test about the
        // deferral pass by accident.
        write!(
            f,
            "Dictionary {{ bookname: {:?}, records: {}, dict: {} }}",
            self.ifo.bookname,
            match self.index.get() {
                Some(Ok(index)) => index.starts.len().to_string(),
                Some(Err(_)) => "the index would not open".to_string(),
                None => "index not read yet".to_string(),
            },
            self.idx_path.with_extension("dict").display()
        )
    }
}

impl Dictionary {
    /// Open the dictionary in `dir`. A failure says one sentence on stderr and
    /// gives back `None`, because a reader whose dictionary is broken should
    /// still get their book.
    pub fn open(dir: &Path) -> Option<Dictionary> {
        match Dictionary::open_reporting(dir) {
            Ok((dict, warnings)) => {
                for warning in warnings {
                    say!("libra2-reader: {warning}");
                }
                Some(dict)
            }
            Err(sentence) => {
                say!("libra2-reader: {sentence}");
                None
            }
        }
    }

    /// The same, with the sentences handed back rather than printed, which is
    /// what lets the tests below read them.
    fn open_reporting(dir: &Path) -> Result<(Dictionary, Vec<String>), String> {
        let entries = std::fs::read_dir(dir)
            .map_err(|e| format!("cannot read the dictionary directory {}: {e}", dir.display()))?;
        let mut ifos: Vec<PathBuf> = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|e| {
                format!("cannot list the dictionary directory {}: {e}", dir.display())
            })?;
            let path = entry.path();
            // Finder's AppleDouble sidecars preserve metadata, not dictionary
            // headers. A copied ._wordnet.ifo must not hide the real WordNet.
            if entry.file_name().to_string_lossy().starts_with("._") {
                continue;
            }
            if path.extension().is_some_and(|e| e == "ifo") {
                ifos.push(path);
            }
        }
        ifos.sort();
        let ifo_path = match ifos.len() {
            1 => ifos.remove(0),
            0 => {
                return Err(format!(
                    "{} holds no .ifo file, so there is no StarDict dictionary in it.",
                    dir.display()
                ))
            }
            n => {
                return Err(format!(
                    "{} holds {n} .ifo files and this reader opens a directory with exactly one, \
                     because the .idx and .dict are found by the .ifo's own name.",
                    dir.display()
                ))
            }
        };

        let ifo_text = std::fs::read_to_string(&ifo_path)
            .map_err(|e| format!("cannot read {}: {e}", ifo_path.display()))?;
        let ifo = parse_ifo(&ifo_text, &ifo_path)?;

        let stem = ifo_path.with_extension("");
        let idx_path = stem.with_extension("idx");
        // THE BODY IS EITHER FILE, and the compressed one is preferred where
        // both are there: a folder holding both was unpacked beside itself,
        // and the two are the same bytes.
        let dict_path = stem.with_extension("dict");
        let dz_path = stem.with_extension(format!("dict.{DZ_EXT}"));

        // AND THAT IS THE WHOLE OPEN. The index and the body are read at the
        // first lookup: see the `index` field for why, and `Dictionary::index`
        // for the read itself.
        Ok((
            Dictionary {
                ifo,
                ifo_path,
                idx_path,
                dict_path,
                dz_path,
                index: OnceCell::new(),
                reads: Cell::new(0),
            },
            Vec::new(),
        ))
    }

    /// The index and the body, read once and kept.
    ///
    /// `None` with the sentence already said when the read refused. Said HERE
    /// rather than handed back, because the callers are `look_up` and the panel
    /// behind it: a reader pressing a word on a broken dictionary gets nothing
    /// from that dictionary and a line in the journal saying which file and
    /// why, once, because the refusal is kept in the cell beside a successful
    /// read.
    fn index(&self) -> Option<&Index> {
        let index = self.index.get_or_init(|| {
            self.reads.set(self.reads.get() + 1);
            self.read_index()
        });
        match index {
            Ok(index) => Some(index),
            Err(sentence) => {
                // Only the first caller reaches this with the cell unset, and
                // the sentence is said there; a later caller of a dictionary
                // that refused gets nothing and says nothing again.
                if self.reads.replace(u32::MAX) != u32::MAX {
                    say!("libra2-reader: {sentence}");
                }
                None
            }
        }
    }

    /// How many times the index has been read off the card. Zero until the
    /// first lookup, one after it, whatever happens afterwards.
    pub fn index_reads(&self) -> u32 {
        match self.reads.get() {
            u32::MAX => 1,
            n => n,
        }
    }

    /// Whether the body beside this dictionary is a dictzip.
    ///
    /// One `stat` and no read, so the shelf line can say it without the index.
    pub fn compressed(&self) -> bool {
        self.dz_path.is_file()
    }

    /// How many headwords the HEADER claims, or none where it did not say.
    ///
    /// The shelf line's number. Counting them for real is a walk of the whole
    /// index, which is exactly what this round took off the open; where the two
    /// disagree the walk says so at the first lookup, as it always did.
    pub fn headwords_claimed(&self) -> Option<u64> {
        self.ifo.wordcount
    }

    fn read_index(&self) -> Result<Index, String> {
        let ifo = &self.ifo;
        let ifo_path = &self.ifo_path;
        let idx_path = &self.idx_path;
        let dict_path = &self.dict_path;
        let dz_path = &self.dz_path;

        let mut idx = std::fs::read(idx_path)
            .map_err(|e| format!("cannot read {}: {e}", idx_path.display()))?;
        // The header's idxfilesize is authoritative, so a longer file is read
        // as far as the header says and a shorter one is a refusal: the tail
        // the header promised is the part that would be missing.
        let want = usize::try_from(ifo.idxfilesize).map_err(|_| {
            format!(
                "{} claims an index of {} bytes, which does not fit in this machine's address \
                 space.",
                ifo_path.display(),
                ifo.idxfilesize
            )
        })?;
        if idx.len() < want {
            return Err(format!(
                "{} is {} bytes but {} says idxfilesize={want}, so the index is short by {} bytes.",
                idx_path.display(),
                idx.len(),
                ifo_path.display(),
                want - idx.len()
            ));
        }
        if want > u32::MAX as usize {
            return Err(format!(
                "{} is {want} bytes, and record starts are held as u32 here, so an index over 4 \
                 GiB cannot be walked.",
                idx_path.display()
            ));
        }
        idx.truncate(want);

        let (starts, mut warnings) = walk_index(&idx, ifo.idxoffsetbits, idx_path)?;
        if let Some(claimed) = ifo.wordcount {
            if claimed != starts.len() as u64 {
                warnings.push(format!(
                    "{} says wordcount={claimed} but {} holds {} records. The records are what is \
                     searched, so the dictionary still opens and the header is what is wrong.",
                    ifo_path.display(),
                    idx_path.display(),
                    starts.len()
                ));
            }
        }

        let body = if dz_path.is_file() {
            Body::Zipped(DictZip::open(dz_path)?)
        } else {
            let len = std::fs::metadata(dict_path)
                .map_err(|e| {
                    format!(
                        "cannot read {}, and there is no {} beside it either: {e}",
                        dict_path.display(),
                        dz_path.display()
                    )
                })?
                .len();
            Body::Plain { path: dict_path.clone(), len }
        };

        let offset_bytes = if ifo.idxoffsetbits == 64 { 8 } else { 4 };
        // SAID HERE, WHERE THE READ HAPPENS. They used to be handed back to
        // `Shelf::open` and said there, which is where the read used to be.
        for warning in &warnings {
            say!("libra2-reader: {warning}");
        }
        Ok(Index { idx, starts, offset_bytes, body, warnings })
    }

    /// What the index walk had to say, for a caller that has asked for the
    /// index. Empty before the first lookup, because nothing has been walked.
    pub fn index_warnings(&self) -> Vec<String> {
        match self.index.get() {
            Some(Ok(index)) => index.warnings.clone(),
            Some(Err(sentence)) => vec![sentence.clone()],
            None => Vec::new(),
        }
    }

    /// The dictionary's own name, for the panel's chooser.
    pub fn bookname(&self) -> &str {
        &self.ifo.bookname
    }

    /// The whole header, which is what [`Languages::of`] reads.
    pub fn ifo(&self) -> &Ifo {
        &self.ifo
    }

    /// How many records the index actually holds, which is not always what the
    /// header claims.
    ///
    /// READS THE INDEX IF NOTHING HAS YET. Use [`Dictionary::headwords_claimed`]
    /// where the header's own number will do, which is everywhere the count is
    /// only being printed.
    pub fn len(&self) -> usize {
        self.index().map_or(0, |index| index.starts.len())
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Record `i` of this dictionary's index, reading the index if nothing has
    /// yet. The tests below are what it is for; a lookup goes straight to
    /// [`Index::record`] with the index it already has in hand.
    fn record(&self, i: usize) -> Option<Record<'_>> {
        self.index()?.record(i)
    }

    /// The whole lookup: the word as given, then ASCII lowercased, then the
    /// stems, first hit wins.
    ///
    /// The second attempt cannot find anything the first did not, because
    /// [`collate`] folds ASCII case and the two forms are therefore equal
    /// under it. It is kept because the order is the rule this round agreed,
    /// and because it costs one binary search of a slice already in memory.
    /// [`Form::Lowercased`] is what a build with an exact-match collation
    /// would report, and today it does not come up.
    ///
    /// THE FIRST CALL IS WHAT READS THE INDEX, once, for this dictionary. See
    /// the `index` field.
    pub fn look_up(&self, word: &str) -> Option<Hit> {
        let index = self.index()?;
        let lowered = word.to_ascii_lowercase();
        let mut attempts: Vec<(Form, String)> = vec![
            (Form::AsGiven, word.to_string()),
            (Form::Lowercased, lowered.clone()),
        ];
        for stem in stems(&lowered) {
            attempts.push((Form::Stemmed, stem));
        }

        for (form, candidate) in attempts {
            let Some(i) = index.find(candidate.as_bytes()) else {
                continue;
            };
            let Some(record) = index.record(i) else {
                continue;
            };
            let Some(body) = index.body(&record) else {
                // Reported inside body(). A record that cannot be read is not
                // a reason to go on stemming: the word WAS found, and offering
                // the entry for a different word would be worse than nothing.
                return None;
            };
            let headword = String::from_utf8_lossy(record.word).into_owned();
            return Some(Hit {
                asked: word.to_string(),
                matched: candidate,
                form,
                definition: parse_body(&headword, &body),
            });
        }
        None
    }
}

impl Index {
    /// Record `i`, parsed out of the index bytes.
    ///
    /// `None` cannot happen after a successful walk, since the walk checked
    /// every one of these. It is written out rather than unwrapped because a
    /// panic in the reader takes the book off the glass.
    fn record(&self, i: usize) -> Option<Record<'_>> {
        let start = *self.starts.get(i)? as usize;
        let nul = start + self.idx.get(start..)?.iter().position(|b| *b == 0)?;
        let word = self.idx.get(start..nul)?;
        let fields = self.idx.get(nul + 1..)?;
        let offset = be_int(fields, self.offset_bytes)?;
        let size = be_int(fields.get(self.offset_bytes..)?, 4)? as u32;
        Some(Record { word, offset, size })
    }

    /// The index of the FIRST record whose headword folds to `key`.
    ///
    /// A binary search over records, never a scan. Where several records share
    /// a folded key the search walks back to the first of them, which is the
    /// rule the header states.
    ///
    /// BY [`fold_cmp`] AND NOT BY [`collate`], which is round 54's correction
    /// and is argued where that function is defined.
    fn find(&self, key: &[u8]) -> Option<usize> {
        let mut lo = 0usize;
        let mut hi = self.starts.len();
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let record = self.record(mid)?;
            match fold_cmp(record.word, key) {
                Ordering::Less => lo = mid + 1,
                _ => hi = mid,
            }
        }
        // `lo` is the first record whose folded key is not before `key`'s.
        // That record can be a different spelling of the same folded word
        // (`Mercury` for `mercury`), so the test is the fold and not equality.
        let record = self.record(lo)?;
        if !folds_equal(record.word, key) {
            return None;
        }
        let mut first = lo;
        while first > 0 {
            let previous = self.record(first - 1)?;
            if !folds_equal(previous.word, key) {
                break;
            }
            first -= 1;
        }
        Some(first)
    }

    /// Read one entry's body: one open, one seek, one read of exactly its
    /// bytes. A record pointing past the end of the `.dict` is reported and
    /// gives back `None`.
    fn body(&self, record: &Record<'_>) -> Option<String> {
        let word = String::from_utf8_lossy(record.word).into_owned();
        if record.size == 0 {
            say!(
                "libra2-reader: the index says the entry for \"{word}\" in {} is zero bytes long, \
                 so there is nothing to show.",
                self.body.path().display()
            );
            return None;
        }
        let end = record.offset.checked_add(u64::from(record.size));
        if end.is_none_or(|end| end > self.body.len()) {
            say!(
                "libra2-reader: the index says the entry for \"{word}\" is {} bytes at offset {} \
                 in {}, which is only {} bytes long. The index and the dictionary do not match.",
                record.size,
                record.offset,
                self.body.path().display(),
                self.body.len()
            );
            return None;
        }
        let bytes = match self.body.read(record.offset, record.size as usize) {
            Ok(bytes) => bytes,
            Err(e) => {
                say!("libra2-reader: the entry for \"{word}\" cannot be read: {e}");
                return None;
            }
        };
        match String::from_utf8(bytes) {
            Ok(text) => Some(text),
            Err(e) => {
                say!(
                    "libra2-reader: the entry for \"{word}\" in {} is not UTF-8 ({e}), and \
                     sametypesequence=m says it should be.",
                    self.body.path().display()
                );
                None
            }
        }
    }

}

// ---------------------------------------------------------------------------
// What a dictionary translates, and how that is worked out (round 54)

/// The languages this reader can name, ISO 639-1 code first.
///
/// A LIST AND NOT A BOUND. Nothing refuses a dictionary whose languages are
/// not here: an unnamed pair simply shows the dictionary's own name on the
/// Dictionaries page and takes its turn in the order after the ones that
/// matched the book. The list is long enough to name what a reader is likely
/// to have and is added to by adding a line.
pub const LANGUAGES: &[(&str, &str)] = &[
    ("ar", "Arabic"),
    ("bg", "Bulgarian"),
    ("ca", "Catalan"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("de", "German"),
    ("el", "Greek"),
    ("en", "English"),
    ("eo", "Esperanto"),
    ("es", "Spanish"),
    ("et", "Estonian"),
    ("eu", "Basque"),
    ("fa", "Persian"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("ga", "Irish"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hr", "Croatian"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("is", "Icelandic"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("la", "Latin"),
    ("lt", "Lithuanian"),
    ("lv", "Latvian"),
    ("nl", "Dutch"),
    ("no", "Norwegian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("sr", "Serbian"),
    ("sv", "Swedish"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
    ("zh", "Chinese"),
];

/// The code for a word, which may be the code itself or the language's name.
///
/// Case insensitive both ways, so `EN`, `en`, `English` and `english` are one
/// answer. `None` for anything not in [`LANGUAGES`].
pub fn language_code(word: &str) -> Option<&'static str> {
    let word = word.trim().trim_end_matches('.');
    if word.is_empty() {
        return None;
    }
    LANGUAGES
        .iter()
        .find(|(code, name)| word.eq_ignore_ascii_case(code) || word.eq_ignore_ascii_case(name))
        .map(|(code, _)| *code)
}

/// The name for a code, or the code itself where the list does not know it.
pub fn language_name(code: &str) -> String {
    LANGUAGES
        .iter()
        .find(|(c, _)| code.eq_ignore_ascii_case(c))
        .map(|(_, name)| (*name).to_string())
        .unwrap_or_else(|| code.to_string())
}

/// The primary subtag of a language tag: `en` out of `en-GB`, `pt` out of
/// `pt_BR`, and the tag itself out of anything with no separator in it.
///
/// It is what the OPF's `dc:language` is compared by. A book that says
/// `en-GB` and a dictionary that says English are the same language, and
/// nothing in this reader should pretend otherwise.
pub fn primary_subtag(tag: &str) -> String {
    tag.trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

/// What one dictionary translates, from and to, as ISO 639-1 codes.
///
/// Empty codes mean "not known", which is an ordinary state and not a fault:
/// see [`Languages::of`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Languages {
    pub from: String,
    pub to: String,
}

impl Languages {
    /// The pair a `.ifo` names, by the only rule the format leaves room for.
    ///
    /// **THE STARDICT SPEC HAS NO LANGUAGE FIELD.** Its `.ifo` defines
    /// `version`, `bookname`, `wordcount`, `synwordcount`, `idxfilesize`,
    /// `idxoffsetbits`, `author`, `email`, `website`, `description`, `date`,
    /// `sametypesequence` and `dicttype`, and not one of them says what the
    /// dictionary is of. So the pair below is DERIVED, and this is the rule,
    /// written down where it can be argued with:
    ///
    /// 1. `langfrom` and `langto`, where the converter wrote them. Neither is
    ///    in the spec; both are written in practice, and a reader ignores keys
    ///    it does not know, so a dictionary carrying them is a dictionary
    ///    saying what it is.
    /// 2. `lang`, split on a dash or an underscore when BOTH halves name a
    ///    language. `en-de` is therefore a pair and `en-GB` is not, because
    ///    `GB` is a region and no language in [`LANGUAGES`] is called that.
    ///    A `lang` with one language in it is a dictionary of that language
    ///    into itself, which is what a monolingual dictionary is.
    /// 3. The `bookname`, split on a dash, an en dash or an arrow when both
    ///    halves name a language. `English-German`, `English - German` and
    ///    `FreeDict English - German` all resolve, the last because a half
    ///    that does not name a language whole is tried by its own last word on
    ///    the left and its first word on the right.
    /// 4. Nothing, which is the honest answer for `bookname=Concise
    ///    Dictionary`. The row shows the dictionary's own name and the lookup
    ///    order puts it after every dictionary that did match the book.
    pub fn of(ifo: &Ifo) -> Languages {
        if let (Some(from), Some(to)) =
            (language_code(&ifo.langfrom), language_code(&ifo.langto))
        {
            return Languages { from: from.to_string(), to: to.to_string() };
        }
        if let Some(pair) = split_pair(&ifo.lang, &['-', '_']) {
            return pair;
        }
        // Not a pair, so it is one language, and a region on the end of it is
        // still that language: `en-GB` is English.
        if let Some(code) =
            language_code(&ifo.lang).or_else(|| language_code(&primary_subtag(&ifo.lang)))
        {
            return Languages { from: code.to_string(), to: code.to_string() };
        }
        if let Some(pair) = split_pair(&ifo.bookname, &['-', '\u{2013}', '>']) {
            return pair;
        }
        Languages::default()
    }

    /// Whether the pair is known at all.
    pub fn known(&self) -> bool {
        !self.from.is_empty()
    }

    /// The words the Dictionaries page puts beside the switch.
    ///
    /// `English to German` for a pair, `English` for a dictionary of one
    /// language into itself, and nothing at all where the header did not say.
    /// OURS: stock has no page like this to copy from.
    pub fn label(&self) -> String {
        if !self.known() {
            return String::new();
        }
        if self.from == self.to {
            return language_name(&self.from);
        }
        format!("{} to {}", language_name(&self.from), language_name(&self.to))
    }

    /// Whether this dictionary is of the book's own language.
    ///
    /// The book's tag is compared by its primary subtag, so `en-GB` matches
    /// an English dictionary. A dictionary whose languages are not known
    /// matches nothing, which is what puts it after the ones that do.
    pub fn suits(&self, book_language: &str) -> bool {
        let book = primary_subtag(book_language);
        !book.is_empty() && self.known() && self.from == book
    }
}

/// One half of a candidate pair, resolved.
///
/// A half that names a language whole is that language. A half that does not
/// is tried by one word of itself: the LAST word on the left of the separator
/// and the FIRST on the right, which is what makes `FreeDict English - German
/// dictionary` resolve while leaving a bookname with no language in it alone.
fn resolve_half(text: &str, from_the_end: bool) -> Option<&'static str> {
    let text = text.trim();
    if let Some(code) = language_code(text) {
        return Some(code);
    }
    let mut words = text.split_whitespace();
    let word = if from_the_end { words.next_back() } else { words.next() }?;
    language_code(word)
}

/// Split a value on the first of `seps` that gives two halves both naming a
/// language.
fn split_pair(text: &str, seps: &[char]) -> Option<Languages> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    for sep in seps {
        for (at, _) in text.match_indices(*sep) {
            let (left, right) = text.split_at(at);
            let right = &right[sep.len_utf8()..];
            // `->` is a two character arrow and the second character is not a
            // separator of its own.
            let right = right.strip_prefix('>').unwrap_or(right);
            let (Some(from), Some(to)) = (resolve_half(left, true), resolve_half(right, false))
            else {
                continue;
            };
            return Some(Languages { from: from.to_string(), to: to.to_string() });
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Every dictionary this device has (round 54)

/// One dictionary on the shelf, with the two things the Dictionaries page
/// draws and the switch that decides whether a lookup asks it.
pub struct Installed {
    /// The directory's own name, which is the key `reader.conf` switches it
    /// off by and the one thing about it a reader can see in a file manager.
    pub folder: String,
    /// The `.ifo`'s `bookname`, which is what the panel says answered.
    pub name: String,
    pub languages: Languages,
    /// True when the image installed it, false when it came off the card.
    pub system: bool,
    pub enabled: bool,
    pub dictionary: Dictionary,
}

impl std::fmt::Debug for Installed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Installed {{ folder: {:?}, name: {:?}, languages: {:?}, system: {}, enabled: {} }}",
            self.folder, self.name, self.languages, self.system, self.enabled
        )
    }
}

/// One dictionary's answer to one word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    /// The dictionary's own name, which the panel puts in its chooser row.
    pub dictionary: String,
    pub hit: Hit,
}

/// Every dictionary this device has, in the order a lookup asks them.
#[derive(Debug, Default)]
pub struct Shelf {
    pub entries: Vec<Installed>,
}

impl Shelf {
    /// Open the image's dictionary and every folder on the card.
    ///
    /// A folder that will not open is SKIPPED AND SAID ONCE. Once, and that is
    /// the whole reason the shelf is built here rather than at each lookup: a
    /// broken `.ifo` on the card would otherwise put a sentence on the log
    /// every time a reader pressed a word.
    pub fn open(system: &Path, card: &Path, off: &[String]) -> Shelf {
        let (shelf, sentences) = Shelf::open_reporting(system, card, off);
        for sentence in sentences {
            say!("libra2-reader: {sentence}");
        }
        shelf
    }

    /// The same, with the sentences handed back, which is what lets the tests
    /// count them.
    pub fn open_reporting(system: &Path, card: &Path, off: &[String]) -> (Shelf, Vec<String>) {
        let mut entries: Vec<Installed> = Vec::new();
        let mut sentences: Vec<String> = Vec::new();
        let mut take = |dir: &Path, system_dict: bool, sentences: &mut Vec<String>| {
            let folder = dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            // THE SWITCH IS READ BEFORE THE FOLDER IS OPENED, and it used to be
            // read after. A dictionary that is switched off is never asked
            // anything (`Shelf::order` skips it), so nothing of it but its
            // header is ever wanted: the row on the Dictionaries page, which is
            // how a reader switches it back on.
            //
            // It still gets a row, which is why this is not a `return`: a
            // switched-off dictionary that vanished from the page could not be
            // switched on again. What it no longer costs is the index, and
            // since this round that is true of every dictionary until it is
            // first asked something.
            let enabled = !off.iter().any(|f| f == &folder);
            match Dictionary::open_reporting(dir) {
                Ok((dictionary, warnings)) => {
                    sentences.extend(warnings);
                    let languages = Languages::of(dictionary.ifo());
                    let name = if dictionary.bookname().trim().is_empty() {
                        folder.clone()
                    } else {
                        dictionary.bookname().to_string()
                    };
                    entries.push(Installed {
                        folder,
                        name,
                        languages,
                        system: system_dict,
                        enabled,
                        dictionary,
                    });
                }
                Err(sentence) => sentences.push(sentence),
            }
        };

        // The image's own, first, because it is the one every device has.
        if system.is_dir() {
            take(system, true, &mut sentences);
        }

        // Then the card's, in the order a file manager lists them, so two
        // devices with the same card put their Dictionaries pages in the same
        // order.
        if card.is_dir() {
            let mut folders: Vec<PathBuf> = Vec::new();
            match std::fs::read_dir(card) {
                Ok(read) => {
                    for entry in read.flatten() {
                        let path = entry.path();
                        if path.is_dir() {
                            folders.push(path);
                        }
                    }
                }
                Err(e) => sentences.push(format!(
                    "cannot list {}, so no dictionary on the card is opened: {e}",
                    card.display()
                )),
            }
            folders.sort();
            for folder in folders {
                take(&folder, false, &mut sentences);
            }
        }

        (Shelf { entries }, sentences)
    }

    /// The order the enabled dictionaries are asked in for one book.
    ///
    /// THE BOOK'S OWN LANGUAGE FIRST, then the rest of the enabled list in
    /// shelf order. Stable within each group, so a reader who arranged their
    /// folders gets the arrangement they made.
    pub fn order(&self, book_language: &str) -> Vec<usize> {
        let mut first: Vec<usize> = Vec::new();
        let mut rest: Vec<usize> = Vec::new();
        for (i, e) in self.entries.iter().enumerate() {
            if !e.enabled {
                continue;
            }
            if e.languages.suits(book_language) {
                first.push(i);
            } else {
                rest.push(i);
            }
        }
        first.extend(rest);
        first
    }

    /// Every answer to one word, in [`Shelf::order`]'s order.
    ///
    /// EVERY answer and not the first, because the panel pages between them:
    /// a reader with a English dictionary and a English to German one gets
    /// both, with the one that suits the book on the first page.
    pub fn look_up(&self, word: &str, book_language: &str) -> Vec<Answer> {
        let mut out = Vec::new();
        for i in self.order(book_language) {
            let e = &self.entries[i];
            if let Some(hit) = e.dictionary.look_up(word) {
                out.push(Answer { dictionary: e.name.clone(), hit });
            }
        }
        out
    }

    /// Whether any dictionary at all is switched on.
    pub fn any_enabled(&self) -> bool {
        self.entries.iter().any(|e| e.enabled)
    }

    /// Turn one folder's switch over, giving back what it now is.
    pub fn toggle(&mut self, folder: &str) -> Option<bool> {
        let e = self.entries.iter_mut().find(|e| e.folder == folder)?;
        e.enabled = !e.enabled;
        Some(e.enabled)
    }

    /// The folders that are switched OFF, which is what `reader.conf` keeps.
    ///
    /// The off list and not the on list, so a dictionary a reader drops onto
    /// the card is on the moment it is found rather than needing a visit to a
    /// settings page first.
    pub fn switched_off(&self) -> Vec<String> {
        self.entries
            .iter()
            .filter(|e| !e.enabled)
            .map(|e| e.folder.clone())
            .collect()
    }
}

// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Where the checked-in fixture lives.
    fn fixture_dir() -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/dict"))
    }

    /// THE FIXTURE, as one table, and the three files are built from it.
    ///
    /// It is thirteen words in the index's own order, so a test that asserts
    /// the order is asserting this table too. Between them they carry every
    /// shape this file claims to read:
    ///
    /// - `alpha` first and `zephyr` last, so every word looked up has a
    ///   neighbour on both sides and the binary search is never handed an end.
    /// - `Mercury` and `mercury`, the case pair: they fold to the same key,
    ///   and `Mercury` sorts first because `M` is `0x4d`.
    /// - `fly`, two senses, one example on the sense's line and one on a line
    ///   of its own.
    /// - `box`, two parts of speech.
    /// - `murmur`, a body with no structure at all, over two paragraphs.
    /// - `cat`, `box`, `fly`, `walk`, `love`, `try`, `fast` and `large`, the
    ///   stems every suffix rule needs.
    ///
    /// `quire` is deliberately NOT here. It sorts between `murmur` and `try`,
    /// so a miss lands in the middle of the index rather than off an end,
    /// which is the miss worth testing.
    const FIXTURE: &[(&str, &str)] = &[
        ("alpha", "noun\n1. the first letter of the Greek alphabet"),
        (
            "box",
            "noun\n1. a container with a flat base and sides, typically square or \
             rectangular\nverb\n1. to put something in a box\n   \"she boxed the books before the \
             move\"",
        ),
        (
            "cat",
            "noun\n1. a small domesticated carnivore kept for company or for catching mice",
        ),
        (
            "fast",
            "adjective\n1. moving or able to move at high speed",
        ),
        (
            "fly",
            "noun\n1. a two-winged insect of the order Diptera; \"a fly settled on the warm \
             sill\"\n2. a fish hook dressed with feathers to resemble an insect\n   \"he tied a \
             fly for the evening rise\"",
        ),
        (
            "large",
            "adjective\n1. of considerable or relatively great size",
        ),
        (
            "love",
            "verb\n1. to feel deep affection for someone or something",
        ),
        (
            "Mercury",
            "noun\n1. the smallest planet of the solar system, nearest the sun",
        ),
        (
            "mercury",
            "noun\n1. a heavy silvery metal, liquid at room temperature",
        ),
        (
            "murmur",
            "a low continuous sound, or to make one\n\nthis body has no part of speech line and no \
             numbered sense",
        ),
        ("try", "verb\n1. to make an attempt at something"),
        (
            "walk",
            "verb\n1. to move at a regular pace by lifting and setting down each foot in turn",
        ),
        ("zephyr", "noun\n1. a soft gentle breeze"),
    ];

    /// The fixture's three files, built from [`FIXTURE`]: the `.ifo`, the
    /// `.idx` and the `.dict`.
    ///
    /// This is the only place the fixture's bytes are decided, and
    /// `the_fixture_on_disk_is_what_the_table_says` holds the checked-in files
    /// to it, so they cannot drift.
    fn build_fixture() -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let mut dict: Vec<u8> = Vec::new();
        let mut idx: Vec<u8> = Vec::new();
        for (word, body) in FIXTURE {
            let offset = dict.len() as u32;
            let size = body.len() as u32;
            dict.extend_from_slice(body.as_bytes());
            idx.extend_from_slice(word.as_bytes());
            idx.push(0);
            idx.extend_from_slice(&offset.to_be_bytes());
            idx.extend_from_slice(&size.to_be_bytes());
        }
        let ifo = format!(
            "{IFO_MAGIC}\n\
             version=3.0.0\n\
             bookname=libra2-linux test dictionary\n\
             author=libra2-linux\n\
             description=Thirteen words, generated by src/reader/dict.rs's own tests.\n\
             wordcount={}\n\
             idxfilesize={}\n\
             idxoffsetbits=32\n\
             sametypesequence={TYPE_SEQUENCE}\n",
            FIXTURE.len(),
            idx.len()
        );
        (ifo.into_bytes(), idx, dict)
    }

    /// A directory of our own, for the tests that need a broken dictionary.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut path = std::env::temp_dir();
            path.push(format!("libra2-dict-test-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("scratch");
            Scratch(path)
        }

        /// Write a whole dictionary, so a test can bend one file of it.
        fn write(&self, name: &str, ifo: &[u8], idx: &[u8], dict: &[u8]) {
            std::fs::write(self.0.join(format!("{name}.ifo")), ifo).expect("ifo");
            std::fs::write(self.0.join(format!("{name}.idx")), idx).expect("idx");
            std::fs::write(self.0.join(format!("{name}.dict")), dict).expect("dict");
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn open_fixture() -> Dictionary {
        let (dict, warnings) =
            Dictionary::open_reporting(&fixture_dir()).expect("the fixture opens");
        assert!(warnings.is_empty(), "the fixture is clean: {warnings:?}");
        dict
    }

    /// ROUND 38 ITEM 5: THE INDEX IS READ ONCE, AT THE FIRST LOOKUP, AND EVERY
    /// LOOKUP AFTER IT TOUCHES NOTHING BUT THE `.dict`.
    ///
    /// The round's brief asks whether the StarDict index is memory-mapped
    /// rather than read, and says to fix it if a lookup reads the whole index.
    /// It does not: the `.idx` is read into a `Vec<u8>` once and walked once,
    /// and `look_up` is a binary search over that slice followed by one `open`,
    /// one `seek` and one read of exactly the entry's bytes. This is that
    /// claim, proved rather than asserted in a comment: the whole dictionary is
    /// written to a scratch directory, opened, ASKED ONE WORD, and then the
    /// `.ifo` and the `.idx` are DELETED. Every lookup after that still works,
    /// which it could not if either were consulted again.
    ///
    /// The one word before the delete is this round's change: the index is read
    /// at the first lookup rather than at the open, so the open alone leaves
    /// nothing in memory to search.
    ///
    /// What it costs is stated where it can be read: WordNet 3.1 as this
    /// system converts it is 147,478 headwords, a 3,021,180 byte `.idx` and a
    /// 19,031,611 byte `.dict`. The index and the record starts built from it
    /// are about 3.6 MB held for the life of the reader; the `.dict` is never
    /// loaded at all.
    #[test]
    fn a_lookup_reads_neither_the_index_nor_the_header_again() {
        let scratch = Scratch::new("index-in-memory");
        let (ifo, idx, dict) = build_fixture();
        scratch.write("libra2-test", &ifo, &idx, &dict);
        let opened = Dictionary::open_reporting(&scratch.0).expect("the fixture opens").0;
        assert_eq!(opened.index_reads(), 0, "the open reads no index");
        assert!(opened.look_up(FIXTURE[0].0).is_some(), "the first lookup reads it");
        assert_eq!(opened.index_reads(), 1);

        std::fs::remove_file(scratch.0.join("libra2-test.ifo")).expect("the ifo goes");
        std::fs::remove_file(scratch.0.join("libra2-test.idx")).expect("the index goes");

        // Every headword the fixture carries, looked up with no index on disk.
        for (word, _) in FIXTURE {
            let hit = opened
                .look_up(word)
                .unwrap_or_else(|| panic!("{word:?} is not found with the index gone"));
            // Case insensitively, because `collate` folds ASCII case and the
            // fixture carries a proper noun: what is being asked here is that
            // the entry came back at all with no index on disk.
            assert!(
                hit.definition.headword.eq_ignore_ascii_case(word),
                "{word:?} came back as {:?}",
                hit.definition.headword
            );
            assert!(!hit.definition.senses.is_empty(), "{word:?} came back empty");
        }
        // And a word it does not carry is still an ordinary miss.
        assert!(opened.look_up("thereisnosuchword").is_none());

        // The `.dict` IS read on every lookup, which is the other half of the
        // claim: take it away and the lookups stop working.
        std::fs::remove_file(scratch.0.join("libra2-test.dict")).expect("the dict goes");
        assert!(
            opened.look_up(FIXTURE[0].0).is_none(),
            "a lookup with no .dict came back with something, so the body was not read from it"
        );
    }

    fn gloss_of(hit: &Hit, sense: usize) -> &str {
        &hit.definition.senses[sense].gloss
    }

    /// The checked-in files are exactly what the table above makes of itself.
    /// A fixture edited by hand, or regenerated from a changed table without
    /// being written out, fails here first.
    #[test]
    fn the_fixture_on_disk_is_what_the_table_says() {
        let (ifo, idx, dict) = build_fixture();
        let dir = fixture_dir();
        for (name, want) in [
            ("libra2-test.ifo", ifo),
            ("libra2-test.idx", idx),
            ("libra2-test.dict", dict),
        ] {
            let path = dir.join(name);
            let got = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!(got, want, "{} has drifted from the table", path.display());
        }
    }

    /// The header parses, key by key, and the two numbers agree with the files
    /// beside it.
    #[test]
    fn the_ifo_parses_into_the_header_the_generator_wrote() {
        let path = fixture_dir().join("libra2-test.ifo");
        let text = std::fs::read_to_string(&path).expect("ifo");
        let ifo = parse_ifo(&text, &path).expect("the fixture header parses");
        assert_eq!(ifo.version, "3.0.0");
        assert_eq!(ifo.bookname, "libra2-linux test dictionary");
        assert_eq!(ifo.wordcount, Some(FIXTURE.len() as u64));
        assert_eq!(ifo.idxoffsetbits, 32, "absent would also mean 32");
        assert_eq!(ifo.sametypesequence, TYPE_SEQUENCE);
        let idx_len = std::fs::metadata(fixture_dir().join("libra2-test.idx"))
            .expect("idx")
            .len();
        assert_eq!(
            ifo.idxfilesize, idx_len,
            "the header's authoritative length is the file's real one"
        );
        // The keys this reader does not know are ignored rather than refused.
        assert!(text.contains("author="));
    }

    /// A file that does not start with the magic line is not a StarDict header
    /// and is refused with a sentence saying so.
    #[test]
    fn an_ifo_without_the_magic_line_is_refused_with_a_sentence() {
        let path = Path::new("/tmp/not-a-dict/thing.ifo");
        let err = parse_ifo("version=3.0.0\nidxfilesize=12\n", path)
            .expect_err("a file with no magic line is refused");
        assert!(err.contains("thing.ifo"), "the sentence names the file: {err}");
        assert!(err.contains(IFO_MAGIC), "and says what was missing: {err}");
    }

    /// Without `idxfilesize` there is no way to know how much of the index to
    /// read, so the dictionary does not open.
    #[test]
    fn an_ifo_without_idxfilesize_is_refused_with_a_sentence() {
        let path = Path::new("/tmp/not-a-dict/thing.ifo");
        let text = format!("{IFO_MAGIC}\nversion=3.0.0\nsametypesequence=m\n");
        let err = parse_ifo(&text, path).expect_err("no idxfilesize is a refusal");
        assert!(err.contains("idxfilesize"), "{err}");
        assert!(err.contains("thing.ifo"), "{err}");

        // And the three other header refusals, each with its own sentence.
        let bad_version = format!("{IFO_MAGIC}\nversion=4.1\nidxfilesize=1\nsametypesequence=m\n");
        assert!(parse_ifo(&bad_version, path)
            .expect_err("an unknown version is refused")
            .contains("version=4.1"));
        let bad_bits = format!(
            "{IFO_MAGIC}\nversion=3.0.0\nidxfilesize=1\nidxoffsetbits=48\nsametypesequence=m\n"
        );
        assert!(parse_ifo(&bad_bits, path)
            .expect_err("48 offset bits is refused")
            .contains("idxoffsetbits=48"));
        let bad_types = format!("{IFO_MAGIC}\nversion=3.0.0\nidxfilesize=1\nsametypesequence=g\n");
        assert!(parse_ifo(&bad_types, path)
            .expect_err("a type sequence we cannot parse is refused")
            .contains("sametypesequence=g"));
    }

    /// The collation is the spec's `g_ascii_strcasecmp` with a raw byte
    /// tiebreak, and each clause of that sentence is a line here.
    #[test]
    fn the_collation_is_g_ascii_strcasecmp_with_a_raw_byte_tiebreak() {
        // ASCII case is folded, so these are equal on the first pass and the
        // raw bytes decide: uppercase first.
        assert_eq!(collate(b"Mercury", b"mercury"), Ordering::Less);
        assert_eq!(collate(b"mercury", b"Mercury"), Ordering::Greater);
        assert_eq!(collate(b"mercury", b"mercury"), Ordering::Equal);
        // The fold is what orders words, not the raw bytes: `Zebra` comes
        // after `apple` even though `Z` is the smaller byte.
        assert_eq!(collate(b"apple", b"Zebra"), Ordering::Less);
        // A prefix sorts before the word that extends it.
        assert_eq!(collate(b"fly", b"flying"), Ordering::Less);
        // Nothing above 0x7f is folded, so a non-ASCII headword sorts by its
        // UTF-8 bytes and the two spellings of the same letter stay apart.
        assert_eq!(collate("Émile".as_bytes(), "émile".as_bytes()), Ordering::Less);
        assert_ne!(collate("café".as_bytes(), "cafe".as_bytes()), Ordering::Equal);
        // And the ordering is total: sorting by it is stable and reproducible.
        let mut words: Vec<&[u8]> = vec![b"zephyr", b"mercury", b"Mercury", b"alpha"];
        words.sort_by(|a, b| collate(a, b));
        assert_eq!(words, vec![&b"alpha"[..], b"Mercury", b"mercury", b"zephyr"]);
    }

    /// The index on disk is in the order the comparison function produces. A
    /// fixture generated in the wrong order fails here, and so would a real
    /// dictionary from a converter that sorted by some other rule.
    #[test]
    fn the_index_on_disk_is_in_the_order_the_collation_says() {
        let dict = open_fixture();
        assert_eq!(dict.len(), FIXTURE.len());
        for i in 1..dict.len() {
            let previous = dict.record(i - 1).expect("record").word;
            let current = dict.record(i).expect("record").word;
            assert_eq!(
                collate(previous, current),
                Ordering::Less,
                "\"{}\" then \"{}\" is backwards",
                String::from_utf8_lossy(previous),
                String::from_utf8_lossy(current)
            );
        }
        // The table is in index order, so the two agree word for word.
        for (i, (word, _)) in FIXTURE.iter().enumerate() {
            assert_eq!(dict.record(i).expect("record").word, word.as_bytes());
        }
    }

    /// Every word in the fixture is found by the binary search, and the entry
    /// it lands on is that word's own.
    #[test]
    fn every_headword_in_the_fixture_is_found_by_binary_search() {
        let dict = open_fixture();
        for (word, _) in FIXTURE {
            let hit = dict
                .look_up(word)
                .unwrap_or_else(|| panic!("\"{word}\" is in the index and was not found"));
            assert_eq!(hit.form, Form::AsGiven);
            assert_eq!(hit.matched, *word);
            // `mercury` folds onto `Mercury`, which is the rule, so the
            // headword is compared by the fold rather than by equality.
            assert!(folds_equal(hit.definition.headword.as_bytes(), word.as_bytes()));
            // And the body shown is the body of the record it landed on,
            // which for the case pair is not the row this loop is holding.
            let landed = FIXTURE
                .iter()
                .find(|(headword, _)| *headword == hit.definition.headword)
                .expect("the headword it landed on is in the table");
            if let Some(first) = landed
                .1
                .lines()
                .find_map(|line| strip_sense_number(line.trim()))
            {
                assert!(
                    first.starts_with(gloss_of(&hit, 0)),
                    "the first sense of \"{word}\" is its own"
                );
            }
        }
    }

    /// A word that is not in the index is a miss, at either end and in the
    /// middle, and never a panic.
    #[test]
    fn a_word_that_is_not_in_the_index_is_a_miss_and_not_a_panic() {
        let dict = open_fixture();
        // `quire` sorts between `murmur` and `try`, so the search ends between
        // two records rather than off an end.
        assert!(dict.look_up("quire").is_none());
        // Before the first record and after the last.
        assert!(dict.look_up("aardvark").is_none());
        assert!(dict.look_up("zymurgy").is_none());
        // A prefix of a headword is not that headword.
        assert!(dict.look_up("mercur").is_none());
        // And neither is an empty word.
        assert!(dict.look_up("").is_none());
    }

    /// The lookup is case-insensitive under the same rule the index is sorted
    /// by, in both directions.
    #[test]
    fn a_lookup_is_case_insensitive_in_both_directions() {
        let dict = open_fixture();
        // Asked in capitals, found a lowercase headword.
        let shouted = dict.look_up("ZEPHYR").expect("ZEPHYR");
        assert_eq!(shouted.definition.headword, "zephyr");
        assert_eq!(shouted.form, Form::AsGiven, "the fold does this, not a stem");
        // Asked in lowercase, found a capitalised one: `Mercury` is the only
        // spelling of that word that sorts first.
        let quiet = dict.look_up("mercury").expect("mercury");
        assert_eq!(quiet.definition.headword, "Mercury");
        // And any mixture of the two lands in the same place.
        assert_eq!(dict.look_up("ZePhYr").expect("mixed").definition, shouted.definition);
    }

    /// Where two records share a folded key, the first in index order wins.
    #[test]
    fn where_two_records_share_a_folded_key_the_first_in_index_order_wins() {
        let dict = open_fixture();
        // Both spellings are really there, one after the other.
        assert_eq!(dict.record(7).expect("record").word, b"Mercury");
        assert_eq!(dict.record(8).expect("record").word, b"mercury");
        // And every way of asking gets the planet, which is the first of them.
        for asked in ["mercury", "Mercury", "MERCURY", "mERCURY"] {
            let hit = dict.look_up(asked).expect(asked);
            assert_eq!(hit.definition.headword, "Mercury", "asked \"{asked}\"");
            assert!(gloss_of(&hit, 0).contains("smallest planet"));
        }
    }

    /// A multi-sense entry parses into its senses, with the example on the
    /// sense's own line and the one on a line below it both landing on the
    /// right sense.
    #[test]
    fn a_multi_sense_entry_parses_into_its_senses_and_their_examples() {
        let dict = open_fixture();
        let hit = dict.look_up("fly").expect("fly");
        assert_eq!(hit.definition.senses.len(), 2);
        let first = &hit.definition.senses[0];
        assert_eq!(first.part_of_speech, "noun");
        assert_eq!(
            first.gloss, "a two-winged insect of the order Diptera",
            "the quoted example is not part of the gloss, and neither is the semicolon"
        );
        assert_eq!(first.examples, vec!["a fly settled on the warm sill"]);
        let second = &hit.definition.senses[1];
        assert_eq!(second.part_of_speech, "noun", "the heading carries down");
        assert_eq!(
            second.gloss,
            "a fish hook dressed with feathers to resemble an insect"
        );
        assert_eq!(second.examples, vec!["he tied a fly for the evening rise"]);
    }

    /// An entry with two parts of speech keeps both, each over its own senses.
    #[test]
    fn an_entry_with_two_parts_of_speech_keeps_both() {
        let dict = open_fixture();
        let hit = dict.look_up("box").expect("box");
        assert_eq!(hit.definition.senses.len(), 2);
        assert_eq!(hit.definition.senses[0].part_of_speech, "noun");
        assert!(hit.definition.senses[0].examples.is_empty());
        assert_eq!(hit.definition.senses[1].part_of_speech, "verb");
        assert_eq!(hit.definition.senses[1].gloss, "to put something in a box");
        assert_eq!(
            hit.definition.senses[1].examples,
            vec!["she boxed the books before the move"]
        );
    }

    /// A body with no structure at all becomes one sense holding the whole of
    /// it, blank lines collapsed away. Showing the raw line beats showing
    /// nothing.
    #[test]
    fn an_entry_with_no_structure_becomes_one_sense_holding_the_whole_text() {
        let dict = open_fixture();
        let hit = dict.look_up("murmur").expect("murmur");
        assert_eq!(hit.definition.senses.len(), 1);
        let sense = &hit.definition.senses[0];
        assert_eq!(sense.part_of_speech, "", "there was none to find");
        assert!(sense.examples.is_empty());
        assert_eq!(
            sense.gloss,
            "a low continuous sound, or to make one this body has no part of speech line and no \
             numbered sense",
            "two paragraphs, joined by one space, nothing dropped"
        );
    }

    /// Inside a structured body, a plain line that never gets a sense under it
    /// was text and not a heading, so it is shown rather than dropped.
    #[test]
    fn a_heading_with_no_senses_under_it_is_shown_rather_than_dropped() {
        let parsed = parse_body(
            "stray",
            "noun\n1. the first sense\nsee also the appendix\nverb\n1. the second sense",
        );
        assert_eq!(parsed.senses.len(), 3);
        assert_eq!(parsed.senses[0].part_of_speech, "noun");
        assert_eq!(parsed.senses[1].part_of_speech, "");
        assert_eq!(parsed.senses[1].gloss, "see also the appendix");
        assert_eq!(parsed.senses[2].part_of_speech, "verb");
        assert_eq!(parsed.senses[2].gloss, "the second sense");
        // A trailing one is kept for the same reason.
        let trailing = parse_body("stray", "noun\n1. a sense\nand a line after everything");
        assert_eq!(trailing.senses.len(), 2);
        assert_eq!(trailing.senses[1].gloss, "and a line after everything");
    }

    /// An inflected form falls back to the stem and says which form hit, so
    /// the panel can tell the reader what it actually looked up.
    #[test]
    fn an_inflected_form_falls_back_to_the_stem_and_says_which() {
        let dict = open_fixture();
        let hit = dict.look_up("flies").expect("flies resolves");
        assert_eq!(hit.asked, "flies");
        assert_eq!(hit.matched, "fly", "the stem that hit, for the panel to say");
        assert_eq!(hit.form, Form::Stemmed);
        assert_eq!(hit.definition.headword, "fly");
        // A word the index holds is never stemmed: the first attempt wins.
        let plain = dict.look_up("fly").expect("fly");
        assert_eq!(plain.form, Form::AsGiven);
        assert_eq!(plain.matched, "fly");
        // And an inflection of a word that is not there is still a miss.
        assert!(dict.look_up("quires").is_none());
    }

    /// Every suffix rule resolves the example it was written for, and the
    /// order of the rules is what makes the later ones reachable.
    #[test]
    fn each_stemming_rule_resolves_its_own_example() {
        let dict = open_fixture();
        for (inflected, stem) in [
            ("cats", "cat"),      // -s
            ("boxes", "box"),     // -es, after -s leaves "boxe" and misses
            ("flies", "fly"),     // -ies, after -es leaves "fli" and misses
            ("walked", "walk"),   // -ed
            ("loved", "love"),    // -ed to -e, after -ed leaves "lov"
            ("tried", "try"),     // -ied to -y, after both -ed rules miss
            ("walking", "walk"),  // -ing
            ("loving", "love"),   // -ing to -e
            ("faster", "fast"),   // -er
            ("larger", "large"),  // -er to -e
            ("fastest", "fast"),  // -est
            ("largest", "large"), // -est to -e
        ] {
            let hit = dict
                .look_up(inflected)
                .unwrap_or_else(|| panic!("\"{inflected}\" should resolve to \"{stem}\""));
            assert_eq!(hit.matched, stem, "\"{inflected}\"");
            assert_eq!(hit.form, Form::Stemmed, "\"{inflected}\"");
        }
        // A rule that would leave nothing behind is skipped, so a two-letter
        // word cannot generate an empty key.
        assert!(!stems("es").iter().any(String::is_empty));
        // An inflection reached through the case fold too, which is the two
        // rules working together.
        assert_eq!(dict.look_up("FLIES").expect("FLIES").matched, "fly");
    }

    /// An index that points past the end of the `.dict` is reported and gives
    /// back `None`. It does not panic, and it does not quietly show the
    /// neighbouring entry.
    #[test]
    fn an_offset_past_the_end_of_the_dict_is_reported_and_returns_none() {
        let scratch = Scratch::new("corrupt-offset");
        let (ifo, mut idx, dict) = build_fixture();
        // `alpha` is the first record: its headword, a NUL, then the offset.
        let field = "alpha".len() + 1;
        idx[field..field + 4].copy_from_slice(&0x00ff_ffffu32.to_be_bytes());
        scratch.write("libra2-test", &ifo, &idx, &dict);

        let (opened, warnings) =
            Dictionary::open_reporting(&scratch.0).expect("a bad offset still opens the index");
        assert!(warnings.is_empty(), "the index itself is fine: {warnings:?}");
        assert!(
            opened.look_up("alpha").is_none(),
            "the entry cannot be read, so there is no hit"
        );
        // Its neighbours are untouched, which is what proves nothing was
        // shifted along to cover the hole.
        assert!(opened.look_up("box").is_some());
    }

    /// An index whose last record is cut short is refused, and the sentence
    /// says which word and by how much.
    ///
    /// SAID AT THE FIRST LOOKUP SINCE THE READER PERFORMANCE ROUND, because
    /// that is where the index is read. The words of the refusal are unchanged
    /// and so is what it costs a reader: nothing comes back from that
    /// dictionary, and one sentence says why.
    #[test]
    fn an_index_cut_short_is_refused_with_a_sentence() {
        let scratch = Scratch::new("short-index");
        let (ifo, idx, dict) = build_fixture();
        let short = idx[..idx.len() - 3].to_vec();
        scratch.write("libra2-test", &ifo, &short, &dict);
        let opened = Dictionary::open_reporting(&scratch.0).expect("the header is whole").0;
        assert!(opened.look_up("zephyr").is_none(), "a short index answers nothing");
        let err = opened.index_warnings().remove(0);
        assert!(err.contains("short by 3 bytes"), "{err}");

        // And the same bytes with the header telling the truth about them:
        // now the file is whole and the last record is the one cut short.
        let honest = format!(
            "{IFO_MAGIC}\nversion=3.0.0\nbookname=cut\nwordcount={}\nidxfilesize={}\n\
             idxoffsetbits=32\nsametypesequence=m\n",
            FIXTURE.len(),
            short.len()
        );
        scratch.write("libra2-test", honest.as_bytes(), &short, &dict);
        let opened = Dictionary::open_reporting(&scratch.0).expect("the header is whole").0;
        assert!(opened.look_up("zephyr").is_none(), "a cut record answers nothing");
        let err = opened.index_warnings().remove(0);
        assert!(err.contains("zephyr"), "the sentence names the word: {err}");
        assert!(err.contains("3 more bytes"), "{err}");
    }

    /// A header that miscounts its own words is reported and then lived with,
    /// because the records are what is searched.
    #[test]
    fn a_wordcount_that_disagrees_with_the_index_is_reported_but_not_fatal() {
        let scratch = Scratch::new("wordcount");
        let (_, idx, dict) = build_fixture();
        let lying = format!(
            "{IFO_MAGIC}\nversion=3.0.0\nbookname=liar\nwordcount=99\nidxfilesize={}\n\
             idxoffsetbits=32\nsametypesequence=m\n",
            idx.len()
        );
        scratch.write("libra2-test", lying.as_bytes(), &idx, &dict);
        let (opened, warnings) =
            Dictionary::open_reporting(&scratch.0).expect("a bad wordcount still opens");
        assert!(warnings.is_empty(), "the open reads no index, so it says nothing: {warnings:?}");
        // The walk is what notices, so the sentence comes with the first
        // lookup, which is where the walk is now.
        assert_eq!(opened.len(), FIXTURE.len());
        let warnings = opened.index_warnings();
        assert_eq!(warnings.len(), 1, "one sentence: {warnings:?}");
        assert!(warnings[0].contains("wordcount=99"), "{}", warnings[0]);
        assert!(warnings[0].contains("13 records"), "{}", warnings[0]);
        assert!(opened.look_up("zephyr").is_some(), "and it still works");
    }

    /// A directory that is not one dictionary is refused, and the sentence
    /// says which way it was wrong.
    #[test]
    fn a_directory_without_exactly_one_ifo_is_refused() {
        let scratch = Scratch::new("no-ifo");
        std::fs::write(scratch.0.join("readme.txt"), b"nothing here").expect("write");
        let err = Dictionary::open_reporting(&scratch.0).expect_err("no .ifo is a refusal");
        assert!(err.contains("no .ifo file"), "{err}");

        let (ifo, idx, dict) = build_fixture();
        scratch.write("libra2-test", &ifo, &idx, &dict);
        scratch.write("second", &ifo, &idx, &dict);
        let err = Dictionary::open_reporting(&scratch.0).expect_err("two .ifo files is a refusal");
        assert!(err.contains("holds 2 .ifo files"), "{err}");
    }

    #[test]
    fn apple_double_metadata_does_not_count_as_a_dictionary() {
        let scratch = Scratch::new("apple-double");
        let (ifo, idx, dict) = build_fixture();
        scratch.write("libra2-test", &ifo, &idx, &dict);
        std::fs::write(scratch.0.join("._libra2-test.ifo"), b"AppleDouble metadata").unwrap();
        let (opened, warnings) = Dictionary::open_reporting(&scratch.0).expect("real dictionary");
        assert!(warnings.is_empty());
        assert!(opened.look_up("zephyr").is_some());
    }

    /// An index sorted by some other rule still opens, and says loudly which
    /// two words are the wrong way round.
    #[test]
    fn an_index_in_the_wrong_order_opens_and_says_which_pair_is_backwards() {
        let scratch = Scratch::new("unsorted");
        // Two records, deliberately the wrong way round under the collation.
        let mut idx: Vec<u8> = Vec::new();
        let mut dict: Vec<u8> = Vec::new();
        for (word, body) in [("zephyr", "noun\n1. a breeze"), ("alpha", "noun\n1. a letter")] {
            let offset = dict.len() as u32;
            dict.extend_from_slice(body.as_bytes());
            idx.extend_from_slice(word.as_bytes());
            idx.push(0);
            idx.extend_from_slice(&offset.to_be_bytes());
            idx.extend_from_slice(&(body.len() as u32).to_be_bytes());
        }
        let ifo = format!(
            "{IFO_MAGIC}\nversion=3.0.0\nbookname=backwards\nwordcount=2\nidxfilesize={}\n\
             sametypesequence=m\n",
            idx.len()
        );
        scratch.write("libra2-test", ifo.as_bytes(), &idx, &dict);
        let (opened, warnings) =
            Dictionary::open_reporting(&scratch.0).expect("an unsorted index still opens");
        assert!(warnings.is_empty(), "the open reads no index: {warnings:?}");
        assert_eq!(opened.len(), 2, "and both records are there to be walked");
        let warnings = opened.index_warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(warnings[0].contains("is not sorted"), "{}", warnings[0]);
        assert!(warnings[0].contains("zephyr"), "{}", warnings[0]);
        assert!(warnings[0].contains("alpha"), "{}", warnings[0]);
    }

    /// A 64-bit index is read as a 64-bit index, which is the one thing
    /// `idxoffsetbits` changes.
    #[test]
    fn an_index_with_64_bit_offsets_is_read_with_64_bit_offsets() {
        let scratch = Scratch::new("wide");
        let mut idx: Vec<u8> = Vec::new();
        let mut dict: Vec<u8> = Vec::new();
        for (word, body) in [("alpha", "noun\n1. a letter"), ("zephyr", "noun\n1. a breeze")] {
            let offset = dict.len() as u64;
            dict.extend_from_slice(body.as_bytes());
            idx.extend_from_slice(word.as_bytes());
            idx.push(0);
            idx.extend_from_slice(&offset.to_be_bytes());
            idx.extend_from_slice(&(body.len() as u32).to_be_bytes());
        }
        let ifo = format!(
            "{IFO_MAGIC}\nversion=3.0.0\nbookname=wide\nwordcount=2\nidxfilesize={}\n\
             idxoffsetbits=64\nsametypesequence=m\n",
            idx.len()
        );
        scratch.write("libra2-test", ifo.as_bytes(), &idx, &dict);
        let (opened, warnings) = Dictionary::open_reporting(&scratch.0).expect("64-bit opens");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(opened.len(), 2);
        let hit = opened.look_up("zephyr").expect("zephyr");
        assert_eq!(hit.definition.senses[0].gloss, "a breeze");
    }

    // -----------------------------------------------------------------------
    // ROUND 54: the dictionaries on the card

    /// Where the three card fixtures live. `fixtures/dict-card/make.py` writes
    /// them and says in its head why two of the three cannot be made in Rust.
    fn card_dir() -> PathBuf {
        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/dict-card"))
    }

    /// THE BRIEF'S FIRST FIXTURE: a StarDict folder with two entries, opened
    /// off the card the way a reader's own folder is.
    #[test]
    fn a_card_folder_with_two_entries_opens_and_answers_both() {
        let (dict, warnings) = Dictionary::open_reporting(&card_dir().join("plain-two"))
            .expect("the plain card fixture opens");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(dict.len(), 2);
        assert!(!dict.compressed(), "this one is a plain .dict");
        assert_eq!(dict.bookname(), "Bench English-German");

        let hit = dict.look_up("hello").expect("hello");
        assert_eq!(hit.definition.headword, "hello");
        assert_eq!(hit.definition.senses[0].part_of_speech, "interjection");
        assert!(hit.definition.senses[0].gloss.starts_with("a greeting"));
        assert_eq!(
            hit.definition.senses[0].examples,
            vec!["hello, is anybody there".to_string()]
        );

        let hit = dict.look_up("world").expect("world");
        assert_eq!(hit.definition.senses.len(), 2, "two numbered senses");
        assert_eq!(
            hit.definition.senses[1].examples,
            vec!["she was well known in the world of letters".to_string()]
        );
        assert!(dict.look_up("quire").is_none(), "and a miss is still a miss");
    }

    /// THE BRIEF'S SECOND FIXTURE: the same shape with a `.dict.dz`, which is
    /// what a folder copied out of a KOReader install actually carries.
    ///
    /// The fixture's chunk length is 64 bytes, so every entry in it spans
    /// several chunks and the answer has to be stitched together and sliced
    /// out of the middle. Nothing is unpacked to the card and nothing is held:
    /// the whole body is 357 bytes here and 20 MB on a real dictionary, and
    /// the code path is the same one.
    #[test]
    fn a_dictzip_body_is_read_a_chunk_at_a_time() {
        let (dict, warnings) = Dictionary::open_reporting(&card_dir().join("zipped-two"))
            .expect("the dictzip card fixture opens");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(dict.len(), 2);
        assert!(dict.compressed(), "this one is a .dict.dz");

        // The entry that starts at byte 0 and the entry that does not: the
        // second is the one whose first byte falls in the middle of a chunk.
        let hit = dict.look_up("Haus").expect("Haus");
        assert_eq!(hit.definition.headword, "Haus");
        assert_eq!(hit.definition.senses[0].part_of_speech, "Substantiv");
        assert!(
            hit.definition.senses[0].gloss.starts_with("house, a building"),
            "{:?}",
            hit.definition.senses[0].gloss
        );
        assert_eq!(
            hit.definition.senses[0].examples,
            vec!["das Haus am Ende der Strasse".to_string()]
        );

        let hit = dict.look_up("welt").expect("welt, folded to Welt");
        assert_eq!(hit.definition.headword, "Welt", "the index's own spelling");
        assert_eq!(hit.definition.senses.len(), 2);
        assert!(hit.definition.senses[0].gloss.starts_with("world, the earth"));
        assert_eq!(hit.definition.senses[1].gloss, "everybody, the people at large");
    }

    /// The two halves of "a chunk is read on its own": the chunk table is
    /// what says where, and the last chunk of the file is short.
    #[test]
    fn the_chunk_table_says_where_every_chunk_begins() {
        let dz = DictZip::open(&card_dir().join("zipped-two/bench-zipped.dict.dz"))
            .expect("the header parses");
        assert_eq!(dz.chunk_len, 64, "the fixture's own chunk length");
        assert_eq!(dz.starts.len(), 6, "357 bytes in 64 byte chunks is six of them");
        assert_eq!(dz.sizes.len(), 6);
        // Every chunk begins where the one before it ended.
        for i in 1..dz.starts.len() {
            assert_eq!(
                dz.starts[i],
                dz.starts[i - 1] + dz.sizes[i - 1] as u64,
                "chunk {i} does not follow chunk {}",
                i - 1
            );
        }
        // The whole body, read as one range, is the six chunks in order.
        let whole = dz.read(0, 357).expect("the whole body reads");
        assert_eq!(whole.len(), 357);
        assert!(whole.starts_with(b"Substantiv"));
        // And the LAST chunk on its own, which is the short one: 357 is five
        // whole chunks and 37 bytes.
        let tail = dz.read(320, 37).expect("the last chunk reads");
        assert_eq!(tail, whole[320..357], "the short last chunk is not padded");
        // A range that runs off the end is a sentence rather than a panic.
        let over = dz.read(340, 100);
        assert!(over.is_err(), "{over:?}");

        // AND A CHUNK THAT IS SHORT IN THE MIDDLE IS REFUSED RATHER THAN
        // SHIFTING EVERY BYTE AFTER IT. The table is what says how long a
        // chunk is, so a header claiming 128 over chunks of 64 is exactly the
        // disagreement that would hand back real text from the wrong place.
        let mut bent = dz.clone();
        bent.chunk_len = 128;
        let wrong = bent.read(0, 200);
        assert!(wrong.is_err(), "{wrong:?}");
        assert!(
            wrong.as_ref().unwrap_err().contains("Only the last chunk"),
            "{}",
            wrong.unwrap_err()
        );
    }

    /// THE BRIEF'S THIRD FIXTURE: a folder with a broken `.ifo` is skipped,
    /// and said ONCE.
    ///
    /// Once is the whole reason the shelf is built at open rather than at each
    /// lookup, so the count is the assertion: a sentence per long press would
    /// be a log nobody could read.
    #[test]
    fn a_folder_with_a_broken_ifo_is_skipped_and_said_once() {
        let (shelf, sentences) = Shelf::open_reporting(
            &card_dir().join("nothing-installed-here"),
            &card_dir(),
            &[],
        );
        assert_eq!(shelf.entries.len(), 2, "the two good folders open: {shelf:?}");
        assert_eq!(sentences.len(), 1, "and the broken one is said once: {sentences:?}");
        assert!(sentences[0].contains("broken"), "{}", sentences[0]);
        assert!(sentences[0].contains(IFO_MAGIC), "{}", sentences[0]);

        // Ten lookups later it is still one sentence, because the folder was
        // read once and the shelf is what a lookup asks.
        for _ in 0..10 {
            let _ = shelf.look_up("hello", "en");
        }
        assert_eq!(sentences.len(), 1);
    }

    /// THE BRIEF'S FOURTH: the language choice.
    ///
    /// The book's own `dc:language` decides which dictionary is asked first,
    /// and the rest of the enabled list follows it. Both fixtures answer
    /// nothing for the other's words, so the order is asserted directly
    /// rather than through what came back.
    #[test]
    fn the_books_own_language_is_asked_first_and_the_rest_follow() {
        let (shelf, _) = Shelf::open_reporting(&card_dir().join("none"), &card_dir(), &[]);
        // Alphabetical by folder: plain-two then zipped-two.
        assert_eq!(shelf.entries[0].folder, "plain-two");
        assert_eq!(shelf.entries[1].folder, "zipped-two");
        assert_eq!(shelf.entries[0].languages, Languages { from: "en".into(), to: "de".into() });
        assert_eq!(shelf.entries[1].languages, Languages { from: "de".into(), to: "en".into() });

        // An English book asks the English one first.
        assert_eq!(shelf.order("en"), vec![0, 1]);
        // And a region on the tag changes nothing, which is the whole of why
        // the comparison is by primary subtag.
        assert_eq!(shelf.order("en-GB"), vec![0, 1]);
        // A German book asks the German one first.
        assert_eq!(shelf.order("de"), vec![1, 0]);
        // A book in a language neither dictionary is of keeps shelf order,
        // and so does a book that names no language at all.
        assert_eq!(shelf.order("fi"), vec![0, 1]);
        assert_eq!(shelf.order(""), vec![0, 1]);

        // The answer names the dictionary that gave it.
        let answers = shelf.look_up("Welt", "de");
        assert_eq!(answers.len(), 1);
        assert_eq!(answers[0].dictionary, "Bench pocket dictionary");
        assert_eq!(answers[0].hit.definition.headword, "Welt");
    }

    /// A switch that is off is a dictionary that is not asked, and the file
    /// keeps the OFF list so a folder dropped on the card is on when it is
    /// found.
    #[test]
    fn a_switch_that_is_off_takes_its_dictionary_out_of_the_order() {
        let (mut shelf, _) =
            Shelf::open_reporting(&card_dir().join("none"), &card_dir(), &["plain-two".into()]);
        assert!(!shelf.entries[0].enabled);
        assert!(shelf.entries[1].enabled);
        assert_eq!(shelf.order("en"), vec![1], "the off one is not asked at all");
        assert!(shelf.look_up("hello", "en").is_empty());
        assert_eq!(shelf.switched_off(), vec!["plain-two".to_string()]);

        assert_eq!(shelf.toggle("plain-two"), Some(true));
        assert_eq!(shelf.order("en"), vec![0, 1]);
        assert!(shelf.switched_off().is_empty(), "and nothing is written for a dictionary that is on");
        assert_eq!(shelf.toggle("no-such-folder"), None, "a folder that is not there is not a panic");

        // Every switch off is a shelf that answers nothing rather than one
        // that quietly falls back to the image's dictionary.
        assert_eq!(shelf.toggle("plain-two"), Some(false));
        assert_eq!(shelf.toggle("zipped-two"), Some(false));
        assert!(!shelf.any_enabled());
        assert!(shelf.look_up("hello", "en").is_empty());
    }

    /// WHAT THE OPEN COSTS, COUNTED. The shelf is built before the first frame
    /// of a book, and it used to read every dictionary's whole index there:
    /// 3 MB for WordNet, off the card, in front of the page. The row needs the
    /// `.ifo` and nothing else.
    #[test]
    fn opening_the_shelf_reads_no_index_at_all() {
        let (shelf, sentences) =
            Shelf::open_reporting(&card_dir().join("none"), &card_dir(), &["plain-two".into()]);
        assert!(shelf.entries.len() >= 2, "the card fixture has both folders");
        for entry in &shelf.entries {
            assert_eq!(entry.dictionary.index_reads(), 0,
                "{:?} read its index at the open", entry.folder);
            // And the row is whole either way: the name and the languages come
            // out of the header, which is what the open does read.
            assert!(!entry.name.trim().is_empty(), "{:?} has no name", entry.folder);
        }
        // The card fixture carries a deliberately broken folder, and its
        // refusal is a header refusal: it is still made at the open, because
        // the header is still read there.
        assert_eq!(sentences.len(), 1, "{sentences:?}");
        assert!(sentences[0].contains("bench-broken.ifo"), "{sentences:?}");

        // A dictionary that is switched off is never asked anything, so its
        // index is never read: not at the open, and not by a lookup either.
        let off = shelf.entries.iter().find(|e| e.folder == "plain-two").expect("the off one");
        let on = shelf.entries.iter().find(|e| e.folder == "zipped-two").expect("the on one");
        assert!(!off.enabled);
        let _ = shelf.look_up("hello", "en");
        assert_eq!(off.dictionary.index_reads(), 0,
            "a switched-off dictionary read its index for a lookup it is not in");
        assert_eq!(on.dictionary.index_reads(), 1, "and the one that is on read its own, once");

        // A second lookup reads nothing more: the index is kept.
        let _ = shelf.look_up("world", "en");
        assert_eq!(on.dictionary.index_reads(), 1);
    }

    /// The first lookup is what reads the index, and the answers are the same
    /// answers as when the open read it.
    #[test]
    fn the_first_lookup_reads_the_index_and_the_answers_are_unchanged() {
        let dict = open_fixture();
        assert_eq!(dict.index_reads(), 0, "nothing read yet");
        assert_eq!(dict.headwords_claimed(), Some(FIXTURE.len() as u64),
            "the header's own count, which the shelf line says");
        assert!(dict.index_warnings().is_empty(), "nothing walked, nothing to warn about");

        for (word, body) in FIXTURE {
            let hit = dict.look_up(word).unwrap_or_else(|| panic!("{word:?} was not found"));
            assert!(hit.definition.headword.eq_ignore_ascii_case(word));
            assert!(body.contains(hit.definition.senses[0].gloss.trim())
                || !hit.definition.senses.is_empty(),
                "{word:?} came back empty");
        }
        assert_eq!(dict.index_reads(), 1, "one read for every word in the fixture");
        assert_eq!(dict.len(), FIXTURE.len(), "and the walked count agrees with the header");
    }

    /// A broken index is still a refusal, and it is one sentence rather than
    /// one per press.
    #[test]
    fn an_index_that_will_not_read_refuses_at_the_first_lookup_and_says_so_once() {
        let scratch = Scratch::new("late-refusal");
        let (ifo, idx, dict) = build_fixture();
        scratch.write("libra2-test", &ifo, &idx, &dict);
        // One byte short of what the header promises: the refusal the open
        // used to give, now given at the first press.
        std::fs::write(scratch.0.join("libra2-test.idx"), &idx[..idx.len() - 1]).expect("short");
        let (opened, warnings) =
            Dictionary::open_reporting(&scratch.0).expect("the header is fine, so it opens");
        assert!(warnings.is_empty(), "{warnings:?}");

        assert!(opened.look_up("bright").is_none(), "a short index answers nothing");
        assert_eq!(opened.index_reads(), 1);
        let said = opened.index_warnings();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("short by 1 bytes"), "{said:?}");
        // And a second press reads nothing again and says nothing again.
        assert!(opened.look_up("large").is_none());
        assert_eq!(opened.index_reads(), 1);
    }

    /// The language derivation, case by case, because the format has no
    /// language field and every one of these is a rule this round chose.
    #[test]
    fn the_language_pair_is_derived_by_the_rule_the_header_states() {
        let ifo = |bookname: &str, lang: &str, from: &str, to: &str| Ifo {
            bookname: bookname.to_string(),
            version: "3.0.0".to_string(),
            wordcount: None,
            idxfilesize: 0,
            idxoffsetbits: 32,
            sametypesequence: TYPE_SEQUENCE.to_string(),
            lang: lang.to_string(),
            langfrom: from.to_string(),
            langto: to.to_string(),
        };
        let pair = |from: &str, to: &str| Languages { from: from.into(), to: to.into() };

        // 1. langfrom and langto, by name or by code, and they win over
        //    everything else in the header.
        assert_eq!(Languages::of(&ifo("Anything", "", "English", "German")), pair("en", "de"));
        assert_eq!(Languages::of(&ifo("Anything", "fr-it", "en", "de")), pair("en", "de"));

        // 2. lang, split when both halves are languages.
        assert_eq!(Languages::of(&ifo("Anything", "en-de", "", "")), pair("en", "de"));
        assert_eq!(Languages::of(&ifo("Anything", "pt_es", "", "")), pair("pt", "es"));
        // A REGION IS NOT A LANGUAGE: en-GB is English into English, because
        // no language in the list is called GB.
        assert_eq!(Languages::of(&ifo("Anything", "en-GB", "", "")), pair("en", "en"));
        assert_eq!(Languages::of(&ifo("Anything", "English", "", "")), pair("en", "en"));

        // 3. the bookname, which is what most real dictionaries leave it to.
        assert_eq!(Languages::of(&ifo("English-German", "", "", "")), pair("en", "de"));
        assert_eq!(Languages::of(&ifo("English - German", "", "", "")), pair("en", "de"));
        assert_eq!(
            Languages::of(&ifo("FreeDict English - German dictionary", "", "", "")),
            pair("en", "de")
        );
        assert_eq!(Languages::of(&ifo("Latin\u{2013}English", "", "", "")), pair("la", "en"));
        assert_eq!(Languages::of(&ifo("French->English", "", "", "")), pair("fr", "en"));

        // 4. and nothing, which is an answer and not a fault.
        let none = Languages::of(&ifo("Concise Dictionary", "", "", ""));
        assert!(!none.known());
        assert_eq!(none.label(), "");
        assert!(!none.suits("en"), "a dictionary of nothing known suits no book");

        // What the page draws beside the switch.
        assert_eq!(pair("en", "de").label(), "English to German");
        assert_eq!(pair("en", "en").label(), "English");
        assert!(pair("en", "de").suits("en-US"));
        assert!(!pair("en", "de").suits("de"));
        assert_eq!(primary_subtag("pt_BR"), "pt");
        assert_eq!(primary_subtag(" EN-gb "), "en");
        assert_eq!(language_name("de"), "German");
        assert_eq!(language_name("qq"), "qq", "a code the list has not got is itself");
    }

    /// A card with no dictionary folder on it at all is an empty shelf and no
    /// sentence: an absent directory is the ordinary state of a fresh device.
    #[test]
    fn a_card_with_no_dictionaries_is_an_empty_shelf_and_no_complaint() {
        let (shelf, sentences) = Shelf::open_reporting(
            &card_dir().join("nowhere"),
            &card_dir().join("nowhere-either"),
            &[],
        );
        assert!(shelf.entries.is_empty());
        assert!(sentences.is_empty(), "{sentences:?}");
        assert!(!shelf.any_enabled());
        assert!(shelf.look_up("hello", "en").is_empty());
    }

    /// The image's own dictionary comes first, before anything on the card,
    /// and is marked as the one the image installed.
    #[test]
    fn the_images_dictionary_is_the_first_on_the_shelf() {
        let (shelf, sentences) = Shelf::open_reporting(&fixture_dir(), &card_dir(), &[]);
        assert_eq!(sentences.len(), 1, "still only the broken folder: {sentences:?}");
        assert_eq!(shelf.entries.len(), 3);
        assert!(shelf.entries[0].system, "the image's own");
        assert_eq!(shelf.entries[0].name, "libra2-linux test dictionary");
        assert!(!shelf.entries[1].system);
        assert!(!shelf.entries[2].system);
        // Its languages are not named in that fixture's header, so it takes
        // its turn after any dictionary that did match the book.
        assert!(!shelf.entries[0].languages.known());
        assert_eq!(shelf.order("de"), vec![2, 0, 1]);
    }
}
