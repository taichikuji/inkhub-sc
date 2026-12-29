//! A zip file read the way a book has to be read: from the end, in pieces.
//!
//! An EPUB is a zip, and everything the library needs to know about a book -
//! its title, its author, the series it belongs to - lives in an XML file of
//! two or three kilobytes near the front of it. The book itself can be forty
//! or fifty megabytes of chapters and cover art, and it sits on a class-4
//! microSD card behind a vfat driver. So the one thing this module must never
//! do is read a whole file to get a small member out of it, and every choice
//! below follows from that.
//!
//! The reading order is the format's own. A zip is a catalogue with the pages
//! in front of it: the end-of-central-directory record is the last thing in
//! the file, it says where the central directory begins, and the central
//! directory says where each member's bytes are. So [`Archive::open`] reads
//! the tail of the file, walks backwards until it finds that record, reads the
//! catalogue and stops. The tail is at most 64 KB and the catalogue of a book
//! is a few hundred bytes, so opening a fifty megabyte novel touches about
//! sixty-five kilobytes of it and no chapter at all. [`Archive::read`] then
//! seeks straight to one member and reads only that member's packed bytes.
//!
//! # What this deliberately is not
//!
//! It is not a zip WRITER. Nothing here creates an archive, and the library
//! never needs to.
//!
//! It does not read ZIP64. A zip64 archive is a different set of records
//! bolted on beside the ones below, and a reader that half-understands it
//! reports a member at the wrong offset and hands back rubbish that looks
//! like data. So the sentinel values that mean "look in the zip64 record
//! instead" are treated as a hard error that says so by name. A book that
//! large is not a book, and a reader who somehow has one deserves to be told
//! why it will not open rather than shown an empty shelf.
//!
//! It does not decrypt. An encrypted member cannot be inflated, so an archive
//! carrying one is refused at open, with the member named.
//!
//! It does not check CRCs. The check would cost a second pass over the bytes
//! for a guarantee we already get for free in the only way that matters: a
//! member whose bytes are damaged does not inflate, and the inflater says
//! where it stopped. Verifying the checksum of a chapter we are not reading
//! would be work spent on a question nobody asked.
//!
//! # Why the inflater is here rather than a crate
//!
//! The rule in this repository is to use what exists rather than rebuild it,
//! and this is one of the two places it gives way. `libra2-ui/src/png.rs` states the
//! same reason from the other side: the shipped binary is statically linked
//! musl for an armv7 device with 509 MB of RAM, `Cargo.lock` is a list of
//! things that must be on the glass, and RFC 1951 decoding is four hundred
//! lines of arithmetic with no I/O and no allocation policy of its own. The
//! encoder over there writes stored blocks so it needs no compressor; this
//! side has to read whatever a publisher's tool produced, which in practice
//! is dynamic Huffman for every member of every EPUB, so all three block
//! types are implemented and none of them is a stub.
//!
//! # The rule about malformed input
//!
//! Every byte read here came off a removable card that may have been written
//! by anything, unplugged mid-write, or filled with something that is not a
//! zip at all. So nothing in this module panics on file content: there is no
//! `unwrap`, no direct slice index on a length that came out of the file, and
//! no arithmetic that can wrap into a plausible offset. Every fault is an
//! `Err` whose text names the file and says what was wrong with it, because
//! the only place a reader will ever see it is a log line.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

/// One entry of the central directory.
///
/// The four numbers are what the catalogue claims, not what has been checked:
/// `offset` has not been visited, and `size` is the archive's own promise
/// about a member nobody has inflated yet. [`Archive::read`] is where those
/// claims are tested against the bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The member's name, with `/` separators, exactly as the archive spells
    /// it. Never rewritten, never normalised: the caller looks entries up by
    /// the name an OPF file gave it, and any tidying here would break that
    /// match.
    ///
    /// A name ending in `/` is a folder. Zip has no directories, only names,
    /// and a tool recording an empty folder writes a zero-length member whose
    /// name ends in a slash. Those rows stay in the listing, because leaving
    /// them out would be this module deciding what its caller finds
    /// interesting; anything walking for content skips them on that slash.
    pub name: String,
    /// 0 for stored and 8 for deflated. Anything else is a compression method
    /// this reader has no decoder for, and it is refused by name when read.
    pub method: u16,
    /// The compressed size, which is how many bytes to read off the card.
    pub packed: u64,
    /// The uncompressed size the archive declares, which is both the buffer
    /// to expect and the bound the inflater is held to.
    pub size: u64,
    /// Where the member's LOCAL header starts, which is not where its data
    /// starts: the local header carries its own copy of the name and its own
    /// extra field, and both have to be stepped over first.
    pub offset: u64,
}

/// A zip file's catalogue, read once and kept.
///
/// The archive holds no open file descriptor, which is why [`Archive::read`]
/// asks for the path again rather than remembering it. The card these books
/// live on can be pulled out of the side of the device at any moment, and it
/// is also handed to a host over USB, at which point every descriptor into it
/// is a reason the unmount fails. A catalogue is a few hundred bytes of names
/// worth keeping in memory for a whole session; the handle that produced it
/// is not worth holding for a second longer than one read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Archive {
    entries: Vec<Entry>,
}

/// The end-of-central-directory record, before its comment.
const EOCD_LEN: usize = 22;

/// How far back from the end of the file that record can possibly be.
///
/// This bound is the format's own arithmetic rather than a guess we could
/// tune: the record is 22 bytes and its last field is the length of a trailing
/// comment, which is a `u16` and so cannot exceed 65,535. Nothing legal can
/// put the signature further from the end than the two added together, so a
/// scan that reaches this far and finds nothing has proved the record is not
/// there rather than merely failed to look hard enough.
const SCAN_BACK: u64 = EOCD_LEN as u64 + 65_535;

const EOCD_SIG: u32 = 0x0605_4b50;
const CENTRAL_SIG: u32 = 0x0201_4b50;
const LOCAL_SIG: u32 = 0x0403_4b50;

/// The fixed part of a central directory header, before its name.
const CENTRAL_LEN: usize = 46;

/// The fixed part of a local file header, before its name.
const LOCAL_LEN: usize = 30;

/// The value a 16-bit field takes when the real one lives in a zip64 record.
const Z64_16: u16 = 0xFFFF;

/// The value a 32-bit field takes when the real one lives in a zip64 record.
const Z64_32: u32 = 0xFFFF_FFFF;

impl Archive {
    /// Read the central directory of the zip at `path`.
    ///
    /// Two seeks and two short reads: the tail of the file to find the
    /// catalogue, then the catalogue itself. No member's data is touched, so
    /// the cost of opening a book is the same whether the book is five
    /// kilobytes or fifty megabytes.
    pub fn open(path: &Path) -> Result<Archive, String> {
        let mut file = File::open(path)
            .map_err(|e| format!("{}: cannot be opened: {e}.", path.display()))?;
        let len = file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("{}: its length cannot be found: {e}.", path.display()))?;
        if len < EOCD_LEN as u64 {
            return Err(format!(
                "{}: it is {len} bytes long, which is too short to be a zip file at all.",
                path.display()
            ));
        }

        let tail_len = len.min(SCAN_BACK);
        let tail_at = len - tail_len;
        let tail = read_at(&mut file, path, tail_at, tail_len as usize)?;
        let eocd = find_eocd(&tail).ok_or_else(|| {
            format!(
                "{}: there is no end of central directory record in its last {tail_len} bytes, \
                 so it is either not a zip file or it has been truncated.",
                path.display()
            )
        })?;
        let rec = &tail[eocd..];

