//! The book's cover and the four facts about it, for the faces the shell
//! draws while this reader is not running.
//!
//! Round 17c part B2. Part A (DEVIATIONS 405) drew the sleep and powered-off
//! faces from the splash; part B1 (DEVIATIONS 406) got the cover out of
//! crengine and into a buffer a Rust reader owns. This is the piece in the
//! middle: the reader writes down what it is reading, and the launcher
//! composes the card from it (B3). **This round draws no card.**
//!
//! # Two files, and what is in them
//!
//! `/var/lib/libra2/reader/cover.pgm` is the picture, and the picture ONLY:
//! no plate, no letterbox, no title drawn into it. `Document::cover(1008,
//! 1520)` hands back the cover scaled to fit that box with its aspect kept
//! and compacted to the front of its own buffer, so what is written here is
//! the drawn size and not the box (DEVIATIONS 406: a 600 by 900 cover comes
//! back 1008 by 1512, width binding). The launcher's card centres it, which
//! is why the pad is not baked in.
//!
//! 1008 by 1520 is the sleep face's own plate: the panel inset 80 px on every
//! side (`docs/reader-survey/photos.md` section 3.2), measured off the three
//! sleep screenshots rather than chosen.
//!
//! `face.conf` is the facts, in the launcher's flat `KEY=value` idiom:
//! `path`, `title`, `author` and `percent`. The percentage is the integer one
//! the progress bar draws (`bands::Where::percent`), so the card and the bar
//! cannot come to disagree about how far in the reader is.
//!
//! # A book with no cover
//!
//! Writes no `cover.pgm` AND REMOVES A STALE ONE, which is the half that
//! matters: the file is the last book read, so leaving the previous book's
//! cover there would put the wrong picture on the sleeping device. The facts
//! are still written, so the card can say the title and the author of a book
//! that has no artwork.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason. It takes the cover as a slice, a width and
//! a height rather than as a `crengine::Grey`, so the PGM writer and the
//! atomic rename are checked by the crate's ordinary `cargo test` with no
//! engine anywhere near them. `libra2-reader/src/app.rs` is the one line that calls
//! `Document::cover` and hands the bytes over.

use std::path::{Path, PathBuf};

/// The plate the launcher's faces are composed on: the panel inset 80 px on
/// all four sides. The cover is fitted inside it with its aspect kept.
pub const COVER_W: u32 = 1008;
pub const COVER_H: u32 = 1520;

/// The thumbnail Home's row draws, measured off stock's own framebuffer.
///
/// `~/Downloads/kobostockui/reader2/png/screen_012.png`, the Home screen of a
/// unit with one book in progress: the plate runs x 80 to 335 and y 242 to
/// 580, which is 256 by 339 with a one pixel hairline around it. Round 21's
/// brief says 256 by 338 from a photograph; the framebuffer says 339 and the
/// framebuffer is the truth (`docs/round-21-home.md` section 2).
///
/// **THE BOX, NOT THE PICTURE (round 39b).** These two are what the engine is
/// asked to fit a cover INSIDE, with its aspect kept; what is written to
/// `<sha>.thumb.pgm` is the jacket that comes back, at its own size. Until
/// round 39b the jacket was centred on a paper card of exactly this size and
/// that card was the file, so the only aspect anything downstream could read
/// was 256/339 and every plate the launcher drew came out the card's shape with
/// the paper painted into the picture. Stock hugs: on screen_012 every frame is
/// its cover's outline plus the hairline. `home::plate_w` is the one rule that
/// turns the jacket's aspect into a plate width, on Home's row, in the carousel
/// and in My Library's grid.
///
/// A plate is still 256 by 339 for a book with NO artwork, which has no aspect
/// to hug, and for the two sheets in the reading view, whose box is a measured
/// one: `read_plate` centres the jacket for them through [`plate`].
pub const THUMB_W: u32 = 256;
pub const THUMB_H: u32 = 339;

pub const COVER_FILE: &str = "cover.pgm";
pub const FACE_FILE: &str = "face.conf";

/// THE ONE FILE OF THIS ROUND'S THREE THAT STAYS ON p1, named here because
/// this reader has to know not to carry it (`store::is_durable_name`).
///
/// The reader never writes it. The launcher composes it from the two files
/// above and leaves it at `/var/lib/libra2/reader/face-off.pgm`, where
/// `mainline/rootfs/etc/init.d/S21libra2-splash` reads it during a halt - by
/// an absolute path, from a script that runs long after every process here is
/// gone. It is a re-render of `cover.pgm` and is written again the first time
/// the launcher sees a new book, so it is cache by nature and losing it to a
/// flash costs one halt's picture. `libra2-ui/src/face.rs` carries the same spelling for
/// the launcher's side and `tests/89c-reader.sh` holds the two together.
pub const OFF_FILE: &str = "face-off.pgm";

/// What the card is told about the book.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Facts {
    /// The book's own path, so the launcher can tell one book from another
    /// without opening either.
    pub path: String,
    pub title: String,
    pub author: String,
    /// The integer percentage the progress bar draws.
    pub percent: u32,
    /// WHICH BOOK, as the digest that names every one of this book's sidecars
    /// (round 37).
    ///
    /// `store::digest_of`, written here because this is the one program that
    /// has a book to hash. It is what lets the reader ask "is `cover.pgm`
    /// already this book's cover" without rendering one to find out, and what
    /// lets the launcher ask "is `face-off.pgm` already this book's face"
    /// without reading two megabytes.
    pub digest: String,
}

