//! An 8-bit greyscale PNG, written by hand, and the screenshot that uses it.
//!
//! Reader round 10. `tools/reader-compare.py` takes a stock screenshot of a
//! reading page and OUR render of the same page and reports where the two
//! disagree, and both of them have to be a 1264 by 1680 PNG. The reader's
//! `--preview` mode is what produces the second one, and this is the encoder
//! behind it.
//!
//! # Why it is not under `src/reader/` any more (round 20)
//!
//! Because the launcher writes one too. The chord in `libra2-ui/src/input.rs` - both
//! page buttons held together - is answered by whichever app has the panel,
//! and the app is the only thing that holds the frame the panel is carrying.
//! So the encoder moved up one level, the two apps pull the same file by path
//! as they pull `libra2-ui/src/grey.rs`, and the second half of this module is
//! the part they share beyond the encoder: where a shot goes, what it is
//! called, and the mount check that keeps it off p1.
//!
//! # Why by hand rather than a crate
//!
//! The rule this repository keeps is the opposite of this one - never build
//! what exists as open source - so the reason has to be a real one, and it is
//! two.
//!
//! The first is the binary. `libra2-reader` is statically linked musl for an
//! armv7 device with 509 MB of RAM, and a PNG encoder brings a deflate
//! implementation with it. The second is `mainline/reader/sources.lock` and
//! `Cargo.lock`: the crate's only non-registry dependency is this
//! repository's own engine binding, every other name in the lock is there
//! because the launcher needs it on the glass, and adding a compressor to the
//! SHIPPED binary for the sake of a bench harness is the wrong trade.
//!
//! # Why the output is not compressed, and why that is still a PNG
//!
//! Deflate has a stored mode - `BTYPE=00`, a length and the bytes - and a
//! decoder must take it. `zlib.decompress` in the harness reads it without
//! knowing the difference, and so does every image viewer. So this writes a
//! valid zlib stream of stored blocks and the file comes out about the size of
//! the pixels: 2.1 MB for a page. That is a file on a bench, written once per
//! comparison, and the alternative was a deflate encoder in the reader.
//!
//! The filter byte is 0 (None) on every row, for the same reason: a filter is
//! there to help a compressor that is not running.
//!
//! # What it imports, and what that changed
//!
//! The encoder below imports nothing at all and still does: it is arithmetic
//! over a slice. The screenshot half names three of the crate's own modules -
//! `clock` for the UTC moment, `grey` for the pixel, `sysfs` for the mount -
//! and every one of them is already declared at the root of BOTH binaries, so
//! `crate::` resolves in each.
//!
//! That is what moved these tests. `libra2-reader/tests/reader-pure.rs` used to pull this
//! file in so the encoder ran under the crate's ordinary `cargo test`; it
//! cannot now, because the pure set is defined by importing nothing. It does
//! not need to: the launcher declares `mod png` and the same `cargo test`
//! runs the same tests once, in the crate's own suite, which is the rule
//! Cargo.toml states for `hittest` and `preview`. One set of results, in one
//! place.

/// The PNG signature, which is the first eight bytes of every one.
const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];

/// The largest a stored deflate block can be, because its length is two bytes.
const STORED_MAX: usize = 0xffff;

/// One page of grey, as the bytes of a PNG file.
///
/// `px` is one byte a pixel with tight rows, 0 ink and 255 paper, which is the
/// engine's own sense and the panel's. Fails with a sentence rather than
/// panicking when the slice is not `w * h`, because the one caller is a bench
/// tool and a truncated buffer there is a bug worth naming.
pub fn grey(px: &[u8], w: usize, h: usize) -> Result<Vec<u8>, String> {
    if w == 0 || h == 0 {
        return Err(format!("a {w} by {h} PNG is not an image"));
    }
    if px.len() != w * h {
        return Err(format!(
            "the buffer holds {} bytes and a {w} by {h} greymap is {}",
            px.len(),
            w * h
        ));
    }

    // The raw stream: one filter byte then one row, h times over.
    let mut raw = Vec::with_capacity(h * (1 + w));
    for row in 0..h {
        raw.push(0); // filter None
        raw.extend_from_slice(&px[row * w..row * w + w]);
    }

    let mut out = Vec::with_capacity(raw.len() + raw.len() / STORED_MAX * 5 + 128);
    out.extend_from_slice(&SIGNATURE);

    // IHDR: width, height, bit depth 8, colour type 0 (greyscale), deflate,
    // filter method 0, not interlaced. The harness refuses an interlaced PNG
    // rather than guessing at one, and this never writes one.
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&(w as u32).to_be_bytes());
    ihdr.extend_from_slice(&(h as u32).to_be_bytes());
    ihdr.extend_from_slice(&[8, 0, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &zlib_stored(&raw));
    chunk(&mut out, b"IEND", &[]);
    Ok(out)
}