        let this_disk = u16_at(rec, 4, path)?;
        let cd_disk = u16_at(rec, 6, path)?;
        let here = u16_at(rec, 8, path)?;
        let total = u16_at(rec, 10, path)?;
        let cd_size = u32_at(rec, 12, path)?;
        let cd_at = u32_at(rec, 16, path)?;

        if total == Z64_16 || here == Z64_16 || cd_size == Z64_32 || cd_at == Z64_32 {
            return Err(zip64(path, "its end of central directory record"));
        }
        if this_disk != 0 || cd_disk != 0 {
            return Err(format!(
                "{}: it says it is disk {} of an archive split across several, and a split \
                 archive cannot be read from one file.",
                path.display(),
                this_disk as u32 + 1
            ));
        }
        if here != total {
            return Err(format!(
                "{}: its end of central directory record says the catalogue holds {here} entries \
                 in one place and {total} in the other, so the two counts disagree.",
                path.display()
            ));
        }
        let cd_end = cd_at as u64 + cd_size as u64;
        if cd_end > len {
            return Err(format!(
                "{}: it puts its central directory at byte {cd_at} and says it runs to byte \
                 {cd_end}, which is past the end of a file of {len} bytes.",
                path.display()
            ));
        }

        let cd = read_at(&mut file, path, cd_at as u64, cd_size as usize)?;
        let mut entries = Vec::with_capacity(total as usize);
        let mut at = 0usize;
        for n in 0..total {
            let (entry, next) = central_entry(&cd, at, n, path)?;
            entries.push(entry);
            at = next;
        }
        Ok(Archive { entries })
    }

    /// Every member the catalogue lists, in the order the archive lists them.
    ///
    /// The order is kept because it is information: an EPUB is required to
    /// begin with an uncompressed `mimetype` member, and a caller checking
    /// that a file really is a book looks at the first row.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entry with this exact name, or none.
    ///
    /// Exact, and therefore case sensitive, even though the card underneath is
    /// not. The names being matched here come out of an OPF file that names
    /// its own members, so a match is the archive agreeing with itself; a
    /// lookup that had to guess at case would be papering over a book whose
    /// manifest is wrong, and quietly opening the wrong member is worse than
    /// saying so.
    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.name == name)
    }

    /// This entry's bytes, inflated if it is deflated.
    ///
    /// The path is passed again rather than held, for the reason on
    /// [`Archive`]. It must be the same file the catalogue came from: the
    /// local header signature is checked before anything is read, so a stale
    /// entry against a changed file gives an error rather than a slice of
    /// somebody else's chapter.
    ///
    /// The local header's name and extra field are stepped over by their own
    /// lengths and not by the central directory's. The two are allowed to
    /// differ, and in practice do: writers pad the local extra field to align
    /// data on a boundary and leave the central copy alone. Trusting the
    /// wrong one lands a few bytes into the deflate stream, which fails in a
    /// way that looks like corruption rather than like a bug here.
    pub fn read(&self, path: &Path, entry: &Entry) -> Result<Vec<u8>, String> {
        let mut file = File::open(path)
            .map_err(|e| format!("{}: cannot be opened: {e}.", path.display()))?;
        let len = file
            .seek(SeekFrom::End(0))
            .map_err(|e| format!("{}: its length cannot be found: {e}.", path.display()))?;

        let head = read_at(&mut file, path, entry.offset, LOCAL_LEN)?;
        if u32_at(&head, 0, path)? != LOCAL_SIG {
            return Err(format!(
                "{}: the member {} should start at byte {}, and what is there is not a local \
                 file header, so the archive does not agree with its own catalogue.",
                path.display(),
                entry.name,
                entry.offset
            ));
        }
        let name_len = u16_at(&head, 26, path)? as u64;
        let extra_len = u16_at(&head, 28, path)? as u64;
        let data_at = entry.offset + LOCAL_LEN as u64 + name_len + extra_len;

        // Checked before the buffer is made rather than after it is filled: a
        // damaged catalogue entry can claim four gigabytes, and on a device
        // with 509 MB of RAM the allocation is the failure, not the read.
        if data_at + entry.packed > len {
            return Err(format!(
                "{}: the member {} says its {} bytes of data start at byte {data_at}, which runs \
                 past the end of a file of {len} bytes.",
                path.display(),
                entry.name,
                entry.packed
            ));
        }

        let packed = usize::try_from(entry.packed).map_err(|_| {
            format!(
                "{}: the member {} claims {} compressed bytes, which is more than this device \
                 can hold in memory.",
                path.display(),
                entry.name,
                entry.packed
            )
        })?;
        let raw = read_at(&mut file, path, data_at, packed)?;

        let size = usize::try_from(entry.size).map_err(|_| {
            format!(
                "{}: the member {} claims {} bytes when uncompressed, which is more than this \
                 device can hold in memory.",
                path.display(),
                entry.name,
                entry.size
            )
        })?;

        let out = match entry.method {
            0 => raw,
            8 => inflate(&raw, size).map_err(|e| {
                format!("{}: the member {} will not inflate: {e}", path.display(), entry.name)
            })?,
            other => {
                return Err(format!(
                    "{}: the member {} is stored with compression method {other}, and this \
                     reader understands only method 0 (stored) and method 8 (deflated).",
                    path.display(),
                    entry.name
                ))
            }
        };
        if out.len() != size {
            return Err(format!(
                "{}: the member {} was declared as {size} bytes and came to {}, so the archive \
                 and its contents disagree.",
                path.display(),
                entry.name,
                out.len()
            ));
        }
        Ok(out)
    }
}

/// The error text for every field that has been handed over to zip64.
///
/// One sentence in one place, because the whole point of the check is that a
/// reader in a log can tell this apart from corruption: the file is fine, it
/// is simply written in a dialect this reader does not read.
fn zip64(path: &Path, what: &str) -> String {
    format!(
        "{}: {what} carries the zip64 marker, so this is a zip64 archive, and this reader does \
         not read zip64.",
        path.display()
    )
}

/// Walk backwards to the end-of-central-directory record.
///
/// The signature alone is not enough to identify it: four bytes of compressed
/// data land on that value often enough to matter, and a false match sends the
/// whole open somewhere arbitrary. So a candidate is only accepted when its
/// comment length accounts for exactly the bytes after it, which is a property
/// only the real record can have, since nothing at all follows the comment.
fn find_eocd(tail: &[u8]) -> Option<usize> {
    let mut i = tail.len().checked_sub(EOCD_LEN)?;
    loop {
        let rec = tail.get(i..)?;
        if rec.len() >= EOCD_LEN
            && u32::from_le_bytes([rec[0], rec[1], rec[2], rec[3]]) == EOCD_SIG
        {
            let comment = u16::from_le_bytes([rec[20], rec[21]]) as usize;
            if EOCD_LEN + comment == rec.len() {
                return Some(i);
            }
        }
        if i == 0 {
            return None;
        }
        i -= 1;
    }
}