impl Facts {
    /// The file as it goes to disk.
    ///
    /// NEWLINES AND EQUALS SIGNS ARE STRIPPED OUT OF THE VALUES, not escaped.
    /// A title with a newline in it would otherwise write a second key, and a
    /// flat file has no quoting to reach for. Stripping is loud in the one way
    /// that matters: the card draws the title with a space where the odd
    /// character was, rather than the launcher reading half a file.
    pub fn render(&self) -> String {
        self.render_as(
            "# libra2-linux reader: the book the sleep and powered-off faces are for.",
        )
    }

    /// The same four keys under a different first line.
    ///
    /// Round 21 gave these facts a second reader: Home's row keeps one file
    /// per recent book (`store::home_file_for_in`) and it holds exactly what
    /// `face.conf` holds, because Home wants exactly what the sleeping face
    /// wants. ONE RENDERER AND ONE PARSER for both, so a key cannot be spelled
    /// one way in one file and another way in the other; only the comment at
    /// the top says which file you are looking at, and that is the half a
    /// person reading the card needs.
    pub fn render_as(&self, headline: &str) -> String {
        format!(
            "{headline}\n\
             # Written by the reader when a book is opened and when it is closed.\n\
             # percent is the whole number the reading view's progress bar draws.\n\
             # digest names this book's sidecars, and says which book the cover\n\
             # and the powered-off face beside them are of.\n\
             path={}\n\
             title={}\n\
             author={}\n\
             percent={}\n\
             digest={}\n",
            flat(&self.path),
            flat(&self.title),
            flat(&self.author),
            self.percent.min(100),
            flat(&self.digest),
        )
    }
}

/// One value, flattened onto one line of a flat file.
fn flat(s: &str) -> String {
    s.chars()
        .map(|c| if c == '\n' || c == '\r' || c == '=' || c == '#' { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_string()
}

/// A binary PGM (`P5`) of an 8 bit greyscale image.
///
/// P5 rather than PNG, and it is the same choice round 1's headless test made
/// for the same reason: the launcher has no image decoder and this repository
/// does not add one to draw one picture. The header is four ASCII fields and
/// the body is the rows, so the reader that writes it and the launcher that
/// reads it need eleven lines of code between them.
///
/// `rows` is the picture with tight rows, `w * h` bytes. A slice that is not
/// that length is refused rather than padded: a short buffer would write a
/// file whose header lies about its own body.
pub fn pgm(w: u32, h: u32, rows: &[u8]) -> Result<Vec<u8>, String> {
    let want = (w as usize) * (h as usize);
    if w == 0 || h == 0 {
        return Err(format!("a cover of {w} by {h} is not a picture"));
    }
    if rows.len() != want {
        return Err(format!(
            "the cover is {w} by {h}, which is {want} bytes, and {} arrived",
            rows.len()
        ));
    }
    let header = format!("P5\n{w} {h}\n255\n");
    let mut out = Vec::with_capacity(header.len() + want);
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(rows);
    Ok(out)
}

/// A cover, centred on a paper plate of exactly `pw` by `ph`.
///
/// The engine hands back a cover already fitted inside the box it was asked
/// for, so it is at most as wide and at most as tall as the plate and usually
/// short in one axis: a 2:3 jacket in a 256 by 339 box leaves 30 px of paper
/// down each side. Stock's own plate is the artwork edge to edge because that
/// jacket happens to carry its own white border; ours centres, which is the
/// same rule `face::fit` follows for the sleeping face and the reason a squat
/// cover is not stretched into a shape nobody would recognise.
///
/// A picture BIGGER than the plate is refused rather than cropped: it would
/// mean the caller asked the engine for one size and handed this another, and
/// a silently cropped cover is a bug that looks like a design.
pub fn plate(pw: u32, ph: u32, w: u32, h: u32, rows: &[u8]) -> Result<Vec<u8>, String> {
    let want = (w as usize) * (h as usize);
    if rows.len() != want {
        return Err(format!(
            "the cover is {w} by {h}, which is {want} bytes, and {} arrived",
            rows.len()
        ));
    }
    if w > pw || h > ph {
        return Err(format!(
            "a {w} by {h} cover does not fit a {pw} by {ph} plate"
        ));
    }
    let mut out = vec![255u8; (pw as usize) * (ph as usize)];
    let x0 = ((pw - w) / 2) as usize;
    let y0 = ((ph - h) / 2) as usize;
    for row in 0..h as usize {
        let from = row * w as usize;
        let to = (y0 + row) * pw as usize + x0;
        out[to..to + w as usize].copy_from_slice(&rows[from..from + w as usize]);
    }
    Ok(out)
}

/// Write a file whole and then rename it into place.
///
/// `store::save`'s own rule and its own reason: a reader who pulls the power
/// out mid-write finds either the old file or the new one and never half of
/// either. The rename is on the same filesystem by construction, both names
/// being in the same directory.
fn atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temp = path.with_extension("new");
    std::fs::write(&temp, bytes).map_err(|e| format!("cannot write {}: {e}", temp.display()))?;
    match std::fs::rename(&temp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&temp);
            Err(format!("cannot put {} in place: {e}", path.display()))
        }
    }
}