/// One chunk: length, type, body, CRC over the type and the body.
fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    let mut crc = crc32(0xffff_ffff, kind);
    crc = crc32(crc, body);
    out.extend_from_slice(&(crc ^ 0xffff_ffff).to_be_bytes());
}

/// A zlib stream of stored deflate blocks over `data`.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    // CMF 0x78: deflate, 32 KiB window. FLG 0x01 makes (CMF << 8 | FLG) a
    // multiple of 31, which is the header's own check.
    let mut out = vec![0x78, 0x01];
    if data.is_empty() {
        out.extend_from_slice(&[0x01, 0x00, 0x00, 0xff, 0xff]);
    } else {
        let mut at = 0;
        while at < data.len() {
            let take = (data.len() - at).min(STORED_MAX);
            let last = at + take == data.len();
            out.push(if last { 1 } else { 0 });
            out.extend_from_slice(&(take as u16).to_le_bytes());
            out.extend_from_slice(&(!(take as u16)).to_le_bytes());
            out.extend_from_slice(&data[at..at + take]);
            at += take;
        }
    }
    out.extend_from_slice(&adler32(data).to_be_bytes());
    out
}

/// The PNG chunk CRC, which is the ordinary CRC-32.
///
/// Bit by bit rather than through a table: it runs over the chunk headers and
/// the one big IDAT once per file, on a bench, and a 1 KiB table in the
/// shipped binary to save a few milliseconds there would be the wrong way
/// round.
fn crc32(seed: u32, data: &[u8]) -> u32 {
    let mut crc = seed;
    for byte in data {
        crc ^= *byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    crc
}

/// The zlib checksum: two sums modulo 65521, the low one of the bytes and the
/// high one of the low.
fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for byte in data {
        a = (a + *byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

// ------------------------------------------------------------- the screenshot
//
// Round 20. `libra2-ui/src/input.rs` says WHEN - both page buttons held together for a
// second - and this says everything after that except the two things only the
// app can do: hand over the frame it is showing, and flash the panel to say
// the picture was taken.

/// The directory a shot lands in, under the card's own mount point.
pub const DIR_NAME: &str = "screenshots";

/// What a shot is called when there is nothing to name it after.
pub const UNNAMED: &str = "screen";

/// The mount table, read before anything is written.
const MOUNTS: &str = "/proc/mounts";

/// Where the shots go: `/mnt/onboard/screenshots`.
///
/// ON THE CARD AND NOWHERE ELSE, which is `libra2-ui/src/prefs.rs`'s rule and its
/// reason: p1 is wiped by every flash, and a picture somebody took in order
/// to show it to somebody else is exactly the file that has to survive one.
pub fn dir() -> std::path::PathBuf {
    std::path::Path::new(crate::sysfs::BOOKS_MOUNT).join(DIR_NAME)
}

/// The moment, in UTC, as `20260904-101500`.
///
/// UTC and not the reader's zone, for `libra2-ui/src/clock.rs`'s own reason: the zone is
/// a display choice that lives in `home.conf` and can change between two shots
/// of the same minute, and a directory listing that sorts by name has to sort
/// by time. It is also the shape `tools/shot.sh` gives the captures it takes
/// over the cable, so a shot from the glass and a shot from the Mac sit in one
/// order beside each other.
pub fn stamp(secs: i64) -> String {
    let c = crate::clock::civil(secs);
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        c.year, c.month, c.day, c.hour, c.minute, c.second
    )
}

/// What was on the glass, as something a file name can carry.
///
/// The launcher hands its current page, the reader the first bytes of the
/// book's digest. Neither can hold a character that would need quoting on a
/// computer, but a name is a name and this is the last place before one is
/// written: lower case, letters, digits and dashes, and a run of anything
/// else is one dash. Empty comes back as [`UNNAMED`] rather than as a file
/// called `20260904-101500-.png`.
pub fn tag(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        UNNAMED.to_string()
    } else {
        trimmed.to_string()
    }
}

/// The whole name: the UTC moment, then what was on the glass.
pub fn file_name(secs: i64, what: &str) -> String {
    format!("{}-{}.png", stamp(secs), tag(what))
}

/// A composited frame as the panel has it: one grey byte a pixel.
///
/// `words` is the RGB565 surface the software renderer drew, in the app's own
/// logical orientation, which is the picture the person holding the device is
/// looking at. `libra2-ui/src/fb.rs` turns it into the panel's native landscape on the
/// way to the mmap and `tools/fb2png.py` turns it back; taking it here means
/// the file needs neither.
///
/// `inverted` is the reader's Dark Mode, and it is not a preference this reads
/// but a fact about the frame: the reader draws a light page and complements
/// it between the render and the blit (`libra2-reader/src/dark.rs`), so the buffer in
/// memory is the negative of what the glass is carrying. Complementing here
/// puts the shot back on the panel's side of that.
pub fn from_frame(words: impl Iterator<Item = u16>, inverted: bool) -> Vec<u8> {
    words
        .map(|w| crate::grey::from_rgb565(if inverted { !w } else { w }))
        .collect()
}

/// Why a shot was not written.
///
/// Two cases and not one string, because the apps answer them differently: a
/// card that is on a computer is a thing the person holding the device can put
/// right and is worth a line on the glass in their own words, and a write that
/// failed is a fault worth its own sentence in the log. Both are loud; neither
/// is a shot that quietly did not happen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotSaved {
    /// The card is not mounted, so there is nowhere for a shot to go.
    NoCard,
    /// The frame would not encode, or the file would not go down.
    Failed(String),
}