/// Parse one central directory header, returning it and where the next begins.
fn central_entry(cd: &[u8], at: usize, n: u16, path: &Path) -> Result<(Entry, usize), String> {
    let head = cd.get(at..at + CENTRAL_LEN).ok_or_else(|| {
        format!(
            "{}: its central directory ends in the middle of entry {}, so the catalogue is \
             truncated.",
            path.display(),
            n as u32 + 1
        )
    })?;
    if u32_at(head, 0, path)? != CENTRAL_SIG {
        return Err(format!(
            "{}: entry {} of its central directory does not start with a central directory \
             header, so the catalogue is damaged.",
            path.display(),
            n as u32 + 1
        ));
    }

    let flags = u16_at(head, 8, path)?;
    let method = u16_at(head, 10, path)?;
    let packed = u32_at(head, 20, path)?;
    let size = u32_at(head, 24, path)?;
    let name_len = u16_at(head, 28, path)? as usize;
    let extra_len = u16_at(head, 30, path)? as usize;
    let comment_len = u16_at(head, 32, path)? as usize;
    let disk = u16_at(head, 34, path)?;
    let offset = u32_at(head, 42, path)?;

    let name_at = at + CENTRAL_LEN;
    let name_bytes = cd.get(name_at..name_at + name_len).ok_or_else(|| {
        format!(
            "{}: entry {} of its central directory says its name is {name_len} bytes long and \
             the catalogue ends before that name does.",
            path.display(),
            n as u32 + 1
        )
    })?;
    // A name in a zip is bytes, and the flag that says which encoding they are
    // is not always honest. A card can carry a book named in any of them, and
    // refusing the whole archive over one mangled character would hide every
    // other member of it. So an undecodable sequence becomes a replacement
    // character and the row stays: the name is still unique, still listable,
    // and still exactly what a lookup will have to match.
    let name = String::from_utf8_lossy(name_bytes).into_owned();

    if packed == Z64_32 || size == Z64_32 || offset == Z64_32 || disk == Z64_16 {
        return Err(zip64(path, &format!("the catalogue entry for {name}")));
    }
    if flags & 1 != 0 {
        return Err(format!(
            "{}: the member {name} is encrypted, and this reader does not decrypt.",
            path.display()
        ));
    }

    let next = name_at + name_len + extra_len + comment_len;
    Ok((
        Entry {
            name,
            method,
            packed: packed as u64,
            size: size as u64,
            offset: offset as u64,
        },
        next,
    ))
}

/// Read exactly `len` bytes from `at`, or say which file was too short.
fn read_at(file: &mut File, path: &Path, at: u64, len: usize) -> Result<Vec<u8>, String> {
    file.seek(SeekFrom::Start(at))
        .map_err(|e| format!("{}: cannot seek to byte {at}: {e}.", path.display()))?;
    let mut buf = vec![0u8; len];
    file.read_exact(&mut buf).map_err(|e| {
        format!("{}: cannot read {len} bytes from byte {at}: {e}.", path.display())
    })?;
    Ok(buf)
}

/// A little-endian `u16` at `i`, or the sentence explaining what ran out.
fn u16_at(b: &[u8], i: usize, path: &Path) -> Result<u16, String> {
    let two = b.get(i..i + 2).ok_or_else(|| {
        format!("{}: a record ends before one of its fields does.", path.display())
    })?;
    Ok(u16::from_le_bytes([two[0], two[1]]))
}

/// A little-endian `u32` at `i`, or the sentence explaining what ran out.
fn u32_at(b: &[u8], i: usize, path: &Path) -> Result<u32, String> {
    let four = b.get(i..i + 4).ok_or_else(|| {
        format!("{}: a record ends before one of its fields does.", path.display())
    })?;
    Ok(u32::from_le_bytes([four[0], four[1], four[2], four[3]]))
}

// ---------------------------------------------------------------------------
// RFC 1951
// ---------------------------------------------------------------------------

/// The longest a Huffman code can be in deflate.
const MAX_BITS: usize = 15;

/// What a length symbol from 257 upwards means, before its extra bits.
const LEN_BASE: [u16; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];

/// How many extra bits each length symbol carries.
const LEN_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];

/// What a distance symbol means, before its extra bits.
const DIST_BASE: [u16; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];

/// How many extra bits each distance symbol carries.
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// The order the code-length alphabet's own lengths arrive in.
///
/// It is not 0 to 18 because the encoder is allowed to send only as many as it
/// needs: the lengths most likely to be zero are put last so they can be left
/// out entirely, which is why a dynamic block header is a handful of bytes
/// rather than a table.
const CLEN_ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

/// A deflate stream read a bit at a time, from the low end of each byte.
///
/// Deflate fills bytes from bit 0 upwards while writing Huffman codes from
/// their high bit downwards, which is the single most common thing to get
/// backwards when reading this format. The two rules live in exactly two
/// places here: [`Bits::take`] pulls a value low bit first, and
/// [`Code::decode`] walks a code high bit first by shifting what it has read
/// up as it goes.
struct Bits<'a> {
    src: &'a [u8],
    next: usize,
    acc: u32,
    have: u32,
}

impl<'a> Bits<'a> {
    fn new(src: &'a [u8]) -> Self {
        Bits { src, next: 0, acc: 0, have: 0 }
    }

    /// `n` bits as a value, low bit first. `n` is never more than 16 here, so
    /// the accumulator cannot overflow while filling.
    fn take(&mut self, n: u32) -> Result<u32, String> {
        while self.have < n {
            let byte = *self.src.get(self.next).ok_or_else(|| {
                format!(
                    "the compressed data ends after {} bytes, before the stream said it was \
                     finished.",
                    self.src.len()
                )
            })?;
            self.next += 1;
            self.acc |= (byte as u32) << self.have;
            self.have += 8;
        }
        let mask = if n == 32 { u32::MAX } else { (1u32 << n) - 1 };
        let value = self.acc & mask;
        self.acc >>= n;
        self.have -= n;
        Ok(value)
    }

    /// Whether there is nothing left at all: no held bits and no bytes.
    ///
    /// Round 54, and it is asked at a BLOCK BOUNDARY only. A dictzip chunk
    /// ends with the empty stored block a full flush leaves behind and the
    /// stream's own final block belongs to the file rather than to the chunk,
    /// so the last chunk of a `.dict.dz` runs out of bytes exactly here. That
    /// is the chunk ending, not the data being short, and the difference is
    /// that this is asked before a block header is read and never inside one.
    fn spent(&self) -> bool {
        self.have == 0 && self.next >= self.src.len()
    }

    /// Throw away the rest of the current byte, which is what a stored block
    /// header requires before its length can be read.
    fn align(&mut self) {
        let stray = self.have % 8;
        self.acc >>= stray;
        self.have -= stray;
    }
}

/// A canonical Huffman code, held as counts per length and symbols in order.
///
/// This is the shape a canonical code already has, so building it is counting
/// rather than tree building, and decoding is a walk down the counts with no
/// allocation and no pointer chasing. It also makes the two ways a code can be
/// wrong easy to say out loud: more codes of a length than that length has
/// room for, and a run of bits that no code claims.
struct Code {
    counts: [u16; MAX_BITS + 1],
    symbols: Vec<u16>,
}