pub fn cover_path(dir: &Path) -> PathBuf {
    dir.join(COVER_FILE)
}

pub fn face_path(dir: &Path) -> PathBuf {
    dir.join(FACE_FILE)
}

/// What is to be done about the picture beside the facts (round 37).
///
/// Three answers and not two, and the third is the whole of this round's rule
/// about covers: a book's cover does not change, so the second open of a book
/// asks the engine for nothing and the picture already on the disk is left
/// exactly where it is. Before this there were two answers - here it is, or
/// there is none - and "there is none" REMOVES a stale picture, which is right
/// for a book with no artwork and catastrophic for a book whose cover simply
/// was not asked for.
#[derive(Clone, Copy, Debug)]
pub enum Cover<'a> {
    /// The engine's answer: the drawn size and the picture's own bytes.
    Rendered(u32, u32, &'a [u8]),
    /// The engine says this book has no artwork, so a picture left by the last
    /// book is removed.
    Absent,
    /// Nothing was asked, because the picture on the disk is already this
    /// book's. It is not written and it is not removed.
    Kept,
}

/// Which of the two pictures this book still owes (round 37).
///
/// `digest` is this book's; `last` is the digest in the `face.conf` that is
/// already there, which is the book the cover on the disk is of. `thumb` is
/// where this book's own plate would be.
///
/// THE COVER IS THE LAST BOOK'S AND THE THUMBNAIL IS EVERY BOOK'S, which is
/// why the two questions are different questions. `cover.pgm` is one file that
/// the sleeping face and the powered-off face are made from, so it is owed
/// whenever the last book is not this book. `<sha>.thumb.pgm` is per book and
/// a book's cover does not change, so it is owed exactly once, ever.
///
/// A book with no artwork owes a thumbnail for ever and pays nothing for it:
/// the engine is asked, says no, and nothing is rendered or written. What this
/// bounds is the case that costs something.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Wanted {
    pub cover: bool,
    pub thumb: bool,
}

impl Wanted {
    /// Is there anything at all to ask the engine for?
    pub fn any(&self) -> bool {
        self.cover || self.thumb
    }
}

pub fn wanted(cache: &Path, thumb: &Path, digest: &str, last: &str) -> Wanted {
    Wanted {
        // An empty digest on either side is "cannot say", and cannot say is
        // asked again: a face.conf from before round 37 carries none, and a
        // book whose digest could not be taken has no sidecars at all.
        cover: digest.is_empty()
            || last.is_empty()
            || digest != last
            || !cover_path(cache).is_file(),
        // ROUND 39B: A PLATE FROM BEFORE THIS ROUND IS ALSO OWED ONE.
        //
        // The picture is right and its shape is not: the jacket is centred on a
        // paper card, so everything downstream reads the card's aspect. There
        // is no version in the file and nothing to migrate it with, so the file
        // is asked about itself.
        thumb: !thumb.is_file() || is_padded_plate(thumb),
    }
}

/// Is the picture at `path` a plate from before round 39b: a jacket centred on
/// a paper card of exactly [`THUMB_W`] by [`THUMB_H`]?
///
/// # The signature, and why it is not just "256 by 339"
///
/// A jacket whose own aspect happens to be 256/339 is written at exactly 256 by
/// 339 by this round too, and rewriting it every time the book is opened would
/// be an engine render and a file write for nothing. So the size is only half
/// the question. The other half is the paper the old plate added:
///
/// - the file is exactly `THUMB_W` by `THUMB_H`;
/// - one PAIR of opposite edges is entirely paper - both end columns, or both
///   end rows;
/// - and the other pair is NOT.
///
/// The last condition is what tells a padded plate from a jacket that carries
/// its own white border. `plate` fitted the cover inside the card and centred
/// it, and the engine returns a cover fitted to the box with its aspect kept,
/// so exactly one axis was ever short: a plate has paper down two sides or
/// across two ends, never round all four. Artwork with a white border round the
/// whole of it has all four, and is left alone.
///
/// # What it costs
///
/// One read of an 87 kB file per open of a book that still has an old plate,
/// and one read of the header plus two columns or two rows afterwards. It is
/// asked once per open and only for books that already have a thumbnail.
///
/// A file that cannot be read or is not a P5 at this size answers false: a
/// picture nothing can parse is not a picture this round can say anything
/// about, and `write_home` will not be asked to replace something it cannot
/// describe.
pub fn is_padded_plate(path: &Path) -> bool {
    let Ok(bytes) = std::fs::read(path) else { return false };
    padded(&bytes)
}

/// [`is_padded_plate`] on the bytes, so the rule can be walked without a file.
pub fn padded(bytes: &[u8]) -> bool {
    let Some((w, h, at)) = pgm_header(bytes) else { return false };
    if (w, h) != (THUMB_W, THUMB_H) {
        return false;
    }
    let (w, h) = (w as usize, h as usize);
    let px = &bytes[at..];
    if px.len() < w * h {
        return false;
    }
    let column_is_paper =
        |x: usize| (0..h).all(|y| px[y * w + x] == PAPER);
    let row_is_paper = |y: usize| px[y * w..y * w + w].iter().all(|&p| p == PAPER);
    let sides = column_is_paper(0) && column_is_paper(w - 1);
    let ends = row_is_paper(0) && row_is_paper(h - 1);
    sides != ends
}