impl std::fmt::Display for NotSaved {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotSaved::NoCard => write!(
                f,
                "{} is not mounted, so there is nowhere on the card for a screenshot and \
                 nothing was written",
                crate::sysfs::BOOKS_MOUNT
            ),
            NotSaved::Failed(e) => write!(f, "{e}"),
        }
    }
}

/// Take the shot: refuse it when the card is not there, and otherwise write
/// the picture and say where it went.
pub fn save(px: &[u8], w: usize, h: usize, what: &str) -> Result<std::path::PathBuf, NotSaved> {
    let table = std::fs::read_to_string(MOUNTS).unwrap_or_default();
    let mounted = crate::sysfs::is_mounted(&table, crate::sysfs::BOOKS_MOUNT);
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    save_in(&dir(), mounted, px, w, h, secs, what)
}

/// The same, with the three facts the device supplies passed in, so a bench
/// can walk every branch of it.
///
/// THE MOUNT IS CHECKED FIRST and it is not a nicety. With p3 away
/// `/mnt/onboard` is an ordinary empty directory on p1, so a shot written
/// "to the card" would go on the partition the next flash destroys, and would
/// look exactly as though it had worked. `libra2-ui/src/prefs.rs` and the reader's
/// `write_auto_rotate` keep the same rule for the same reason.
pub fn save_in(
    dir: &std::path::Path,
    mounted: bool,
    px: &[u8],
    w: usize,
    h: usize,
    secs: i64,
    what: &str,
) -> Result<std::path::PathBuf, NotSaved> {
    if !mounted {
        return Err(NotSaved::NoCard);
    }
    let bytes = grey(px, w, h).map_err(NotSaved::Failed)?;
    std::fs::create_dir_all(dir)
        .map_err(|e| NotSaved::Failed(format!("cannot make {}: {e}", dir.display())))?;
    let path = dir.join(file_name(secs, what));
    std::fs::write(&path, &bytes)
        .map_err(|e| NotSaved::Failed(format!("cannot write {}: {e}", path.display())))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Read the file back with nothing but this file's own arithmetic: the
    /// chunks, their lengths and their CRCs, and the stored blocks inside the
    /// zlib stream. A round trip and not a golden file, so what is checked is
    /// the format rather than a copy of last week's output.
    fn decode(png: &[u8]) -> (usize, usize, Vec<u8>) {
        assert_eq!(&png[..8], &SIGNATURE, "the signature is wrong");
        let mut at = 8;
        let mut size = (0usize, 0usize);
        let mut raw = Vec::new();
        let mut ended = false;
        while at < png.len() {
            let len = u32::from_be_bytes(png[at..at + 4].try_into().unwrap()) as usize;
            let kind: [u8; 4] = png[at + 4..at + 8].try_into().unwrap();
            let body = &png[at + 8..at + 8 + len];
            let want = u32::from_be_bytes(png[at + 8 + len..at + 12 + len].try_into().unwrap());
            let mut crc = crc32(0xffff_ffff, &kind);
            crc = crc32(crc, body);
            assert_eq!(crc ^ 0xffff_ffff, want, "the CRC of {:?} is wrong", kind);
            match &kind {
                b"IHDR" => {
                    size.0 = u32::from_be_bytes(body[0..4].try_into().unwrap()) as usize;
                    size.1 = u32::from_be_bytes(body[4..8].try_into().unwrap()) as usize;
                    assert_eq!(&body[8..], &[8, 0, 0, 0, 0], "not 8-bit greyscale, or interlaced");
                }
                b"IDAT" => {
                    assert_eq!(body[0], 0x78, "not a deflate zlib header");
                    assert_eq!(
                        (u16::from_be_bytes([body[0], body[1]]) % 31),
                        0,
                        "the zlib header check fails"
                    );
                    let mut i = 2;
                    let stream_end = body.len() - 4;
                    loop {
                        let last = body[i] & 1 == 1;
                        assert_eq!(body[i] >> 1, 0, "not a stored block");
                        let n = u16::from_le_bytes([body[i + 1], body[i + 2]]) as usize;
                        let m = u16::from_le_bytes([body[i + 3], body[i + 4]]);
                        assert_eq!(m, !(n as u16), "the stored block's NLEN is wrong");
                        raw.extend_from_slice(&body[i + 5..i + 5 + n]);
                        i += 5 + n;
                        if last {
                            break;
                        }
                    }
                    assert_eq!(i, stream_end, "the stored blocks do not fill the stream");
                    let sum = u32::from_be_bytes(body[stream_end..].try_into().unwrap());
                    assert_eq!(sum, adler32(&raw), "the adler32 is wrong");
                }
                b"IEND" => {
                    assert_eq!(len, 0);
                    ended = true;
                }
                other => panic!("an unexpected chunk: {other:?}"),
            }
            at += 12 + len;
        }
        assert!(ended, "there is no IEND");
        assert_eq!(at, png.len(), "there are bytes after the last chunk");

        // Undo the filter bytes, which are all None.
        let mut px = Vec::with_capacity(size.0 * size.1);
        for row in 0..size.1 {
            let start = row * (1 + size.0);
            assert_eq!(raw[start], 0, "row {row} is filtered");
            px.extend_from_slice(&raw[start + 1..start + 1 + size.0]);
        }
        (size.0, size.1, px)
    }

    #[test]
    fn a_page_of_grey_comes_back_pixel_for_pixel() {
        // A real page's shape, so the multi-block path is the one under test:
        // 1680 rows of 1265 bytes is 2,125,200, which is 33 stored blocks.
        let (w, h) = (1264usize, 1680usize);
        let px: Vec<u8> = (0..w * h).map(|i| ((i * 7 + i / w) % 256) as u8).collect();
        let png = grey(&px, w, h).expect("the page encodes");
        let (gw, gh, back) = decode(&png);
        assert_eq!((gw, gh), (w, h));
        assert_eq!(back, px);
        assert!(png.len() > w * h, "the file is smaller than its own pixels");
        // 33 blocks of at most 65535, plus five bytes of header each.
        assert!(png.len() < w * h + h + 1024, "the file carries more than the pixels and the frames");
    }

    #[test]
    fn the_small_shapes_are_right_too() {
        // One pixel, one row, one column, and a block boundary: 65535 bytes of
        // raw is exactly one full stored block, so 65536 is where the second
        // one starts.
        for (w, h) in [(1usize, 1usize), (7, 1), (1, 7), (255, 257), (65535, 1)] {
            let px: Vec<u8> = (0..w * h).map(|i| (i % 251) as u8).collect();
            let png = grey(&px, w, h).unwrap_or_else(|e| panic!("{w}x{h}: {e}"));
            let (gw, gh, back) = decode(&png);
            assert_eq!((gw, gh), (w, h), "{w}x{h}");
            assert_eq!(back, px, "{w}x{h}");
        }
    }

    #[test]
    fn paper_and_ink_are_the_bytes_they_went_in_as() {
        let px = [0u8, 36, 73, 109, 146, 182, 219, 255];
        let png = grey(&px, 8, 1).expect("encodes");
        let (_, _, back) = decode(&png);
        assert_eq!(back, px, "the encoder is not lossless");
    }

    #[test]
    fn a_buffer_that_is_not_the_picture_is_a_sentence_and_not_a_panic() {
        let e = grey(&[0u8; 10], 4, 4).expect_err("10 bytes is not 4 by 4");
        assert!(e.contains("10 bytes") && e.contains("16"), "{e}");
        assert!(grey(&[], 0, 4).is_err());
        assert!(grey(&[], 4, 0).is_err());
    }

    // ---------------------------------------------------- the screenshot

    /// A directory that goes away with the test, whatever it did.
    fn scratch(name: &str) -> std::path::PathBuf {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-shot-{}-{}", std::process::id(), name));
        let _ = std::fs::remove_dir_all(&p);
        p
    }

    #[test]
    fn the_shots_go_on_the_card_and_nowhere_else() {
        assert_eq!(
            dir(),
            std::path::Path::new("/mnt/onboard").join("screenshots"),
            "a shot written anywhere but the card is a shot the next flash destroys"
        );
    }

    #[test]
    fn the_name_is_the_utc_moment_and_then_what_was_on_the_glass() {
        // 2026-09-04T10:15:00Z, which is the shape tools/shot.sh writes on
        // the Mac: sorting the directory by name sorts it by time.
        let secs = crate::clock::from_civil(2026, 9, 4, 10, 15, 0);
        assert_eq!(stamp(secs), "20260904-101500");
        assert_eq!(file_name(secs, "home"), "20260904-101500-home.png");
        // The reader's half: a book is named by the front of its digest.
        assert_eq!(
            file_name(secs, "3f2a1b4c5d6e"),
            "20260904-101500-3f2a1b4c5d6e.png"
        );
        // Midnight is not a special case and neither is a leap day.
        assert_eq!(stamp(crate::clock::from_civil(2028, 2, 29, 0, 0, 0)), "20280229-000000");
    }

    #[test]
    fn a_tag_is_something_a_file_name_can_carry() {
        assert_eq!(tag("home"), "home");
        assert_eq!(tag("bluetooth"), "bluetooth");
        assert_eq!(tag("Date and time"), "date-and-time");
        // A run of anything else is one dash, and the ends are trimmed.
        assert_eq!(tag("  a//b  "), "a-b");
        assert_eq!(tag("../../etc/passwd"), "etc-passwd");
        // Nothing left is a name of its own rather than an empty slot.
        assert_eq!(tag(""), UNNAMED);
        assert_eq!(tag("///"), UNNAMED);
    }

    #[test]
    fn with_the_card_away_nothing_is_written_and_the_sentence_says_why() {
        let dir = scratch("no-card");
        let e = save_in(&dir, false, &[0u8; 4], 2, 2, 0, "home")
            .expect_err("a shot with no card is a refusal");
        assert_eq!(e, NotSaved::NoCard);
        let said = e.to_string();
        assert!(said.contains("/mnt/onboard") && said.contains("not mounted"), "{said}");
        assert!(
            !dir.exists(),
            "the directory was made on p1, which is the partition the next flash wipes"
        );
    }

    #[test]
    fn a_shot_lands_in_the_directory_and_reads_back_pixel_for_pixel() {
        let dir = scratch("card");
        let (w, h) = (8usize, 4usize);
        let px: Vec<u8> = (0..w * h).map(|i| (i * 7) as u8).collect();
        let secs = crate::clock::from_civil(2026, 9, 4, 10, 15, 0);
        let path = save_in(&dir, true, &px, w, h, secs, "library").expect("the shot is written");
        assert_eq!(path, dir.join("20260904-101500-library.png"));
        let (gw, gh, back) = decode(&std::fs::read(&path).expect("read it back"));
        assert_eq!((gw, gh), (w, h));
        assert_eq!(back, px);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_that_is_not_the_size_it_says_is_a_sentence_and_writes_nothing() {
        let dir = scratch("short");
        let e = save_in(&dir, true, &[0u8; 10], 40, 30, 0, "home").expect_err("10 bytes is not it");
        assert!(e.to_string().contains("10 bytes"), "{e}");
        assert!(matches!(e, NotSaved::Failed(_)), "a short frame is a fault, not a missing card");
        assert!(!dir.join("19700101-000000-home.png").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_frame_becomes_the_grey_the_panel_is_given() {
        // Paper, ink and the six between: the frame carries the launcher's
        // own RGB565 and the shot carries what libra2-ui/src/fb.rs would hand the
        // panel for it.
        let levels: Vec<u8> = crate::grey::BODY.to_vec();
        let words: Vec<u16> = levels.iter().map(|g| crate::grey::to_rgb565(*g)).collect();
        let px = from_frame(words.iter().copied(), false);
        for (i, g) in levels.iter().enumerate() {
            assert!(px[i].abs_diff(*g) <= 2, "level {g} came back as {}", px[i]);
        }

        // DARK MODE. The reader complements the frame between the render and
        // the blit, so the buffer in memory is the negative of the glass and
        // the shot has to be the glass.
        let dark = from_frame(words.iter().copied(), true);
        for (i, g) in levels.iter().enumerate() {
            let want = 255 - *g;
            assert!(dark[i].abs_diff(want) <= 2, "level {g} inverted came back as {}", dark[i]);
        }
    }
}