impl Code {
    /// Build the code described by one length per symbol, zero meaning absent.
    ///
    /// An over-subscribed code is refused here, because it is the one fault
    /// that would otherwise decode into a symbol that was never encoded. An
    /// INCOMPLETE code is allowed through: it is legal and common for the
    /// distance code of a block that contains no matches, and any bit pattern
    /// that falls in the unused space is caught by [`Code::decode`] as the
    /// invalid code it is.
    fn build(lengths: &[u8], what: &str) -> Result<Code, String> {
        let mut counts = [0u16; MAX_BITS + 1];
        for &len in lengths {
            let len = len as usize;
            if len > MAX_BITS {
                return Err(format!(
                    "{what} gives a symbol a code {len} bits long, and deflate codes stop at \
                     {MAX_BITS}."
                ));
            }
            counts[len] += 1;
        }
        counts[0] = 0;

        let mut room: i32 = 1;
        for len in 1..=MAX_BITS {
            room <<= 1;
            room -= counts[len] as i32;
            if room < 0 {
                return Err(format!(
                    "{what} has more codes of {len} bits than {len} bits can hold, so it cannot \
                     be decoded."
                ));
            }
        }

        let mut offsets = [0u16; MAX_BITS + 2];
        for len in 1..=MAX_BITS {
            offsets[len + 1] = offsets[len] + counts[len];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (symbol, &len) in lengths.iter().enumerate() {
            if len == 0 {
                continue;
            }
            let slot = offsets[len as usize] as usize;
            let cell = symbols.get_mut(slot).ok_or_else(|| {
                format!("{what} describes more symbols than it has room for.")
            })?;
            *cell = symbol as u16;
            offsets[len as usize] += 1;
        }
        Ok(Code { counts, symbols })
    }

    /// Read one symbol, taking a bit at a time until the code is complete.
    fn decode(&self, bits: &mut Bits, what: &str) -> Result<u16, String> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..=MAX_BITS {
            code |= bits.take(1)? as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                let slot = (index + code - first) as usize;
                return self.symbols.get(slot).copied().ok_or_else(|| {
                    format!("{what} decoded to a symbol it does not define.")
                });
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(format!("the stream holds {MAX_BITS} bits that are not any code in {what}."))
    }
}

/// The literal/length and distance codes every fixed-Huffman block uses.
///
/// The distance code is built with thirty symbols rather than the thirty-two
/// the five-bit pattern could address, which leaves the last two patterns
/// belonging to no symbol. That is deliberate: symbols 30 and 31 are reserved
/// and mean nothing, so a stream that emits one is broken, and an incomplete
/// code turns it into the error it is instead of a distance nobody defined.
fn fixed_codes() -> Result<(Code, Code), String> {
    let mut lit = [0u8; 288];
    for (symbol, len) in lit.iter_mut().enumerate() {
        *len = match symbol {
            0..=143 => 8,
            144..=255 => 9,
            256..=279 => 7,
            _ => 8,
        };
    }
    let dist = [5u8; 30];
    Ok((
        Code::build(&lit, "the fixed literal code")?,
        Code::build(&dist, "the fixed distance code")?,
    ))
}

/// Read a dynamic block's header and build the two codes it describes.
fn dynamic_codes(bits: &mut Bits) -> Result<(Code, Code), String> {
    let lit_count = bits.take(5)? as usize + 257;
    let dist_count = bits.take(5)? as usize + 1;
    let clen_count = bits.take(4)? as usize + 4;
    if lit_count > 286 || dist_count > 30 {
        return Err(format!(
            "a dynamic block declares {lit_count} literal codes and {dist_count} distance \
             codes, and deflate allows at most 286 and 30."
        ));
    }

    let mut clen = [0u8; 19];
    for &slot in CLEN_ORDER.iter().take(clen_count) {
        clen[slot] = bits.take(3)? as u8;
    }
    let code_lengths = Code::build(&clen, "the code-length alphabet")?;

    // The two tables are read as one run, because a repeat is allowed to
    // carry over from the end of the literal lengths into the distance
    // lengths and encoders do use that.
    let total = lit_count + dist_count;
    let mut lengths = vec![0u8; total];
    let mut at = 0usize;
    while at < total {
        let symbol = code_lengths.decode(bits, "the code-length alphabet")?;
        match symbol {
            0..=15 => {
                lengths[at] = symbol as u8;
                at += 1;
            }
            16 => {
                // Repeat the previous length three to six times. There has to
                // BE a previous length: a run that starts with a repeat has
                // nothing to repeat, and a decoder that guessed zero here
                // would silently accept a corrupt header.
                let previous = if at == 0 {
                    return Err(
                        "a dynamic block starts its code lengths with a repeat, and there is \
                         nothing before it to repeat."
                            .to_string(),
                    );
                } else {
                    lengths[at - 1]
                };
                let run = 3 + bits.take(2)? as usize;
                fill(&mut lengths, &mut at, previous, run)?;
            }
            17 => {
                let run = 3 + bits.take(3)? as usize;
                fill(&mut lengths, &mut at, 0, run)?;
            }
            18 => {
                let run = 11 + bits.take(7)? as usize;
                fill(&mut lengths, &mut at, 0, run)?;
            }
            other => {
                return Err(format!(
                    "a dynamic block's code lengths contain symbol {other}, and that alphabet \
                     stops at 18."
                ))
            }
        }
    }

    let (lit, dist) = lengths.split_at(lit_count);
    if lit.get(256).copied().unwrap_or(0) == 0 {
        return Err(
            "a dynamic block gives no code to the end-of-block symbol, so the block could \
             never end."
                .to_string(),
        );
    }
    Ok((
        Code::build(lit, "a dynamic block's literal code")?,
        Code::build(dist, "a dynamic block's distance code")?,
    ))
}

/// Write `run` copies of `value` into the length table, refusing to run past
/// the end of it, which is how a corrupt header announces itself.
fn fill(lengths: &mut [u8], at: &mut usize, value: u8, run: usize) -> Result<(), String> {
    if *at + run > lengths.len() {
        return Err(format!(
            "a dynamic block repeats a code length {run} times, which runs {} past the end of \
             the table it declared.",
            *at + run - lengths.len()
        ));
    }
    for _ in 0..run {
        lengths[*at] = value;
        *at += 1;
    }
    Ok(())
}

/// What the inflater does when the output reaches the bound it was given.
///
/// [`Bound::Exact`] is the zip's own rule and the one this module was written
/// for: the catalogue said how many bytes this member holds, so a stream that
/// wants to write one more has contradicted the catalogue and the honest thing
/// is to say so.
///
/// [`Bound::UpTo`] is round 54's, for a dictzip chunk. A `.dict.dz` is one
/// deflate stream with a full flush between chunks, so a chunk begins on a
/// byte boundary with an empty history and can be inflated on its own - but
/// the block it ends with is NOT the stream's last, and the bytes after it
/// belong to the next chunk. So the chunk's own length is where to stop, and
/// stopping there is the ordinary outcome rather than a fault.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Bound {
    Exact,
    UpTo,
}

/// Raw DEFLATE (RFC 1951), `expect` being the size the archive declares.
///
/// The bound is not a safety cap somebody chose. It is the archive's own claim
/// about this member, so a stream that wants to write past it has already
/// contradicted the catalogue that sent us here, and the honest thing is to
/// stop and say which of the two is now unreliable. It also means a damaged
/// stream cannot spend a device with 509 MB of RAM into swapless death by
/// decoding noise forever.
pub fn inflate(src: &[u8], expect: usize) -> Result<Vec<u8>, String> {
    inflate_bounded(src, expect, Bound::Exact)
}

/// Raw DEFLATE, stopping at `want` bytes rather than refusing them.
///
/// One dictzip chunk, and nothing else in this tree uses it. `want` is the
/// chunk length out of the `.dict.dz` header, so the answer is either exactly
/// that many bytes or - for the last chunk of the file, which ends with the
/// stream's own final block - the fewer bytes that chunk really holds.
/// Everything else a damaged stream can do is still the error it was.
pub fn inflate_upto(src: &[u8], want: usize) -> Result<Vec<u8>, String> {
    inflate_bounded(src, want, Bound::UpTo)
}