/// The one value this module calls paper, which is [`plate`]'s own fill and the
/// panel's white.
const PAPER: u8 = 255;

/// The width, the height and where the pixels start, out of a binary P5 header.
///
/// Only P5 and only maxval 255, which is the only thing this project writes.
/// The fields are separated by whitespace and a `#` runs to the end of its
/// line, which is the format's own grammar; nothing here writes a comment, and
/// reading one costs four lines.
fn pgm_header(bytes: &[u8]) -> Option<(u32, u32, usize)> {
    let mut at = 0usize;
    let mut field = || -> Option<String> {
        loop {
            while at < bytes.len() && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            if at < bytes.len() && bytes[at] == b'#' {
                while at < bytes.len() && bytes[at] != b'\n' {
                    at += 1;
                }
                continue;
            }
            break;
        }
        let from = at;
        while at < bytes.len() && !bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at == from {
            return None;
        }
        String::from_utf8(bytes[from..at].to_vec()).ok()
    };
    if field()? != "P5" {
        return None;
    }
    let w: u32 = field()?.parse().ok()?;
    let h: u32 = field()?.parse().ok()?;
    if field()? != "255" {
        return None;
    }
    // Exactly ONE whitespace byte between the header and the body, which is the
    // format's rule and what `pgm` writes.
    Some((w, h, at + 1))
}

/// Write the facts, and the cover when this book still owes one.
///
/// TWO DIRECTORIES SINCE ROUND 37. `data` is the card, where `face.conf` goes
/// because the four facts in it are the only record of which book was last
/// read. `cache` is p1, where `cover.pgm` goes because it is a picture the
/// engine can make again and 1.5 MB of it was being written to a vfat card
/// mounted `flush` on the way out of every book.
///
/// Every failure is one sentence in the returned list and none of them is
/// fatal: a reader who cannot write a sleep card should still be able to read
/// the book in front of them.
pub fn write(data: &Path, cache: &Path, facts: &Facts, cover: Cover<'_>) -> Vec<String> {
    let mut said = Vec::new();
    if let Err(e) = std::fs::create_dir_all(data) {
        said.push(format!("cannot make {}: {e}", data.display()));
        return said;
    }
    if let Err(e) = std::fs::create_dir_all(cache) {
        said.push(format!("cannot make {}: {e}", cache.display()));
        return said;
    }
    match cover {
        Cover::Rendered(w, h, rows) => match pgm(w, h, rows) {
            Ok(bytes) => {
                if let Err(e) = atomically(&cover_path(cache), &bytes) {
                    said.push(e);
                }
            }
            Err(e) => said.push(e),
        },
        Cover::Absent => {
            let path = cover_path(cache);
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => said.push(format!(
                    "this book has no cover and {} could not be removed: {e}. The \
                     sleeping device would show the last book's cover.",
                    path.display()
                )),
            }
        }
        Cover::Kept => {}
    }
    if let Err(e) = atomically(&face_path(data), facts.render().as_bytes()) {
        said.push(e);
    }
    said
}

/// One plate, on its own, for `libra2-reader --thumb` (round 23).
///
/// [`write_home`] without the record beside it: My Library's index keeps its
/// own thumbnails, numbered rather than named after a digest, and the launcher
/// asks for one by running this binary with a path to write to. The fitting,
/// the PGM and the atomic rename are the ones that were already here, which is
/// what makes the picture in the library and the picture on Home the same
/// picture.
///
/// The returned list is empty when it worked, and is one sentence per failure
/// otherwise, which is this module's own idiom.
pub fn write_thumb(out: &Path, w: u32, h: u32, rows: &[u8]) -> Vec<String> {
    if let Some(dir) = out.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            return vec![format!("cannot make {}: {e}", dir.display())];
        }
    }
    // ROUND 39B: THE JACKET AT ITS OWN SIZE, and no paper round it. See
    // [`write_home`], which is the same change for the same reason.
    match pgm(w, h, rows) {
        Ok(bytes) => match atomically(out, &bytes) {
            Ok(()) => Vec::new(),
            Err(e) => vec![e],
        },
        Err(e) => vec![e],
    }
}

/// Home's record for ONE book: the facts, and a plate at [`THUMB_W`] by
/// [`THUMB_H`] beside them (round 21).
///
/// The paths come from `store.rs`, which is where the digest that names them
/// lives; the writing is here because this is where the atomic rename and the
/// PGM writer already are, and a second copy of either in a second file is a
/// second thing that can be wrong.
///
/// `cover` is the drawn size and the picture's own bytes, exactly as [`write`]
/// takes them, and a book with no artwork REMOVES a stale thumbnail: a row
/// showing the last book's jacket over this book's title would be worse than
/// the book glyph the launcher draws instead.
///
/// Every failure is one sentence in the returned list and none of them is
/// fatal, for [`write`]'s reason.
pub fn write_home(
    home: &Path,
    thumb: &Path,
    facts: &Facts,
    cover: Cover<'_>,
) -> Vec<String> {
    let mut said = Vec::new();
    if let Some(dir) = home.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            said.push(format!("cannot make {}: {e}", dir.display()));
            return said;
        }
    }
    // THE PLATE IS CACHE AND THE RECORD IS NOT (round 37), so the two now sit
    // on two partitions and the directory each is in has to be made.
    if let Some(dir) = thumb.parent() {
        if let Err(e) = std::fs::create_dir_all(dir) {
            said.push(format!("cannot make {}: {e}", dir.display()));
            return said;
        }
    }
    match cover {
        // ROUND 39B: THE JACKET AT ITS OWN SIZE, AND NO PAPER ROUND IT.
        //
        // The engine is asked for a cover fitted inside THUMB_W by THUMB_H with
        // its aspect kept, so what arrives is the jacket and is at most that
        // box; it used to be centred on a paper card of exactly 256 by 339 and
        // written as that. The card was a lie about the picture: the only
        // aspect anything downstream could read off the file was the card's
        // 0.755, so every plate the launcher drew came out at the card's shape
        // with the paper painted into the picture, and stock hugs (screen_012:
        // every frame is its cover's outline plus the hairline).
        //
        // So the header now carries the jacket's real dimensions and the body
        // is the jacket. `home::plate_w` turns that aspect into a plate width
        // on all three surfaces that draw one.
        Cover::Rendered(w, h, rows) => match pgm(w, h, rows) {
            Ok(bytes) => {
                if let Err(e) = atomically(thumb, &bytes) {
                    said.push(e);
                }
            }
            Err(e) => said.push(e),
        },
        Cover::Absent => match std::fs::remove_file(thumb) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => said.push(format!(
                "this book has no cover and {} could not be removed: {e}. Home's row \
                 would show the last book's jacket.",
                thumb.display()
            )),
        },
        Cover::Kept => {}
    }
    let body = facts.render_as("# libra2-linux reader: one book of Home's row.");
    if let Err(e) = atomically(home, body.as_bytes()) {
        said.push(e);
    }
    said
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-face-test-{}-{}", tag, std::process::id()));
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

    fn facts() -> Facts {
        Facts {
            path: "/mnt/onboard/books/regime-change.epub".to_string(),
            title: "Regime Change".to_string(),
            author: "Maggie Haberman and Jonathan Swan".to_string(),
            percent: 21,
            digest: "deadbeef".to_string(),
        }
    }

    #[test]
    fn the_plate_is_the_sleep_faces_own() {
        // Section 3.2 of the photograph survey: 1008 by 1520 at x 128, y 80,
        // which is the panel inset 80 px on every side.
        assert_eq!((COVER_W, COVER_H), (1008, 1520));
        assert_eq!(1264 - 2 * 128, COVER_W as i32);
        assert_eq!(1680 - 2 * 80, COVER_H as i32);
    }

    /// Round 21: Home's plate is stock's own box, and a cover is centred on
    /// it rather than stretched into it.
    #[test]
    fn the_home_plate_is_stocks_own_box_and_a_cover_is_centred_on_it() {
        // screen_012: x 80 to 335 and y 242 to 580.
        assert_eq!((THUMB_W, THUMB_H), (256, 339));
        assert_eq!(336 - 80, THUMB_W as i32);
        assert_eq!(581 - 242, THUMB_H as i32);

        // A 2:3 jacket fitted by height: 226 by 339, so 15 px of paper down
        // each side and none top or bottom.
        let (w, h) = (226u32, 339u32);
        let px = plate(THUMB_W, THUMB_H, w, h, &vec![7u8; (w * h) as usize])
            .expect("a plate");
        assert_eq!(px.len(), (THUMB_W * THUMB_H) as usize);
        let at = |x: u32, y: u32| px[(y * THUMB_W + x) as usize];
        assert_eq!(at(0, 0), 255, "the paper down the left");
        assert_eq!(at(14, 170), 255);
        assert_eq!(at(15, 170), 7, "and the cover from x 15");
        assert_eq!(at(240, 170), 7);
        assert_eq!(at(241, 170), 255, "to x 240");
        assert_eq!(at(128, 0), 7, "and edge to edge in the other axis");
        assert_eq!(at(128, THUMB_H - 1), 7);

        // A picture that does not fit is refused rather than cropped: it would
        // mean the caller asked the engine for one size and handed this
        // another, and a silently cropped cover is a bug that looks like a
        // design.
        assert!(plate(THUMB_W, THUMB_H, 300, 339, &vec![0; 300 * 339]).is_err());
        assert!(plate(THUMB_W, THUMB_H, 226, 400, &vec![0; 226 * 400]).is_err());
        // And a buffer that does not match its own size, for `pgm`'s reason.
        assert!(plate(THUMB_W, THUMB_H, 226, 339, &[0; 10]).is_err());
    }

    /// The two files Home reads for one book, and the one that goes away when
    /// a book has no artwork.
    #[test]
    fn a_books_home_record_is_the_facts_and_a_plate_beside_them() {
        let s = Scratch::new("home");
        let home = s.0.join("deadbeef.home");
        let thumb = s.0.join("deadbeef.thumb.pgm");
        let px = vec![9u8; (226 * 339) as usize];

        let said = write_home(&home, &thumb, &facts(), Cover::Rendered(226, 339, &px));
        assert!(said.is_empty(), "{said:?}");
        let text = std::fs::read_to_string(&home).expect("the record");
        // THE SAME FOUR KEYS `face.conf` CARRIES, and only the first line
        // differs, so a reader on the card can tell the two files apart.
        assert!(text.contains("path=/mnt/onboard/books/regime-change.epub\n"));
        assert!(text.contains("title=Regime Change\n"));
        assert!(text.contains("percent=21\n"));
        assert!(text.starts_with("# libra2-linux reader: one book of Home's row.\n"));
        // The same four keys `face.conf` carries, in the same order, so the
        // parser the launcher already has reads both files.
        let keys: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| l.split_once('=').map(|(k, _)| k))
            .collect();
        assert_eq!(keys, vec!["path", "title", "author", "percent", "digest"]);
        let pic = std::fs::read(&thumb).expect("the plate");
        // ROUND 39B: THE JACKET'S OWN SIZE, in the header and in the body. It
        // used to be 256 by 339 with 15 px of paper down each side, and the
        // paper was the only aspect anything downstream could read.
        assert!(pic.starts_with(b"P5\n226 339\n255\n"));
        assert_eq!(pic.len(), 15 + 226 * 339);

        // A book with no artwork REMOVES the last one's plate: a row showing
        // the wrong jacket over the right title is worse than the book glyph.
        let said = write_home(&home, &thumb, &facts(), Cover::Absent);
        assert!(said.is_empty(), "{said:?}");
        assert!(!thumb.exists());
        assert!(home.is_file(), "and the facts are still there");
        // Twice is not an error.
        assert!(write_home(&home, &thumb, &facts(), Cover::Absent).is_empty());
        assert!(!s.0.join("deadbeef.new").exists(), "nothing is left behind");

        // ROUND 37: A PLATE THAT IS ALREADY THERE IS LEFT ALONE. The record
        // is rewritten with the new page and the picture is not touched,
        // which is what makes a second open of a book cost no engine call.
        let said = write_home(&home, &thumb, &facts(), Cover::Rendered(226, 339, &px));
        assert!(said.is_empty(), "{said:?}");
        let was = std::fs::metadata(&thumb).unwrap().len();
        let mut on = facts();
        on.percent = 44;
        assert!(write_home(&home, &thumb, &on, Cover::Kept).is_empty());
        assert_eq!(std::fs::metadata(&thumb).unwrap().len(), was, "the plate was rewritten");
        assert!(std::fs::read_to_string(&home).unwrap().contains("percent=44\n"));
    }

    /// `libra2-reader --thumb`'s half of the same thing: the plate on its own,
    /// at a path somebody else chose (round 23).
    #[test]
    fn a_plate_can_be_written_on_its_own_for_my_librarys_index() {
        let s = Scratch::new("thumb");
        let out = s.0.join("thumb").join("0007.pgm");
        let px = vec![9u8; (226 * 339) as usize];

        let said = write_thumb(&out, 226, 339, &px);
        assert!(said.is_empty(), "{said:?}");
        let pic = std::fs::read(&out).expect("the plate");
        // EXACTLY what `write_home` writes, which is what lets one picture
        // serve Home's row and both of My Library's views: the jacket at its
        // own size since round 39b.
        assert!(pic.starts_with(b"P5\n226 339\n255\n"));
        assert_eq!(pic.len(), 15 + 226 * 339);
        assert!(!out.with_extension("new").exists(), "nothing is left behind");
    }

    /// Round 39b: a plate written before this round is a jacket centred on
    /// paper, and it is owed a rewrite. Everything else is left alone.
    #[test]
    fn a_padded_plate_is_told_from_a_jacket_and_from_a_white_border() {
        // The old shape: a 226 by 339 jacket centred on a 256 by 339 card, so
        // 15 columns of paper down each side and ink at the top and bottom
        // rows.
        let jacket = |w: u32, h: u32| vec![9u8; (w * h) as usize];
        let old = plate(THUMB_W, THUMB_H, 226, 339, &jacket(226, 339)).expect("the old plate");
        assert!(padded(&pgm(THUMB_W, THUMB_H, &old).unwrap()), "paper down two sides");

        // The other axis: a wide cover was padded across the ends instead.
        let wide = plate(THUMB_W, THUMB_H, 256, 300, &jacket(256, 300)).expect("a wide plate");
        assert!(padded(&pgm(THUMB_W, THUMB_H, &wide).unwrap()), "paper across two ends");

        // ROUND 39B'S OWN FILE: the jacket at its own size, whatever that is.
        assert!(!padded(&pgm(226, 339, &jacket(226, 339)).unwrap()));
        assert!(!padded(&pgm(256, 300, &jacket(256, 300)).unwrap()));

        // THE CASE THE SIZE ALONE WOULD GET WRONG. A jacket that really is 256
        // by 339 and carries its own white border has paper on all FOUR edges,
        // which is not what `plate` ever produced: it fitted the cover and
        // centred it, so exactly one axis was ever short. Rewriting this every
        // time the book was opened would be an engine render for nothing.
        let mut bordered = vec![9u8; (THUMB_W * THUMB_H) as usize];
        let (w, h) = (THUMB_W as usize, THUMB_H as usize);
        for x in 0..w {
            bordered[x] = 255;
            bordered[(h - 1) * w + x] = 255;
        }
        for y in 0..h {
            bordered[y * w] = 255;
            bordered[y * w + w - 1] = 255;
        }
        assert!(
            !padded(&pgm(THUMB_W, THUMB_H, &bordered).unwrap()),
            "white on all four edges is artwork, not a card"
        );

        // And a jacket that fills the card edge to edge is not padded either.
        assert!(!padded(&pgm(THUMB_W, THUMB_H, &jacket(THUMB_W, THUMB_H)).unwrap()));

        // Nothing that is not a P5 at this size is anything.
        assert!(!padded(b"not a picture"));
        assert!(!padded(&[]));
        assert!(!padded(&pgm(4, 3, &jacket(4, 3)).unwrap()));
    }

    /// And `wanted` acts on it: an old plate is asked for again, a new one is
    /// not.
    #[test]
    fn an_old_plate_is_owed_a_rewrite_and_a_new_one_is_not() {
        let s = Scratch::new("owed");
        let thumb = s.0.join("deadbeef.thumb.pgm");
        let cache = s.0.clone();
        std::fs::write(cover_path(&cache), b"P5\n1 1\n255\n\x00").expect("cover.pgm");

        // No plate at all: owed, which is what it always answered.
        assert!(wanted(&cache, &thumb, "abc", "abc").thumb);

        // The old shape: owed, and this is the round.
        let old = plate(THUMB_W, THUMB_H, 226, 339, &vec![9u8; 226 * 339]).expect("plate");
        std::fs::write(&thumb, pgm(THUMB_W, THUMB_H, &old).unwrap()).expect("the old plate");
        assert!(wanted(&cache, &thumb, "abc", "abc").thumb, "a padded plate is owed one");

        // This round's own: not owed, so a second open of a book still costs
        // the engine nothing.
        std::fs::write(&thumb, pgm(226, 339, &vec![9u8; 226 * 339]).unwrap()).expect("the jacket");
        assert!(!wanted(&cache, &thumb, "abc", "abc").thumb, "and the new one is left alone");
    }

    /// A cover the fitter cannot make sense of is one sentence back, not a
    /// half-written file.
    #[test]
    fn a_plate_that_cannot_be_made_says_so_and_writes_nothing() {
        let s = Scratch::new("thumb-bad");
        let out = s.0.join("0000.pgm");
        // Fewer bytes than the width and height claim.
        let said = write_thumb(&out, 226, 339, &[0u8; 4]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(!out.exists());
    }

    #[test]
    fn the_pgm_says_what_is_in_it() {
        let rows = vec![0x5a; 4 * 3];
        let out = pgm(4, 3, &rows).expect("a 4 by 3 picture");
        assert_eq!(&out[..11], b"P5\n4 3\n255\n");
        assert_eq!(out.len(), 11 + 12);
        assert_eq!(&out[11..], &rows[..]);
        // DEVIATIONS 406's own numbers: a 600 by 900 cover comes back 1008 by
        // 1512, so that is the shape this has to be able to write.
        let big = vec![0u8; 1008 * 1512];
        let out = pgm(1008, 1512, &big).expect("the fixture book's cover");
        assert!(out.starts_with(b"P5\n1008 1512\n255\n"));
        assert_eq!(out.len(), 17 + 1008 * 1512);
    }

    #[test]
    fn a_buffer_that_does_not_match_its_own_header_is_refused() {
        assert!(pgm(4, 3, &[0; 11]).is_err(), "a byte short");
        assert!(pgm(4, 3, &[0; 13]).is_err(), "a byte long");
        assert!(pgm(0, 3, &[]).is_err());
        assert!(pgm(4, 0, &[]).is_err());
    }

    #[test]
    fn the_facts_are_four_keys_and_the_bars_own_percentage() {
        let text = facts().render();
        assert!(text.contains("path=/mnt/onboard/books/regime-change.epub\n"));
        assert!(text.contains("title=Regime Change\n"));
        assert!(text.contains("author=Maggie Haberman and Jonathan Swan\n"));
        assert!(text.contains("percent=21\n"));
        assert!(text.contains("digest=deadbeef\n"));
        // A percentage that cannot be one is clamped rather than written.
        let mut f = facts();
        f.percent = 5000;
        assert!(f.render().contains("percent=100\n"));
    }

    #[test]
    fn a_title_cannot_write_a_second_key() {
        let mut f = facts();
        f.title = "Regime\nauthor=Somebody Else".to_string();
        let text = f.render();
        // One author line, and it is the real one.
        assert_eq!(text.matches("\nauthor=").count(), 1);
        assert!(text.contains("author=Maggie Haberman and Jonathan Swan\n"));
        assert!(text.contains("title=Regime author Somebody Else\n"));
    }

    #[test]
    fn both_files_land_and_a_book_with_no_cover_takes_the_old_one_away() {
        let s = Scratch::new("write");
        // TWO DIRECTORIES SINCE ROUND 37: the facts on the card, the picture
        // in the cache on p1.
        let data = s.0.join("card");
        let cache = s.0.join("p1");
        let rows = vec![0x40; 8 * 4];
        let said = write(&data, &cache, &facts(), Cover::Rendered(8, 4, &rows));
        assert!(said.is_empty(), "{said:?}");
        let cover = std::fs::read(cover_path(&cache)).expect("cover.pgm");
        assert!(cover.starts_with(b"P5\n8 4\n255\n"));
        assert!(!cover_path(&data).exists(), "the cover went to the card");
        assert!(std::fs::read_to_string(face_path(&data)).unwrap().contains("percent=21"));
        assert!(!face_path(&cache).exists(), "the facts went to p1");
        // Nothing is left behind by the atomic write.
        assert!(!cache.join("cover.new").exists());
        assert!(!data.join("face.new").exists());

        // The next book has no cover: the facts are rewritten and the stale
        // picture goes, because a sleeping device must not show the wrong one.
        let mut next = facts();
        next.title = "A Book With No Artwork".to_string();
        next.percent = 3;
        let said = write(&data, &cache, &next, Cover::Absent);
        assert!(said.is_empty(), "{said:?}");
        assert!(!cover_path(&cache).exists(), "the last book's cover is still there");
        let text = std::fs::read_to_string(face_path(&data)).unwrap();
        assert!(text.contains("title=A Book With No Artwork\n"));
        assert!(text.contains("percent=3\n"));

        // And a second book with no cover is not an error just because there
        // was nothing to remove.
        assert!(write(&data, &cache, &next, Cover::Absent).is_empty());

        // ROUND 37: A COVER THAT IS ALREADY THIS BOOK'S IS NEITHER REWRITTEN
        // NOR REMOVED. This is the difference between the third answer and
        // the second one, and getting it wrong would take the sleeping
        // device's picture away on the second open of the book it is of.
        assert!(write(&data, &cache, &facts(), Cover::Rendered(8, 4, &rows)).is_empty());
        let was = std::fs::metadata(cover_path(&cache)).unwrap().len();
        let mut on = facts();
        on.percent = 44;
        assert!(write(&data, &cache, &on, Cover::Kept).is_empty());
        assert_eq!(std::fs::metadata(cover_path(&cache)).unwrap().len(), was);
        assert!(std::fs::read_to_string(face_path(&data)).unwrap().contains("percent=44\n"));
    }

    /// ROUND 37: THE SECOND OPEN OF A BOOK RENDERS NOTHING.
    #[test]
    fn a_cover_is_asked_for_once_per_book_and_a_plate_once_ever() {
        let s = Scratch::new("wanted");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&cache).unwrap();
        let thumb = cache.join("aaa.thumb.pgm");
        let other = cache.join("bbb.thumb.pgm");

        // The first open of the first book on a device: both are owed.
        let first = wanted(&cache, &thumb, "aaa", "");
        assert_eq!(first, Wanted { cover: true, thumb: true });
        assert!(first.any());

        // Both are rendered and written.
        let rows = vec![0x40; 8 * 4];
        let px = vec![9u8; (226 * 339) as usize];
        write(&s.0, &cache, &facts(), Cover::Rendered(8, 4, &rows));
        write_home(&s.0.join("aaa.home"), &thumb, &facts(), Cover::Rendered(226, 339, &px));

        // THE SECOND OPEN OF THE SAME BOOK OWES NOTHING AT ALL.
        let again = wanted(&cache, &thumb, "aaa", "aaa");
        assert_eq!(again, Wanted { cover: false, thumb: false });
        assert!(!again.any(), "a second open would ask the engine for a picture");

        // A different book owes both: the cover on the disk is the last
        // book's, and this book has never had a plate.
        assert_eq!(wanted(&cache, &other, "bbb", "aaa"), Wanted { cover: true, thumb: true });

        // Coming BACK to a book that already has a plate owes the cover and
        // not the plate, because the cover is the last book's one file and
        // the plate is this book's own.
        assert_eq!(wanted(&cache, &thumb, "aaa", "bbb"), Wanted { cover: true, thumb: false });

        // A face.conf from before round 37 carries no digest and cannot say,
        // so the cover is asked for once and the record settles it after.
        assert!(wanted(&cache, &thumb, "aaa", "").cover);
        // A book whose digest could not be taken has no sidecars to trust.
        assert!(wanted(&cache, &thumb, "", "aaa").cover);

        // And a cover that has been taken off p1 by a flash is owed again
        // however sure the record is.
        std::fs::remove_file(cover_path(&cache)).unwrap();
        assert!(wanted(&cache, &thumb, "aaa", "aaa").cover);
    }

    #[test]
    fn a_cover_that_does_not_add_up_leaves_the_facts_written() {
        let s = Scratch::new("badcover");
        let cache = s.0.join("p1");
        let said = write(&s.0, &cache, &facts(), Cover::Rendered(8, 4, &[0; 3]));
        assert_eq!(said.len(), 1, "one sentence about the cover");
        assert!(said[0].contains("32 bytes"), "{}", said[0]);
        // The facts are the half that can still be right.
        assert!(face_path(&s.0).exists());
        assert!(!cover_path(&cache).exists());
    }
}