fn inflate_bounded(src: &[u8], expect: usize, bound: Bound) -> Result<Vec<u8>, String> {
    let mut bits = Bits::new(src);
    // Reserved in the caller's units but not blindly: `expect` is a number
    // out of a file, and a corrupt one asking for a gigabyte would be granted
    // before a single byte was checked. Growing costs a few copies on a large
    // member and nothing at all on the small ones this exists to read.
    let mut out: Vec<u8> = Vec::with_capacity(expect.min(64 * 1024));
    loop {
        // A chunk that has given up everything its header promised is done,
        // and the bits after it are the next chunk's. Checked before the block
        // header is read, because a full flush leaves an empty stored block
        // behind and reading into it would be reading past the chunk.
        if bound == Bound::UpTo && (out.len() >= expect || bits.spent()) {
            return Ok(out);
        }
        let last = bits.take(1)? == 1;
        let room = match bits.take(2)? {
            0 => stored_block(&mut bits, &mut out, expect, bound)?,
            1 => {
                let (lit, dist) = fixed_codes()?;
                coded_block(&mut bits, &mut out, &lit, &dist, expect, bound)?
            }
            2 => {
                let (lit, dist) = dynamic_codes(&mut bits)?;
                coded_block(&mut bits, &mut out, &lit, &dist, expect, bound)?
            }
            _ => {
                return Err(
                    "a block says its type is 3, which deflate reserves and never uses, so \
                     this is not a deflate stream or it has been damaged."
                        .to_string(),
                )
            }
        };
        if last || !room {
            return Ok(out);
        }
    }
}

/// A stored block: the length, its complement, and that many raw bytes.
///
/// `false` means the output reached its bound part way through, which only
/// [`Bound::UpTo`] can produce and which is that mode's ordinary stop.
fn stored_block(
    bits: &mut Bits,
    out: &mut Vec<u8>,
    expect: usize,
    bound: Bound,
) -> Result<bool, String> {
    bits.align();
    let len = bits.take(16)?;
    let not_len = bits.take(16)?;
    // The complement is the format's own check that we are aligned where the
    // encoder thought we were. It costs nothing and it catches a stream that
    // has slipped by a bit before it copies rubbish into the output.
    let complement = (!not_len) & 0xFFFF;
    if len != complement {
        return Err(format!(
            "a stored block says it is {len} bytes long and its check field says {complement}, \
             and the two must be complements of each other."
        ));
    }
    for _ in 0..len {
        let byte = bits.take(8)? as u8;
        if !push(out, byte, expect, bound)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A fixed or dynamic block: literals until the end-of-block symbol.
///
/// `false` is [`stored_block`]'s `false`, for the same reason.
fn coded_block(
    bits: &mut Bits,
    out: &mut Vec<u8>,
    lit: &Code,
    dist: &Code,
    expect: usize,
    bound: Bound,
) -> Result<bool, String> {
    loop {
        let symbol = lit.decode(bits, "the literal code")?;
        match symbol {
            0..=255 => {
                if !push(out, symbol as u8, expect, bound)? {
                    return Ok(false);
                }
            }
            256 => return Ok(true),
            257..=285 => {
                let index = symbol as usize - 257;
                let base = LEN_BASE[index] as usize;
                let length = base + bits.take(LEN_EXTRA[index])? as usize;

                let d = dist.decode(bits, "the distance code")?;
                let d = d as usize;
                if d >= DIST_BASE.len() {
                    return Err(format!(
                        "a match names distance code {d}, and deflate defines distance codes \
                         up to 29."
                    ));
                }
                let distance = DIST_BASE[d] as usize + bits.take(DIST_EXTRA[d])? as usize;
                if !copy_back(out, distance, length, expect, bound)? {
                    return Ok(false);
                }
            }
            other => {
                return Err(format!(
                    "a block decodes to literal symbol {other}, and deflate defines symbols up \
                     to 285."
                ))
            }
        }
    }
}

/// Append one byte, holding the output to what the archive said it would be.
///
/// `false` is the bound reached under [`Bound::UpTo`], where it is a stop and
/// not a fault. Under [`Bound::Exact`] the bound is still the refusal it
/// always was, word for word.
fn push(out: &mut Vec<u8>, byte: u8, expect: usize, bound: Bound) -> Result<bool, String> {
    if out.len() >= expect {
        if bound == Bound::UpTo {
            return Ok(false);
        }
        return Err(format!(
            "the compressed data holds more than the {expect} bytes the archive declares for \
             this member, so the catalogue and the data disagree."
        ));
    }
    out.push(byte);
    Ok(true)
}

/// Copy a match out of what has already been decoded.
///
/// The copy is a byte at a time on purpose. A match is allowed to reach back
/// less far than it is long - that is how deflate says "repeat this run" - so
/// the bytes being read include bytes this very loop is writing, and any
/// block copy would get the wrong answer.
fn copy_back(
    out: &mut Vec<u8>,
    distance: usize,
    length: usize,
    expect: usize,
    bound: Bound,
) -> Result<bool, String> {
    if distance == 0 || distance > out.len() {
        return Err(format!(
            "a match reaches {distance} bytes back into output that is only {} bytes long, so \
             the stream is damaged.",
            out.len()
        ));
    }
    for _ in 0..length {
        let from = out.len() - distance;
        let byte = *out
            .get(from)
            .ok_or_else(|| "a match reaches back past the start of the output.".to_string())?;
        if !push(out, byte, expect, bound)? {
            return Ok(false);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A scratch directory of this test's own, cleaned up when it drops.
    ///
    /// The shape is `libra2-ui/src/store.rs`'s, and the counter is the one thing
    /// added to it: several tests here want a directory each within one
    /// process, and the process id alone would give them all the same one.
    struct Scratch(PathBuf);

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let n = NEXT.fetch_add(1, Ordering::SeqCst);
            let mut p = std::env::temp_dir();
            p.push(format!("zip-test-{}-{}-{}", tag, std::process::id(), n));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch");
            Scratch(p)
        }

        /// Put `bytes` in this directory under `name` and hand back the path.
        fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let p = self.0.join(name);
            std::fs::write(&p, bytes).expect("write");
            p
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The real EPUB beside this crate, built by hand to be a real EPUB:
    /// stored mimetype first, then three deflated members.
    fn fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/library/sample.epub")
    }

    fn fixture_bytes() -> Vec<u8> {
        std::fs::read(fixture()).expect("fixture")
    }

    /// Where the named member's central directory header starts, so a test can
    /// corrupt one field of it and leave the rest of the archive alone.
    fn central_of(zip: &[u8], name: &str) -> usize {
        let eocd = find_eocd(zip).expect("eocd");
        let total = u16::from_le_bytes([zip[eocd + 10], zip[eocd + 11]]) as usize;
        let mut at =
            u32::from_le_bytes([zip[eocd + 16], zip[eocd + 17], zip[eocd + 18], zip[eocd + 19]])
                as usize;
        for _ in 0..total {
            let name_len = u16::from_le_bytes([zip[at + 28], zip[at + 29]]) as usize;
            let extra = u16::from_le_bytes([zip[at + 30], zip[at + 31]]) as usize;
            let comment = u16::from_le_bytes([zip[at + 32], zip[at + 33]]) as usize;
            let here = &zip[at + CENTRAL_LEN..at + CENTRAL_LEN + name_len];
            if here == name.as_bytes() {
                return at;
            }
            at += CENTRAL_LEN + name_len + extra + comment;
        }
        panic!("no central header for {name} in the fixture");
    }

    /// Where the named member's LOCAL header starts.
    fn local_of(zip: &[u8], name: &str) -> usize {
        let c = central_of(zip, name);
        u32::from_le_bytes([zip[c + 42], zip[c + 43], zip[c + 44], zip[c + 45]]) as usize
    }

    fn put16(zip: &mut [u8], at: usize, v: u16) {
        zip[at..at + 2].copy_from_slice(&v.to_le_bytes());
    }

    fn put32(zip: &mut [u8], at: usize, v: u32) {
        zip[at..at + 4].copy_from_slice(&v.to_le_bytes());
    }

    /// A stored-only zip built from nothing, for the cases the fixture cannot
    /// hold: a folder row, and a name that is not UTF-8.
    ///
    /// The CRC fields are left at zero, which is a lie the file tells and this
    /// reader never asks about. That is exactly the point of the module header
    /// saying it does not check CRCs, and this helper is the test that would
    /// break first if it ever started.
    fn stored_zip(members: &[(&[u8], &[u8])]) -> Vec<u8> {
        let mut out: Vec<u8> = Vec::new();
        let mut central: Vec<u8> = Vec::new();
        for &(name, body) in members {
            let at = out.len() as u32;
            out.extend_from_slice(&LOCAL_SIG.to_le_bytes());
            out.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(body);

            central.extend_from_slice(&CENTRAL_SIG.to_le_bytes());
            central.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&(body.len() as u32).to_le_bytes());
            central.extend_from_slice(&(body.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&at.to_le_bytes());
            central.extend_from_slice(name);
        }
        let cd_at = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&EOCD_SIG.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(members.len() as u16).to_le_bytes());
        out.extend_from_slice(&(members.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_at.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    /// Bits into a deflate stream, so a test can write a block by hand.
    ///
    /// Two ways in, because deflate has two: plain values go in low bit first
    /// and Huffman codes go in high bit first.
    #[derive(Default)]
    struct Writer {
        bytes: Vec<u8>,
        used: u32,
    }

    impl Writer {
        fn value(&mut self, v: u32, n: u32) {
            for i in 0..n {
                self.bit((v >> i) & 1);
            }
        }

        fn code(&mut self, v: u32, n: u32) {
            for i in (0..n).rev() {
                self.bit((v >> i) & 1);
            }
        }

        fn bit(&mut self, b: u32) {
            if self.used == 0 {
                self.bytes.push(0);
            }
            if b == 1 {
                let last = self.bytes.len() - 1;
                self.bytes[last] |= 1 << self.used;
            }
            self.used = (self.used + 1) % 8;
        }

        fn align(&mut self) {
            self.used = 0;
        }

        fn done(self) -> Vec<u8> {
            self.bytes
        }
    }

    /// The fixed literal code for symbols 0 to 143: eight bits, from 0x30.
    fn fixed_literal(w: &mut Writer, byte: u8) {
        w.code(0x30 + byte as u32, 8);
    }

    // -- inflate, on blocks written by hand ---------------------------------

    #[test]
    fn a_stored_block_is_copied_out_byte_for_byte() {
        let body = b"the wind on the moor";
        let mut w = Writer::default();
        w.value(1, 1); // BFINAL
        w.value(0, 2); // BTYPE 00, stored
        w.align();
        let mut raw = w.done();
        raw.extend_from_slice(&(body.len() as u16).to_le_bytes());
        raw.extend_from_slice(&(!(body.len() as u16)).to_le_bytes());
        raw.extend_from_slice(body);
        assert_eq!(inflate(&raw, body.len()).unwrap(), body.to_vec());
    }

    #[test]
    fn a_stored_block_whose_check_field_is_wrong_is_refused() {
        let body = b"moorland";
        let mut w = Writer::default();
        w.value(1, 1);
        w.value(0, 2);
        w.align();
        let mut raw = w.done();
        raw.extend_from_slice(&(body.len() as u16).to_le_bytes());
        raw.extend_from_slice(&0u16.to_le_bytes()); // not the complement
        raw.extend_from_slice(body);
        let e = inflate(&raw, body.len()).unwrap_err();
        assert!(e.contains("complements"), "{e}");
    }

    #[test]
    fn a_stored_block_that_stops_short_of_its_length_is_refused() {
        let mut w = Writer::default();
        w.value(1, 1);
        w.value(0, 2);
        w.align();
        let mut raw = w.done();
        raw.extend_from_slice(&100u16.to_le_bytes());
        raw.extend_from_slice(&(!100u16).to_le_bytes());
        raw.extend_from_slice(b"only nine");
        let e = inflate(&raw, 100).unwrap_err();
        assert!(e.contains("ends after"), "{e}");
    }

    #[test]
    fn a_fixed_huffman_block_decodes_literals_and_an_overlapping_match() {
        // "ab", then a four byte match three... two bytes back, which reads
        // the bytes this same copy is writing: "ab" + "abab" = "ababab".
        let mut w = Writer::default();
        w.value(1, 1); // BFINAL
        w.value(1, 2); // BTYPE 01, fixed
        fixed_literal(&mut w, b'a');
        fixed_literal(&mut w, b'b');
        w.code(2, 7); // symbol 258, length 4
        w.code(1, 5); // distance code 1, distance 2
        w.code(0, 7); // symbol 256, end of block
        assert_eq!(inflate(&w.done(), 6).unwrap(), b"ababab".to_vec());
    }

    #[test]
    fn a_fixed_huffman_match_reads_its_extra_bits() {
        // Twelve bytes of "abcd" repeated: length symbol 265 is base 11 with
        // one extra bit, and distance code 3 is a plain four.
        let mut w = Writer::default();
        w.value(1, 1);
        w.value(1, 2);
        for b in b"abcd" {
            fixed_literal(&mut w, *b);
        }
        w.code(265 - 256, 7); // length 11 plus one extra bit
        w.value(1, 1); // that extra bit: length 12
        w.code(3, 5); // distance 4
        w.code(0, 7);
        assert_eq!(inflate(&w.done(), 16).unwrap(), b"abcdabcdabcdabcd".to_vec());
    }

    #[test]
    fn a_match_that_reaches_back_further_than_the_output_is_refused() {
        let mut w = Writer::default();
        w.value(1, 1);
        w.value(1, 2);
        fixed_literal(&mut w, b'a');
        w.code(2, 7); // a four byte match
        w.code(4, 5); // distance code 4: five bytes back, with one byte written
        w.value(0, 1);
        w.code(0, 7);
        let e = inflate(&w.done(), 16).unwrap_err();
        assert!(e.contains("reaches 5 bytes back"), "{e}");
    }

    #[test]
    fn a_stream_that_declares_less_than_it_produces_is_refused() {
        // Six bytes of output against a declared size of four.
        let mut w = Writer::default();
        w.value(1, 1);
        w.value(1, 2);
        fixed_literal(&mut w, b'a');
        fixed_literal(&mut w, b'b');
        w.code(2, 7);
        w.code(1, 5);
        w.code(0, 7);
        let e = inflate(&w.done(), 4).unwrap_err();
        assert!(e.contains("more than the 4 bytes"), "{e}");
        assert!(e.contains("disagree"), "{e}");
    }

    #[test]
    fn a_reserved_block_type_is_refused_rather_than_guessed_at() {
        let mut w = Writer::default();
        w.value(1, 1);
        w.value(3, 2);
        let e = inflate(&w.done(), 16).unwrap_err();
        assert!(e.contains("type is 3"), "{e}");
    }

    #[test]
    fn empty_and_nonsense_input_come_back_as_errors_and_never_panic() {
        assert!(inflate(&[], 10).is_err());
        assert!(inflate(&[0x00], 10).is_err());
        for byte in 0u16..=255 {
            let _ = inflate(&[byte as u8, 0xff, 0x00, 0x9c], 32);
        }
    }

    // -- the real archive ---------------------------------------------------

    #[test]
    fn the_fixture_lists_its_four_members_in_the_order_it_stores_them() {
        let a = Archive::open(&fixture()).unwrap();
        let names: Vec<&str> = a.entries().iter().map(|e| e.name.as_str()).collect();
        assert_eq!(
            names,
            vec!["mimetype", "META-INF/container.xml", "OEBPS/content.opf", "OEBPS/ch1.xhtml"]
        );
        assert_eq!(a.entries()[0].method, 0, "an EPUB's mimetype must be stored");
        for e in &a.entries()[1..] {
            assert_eq!(e.method, 8, "{} should be deflated", e.name);
        }
        assert!(a.entries().iter().all(|e| !e.name.ends_with('/')));
    }

    #[test]
    fn every_member_inflates_to_exactly_the_length_the_catalogue_declares() {
        let path = fixture();
        let a = Archive::open(&path).unwrap();
        for e in a.entries() {
            let body = a.read(&path, e).unwrap();
            assert_eq!(body.len() as u64, e.size, "{} came back the wrong length", e.name);
        }
    }

    #[test]
    fn the_mimetype_member_is_the_one_string_an_epub_must_contain() {
        let path = fixture();
        let a = Archive::open(&path).unwrap();
        let e = a.find("mimetype").expect("mimetype");
        assert_eq!(a.read(&path, e).unwrap(), b"application/epub+zip".to_vec());
    }

    #[test]
    fn the_container_points_at_the_package_document() {
        let path = fixture();
        let a = Archive::open(&path).unwrap();
        let e = a.find("META-INF/container.xml").expect("container");
        let xml = String::from_utf8(a.read(&path, e).unwrap()).unwrap();
        assert!(xml.contains("full-path=\"OEBPS/content.opf\""), "{xml}");
        assert!(xml.contains("urn:oasis:names:tc:opendocument:xmlns:container"), "{xml}");
    }

    #[test]
    fn the_package_document_carries_the_metadata_a_shelf_is_built_from() {
        let path = fixture();
        let a = Archive::open(&path).unwrap();
        let e = a.find("OEBPS/content.opf").expect("opf");
        let opf = String::from_utf8(a.read(&path, e).unwrap()).unwrap();
        for wanted in [
            "<dc:title>The Wind on the Moor</dc:title>",
            "<dc:creator>Alice Fenwick</dc:creator>",
            "<dc:language>en-GB</dc:language>",
            "<meta name=\"calibre:series\" content=\"Moorland\"/>",
            "<meta name=\"calibre:series_index\" content=\"2\"/>",
        ] {
            assert!(opf.contains(wanted), "the package document is missing {wanted}");
        }
    }

    #[test]
    fn the_chapter_is_a_dynamic_huffman_block_and_comes_back_whole() {
        let path = fixture();
        let a = Archive::open(&path).unwrap();
        let e = a.find("OEBPS/ch1.xhtml").expect("chapter");

        // The first bits of the member's own data, so this test fails if the
        // fixture is ever rebuilt into something that no longer exercises the
        // dynamic path at all.
        let raw = fixture_bytes();
        let local = local_of(&raw, "OEBPS/ch1.xhtml");
        let name_len = u16::from_le_bytes([raw[local + 26], raw[local + 27]]) as usize;
        let extra = u16::from_le_bytes([raw[local + 28], raw[local + 29]]) as usize;
        let first = raw[local + LOCAL_LEN + name_len + extra];
        assert_eq!((first >> 1) & 3, 2, "the chapter is not a dynamic Huffman block");

        let body = String::from_utf8(a.read(&path, e).unwrap()).unwrap();
        assert!(body.starts_with("<?xml"), "the chapter does not start where it should");
        assert!(body.trim_end().ends_with("</html>"), "the chapter is cut short");
        assert!(body.len() > 30_000, "the chapter is {} bytes", body.len());
    }

    #[test]
    fn a_name_that_is_not_in_the_archive_is_none_rather_than_an_error() {
        let a = Archive::open(&fixture()).unwrap();
        assert!(a.find("OEBPS/ch2.xhtml").is_none());
        assert!(a.find("MIMETYPE").is_none(), "the lookup is exact, so case matters");
        assert!(a.find("").is_none());
        assert!(a.find("mimetype").is_some());
    }

    // -- archives that are wrong --------------------------------------------

    #[test]
    fn a_file_truncated_part_way_through_says_the_catalogue_is_missing() {
        let scratch = Scratch::new("truncated");
        let whole = fixture_bytes();
        let path = scratch.file("cut.epub", &whole[..whole.len() / 2]);
        let e = Archive::open(&path).unwrap_err();
        assert!(e.contains("no end of central directory record"), "{e}");
        assert!(e.contains("truncated"), "{e}");
        assert!(e.contains("cut.epub"), "the error does not name the file: {e}");
    }

    #[test]
    fn a_file_that_is_not_a_zip_at_all_is_refused_by_name() {
        let scratch = Scratch::new("notazip");
        let path = scratch.file("notes.txt", &vec![b'x'; 4096]);
        let e = Archive::open(&path).unwrap_err();
        assert!(e.contains("no end of central directory record"), "{e}");
        assert!(e.contains("notes.txt"), "{e}");

        let tiny = scratch.file("tiny.epub", b"PK");
        let e = Archive::open(&tiny).unwrap_err();
        assert!(e.contains("too short to be a zip file"), "{e}");
    }

    #[test]
    fn a_member_whose_local_header_is_not_there_is_refused() {
        let scratch = Scratch::new("badlocal");
        let mut raw = fixture_bytes();
        let at = local_of(&raw, "OEBPS/content.opf");
        put32(&mut raw, at, 0x1234_5678);
        let path = scratch.file("bad.epub", &raw);

        let a = Archive::open(&path).unwrap();
        let e = a.find("OEBPS/content.opf").unwrap();
        let err = a.read(&path, e).unwrap_err();
        assert!(err.contains("not a local file header"), "{err}");
        assert!(err.contains("OEBPS/content.opf"), "{err}");
        // The other members are untouched, so the fault is one member's.
        let ok = a.find("mimetype").unwrap();
        assert!(a.read(&path, ok).is_ok());
    }

    #[test]
    fn a_member_stored_with_a_method_we_have_no_decoder_for_names_the_method() {
        let scratch = Scratch::new("method99");
        let mut raw = fixture_bytes();
        let at = central_of(&raw, "OEBPS/ch1.xhtml");
        put16(&mut raw, at + 10, 99);
        let path = scratch.file("odd.epub", &raw);

        let a = Archive::open(&path).unwrap();
        let e = a.find("OEBPS/ch1.xhtml").unwrap();
        assert_eq!(e.method, 99);
        let err = a.read(&path, e).unwrap_err();
        assert!(err.contains("compression method 99"), "{err}");
        assert!(err.contains("OEBPS/ch1.xhtml"), "{err}");
    }

    #[test]
    fn a_member_that_inflates_past_its_declared_size_says_so() {
        let scratch = Scratch::new("shortsize");
        let mut raw = fixture_bytes();
        let at = central_of(&raw, "OEBPS/content.opf");
        put32(&mut raw, at + 24, 40); // the package document is far longer
        let path = scratch.file("short.epub", &raw);

        let a = Archive::open(&path).unwrap();
        let e = a.find("OEBPS/content.opf").unwrap();
        let err = a.read(&path, e).unwrap_err();
        assert!(err.contains("more than the 40 bytes"), "{err}");
        assert!(err.contains("OEBPS/content.opf"), "{err}");
    }

    #[test]
    fn a_stored_member_whose_declared_length_is_wrong_is_refused() {
        let scratch = Scratch::new("storedsize");
        let mut raw = fixture_bytes();
        let at = central_of(&raw, "mimetype");
        put32(&mut raw, at + 24, 19); // one short of the twenty stored bytes
        let path = scratch.file("stored.epub", &raw);

        let a = Archive::open(&path).unwrap();
        let e = a.find("mimetype").unwrap();
        let err = a.read(&path, e).unwrap_err();
        assert!(err.contains("declared as 19 bytes and came to 20"), "{err}");
    }

    #[test]
    fn a_zip64_end_record_is_refused_loudly_rather_than_guessed_at() {
        let scratch = Scratch::new("z64end");
        let mut raw = fixture_bytes();
        let eocd = find_eocd(&raw).unwrap();
        put32(&mut raw, eocd + 12, 0xFFFF_FFFF); // the size of the catalogue
        let path = scratch.file("big.epub", &raw);
        let e = Archive::open(&path).unwrap_err();
        assert!(e.contains("zip64 archive"), "{e}");
        assert!(e.contains("does not read zip64"), "{e}");
        assert!(e.contains("big.epub"), "{e}");
    }

    #[test]
    fn a_zip64_catalogue_entry_is_refused_and_names_the_member() {
        let scratch = Scratch::new("z64entry");
        let mut raw = fixture_bytes();
        let at = central_of(&raw, "OEBPS/ch1.xhtml");
        put32(&mut raw, at + 42, 0xFFFF_FFFF); // the local header offset
        let path = scratch.file("big.epub", &raw);
        let e = Archive::open(&path).unwrap_err();
        assert!(e.contains("zip64"), "{e}");
        assert!(e.contains("OEBPS/ch1.xhtml"), "{e}");
    }

    #[test]
    fn an_encrypted_member_is_refused_at_open_and_named() {
        let scratch = Scratch::new("encrypted");
        let mut raw = fixture_bytes();
        let at = central_of(&raw, "OEBPS/content.opf");
        put16(&mut raw, at + 8, 1); // the general purpose flag for encryption
        let path = scratch.file("locked.epub", &raw);
        let e = Archive::open(&path).unwrap_err();
        assert!(e.contains("is encrypted"), "{e}");
        assert!(e.contains("OEBPS/content.opf"), "{e}");
    }

    #[test]
    fn a_catalogue_that_ends_early_is_refused() {
        let scratch = Scratch::new("shortcd");
        let mut raw = fixture_bytes();
        let eocd = find_eocd(&raw).unwrap();
        put16(&mut raw, eocd + 8, 9);
        put16(&mut raw, eocd + 10, 9); // nine entries in a catalogue of four
        let path = scratch.file("liar.epub", &raw);
        let e = Archive::open(&path).unwrap_err();
        assert!(e.contains("central directory"), "{e}");
        assert!(e.contains("truncated") || e.contains("damaged"), "{e}");
    }

    // -- names, and rows that are not files ---------------------------------

    #[test]
    fn a_folder_row_stays_in_the_listing_for_the_caller_to_skip() {
        let scratch = Scratch::new("folder");
        let raw = stored_zip(&[
            (&b"OEBPS/"[..], &b""[..]),
            (&b"OEBPS/notes.txt"[..], &b"a line and then another line"[..]),
        ]);
        let path = scratch.file("dirs.zip", &raw);
        let a = Archive::open(&path).unwrap();
        assert_eq!(a.entries().len(), 2);
        assert!(a.entries()[0].name.ends_with('/'), "the folder row was dropped");
        assert_eq!(a.entries()[0].size, 0);
        assert!(!a.entries()[1].name.ends_with('/'));
        assert!(a.read(&path, &a.entries()[0]).unwrap().is_empty());
        assert_eq!(
            a.read(&path, &a.entries()[1]).unwrap(),
            b"a line and then another line".to_vec()
        );
    }

    #[test]
    fn a_name_that_is_not_utf8_is_kept_with_its_bad_bytes_replaced() {
        let scratch = Scratch::new("badname");
        let raw =
            stored_zip(&[(&b"caf\xe9.txt"[..], &b"latin-1, from some other machine"[..])]);
        let path = scratch.file("mixed.zip", &raw);
        let a = Archive::open(&path).unwrap();
        assert_eq!(a.entries().len(), 1, "a bad name must not lose the archive");
        assert_eq!(a.entries()[0].name, "caf\u{fffd}.txt");
        assert!(a.read(&path, &a.entries()[0]).is_ok());
    }

    #[test]
    fn an_archive_with_nothing_in_it_opens_and_lists_nothing() {
        let scratch = Scratch::new("empty");
        let path = scratch.file("empty.zip", &stored_zip(&[]));
        let a = Archive::open(&path).unwrap();
        assert!(a.entries().is_empty());
        assert!(a.find("anything").is_none());
    }

    #[test]
    fn the_end_record_is_found_behind_a_comment_and_not_in_the_data() {
        let scratch = Scratch::new("comment");
        // A comment whose own bytes contain the end-of-record signature: the
        // scan must land on the real record in front of it, not the decoy.
        let mut raw = stored_zip(&[(&b"a.txt"[..], &b"PK\x05\x06 and more besides"[..])]);
        let comment: &[u8] = b"PK\x05\x06 written into a comment on purpose";
        let eocd = raw.len() - EOCD_LEN;
        put16(&mut raw, eocd + 20, comment.len() as u16);
        raw.extend_from_slice(comment);
        let path = scratch.file("commented.zip", &raw);
        let a = Archive::open(&path).unwrap();
        assert_eq!(a.entries().len(), 1);
        assert_eq!(a.entries()[0].name, "a.txt");
    }

    /// ROUND 54: the second bound, which one dictzip chunk needs.
    ///
    /// A chunk is a run of stored or coded blocks with no final block at the
    /// end of it, because the stream goes on into the next chunk. So the
    /// chunk's own length is the stop, and reaching it is the ordinary outcome
    /// rather than the refusal [`inflate`] makes of it.
    #[test]
    fn a_bounded_inflate_stops_at_the_length_it_was_given() {
        // Three stored blocks of ten bytes, none of them the stream's last,
        // which is the shape a full flush leaves behind.
        let mut raw: Vec<u8> = Vec::new();
        for run in [b"aaaaaaaaaa", b"bbbbbbbbbb", b"cccccccccc"] {
            raw.push(0x00); // BFINAL 0, type 0 (stored)
            raw.extend_from_slice(&10u16.to_le_bytes());
            raw.extend_from_slice(&(!10u16).to_le_bytes());
            raw.extend_from_slice(run);
        }

        // Stopping inside the second block, at the boundary, and past the end.
        assert_eq!(inflate_upto(&raw, 15).unwrap(), b"aaaaaaaaaabbbbb".to_vec());
        assert_eq!(inflate_upto(&raw, 20).unwrap(), b"aaaaaaaaaabbbbbbbbbb".to_vec());
        assert_eq!(
            inflate_upto(&raw, 100).unwrap(),
            b"aaaaaaaaaabbbbbbbbbbcccccccccc".to_vec(),
            "running out of bytes at a block boundary is the chunk ending"
        );

        // The exact bound is still the refusal it always was, because a zip's
        // catalogue said how long the member is and this stream disagrees.
        let refused = inflate(&raw, 15);
        assert!(refused.is_err(), "{refused:?}");
        assert!(refused.unwrap_err().contains("15 bytes"));

        // And damage is still damage in either mode: a stored block whose
        // check field is not the complement of its length.
        let mut bent = raw.clone();
        bent[3] = 0x00;
        let bad = inflate_upto(&bent, 30);
        assert!(bad.is_err(), "{bad:?}");
        assert!(bad.unwrap_err().contains("complements"));
    }
}
