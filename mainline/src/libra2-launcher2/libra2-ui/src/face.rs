//! The sleeping face and the powered-off face: the last book's cover, with a
//! word over it.
//!
//! Round 17c part B3. Part A (DEVIATIONS 405) made the two faces out of the
//! splash with a caption; B1 (406) got the cover out of the engine; B2 (408)
//! had the reader write `/var/lib/libra2/reader/cover.pgm` and `face.conf`
//! every time a book is opened or closed. This is the composer that turns
//! those two files into the picture the device wears while it is asleep and
//! the picture it wears while it is off.
//!
//! # Two compositions, one setting
//!
//! Stock has a switch, `Show book covers full screen`, and the two states are
//! two different pictures. Both are built here and the setting chooses:
//!
//! **`covers_full_screen = no`, the default and stock's own default**, is the
//! composition in Justin's photograph of his unit,
//! `~/Downloads/IMG_2672.jpg`, 2026-09-03: a white page, `Sleeping` near the
//! top, the battery line under it, a hairline frame with the cover mounted
//! inside it, and `N% read` at the foot. [`framed`] holds the geometry and
//! says where every number in it was measured.
//!
//! **`covers_full_screen = yes`** is the composition
//! `docs/reader-survey/photos.md` section 3 measured to the pixel off ten
//! stock screenshots: the cover as a full plate inset 80 px, and a hairline
//! card at the left that bleeds off the panel's edge, on a wash of white at
//! 75 %. [`plate`] holds that geometry.
//!
//! Round 31 adds `sleep-without-text`, off by default. With it on, only
//! the fitted cover is drawn: no frame, caption, gauge, wash or progress.
//! Without artwork the clean face is paper. Both choices are part of the
//! cached face record, including the clean no-book fallback.
//!
//! # What is drawn when there is no book, and when there is no cover
//!
//! No `face.conf` at all means this device has never read a book in our
//! reader, and the face is then part A's `splash-sleep.pgm` - the splash with
//! `Sleeping` under the name. That fallback is the CALLER's, because it is a
//! file on the image rather than a composition; this module only says it has
//! nothing ([`load`] returns `None`).
//!
//! A book with no `cover.pgm` gets its title and author set in the serif where
//! the cover would have been. The reader REMOVES a stale `cover.pgm` when it
//! opens a book with no artwork (B2), so a missing file always means this
//! book, never the last one.
//!
//! # Why this file imports nothing but the serif
//!
//! `libra2-ui/src/grey.rs`'s reason, and it matters more here than anywhere: a
//! composition specified in rows and columns is exactly the kind of thing that
//! is asserted in prose and never measured. Everything below works on a
//! greymap that is a `Vec<u8>`, so `cargo test` renders both faces and reads
//! the rules and the baselines back off the pixels with no panel, no window
//! and no framebuffer in the process.

use crate::serif;
use std::path::{Path, PathBuf};

/// The panel, portrait. The faces are composed at this size and no other: the
/// launcher has no landscape layout and holds portrait through a turn, and
/// every number below was measured on this geometry.
pub const PANEL_W: usize = 1264;
pub const PANEL_H: usize = 1680;

/// Where the launcher leaves the powered-off face, and where the reader left
/// all three files before reader round 11.
///
/// `/var/lib/libra2/<app directory>` is the app contract's state directory
/// (docs/apps.md section 4) and `reader` is our reader's directory. It is
/// CACHE, which is the rule round 11 finally read properly: the reader's two
/// files moved to [`DATA_DIR`] on the card, and this one did not, because
/// `S21libra2-splash` reads it during a halt from this absolute path and
/// because it is a re-render of `cover.pgm` and can always be made again.
pub const DIR: &str = "/var/lib/libra2/reader";

/// Where the reader leaves the two files it writes, from reader round 11.
///
/// The contract's `LIBRA2_DATA_DIR` for the app whose directory is `reader`:
/// `<the card>/libra2-linux/reader`. Spelled out here rather than composed
/// from `prefs::MACHINERY` because this module imports nothing but the serif,
/// and `the_two_halves_of_the_data_directory_agree` holds the two spellings
/// together.
pub const DATA_DIR: &str = "/mnt/onboard/libra2-linux/reader";

/// Home's own thumbnail, measured off stock's framebuffer and written by the
/// reader (round 21).
///
/// `~/Downloads/kobostockui/reader2/png/screen_012.png`: the plate runs x 80
/// to 335 and y 242 to 580, so 256 by 339 with a one pixel hairline around it.
/// `libra2-ui/src/readerface.rs` carries the same two numbers for the writer's side and
/// `tests/89c-reader.sh` holds the two spellings together, exactly as it does
/// for `face.conf` and `cover.pgm`.
pub const THUMB_W: usize = 256;
pub const THUMB_H: usize = 339;

/// The last book's cover at [`crate::face::PANEL_W`] less its inset, and CACHE
/// SINCE ROUND 37.
///
/// It lives in [`DIR`] on p1 with the powered-off face beside it, because it
/// is a picture the engine can make again out of a book that has not changed:
/// the classes in `docs/apps.md` section 4 say that is exactly what p1 is for,
/// and 1.5 MB of it was being written to a vfat card mounted `flush` on the
/// way out of every book. `face.conf` stays on the card, because the four
/// facts in it are the only record of WHICH book was last read.
///
/// It is the LAST book's and not one file per book: thirty covers would be
/// 46 MB of a partition with 222 MB free, and the only two things that read
/// this file - the sleeping face and the powered-off face - are about the last
/// book by definition. Which book it is of is `digest=` in `face.conf`, so a
/// cover that is already this book's is never rendered again.
pub const COVER_FILE: &str = "cover.pgm";
pub const FACE_FILE: &str = "face.conf";
/// The powered-off face. Pre-rendered BY THE READER since round 37, in the
/// background after its first frame, because the launcher was composing it on
/// the way back from every book with a finger waiting on the glass. The
/// launcher still composes one when nothing else has (`prerender`), and the
/// halt reads it either way: `S21libra2-splash stop` draws it when it is there
/// and `splash-off.pgm` when it is not.
pub const OFF_FILE: &str = "face-off.pgm";
/// What the powered-off face beside it was made from (round 37).
///
/// Two programs can write `face-off.pgm` now - the reader after its first
/// frame, and the launcher at start, on a covers switch and on the way into a
/// sleep - so the question "is the picture on disk the picture this book
/// wants" has to be answerable by whichever of them asks it, without reading
/// two megabytes to find out. This is the answer: the digest of the book, the
/// percentage drawn on it and the covers switch it was composed under.
pub const MADE_FILE: &str = "face-off.conf";

/// Part A's sleeping face, the fallback for a device that has read no book.
pub const SPLASH_SLEEP: &str = "/usr/share/libra2-linux/splash-sleep.pgm";

/// The word over the picture. Two, and they are the two part A put under the
/// mark on the splash, so a device shows the same word whichever face it is
/// wearing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Word {
    Sleeping,
    PoweredOff,
    /// The Restart control in Settings (18 September 2026): the face the
    /// glass holds through the reboot, so the reader is not told the tablet
    /// is powered off while it is coming back.
    Restarting,
}

impl Word {
    pub fn as_str(self) -> &'static str {
        match self {
            Word::Sleeping => "Sleeping",
            Word::PoweredOff => "Powered off",
            Word::Restarting => "Restarting",
        }
    }
}

/// What the gauge said when the face was composed.
///
/// E-ink holds its last frame with no power, so this is a reading from the
/// moment the device stopped and not a live one - which is exactly what a
/// reader picking the device up tomorrow wants to see.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Power {
    /// Off a cable.
    Battery(u32),
    /// On one. Stock draws this line and only this line on its full-plate
    /// card (photos.md 3.6).
    Charging(u32),
    /// The charger reports that charging is complete.
    Charged,
    /// No gauge node, or none with a `capacity`. Drawn as no line at all
    /// rather than as a zero, which would be a reading.
    Unknown,
}

impl Power {
    /// Keep charger status distinct from the displayed percentage.
    pub fn from_battery(capacity: Option<i32>, status: Option<&str>) -> Self {
        let Some(percent) = capacity.filter(|value| *value >= 0) else {
            return Self::Unknown;
        };
        match status {
            Some("Full") => Self::Charged,
            Some("Charging") => Self::Charging((percent as u32).min(100)),
            _ => Self::Battery((percent as u32).min(100)),
        }
    }


    /// The line, or none. `Battery: 80%` is the photograph's own wording and
    /// `Charging: 92%` is photos.md 3.4's.
    pub fn line(self) -> Option<String> {
        match self {
            Power::Battery(p) => Some(format!("Battery: {}%", p.min(100))),
            Power::Charging(p) => Some(format!("Charging: {}%", p.min(100))),
            Power::Charged => Some("Charged".to_string()),
            Power::Unknown => None,
        }
    }

    /// Is a cable in? The full-plate card draws a battery line only then.
    pub fn on_cable(self) -> bool {
        matches!(self, Power::Charging(_) | Power::Charged)
    }
}

/// The facts the reader writes down about the book.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Facts {
    pub path: String,
    pub title: String,
    pub author: String,
    /// The integer percentage the reading view's progress bar draws, so the
    /// card and the bar cannot come to disagree.
    pub percent: u32,
    /// WHICH BOOK THIS IS, as the digest that names every one of its sidecars
    /// (round 37).
    ///
    /// `sha256` of the book's path, written by `store::digest_of` in the one
    /// program that has a book to hash. The launcher still computes no digest:
    /// it reads this key the way `libra2-launcher/src/recents.rs` reads a file's stem, and it
    /// is what says whether `cover.pgm` beside it is already this book's
    /// cover and whether `face-off.pgm` is already this book's face.
    ///
    /// Empty is a `face.conf` written by a build before round 37, and every
    /// reader of it treats that as "cannot say", which costs one re-render.
    pub digest: String,
}

impl Facts {
    /// `face.conf`, in the flat `KEY=value` idiom every configuration file in
    /// this project uses: `#` starts a comment, unknown keys are ignored so a
    /// file from a later build still reads here, and a key with no value is a
    /// key with an empty value.
    pub fn parse(text: &str) -> Facts {
        let mut f = Facts::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "path" => f.path = v.to_string(),
                "title" => f.title = v.to_string(),
                "author" => f.author = v.to_string(),
                "digest" => f.digest = v.to_string(),
                "percent" => match v.parse::<u32>() {
                    Ok(n) => f.percent = n.min(100),
                    Err(_) => say!(
                        "libra2-launcher2: face: face.conf says percent={v:?}, which is not \
                         a number - the card says 0% read"
                    ),
                },
                _ => {}
            }
        }
        f
    }

    /// `N% read`, photos.md 3.6's wording and the photograph's.
    pub fn read_line(&self) -> String {
        format!("{}% read", self.percent)
    }
}

/// An 8 bit greymap with tight rows: 0 ink, 255 paper, which is the panel's
/// own sense and `libra2-ui/src/grey.rs`'s.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Grey {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Grey {
    pub fn paper(w: usize, h: usize) -> Grey {
        Grey { w, h, px: vec![255u8; w * h] }
    }

    pub fn at(&self, x: usize, y: usize) -> u8 {
        self.px[y * self.w + x]
    }

    /// The file as it goes to disk: a binary PGM, the same four ASCII fields
    /// and one byte a pixel that the reader writes `cover.pgm` with and that
    /// `libra2-splash` reads.
    pub fn pgm(&self) -> Vec<u8> {
        let header = format!("P5\n{} {}\n255\n", self.w, self.h);
        let mut out = Vec::with_capacity(header.len() + self.px.len());
        out.extend_from_slice(header.as_bytes());
        out.extend_from_slice(&self.px);
        out
    }
}

/// Read a binary PGM.
///
/// Only P5 and only maxval 255, because that is the only thing anything in
/// this project writes. Anything else is one sentence back rather than a
/// guess: a face drawn from a misread header is a face nobody can debug.
pub fn read_pgm(bytes: &[u8]) -> Result<Grey, String> {
    let mut at = 0usize;
    let field = |at: &mut usize| -> Result<String, String> {
        loop {
            while *at < bytes.len() && bytes[*at].is_ascii_whitespace() {
                *at += 1;
            }
            if *at < bytes.len() && bytes[*at] == b'#' {
                while *at < bytes.len() && bytes[*at] != b'\n' {
                    *at += 1;
                }
                continue;
            }
            break;
        }
        let start = *at;
        while *at < bytes.len() && !bytes[*at].is_ascii_whitespace() {
            *at += 1;
        }
        if start == *at {
            return Err("the header ends before it says what it is".to_string());
        }
        String::from_utf8(bytes[start..*at].to_vec())
            .map_err(|_| "the header is not ASCII".to_string())
    };
    let magic = field(&mut at)?;
    if magic != "P5" {
        return Err(format!("this is {magic:?} and not a binary PGM"));
    }
    let w: usize = field(&mut at)?.parse().map_err(|_| "the width is not a number")?;
    let h: usize = field(&mut at)?.parse().map_err(|_| "the height is not a number")?;
    let max: u32 = field(&mut at)?.parse().map_err(|_| "the maxval is not a number")?;
    if max != 255 {
        return Err(format!("the maxval is {max} and only 255 is read here"));
    }
    // Exactly one whitespace byte separates the header from the body.
    at += 1;
    if w == 0 || h == 0 {
        return Err(format!("a picture of {w} by {h} is not a picture"));
    }
    let want = w * h;
    if bytes.len() < at + want {
        return Err(format!(
            "the header says {w} by {h}, which is {want} bytes, and the file has {}",
            bytes.len().saturating_sub(at)
        ));
    }
    Ok(Grey { w, h, px: bytes[at..at + want].to_vec() })
}

// --- the framed page, from the photograph -----------------------------------

/// The composition of `~/Downloads/IMG_2672.jpg`, measured.
///
/// **HOW.** The photograph is a hand-held shot of the glass, so it carries a
/// tilt and a little barrel distortion and it is cropped at the bottom and by
/// about seven panel pixels on the left. It is calibrated on three
/// measurements that agree: the panel's top bezel gives the origin row; the
/// word `Sleeping` sets 411 photograph pixels wide against the 201 px
/// photos.md 3.4 measured on a stock SCREENSHOT of the same word at the same
/// size, which fixes the scale at 0.4889 panel pixels per photograph pixel;
/// and at that scale the ascender of `Sleeping` comes out 41 px and its cap 38,
/// against photos.md's 41 and 39. The horizontal origin is then the centre of
/// that word, which is centred on the panel. Every number below is a
/// measurement through that transform, rounded to the pixel.
///
/// **AND IT IS NOT THE NUMBERS THE BRIEF GUESSED.** `docs/plans/round-17c-faces.md`
/// says "inset about 110 px", "about 220 px to about 1290 px" and a foot line
/// with its cap top "about 1330 px". Measured, those are 149, 258 to 1540, and
/// 1602. The brief's own sentence is what settles it: the photograph IS the
/// reference. The foot line is the one that shows the difference matters - at
/// 1330 it would sit with 330 px of empty white under it, and the photograph
/// has it just clear of the bottom edge.
pub mod framed {
    /// The heading's cap top. Measured 58; the brief said about 60.
    pub const HEAD_CAP_TOP: i32 = 58;
    /// The battery line's cap top.
    pub const LINE_CAP_TOP: i32 = 164;
    /// The left rule. The right one is the panel's mirror of it.
    pub const FRAME_X: i32 = 149;
    pub const FRAME_TOP: i32 = 258;
    pub const FRAME_BOTTOM: i32 = 1540;
    /// The mount: how far inside the frame's own interior the cover is fitted.
    ///
    /// Measured as the gap between the top rule and the top of the cover, 76 px,
    /// and confirmed by the arithmetic on the other axis: a 0.661 cover fitted
    /// into the interior less 76 px on every side comes out 746 by 1129 at
    /// x 258, and the photograph has it 748 by 1131 at x 254.
    pub const MOUNT: i32 = 76;
    /// `N% read`'s cap top. Measured 1602; the brief said about 1330.
    pub const FOOT_CAP_TOP: i32 = 1602;

    /// The right rule, which is the left one mirrored.
    pub const fn frame_right() -> i32 {
        super::PANEL_W as i32 - 1 - FRAME_X
    }

    /// The box the cover is fitted into: the frame's interior, less the mount.
    pub const fn mount_box() -> (i32, i32, i32, i32) {
        let x = FRAME_X + 1 + MOUNT;
        let y = FRAME_TOP + 1 + MOUNT;
        let w = frame_right() - FRAME_X - 1 - 2 * MOUNT;
        let h = FRAME_BOTTOM - FRAME_TOP - 1 - 2 * MOUNT;
        (x, y, w, h)
    }
}

// --- the full plate, from the ten screenshots -------------------------------

/// The composition `docs/reader-survey/photos.md` section 3 measured off ten
/// stock screenshots. Those are framebuffer dumps rather than photographs, so
/// every number here is exact.
pub mod plate {
    /// The fit box is the panel inset by 80 px on every side (photos.md 3.2).
    pub const INSET: i32 = 80;
    /// The card's right rule. There is no left rule: the card bleeds off the
    /// panel's left edge (photos.md 3.3).
    pub const CARD_RIGHT: i32 = 444;
    /// The wash is inflated this far from the rules on every side.
    pub const WASH_INFLATE: i32 = 25;
    /// White at 75 % over the cover. The darkest pixel anywhere inside stock's
    /// wash is 191 and 255 x 0.75 is 191.25.
    pub const WASH_PERCENT: u32 = 75;
    /// The text's left edge, measured from the PANEL's left edge because the
    /// card's own is off-screen.
    pub const TEXT_X: i32 = 75;

    /// Where the rules and the baselines go, which depends only on how many
    /// lines the card carries.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub struct Rules {
        pub top: i32,
        pub bottom: i32,
        pub head: i32,
        pub middle: Option<i32>,
        pub foot: i32,
    }

    /// Off the cable: `Sleeping` and `N% read`. Box height 180 px between rule
    /// centres.
    pub const TWO: Rules =
        Rules { top: 1112, bottom: 1292, head: 1186, middle: None, foot: 1260 };

    /// On it: `Sleeping`, `Charging: NN%` and `N% read`. An extra status line
    /// costs 42 px, so the box is 222 px.
    pub const THREE: Rules =
        Rules { top: 1080, bottom: 1302, head: 1154, middle: Some(1217), foot: 1270 };

    /// The box the cover is fitted into.
    pub const fn plate_box() -> (i32, i32, i32, i32) {
        (INSET, INSET, super::PANEL_W as i32 - 2 * INSET, super::PANEL_H as i32 - 2 * INSET)
    }
}

// --- composing --------------------------------------------------------------

/// The composition choices shared by the reader and launcher.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Options {
    pub full_screen: bool,
    pub without_text: bool,
    pub my_images: bool,
}

impl From<bool> for Options {
    fn from(full_screen: bool) -> Self {
        Self { full_screen, without_text: false, my_images: false }
    }
}

impl Options {
    pub fn read(path: &Path) -> Self {
        let mut options = Self::default();
        let text = std::fs::read_to_string(path).unwrap_or_default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else { continue };
            match key.trim() {
                "covers-full-screen" => options.full_screen = value.trim() == "on",
                "sleep-without-text" => options.without_text = value.trim() == "on",
                "sleep-screen" => options.my_images = value.trim() == "images",
                _ => {}
            }
        }
        options
    }
}

/// Everything one face is made of.
pub struct Card<'a> {
    pub word: Word,
    pub power: Power,
    pub facts: &'a Facts,
    pub cover: Option<&'a Grey>,
    /// The `Show book covers full screen` switch.
    pub full_screen: bool,
    pub without_text: bool,
}

/// Draw one face.
pub fn compose(card: &Card) -> Grey {
    let mut g = Grey::paper(PANEL_W, PANEL_H);
    if card.without_text {
        if let Some(cover) = card.cover {
            let (x, y, w, h) = if card.full_screen { plate::plate_box() } else { framed::mount_box() };
            place_cover(&mut g, cover, x, y, w, h);
            dither_artwork(&mut g, x, y, w, h);
        }
    } else if card.full_screen {
        compose_plate(&mut g, card);
    } else {
        compose_framed(&mut g, card);
    }
    g
}

/// The middle of the panel, which every centred line on the framed page sits
/// on.
const CX: i32 = PANEL_W as i32 / 2;

fn compose_framed(g: &mut Grey, card: &Card) {
    use framed::*;
    let (w, h) = (g.w, g.h);

    serif::draw_centred(&mut g.px, w, h, &serif::TITLE, card.word.as_str(), CX, HEAD_CAP_TOP);
    // Frozen screens cannot update a battery reading or cable status.
    // Neither belongs on a sleeping, powered-off or restarting face.

    let right = frame_right();
    hairline(g, FRAME_X, FRAME_TOP, right, FRAME_TOP);
    hairline(g, FRAME_X, FRAME_BOTTOM, right, FRAME_BOTTOM);
    hairline(g, FRAME_X, FRAME_TOP, FRAME_X, FRAME_BOTTOM);
    hairline(g, right, FRAME_TOP, right, FRAME_BOTTOM);

    let (bx, by, bw, bh) = mount_box();
    match card.cover {
        Some(cover) => {
            place_cover(g, cover, bx, by, bw, bh);
            dither_artwork(g, bx, by, bw, bh);
        },
        None => book_words(g, card.facts, bx, by, bw, bh),
    }

    serif::draw_centred(
        &mut g.px,
        w,
        h,
        &serif::LINE,
        &card.facts.read_line(),
        CX,
        FOOT_CAP_TOP,
    );
}

fn compose_plate(g: &mut Grey, card: &Card) {
    use plate::*;
    let (w, h) = (g.w, g.h);
    let rules = TWO;
    let (bx, by, bw, bh) = plate_box();

    match card.cover {
        Some(cover) => place_cover(g, cover, bx, by, bw, bh),
        None => {
            // No artwork, so the words stand in for it - ABOVE the card rather
            // than under it, because the card is opaque enough to swallow a
            // title and the plate has room to spare over it.
            let top = rules.top - WASH_INFLATE;
            book_words(g, card.facts, bx, by, bw, top - by);
        }
    }

    // The wash, then the rules, then the words: stock's own order, and the one
    // that puts pure black rules on top of a 75 % pad rather than under it.
    wash(g, 0, rules.top - WASH_INFLATE, CARD_RIGHT + WASH_INFLATE, rules.bottom + WASH_INFLATE);
    // Fit and tint first, then convert artwork to panel tones before captions.
    if card.cover.is_some() { dither_artwork(g, bx, by, bw, bh); }
    hairline(g, 0, rules.top, CARD_RIGHT, rules.top);
    hairline(g, 0, rules.bottom, CARD_RIGHT, rules.bottom);
    hairline(g, CARD_RIGHT, rules.top, CARD_RIGHT, rules.bottom);

    serif::draw_ink_left(&mut g.px, w, h, &serif::TITLE, card.word.as_str(), TEXT_X, rules.head);
    serif::draw_ink_left(
        &mut g.px,
        w,
        h,
        &serif::LINE,
        &card.facts.read_line(),
        TEXT_X,
        rules.foot,
    );
}

/// One pixel of pure black, from one point to another along a row or a column.
///
/// Pure black rather than the antialiased grey a renderer would give a
/// one-pixel line: photos.md 3.3 measured stock's rules as one pixel wide and
/// pure black, and a hairline that is 40 % grey on this panel's sixteen levels
/// is a hairline that disappears.
fn hairline(g: &mut Grey, x0: i32, y0: i32, x1: i32, y1: i32) {
    let (xa, xb) = (x0.min(x1).max(0), x1.max(x0).min(g.w as i32 - 1));
    let (ya, yb) = (y0.min(y1).max(0), y1.max(y0).min(g.h as i32 - 1));
    for y in ya..=yb {
        for x in xa..=xb {
            g.px[y as usize * g.w + x as usize] = 0;
        }
    }
}

/// White at 75 % over whatever is there, clipped to the panel.
fn wash(g: &mut Grey, x0: i32, y0: i32, x1: i32, y1: i32) {
    let (xa, xb) = (x0.max(0), x1.min(g.w as i32 - 1));
    let (ya, yb) = (y0.max(0), y1.min(g.h as i32 - 1));
    let keep = 100 - plate::WASH_PERCENT;
    for y in ya..=yb {
        for x in xa..=xb {
            let i = y as usize * g.w + x as usize;
            let under = g.px[i] as u32;
            g.px[i] = ((under * keep + 255 * plate::WASH_PERCENT + 50) / 100) as u8;
        }
    }
}

/// The size a picture takes when it is fitted inside a box with its aspect
/// kept. photos.md 3.2's rule: one inset, one fit, and the side margins fall
/// out of the centring.
pub fn fit(cw: usize, ch: usize, bw: i32, bh: i32) -> (usize, usize) {
    if cw == 0 || ch == 0 || bw <= 0 || bh <= 0 {
        return (0, 0);
    }
    let by_w = (bw as f64) / (cw as f64);
    let by_h = (bh as f64) / (ch as f64);
    let s = by_w.min(by_h);
    (((cw as f64 * s).round() as usize).max(1), ((ch as f64 * s).round() as usize).max(1))
}

/// Scale a greymap to an exact size with a box filter.
///
/// Separable, and each destination pixel is the AREA AVERAGE of the source
/// range it covers, edges weighted by the fraction they contribute. That is
/// the right filter for the direction this actually goes: `cover.pgm` arrives
/// already fitted to 1008 by 1520 (B2) and both boxes here are smaller or the
/// same, so every call is a downscale or very nearly a copy. On the rare
/// fractional upscale the range is narrower than a source pixel and the filter
/// degenerates to nearest, which is what a 0.5 % enlargement deserves.
pub fn resample(src: &Grey, dw: usize, dh: usize) -> Grey {
    if dw == 0 || dh == 0 {
        return Grey { w: 0, h: 0, px: Vec::new() };
    }
    let mut mid = vec![0f32; dw * src.h];
    axis(&src.px, src.w, src.h, dw, true, &mut mid);
    let mut out = vec![0f32; dw * dh];
    axis_f(&mid, dw, src.h, dh, &mut out);
    Grey {
        w: dw,
        h: dh,
        px: out.iter().map(|v| v.round().clamp(0.0, 255.0) as u8).collect(),
    }
}

/// The horizontal pass: `src` bytes to `dst` floats, `n` columns out.
fn axis(src: &[u8], sw: usize, sh: usize, n: usize, _horizontal: bool, dst: &mut [f32]) {
    let scale = sw as f64 / n as f64;
    for y in 0..sh {
        let row = &src[y * sw..(y + 1) * sw];
        for x in 0..n {
            let a = x as f64 * scale;
            let b = (x + 1) as f64 * scale;
            dst[y * n + x] = span(a, b, sw, |i| row[i] as f64) as f32;
        }
    }
}

/// The vertical pass, over the floats the first one produced.
fn axis_f(src: &[f32], w: usize, sh: usize, n: usize, dst: &mut [f32]) {
    let scale = sh as f64 / n as f64;
    for y in 0..n {
        let a = y as f64 * scale;
        let b = (y + 1) as f64 * scale;
        for x in 0..w {
            dst[y * w + x] = span(a, b, sh, |i| src[i * w + x] as f64) as f32;
        }
    }
}

/// The area average of `[a, b)` over a run of `n` samples, edges weighted by
/// the fraction of the sample the range covers.
fn span(a: f64, b: f64, n: usize, at: impl Fn(usize) -> f64) -> f64 {
    let first = (a.floor() as usize).min(n - 1);
    let last = ((b.ceil() as usize).max(first + 1)).min(n);
    let mut sum = 0.0;
    let mut weight = 0.0;
    for i in first..last {
        let lo = a.max(i as f64);
        let hi = b.min(i as f64 + 1.0);
        let wgt = (hi - lo).max(0.0);
        // A destination pixel narrower than a source one lands inside a single
        // sample, and the weight is then the whole of the range.
        let wgt = if wgt == 0.0 && first + 1 == last { 1.0 } else { wgt };
        sum += at(i) * wgt;
        weight += wgt;
    }
    if weight > 0.0 {
        sum / weight
    } else {
        at(first)
    }
}

/// Fit the cover inside a box and centre it there.
fn place_cover(g: &mut Grey, cover: &Grey, bx: i32, by: i32, bw: i32, bh: i32) {
    let (dw, dh) = fit(cover.w, cover.h, bw, bh);
    if dw == 0 || dh == 0 {
        return;
    }
    let scaled = resample(cover, dw, dh);
    let x0 = bx + (bw - dw as i32) / 2;
    let y0 = by + (bh - dh as i32) / 2;
    for y in 0..dh {
        let ty = y0 + y as i32;
        if ty < 0 || ty >= g.h as i32 {
            continue;
        }
        for x in 0..dw {
            let tx = x0 + x as i32;
            if tx < 0 || tx >= g.w as i32 {
                continue;
            }
            g.px[ty as usize * g.w + tx as usize] = scaled.px[y * dw + x];
        }
    }
}

/// Convert the fitted artwork after any translucent wash, before captions.
fn dither_artwork(g: &mut Grey, bx: i32, by: i32, bw: i32, bh: i32) {
    let x = bx.max(0) as usize;
    let y = by.max(0) as usize;
    let right = (bx + bw).clamp(0, g.w as i32) as usize;
    let bottom = (by + bh).clamp(0, g.h as i32) as usize;
    if right <= x || bottom <= y { return; }
    let (w, h) = (right - x, bottom - y);
    let mut pixels = Vec::with_capacity(w * h);
    for row in y..bottom { pixels.extend_from_slice(&g.px[row*g.w+x..row*g.w+right]); }
    let pixels = crate::cover_render::render(&pixels, w, h, w, h);
    for row in 0..h { g.px[(y+row)*g.w+x..(y+row)*g.w+right].copy_from_slice(&pixels[row*w..(row+1)*w]); }
}

/// The title and the author, set where the cover would have been.
///
/// The title in the heading's register and the author in the status lines',
/// which is the same two sizes the rest of the face uses: a book with no
/// artwork should look like the same design and not like a different screen.
/// The block is centred in the box on both axes.
fn book_words(g: &mut Grey, facts: &Facts, bx: i32, by: i32, bw: i32, bh: i32) {
    if bw <= 0 || bh <= 0 {
        return;
    }
    let title = if facts.title.trim().is_empty() { "Untitled" } else { facts.title.trim() };
    let lines = serif::wrap(&serif::TITLE, title, bw);
    // The title's own pitch, which is stock's gap from its heading to the next
    // baseline (photos.md 3.4, the two-line card's 74 px).
    let pitch = 74i32;
    let author = facts.author.trim();
    let gap = if author.is_empty() { 0 } else { 74 };
    let block = (lines.len() as i32 - 1).max(0) * pitch
        + serif::TITLE.cap
        + gap
        + if author.is_empty() { 0 } else { serif::LINE.cap };
    let mut cap_top = by + (bh - block) / 2;
    let (w, h) = (g.w, g.h);
    let cx = bx + bw / 2;
    for line in &lines {
        serif::draw_centred(&mut g.px, w, h, &serif::TITLE, line, cx, cap_top);
        cap_top += pitch;
    }
    if !author.is_empty() {
        cap_top += gap - pitch;
        for line in serif::wrap(&serif::LINE, author, bw) {
            serif::draw_centred(&mut g.px, w, h, &serif::LINE, &line, cx, cap_top);
            cap_top += (serif::LINE.line.round() as i32).max(serif::LINE.cap + 8);
        }
    }
}

// --- the files --------------------------------------------------------------

/// A greymap, as a Slint `image` property wants it.
///
/// `slint::Image` has no 8 bit greyscale form, so the widening is three copies
/// of the same byte, and the software renderer's own `Rgb565Pixel::from_rgb`
/// then takes it back to the 5/6/5 the panel wants with exactly the arithmetic
/// `libra2-ui/src/grey.rs`'s table uses. It is the same trip the reading view's
/// page makes (`libra2-reader/src/view.rs`), and it is here rather than at either
/// call site so the launcher and the preview harness cannot widen a cover two
/// different ways.
///
/// One allocation per call, which is right for what calls it: Home's
/// row of books is published when one changes and never in the
/// loop.
pub fn image(g: &Grey) -> slint::Image {
    let mut buf = slint::SharedPixelBuffer::<slint::Rgb8Pixel>::new(g.w as u32, g.h as u32);
    for (px, &v) in buf.make_mut_slice().iter_mut().zip(g.px.iter()) {
        *px = slint::Rgb8Pixel { r: v, g: v, b: v };
    }
    slint::Image::from_rgb8(buf)
}

pub fn cover_path(dir: &Path) -> PathBuf {
    dir.join(COVER_FILE)
}

pub fn face_path(dir: &Path) -> PathBuf {
    dir.join(FACE_FILE)
}

pub fn off_path(dir: &Path) -> PathBuf {
    dir.join(OFF_FILE)
}

/// What the powered-off face beside it was made from (round 37).
pub fn made_path(dir: &Path) -> PathBuf {
    dir.join(MADE_FILE)
}

/// Which of the two directories the reader's two files are in.
///
/// P3 FIRST AND p1 AFTER IT, decided by the file itself rather than by the
/// mount, and the difference matters on exactly one device: the one that has
/// been reading books for eight rounds and is upgrading into this one. Its
/// `face.conf` is on p1 until the reader next opens a book and carries it
/// across, and Home has to keep drawing the row in the meantime.
///
/// `card` is whether p3 is mounted, which the caller already knows and this
/// module must not go and find out: with the card away, `/mnt/onboard` is an
/// ordinary empty directory on p1 and a `face.conf` found under it would be a
/// file nobody wrote.
pub fn dir(card: bool) -> PathBuf {
    resolve(card, Path::new(DATA_DIR), Path::new(DIR))
}

pub fn resolve(card: bool, data: &Path, state: &Path) -> PathBuf {
    if card && face_path(data).is_file() {
        return data.to_path_buf();
    }
    state.to_path_buf()
}

/// What the reader last wrote down.
pub struct Book {
    pub facts: Facts,
    pub cover: Option<Grey>,
}

/// Read the two files.
///
/// `None` means NO `face.conf`, which means this device has not read a book in
/// our reader and the caller draws part A's `splash-sleep.pgm` instead. A
/// `face.conf` that is there and unreadable is the same answer with a line in
/// the log, because a face composed from nothing is a blank frame and the
/// splash at least says what the device is doing.
pub fn load(dir: &Path, cache: &Path) -> Option<Book> {
    let path = face_path(dir);
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => {
            say!(
                "libra2-launcher2: face: cannot read {}: {e}. The face falls back to the \
                 splash.",
                path.display()
            );
            return None;
        }
    };
    let facts = Facts::parse(&text);
    // THE COVER IS IN THE CACHE AND NOT BESIDE THE FACTS (round 37). It is a
    // picture the engine can make again, so it moved to p1 with the
    // powered-off face; `face.conf` stayed on the card because the four facts
    // in it are the only record of which book was last read.
    let cover = match std::fs::read(cover_path(cache)) {
        Ok(bytes) => match read_pgm(&bytes) {
            Ok(g) => Some(g),
            Err(e) => {
                say!(
                    "libra2-launcher2: face: {} is not a picture this can read: {e}. The \
                     card takes the title and the author instead.",
                    cover_path(cache).display()
                );
                None
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            say!(
                "libra2-launcher2: face: cannot read {}: {e}",
                cover_path(cache).display()
            );
            None
        }
    };
    Some(Book { facts, cover })
}

/// The picture a sleeping device wears, and the only frame a sleep draws.
///
/// Two answers, in order, and each one says which it took:
///
/// 1. the last book read in our reader, composed from `cover.pgm` and
///    `face.conf` in the composition the covers switch chooses;
/// 2. part A's `splash-sleep.pgm`, the splash with `Sleeping` under the name,
///    for a device that has read no book.
///
/// **THERE IS NO THIRD ANSWER ANY MORE, AND THAT IS ROUND 14J.** There was:
/// `ui/screens.slint`'s `SleepScreen`, a text card reading `Sleeping`,
/// `Press any key to wake` and the charge on a grey field, which round 17c
/// kept as the fallback for a missing asset. On the bench on 5 September it
/// was not a fallback at all. The launcher composed the face, blitted it, and
/// then the NEXT pass of its own loop found the window dirty - the card had
/// set the screen and its properties - rendered the text card and blitted that
/// over the top, between the face and the write to `/sys/power/state`. With a
/// book on the device that is the reader's own cover put up and then covered.
///
/// So the card is deleted, strings and all. `None` now means the launcher
/// draws NOTHING: it does not acknowledge pm's request, pm waits out its own
/// timeout and takes the splash, and the log says so. What `None` means about
/// the device is that `splash-sleep.pgm` is missing from an image that
/// installs it, which is a broken build rather than a state a reader reaches.
///
/// `from` is where the reader last wrote the facts (the card, or p1 when the
/// card is out); `cache` is p1, where the cover is; `splash` is the asset.
/// All three are arguments rather than constants so that the harnesses and the
/// tests below can walk every answer without a device.
fn artwork_book(from: &Path, cache: &Path, options: Options) -> Option<Book> {
    let book = load(from, cache);
    if options.my_images {
        if let Some((id, path)) = crate::sleepimages::selected(Path::new(crate::sleepimages::DIR)) {
            if let Some(cover) = std::fs::read(path).ok().and_then(|b|read_pgm(&b).ok()) {
                let mut book = book.unwrap_or(Book { facts: Facts::default(), cover: None });
                book.facts.digest = format!("custom:{id}:{}",book.facts.digest);
                book.cover = Some(cover); return Some(book);
            }
        }
    }
    book
}

pub fn sleeping(
    from: &Path,
    cache: &Path,
    splash: &Path,
    size: (usize, usize),
    options: impl Into<Options>,
    power: Power,
) -> Option<Grey> {
    let options = options.into();
    let full_screen = options.full_screen;
    let (lw, lh) = size;
    if (lw, lh) != (PANEL_W, PANEL_H) {
        // The launcher takes neither landscape (main.rs's follow_orientation
        // refuses it: there is no landscape layout), so the only way here is a
        // panel that is not this device's.
        say!(
            "libra2-launcher2: face: the surface is {lw}x{lh} and every face is composed at \
             {PANEL_W}x{PANEL_H}, so this sleep has no picture to draw"
        );
        return None;
    }
    if let Some(book) = artwork_book(from, cache, options) {
        say!(
            "libra2-launcher2: face: the sleeping face is {:?} at {}% read, {}, {}",
            book.facts.title,
            book.facts.percent,
            if book.cover.is_some() { "with its cover" } else { "with no cover" },
            if full_screen { "full screen" } else { "framed" }
        );
        return Some(compose(&Card {
            word: Word::Sleeping,
            power,
            facts: &book.facts,
            cover: book.cover.as_ref(),
            full_screen,
            without_text: options.without_text,
        }));
    }
    if options.without_text { return Some(Grey::paper(lw, lh)); }
    match std::fs::read(splash) {
        Ok(bytes) => match read_pgm(&bytes) {
            Ok(g) if (g.w, g.h) == (lw, lh) => {
                say!(
                    "libra2-launcher2: face: no book has been read here, so the sleeping \
                     face is {}",
                    splash.display()
                );
                Some(g)
            }
            Ok(g) => {
                say!(
                    "libra2-launcher2: face: {} is {}x{} and this panel is {lw}x{lh}, so \
                     this sleep has no picture to draw",
                    splash.display(),
                    g.w,
                    g.h
                );
                None
            }
            Err(e) => {
                say!(
                    "libra2-launcher2: face: {}: {e}. This sleep has no picture to draw.",
                    splash.display()
                );
                None
            }
        },
        Err(e) => {
            say!(
                "libra2-launcher2: face: cannot read {}: {e}. This image is missing an \
                 asset the p1 build installs, so this sleep has no picture to draw.",
                splash.display()
            );
            None
        }
    }
}

/// What a powered-off face was made from, and what one WOULD be made from
/// (round 37).
///
/// Three things, and a picture that was made from these three is this book's
/// picture: which book it is, how far into it the reader is, and which of the
/// two compositions the covers switch asks for.
///
/// It replaces the length-and-modification-time stamp round 17c kept in the
/// launcher's memory, and the reason is that the launcher is no longer the
/// only thing that composes this face. The reader pre-renders it in the
/// background after its first frame, while the launcher is blocked in front of
/// an app and has nothing in memory to compare with; a record on the disk
/// beside the picture is a question either of them can ask.
///
/// A modification time could not have answered it either way round: the reader
/// rewrites `face.conf` on the way out of every book because the percentage
/// has moved, so a stamp over that file said "changed" every single time and
/// the launcher recomposed 2 MB on the way back from every book. This says
/// what actually changed.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Made {
    /// The digest of the book, from `face.conf`'s own `digest=`. Empty is a
    /// `face.conf` from before round 37, and an empty digest never matches
    /// anything - which costs one re-render and never draws the wrong book.
    pub digest: String,
    pub percent: u32,
    /// The setting is part of the record because it is part of the PICTURE: a
    /// reader who moves the switch has a powered-off face that no longer
    /// matches the sleeping one until something notices.
    pub full_screen: bool,
    pub without_text: bool,
}

impl Made {
    /// The file as it goes to disk, in the flat `KEY=value` idiom every other
    /// configuration file here uses.
    pub fn render(&self) -> String {
        format!(
            "# libra2-linux: what {OFF_FILE} beside this file was made from.\n\
             # Written by whichever program composed it, the reader or the launcher.\n\
             artwork-render=2\n\
             digest={}\n\
             percent={}\n\
             covers-full-screen={}\n\
             sleep-without-text={}\n",
            self.digest,
            self.percent.min(100),
            if self.full_screen { "yes" } else { "no" },
            if self.without_text { "yes" } else { "no" },
        )
    }

    pub fn parse(text: &str) -> Made {
        let mut m = Made::default();
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "digest" => m.digest = v.to_string(),
                "percent" => m.percent = v.parse::<u32>().unwrap_or(0).min(100),
                "covers-full-screen" => m.full_screen = v == "yes",
                "sleep-without-text" => m.without_text = v == "yes",
                _ => {}
            }
        }
        m
    }

    /// Is there a book at all? A record with no digest in it names nothing,
    /// and the powered-off face is then the splash.
    pub fn has_book(&self) -> bool {
        !self.digest.is_empty()
    }
}

/// What the powered-off face on disk was made from, or `None` when nothing has
/// made one.
pub fn made(into: &Path) -> Option<Made> {
    let text = std::fs::read_to_string(made_path(into)).ok()?;
    // Old faces contain undithered gradients and must be composed once again.
    if !text.lines().any(|line| line.trim() == "artwork-render=2") { return None; }
    Some(Made::parse(&text))
}

/// What a powered-off face SHOULD be made from, out of `face.conf`.
///
/// With captions enabled, an absent record returns `None` and halt uses the
/// splash. Clean mode records a blank face so that it is cached once too.
pub fn wanted(from: &Path, options: impl Into<Options>) -> Option<Made> {
    let options = options.into();
    if options.my_images {
        if let Some((id, _)) = crate::sleepimages::selected(Path::new(crate::sleepimages::DIR)) {
            let facts = Facts::parse(&std::fs::read_to_string(face_path(from)).unwrap_or_default());
            return Some(Made { digest: format!("custom:{id}:{}",facts.digest),
                percent: if options.without_text {0} else {facts.percent},
                full_screen: options.full_screen, without_text: options.without_text });
        }
    }
    let text = match std::fs::read_to_string(face_path(from)) {
        Ok(text) => text,
        Err(_) if options.without_text => return Some(Made {
            digest: "no-book".into(), percent: 0,
            full_screen: options.full_screen, without_text: true,
        }),
        Err(_) => return None,
    };
    let facts = Facts::parse(&text);
    Some(Made { digest: facts.digest, percent: if options.without_text { 0 } else { facts.percent }, full_screen: options.full_screen, without_text: options.without_text })
}

/// Is the picture on disk already the picture this book wants?
///
/// THE WHOLE OF WHAT THE LAUNCHER DOES ON THE WAY BACK FROM AN APP (round 37).
/// Two small file reads and a comparison, where round 17c read a 1.5 MB cover,
/// composed 1264 by 1680 and wrote 2 MB, every single time, with a finger
/// waiting on the glass.
///
/// A record that names no book is compared all the same: a device whose last
/// book has been deleted wants the stale face REMOVED, and that is a job as
/// much as composing one is.
pub fn off_face_is_current(from: &Path, into: &Path, options: impl Into<Options>) -> bool {
    let options = options.into();
    let want = wanted(from, options);
    let made = made(into);
    let on_disk = off_path(into).exists();
    match (want, made) {
        // No book and no picture: there is nothing to do and nothing to undo.
        (None, _) => !on_disk,
        // A book with an unreadable or absent record: compose, because nothing
        // can say what the picture is of.
        (Some(_), None) => false,
        // A `face.conf` from before round 37 carries no digest, so it can
        // never match and the face is composed once, after which the reader
        // writes a digest and this settles.
        (Some(want), Some(made)) => want.has_book() && want == made && on_disk,
    }
}

/// Write a file whole and rename it into place.
///
/// `libra2-ui/src/readerface.rs`'s rule and its reason, and it matters more for this
/// file than for the two the reader writes: `S21libra2-splash` reads it during
/// a halt, so a half-written face is a half-drawn picture on a device nobody
/// can look at again until they switch it on.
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

/// Compose the powered-off face and leave it where the halt can find it.
///
/// Returns what happened, as one sentence, because every caller logs it: this
/// runs on the way back from an app and on the way into a sleep, where nothing
/// is watching and a silent failure would be a device that shows the wrong
/// book for a fortnight.
///
/// TWO DIRECTORIES SINCE READER ROUND 11, and they are not interchangeable.
/// `from` is where the reader's `face.conf` and `cover.pgm` are, which is the
/// card when the card is there ([`dir`]). `into` is where the pre-render goes,
/// and it is p1 and only p1: `S21libra2-splash` reads that path during a halt,
/// from a script that cannot ask anybody where to look.
pub fn prerender(from: &Path, into: &Path, options: impl Into<Options>, power: Power) -> String {
    let options = options.into();
    let full_screen = options.full_screen;
    let path = off_path(into);
    let dir = into;
    let Some(book) = artwork_book(from, into, options) else {
        if options.without_text {
            if let Err(e) = std::fs::create_dir_all(dir) { return e.to_string(); }
            return match atomically(&path, &Grey::paper(PANEL_W, PANEL_H).pgm()) {
                Ok(()) => {
                    if let Some(made) = wanted(from, options) {
                        if let Err(e) = atomically(&made_path(into), made.render().as_bytes()) { return e; }
                    }
                    "the clean powered-off face has no cover".into()
                },
                Err(e) => e,
            };
        }
        // NO BOOK, SO NO FACE, and a stale one is REMOVED rather than left.
        // Same half that matters as the reader's own rule about `cover.pgm`:
        // the file is the LAST book read, so leaving it would put a book this
        // device no longer has on the glass of a device that is switched off.
        //
        // The record goes with the picture, and it goes SECOND: while it is
        // there it describes a picture, and the one order that can never lie
        // is picture first (round 37).
        let gone = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(made_path(into));
        return match gone {
            Ok(()) => format!(
                "no {} any more, so {} was removed and the halt draws the splash",
                FACE_FILE,
                path.display()
            ),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                format!("no {FACE_FILE}, so the halt draws the splash")
            }
            Err(e) => format!("no {FACE_FILE} and {} could not be removed: {e}", path.display()),
        };
    };
    let card = Card {
        word: Word::PoweredOff,
        power,
        facts: &book.facts,
        cover: book.cover.as_ref(),
        full_screen,
        without_text: options.without_text,
    };
    let g = compose(&card);
    if let Err(e) = std::fs::create_dir_all(dir) {
        return format!("cannot make {}: {e}", dir.display());
    }
    match atomically(&path, &g.pgm()) {
        Ok(()) => {
            // AND WHAT IT WAS MADE FROM, second and never first: a record
            // standing over a picture that is not there yet would tell the
            // next asker there is nothing to do.
            let made = Made {
                digest: book.facts.digest.clone(),
                percent: if options.without_text { 0 } else { book.facts.percent },
                full_screen,
                without_text: options.without_text,
            };
            if let Err(e) = atomically(&made_path(into), made.render().as_bytes()) {
                // Loud and not fatal: the picture is right and the next look
                // simply composes it again.
                return format!(
                    "{} is the powered-off face of {:?}, but {e}",
                    path.display(),
                    book.facts.title
                );
            }
            format!(
                "{} is the powered-off face of {:?}{}",
                path.display(),
                book.facts.title,
                if book.cover.is_some() { "" } else { ", which has no cover" }
            )
        }
        Err(e) => e,
    }
}

// ------------------------------------------------------- the covers switch

/// Where the launcher keeps the home screen's preferences.
///
/// Spelled here for [`DATA_DIR`]'s reason and held to `prefs`'s own spelling
/// by `the_home_conf_path_is_the_launchers_own` below. The reader needs ONE
/// key out of this file - which of the two compositions the faces take - and
/// `libra2-ui/src/prefs.rs` reaches the weather, the orientation switch and the mount
/// table to answer everything else in it, none of which belongs in a reader.
pub const HOME_CONF: &str = "/mnt/onboard/libra2-linux/launcher/home.conf";

/// The one key of it the faces depend on.
///
/// FALSE WHEN THE FILE CANNOT BE READ, which is `prefs::HomePrefs::default`'s
/// own answer and stock's own default: the framed composition. A card on a
/// computer is the ordinary way to get here.
pub fn covers_full_screen(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else { return false };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim() == "covers-full-screen" {
            // `on` and nothing else, which is `prefs::switch`'s own answer:
            // two dialects of one file is exactly the drift the test below
            // exists to catch.
            return v.trim() == "on";
        }
    }
    false
}

// --- the face composed ahead of the press (round 14o part B) ----------------

/// Everything one sleeping face is composed FROM, in a value that can be
/// compared.
///
/// Round 14o measured the face path at 1.17 s from `pm`'s request to the ack,
/// of which 398 ms was the driver's drive and the rest was the launcher
/// reading a two megabyte cover off p1, composing 1264 by 1680 and turning the
/// greymap into a blit surface - none of it depending on the moment of the
/// press. So the launcher composes the face BEFORE the press and keeps it, and
/// this is the value that says whether the one it is keeping is still the one
/// this moment wants.
///
/// The four fields are the four arguments a composition takes that can move
/// while a device sits on a home screen:
///
/// - `card`, because the facts come from the card when it is in and from p1
///   when it is out, and the two files are not the same file;
/// - `made`, which is `face.conf`'s own digest and percentage - the book and
///   how far into it the reader is - or `None` for a device that has read no
///   book, whose face is the splash;
/// - `power`, because the gauge line is drawn INTO the greymap;
/// - `size`, because a composition is for one panel geometry and a face
///   composed at another one is not a face at all.
///
/// What is deliberately NOT in it: the cover file's own modification time.
/// `Made`'s digest names the book, and `cover.pgm` beside it is that book's
/// cover or the load says so; a stamp would say "changed" every time the
/// reader rewrote a file, which is the fault round 37 removed from
/// `off_face_is_current`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Recipe {
    /// Whether the facts were read from the card's directory or from p1's.
    pub card: bool,
    /// What `face.conf` says, or none for a device that has read no book.
    pub made: Option<Made>,
    /// What the gauge said, which is a line on both compositions.
    pub power: Power,
    /// The panel this face was composed for.
    pub size: (usize, usize),
    pub options: Options,
}

impl Recipe {
    /// Percentage jitter must not keep decoding a cover while Home is idle.
    /// Only background preparation is throttled; sleep still requires an
    /// exact recipe match and composes the current reading before drawing.
    pub fn background_refresh_needed(&self, previous: &Self, age: std::time::Duration) -> bool {
        if self == previous {
            return false;
        }
        let mut same_power = self.clone();
        same_power.power = previous.power;
        let percentage_only = same_power == *previous
            && matches!((self.power, previous.power),
                (Power::Battery(_), Power::Battery(_))
                    | (Power::Charging(_), Power::Charging(_)));
        !percentage_only || age >= std::time::Duration::from_secs(60)
    }
}

/// What a face composed right now would be made of.
///
/// `card` is whether p3 is mounted, which the caller already knows; `from` is
/// the directory `dir(card)` resolved to. Two small reads and nothing else: it
/// is asked on an idle pass, so it must cost about what
/// [`off_face_is_current`] costs.
pub fn recipe(
    card: bool,
    from: &Path,
    options: impl Into<Options>,
    _power: Power,
    size: (usize, usize),
) -> Recipe {
    let options = options.into();
    let power = Power::Unknown;
    Recipe { card, made: wanted(from, options), power, size, options }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sleep_and_off_cover_gradients_use_panel_tones_after_fitting() {
        let source = Grey { w: 32, h: 32, px: vec![120; 32 * 32] };
        let mut dest = Grey::paper(64, 64);
        place_cover(&mut dest, &source, 8, 8, 48, 48);
        dither_artwork(&mut dest, 8, 8, 48, 48);
        assert!(dest.px.iter().all(|p| p % 17 == 0));
        let mean = (8..56).flat_map(|y| (8..56).map(move |x| y * 64 + x))
            .map(|i| dest.px[i] as f64).sum::<f64>() / (48 * 48) as f64;
        assert!((mean - 120.0).abs() < 1.0);
        assert_eq!(dest.at(0, 0), 255);
    }

    #[test]
    fn old_undithered_face_cache_is_invalidated_once() {
        let s = Scratch::new("render-version");
        let record = Made { digest: "book".into(), ..Made::default() };
        std::fs::write(made_path(&s.0), record.render().replace("artwork-render=2\n", "")).unwrap();
        assert!(made(&s.0).is_none());
        std::fs::write(made_path(&s.0), record.render()).unwrap();
        assert_eq!(made(&s.0), Some(record));
    }

    #[test]
    fn sleep_status_distinguishes_full_from_charging() {
        assert_eq!(Power::from_battery(Some(98), Some("Full")).line().as_deref(), Some("Charged"));
        assert!(Power::Charged.on_cable());
        assert_eq!(Power::from_battery(Some(100), Some("Charging")).line().as_deref(), Some("Charging: 100%"));
        for status in [Some("Discharging"), Some("Not charging"), Some("Unknown"), None] {
            assert_eq!(Power::from_battery(Some(75), status), Power::Battery(75));
        }
        assert_eq!(Power::from_battery(None, Some("Full")), Power::Unknown);
        assert_eq!(Power::from_battery(Some(-1), Some("Charging")), Power::Unknown);
    }

    #[test]
    fn background_percentage_jitter_is_bounded_but_content_and_cable_changes_are_immediate() {
        use std::time::Duration;
        let old = Recipe { card: true, made: None, power: Power::Battery(97),
            size: (1264, 1680), options: false.into() };
        let mut new = old.clone();
        assert!(!new.background_refresh_needed(&old, Duration::from_secs(120)));
        new.power = Power::Battery(96);
        assert!(!new.background_refresh_needed(&old, Duration::from_secs(59)));
        assert!(new.background_refresh_needed(&old, Duration::from_secs(60)));
        assert_ne!(new, old, "sleep must still reject the stale percentage");
        new.power = Power::Charging(97);
        assert!(new.background_refresh_needed(&old, Duration::ZERO));
        let charging = new.clone();
        new.power = Power::Charging(98);
        assert!(!new.background_refresh_needed(&charging, Duration::from_secs(59)));
        new.power = Power::Charged;
        assert!(new.background_refresh_needed(&charging, Duration::ZERO), "completion must update immediately");
        new = old.clone();
        new.size = (1680, 1264);
        assert!(new.background_refresh_needed(&old, Duration::ZERO));
        new = old.clone();
        new.card = false;
        assert!(new.background_refresh_needed(&old, Duration::ZERO));
        new = old.clone();
        new.options.without_text = true;
        assert!(new.background_refresh_needed(&old, Duration::ZERO));
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-face-card-{}-{}", tag, std::process::id()));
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
            percent: 5,
            digest: String::new(),
        }
    }

    /// A cover with a recognisable edge: a mid grey plate with a black border,
    /// at the aspect of the book in the photograph.
    fn cover() -> Grey {
        let (w, h) = (1008usize, 1524usize);
        let mut g = Grey { w, h, px: vec![128u8; w * h] };
        for x in 0..w {
            g.px[x] = 0;
            g.px[(h - 1) * w + x] = 0;
        }
        for y in 0..h {
            g.px[y * w] = 0;
            g.px[y * w + w - 1] = 0;
        }
        g
    }

    #[test]
    fn frozen_faces_are_identical_for_every_battery_and_cable_state() {
        let facts = facts();
        let cover = cover();
        for word in [Word::Sleeping, Word::PoweredOff, Word::Restarting] {
            for full_screen in [false, true] {
                let baseline = compose(&Card { word, power: Power::Unknown, facts: &facts,
                    cover: Some(&cover), full_screen, without_text: false });
                for power in [Power::Battery(0), Power::Battery(30), Power::Battery(100),
                              Power::Charging(0), Power::Charging(99), Power::Charged] {
                    let frame = compose(&Card { word, power, facts: &facts,
                        cover: Some(&cover), full_screen, without_text: false });
                    assert_eq!(frame.px, baseline.px, "{word:?} {power:?}");
                }
            }
        }
    }

    #[test]
    fn clean_faces_show_only_artwork_for_all_seventy_two_variants() {
        let facts = facts();
        let tall = Grey { w: 30, h: 60, px: vec![80; 30 * 60] };
        let wide = Grey { w: 60, h: 30, px: vec![120; 60 * 30] };
        let mut count = 0;
        for full_screen in [false, true] {
            for cover in [None, Some(&tall), Some(&wide)] {
                let mut baseline = None;
                for word in [Word::Sleeping, Word::PoweredOff, Word::Restarting] {
                    for power in [Power::Unknown, Power::Battery(72), Power::Charging(99), Power::Charged] {
                        let grey = compose(&Card { word, power, facts: &facts, cover, full_screen, without_text: true });
                        assert_eq!(grey.px.len(), PANEL_W * PANEL_H);
                        // A flat cover uses its two surrounding panel tones and paper.
                        // Captions or rules would introduce black into these fixtures.
                        let tone = cover.map(|g| g.px[0]).unwrap_or(255);
                        assert!(grey.px.iter().all(|&p| p == 255 || p == tone / 17 * 17 || p == tone.div_ceil(17) * 17));
                        if cover.is_some() { assert!(grey.px.iter().any(|&p| p != 255)); }
                        if let Some(old) = &baseline { assert_eq!(&grey.px, old); }
                        else { baseline = Some(grey.px); }
                        count += 1;
                    }
                }
            }
        }
        // Two layouts, three covers, three words, four power readings.
        assert_eq!(count, 72);
    }

    #[test]
    fn clean_choice_invalidates_both_cached_faces_and_survives_the_no_book_case() {
        let scratch = Scratch::new("clean-faces");
        let clean = Options { full_screen: false, without_text: true, my_images: false };
        assert!(!off_face_is_current(&scratch.0, &scratch.0, clean));
        prerender(&scratch.0, &scratch.0, clean, Power::Unknown);
        assert!(off_face_is_current(&scratch.0, &scratch.0, clean));
        let blank = read_pgm(&std::fs::read(off_path(&scratch.0)).unwrap()).unwrap();
        assert!(blank.px.iter().all(|&p| p == 255));
        std::fs::write(face_path(&scratch.0), "path=/book.epub\ntitle=A Book\ndigest=abc\npercent=5\n").unwrap();
        std::fs::write(cover_path(&scratch.0), cover().pgm()).unwrap();
        assert!(!off_face_is_current(&scratch.0, &scratch.0, clean));
        prerender(&scratch.0, &scratch.0, clean, Power::Charging(99));
        assert!(off_face_is_current(&scratch.0, &scratch.0, clean));
        assert!(!off_face_is_current(&scratch.0, &scratch.0, false));
        std::fs::write(face_path(&scratch.0), "path=/book.epub\ntitle=A Book\ndigest=abc\npercent=80\n").unwrap();
        assert!(off_face_is_current(&scratch.0, &scratch.0, clean), "hidden progress need not rewrite the face");
        assert_eq!(recipe(true, &scratch.0, clean, Power::Battery(10), (PANEL_W, PANEL_H)),
                   recipe(true, &scratch.0, clean, Power::Charging(99), (PANEL_W, PANEL_H)));
        assert_ne!(recipe(true, &scratch.0, clean, Power::Unknown, (PANEL_W, PANEL_H)),
                   recipe(true, &scratch.0, false, Power::Unknown, (PANEL_W, PANEL_H)));
        let sleeping = sleeping(&scratch.0, &scratch.0, &scratch.0.join("none"),
            (PANEL_W, PANEL_H), clean, Power::Battery(22)).unwrap();
        assert_eq!(sleeping.pgm(), std::fs::read(off_path(&scratch.0)).unwrap());
        prerender(&scratch.0, &scratch.0, false, Power::Battery(22));
        assert!(off_face_is_current(&scratch.0, &scratch.0, false));
    }

    fn card<'a>(
        facts: &'a Facts,
        cover: Option<&'a Grey>,
        power: Power,
        full_screen: bool,
    ) -> Card<'a> {
        Card { word: Word::Sleeping, power, facts, cover, full_screen, without_text: false }
    }

    /// The rows of a column that are pure black, which is how a hairline is
    /// found without knowing where it is.
    fn black_rows_in_column(g: &Grey, x: usize) -> Vec<usize> {
        (0..g.h).filter(|&y| g.at(x, y) == 0).collect()
    }

    fn black_cols_in_row(g: &Grey, y: usize) -> Vec<usize> {
        (0..g.w).filter(|&x| g.at(x, y) == 0).collect()
    }

    /// The same two, restricted to a run.
    ///
    /// The full-plate card sits ON the cover, so a scan of a whole column
    /// would find the cover's own edges as well as the card's rules. Inside
    /// the wash it cannot: white at 75 % over pure black is 191, so the only
    /// pure black anywhere in the washed rectangle is a rule.
    fn black_rows_between(g: &Grey, x: usize, y0: i32, y1: i32) -> Vec<usize> {
        (y0.max(0) as usize..=(y1.min(g.h as i32 - 1) as usize))
            .filter(|&y| g.at(x, y) == 0)
            .collect()
    }

    fn black_cols_between(g: &Grey, y: usize, x0: i32, x1: i32) -> Vec<usize> {
        (x0.max(0) as usize..=(x1.min(g.w as i32 - 1) as usize))
            .filter(|&x| g.at(x, y) == 0)
            .collect()
    }

    /// How far the top of a line's INK sits above the cap top it was placed
    /// at.
    ///
    /// Never below it and never far above: an ascender rises about two pixels
    /// over the cap at this size (photos.md 3.4 measured 41 against 39), and
    /// the topmost raster row of a glyph can fall under a 50 % threshold. So
    /// a set line's ink box starts at the cap top or a little over it, and a
    /// line placed anywhere else fails by more than that.
    fn cap_top_within(measured: usize, asked: i32, what: &str) {
        let over = asked - measured as i32;
        assert!(
            (-1..=4).contains(&over),
            "{what}: the ink starts at {measured} and the cap top is {asked}"
        );
    }

    /// The ink box of a band of rows, ink being anything under 128.
    fn band_ink(g: &Grey, y0: usize, y1: usize) -> Option<(usize, usize, usize, usize)> {
        band_ink_in(g, 0, g.w, y0, y1)
    }

    /// The same, inside a box, for the places a frame rule would otherwise be
    /// the leftmost ink on every row.
    fn band_ink_in(
        g: &Grey,
        cx0: usize,
        cx1: usize,
        y0: usize,
        y1: usize,
    ) -> Option<(usize, usize, usize, usize)> {
        let (mut x0, mut xa, mut ya, mut yb) = (usize::MAX, 0usize, usize::MAX, 0usize);
        for y in y0..y1.min(g.h) {
            for x in cx0..cx1.min(g.w) {
                if g.at(x, y) < 128 {
                    x0 = x0.min(x);
                    xa = xa.max(x);
                    ya = ya.min(y);
                    yb = yb.max(y);
                }
            }
        }
        if x0 == usize::MAX {
            None
        } else {
            Some((x0, ya, xa, yb))
        }
    }

    // --- the framed page ----------------------------------------------------

    #[test]
    fn the_framed_geometry_is_the_photographs() {
        let f = facts();
        let c = cover();
        let g = compose(&card(&f, Some(&c), Power::Battery(80), false));
        assert_eq!((g.w, g.h), (PANEL_W, PANEL_H));

        // THE TABLE, as it was measured. Every one of these is read off the
        // rendered picture rather than off the constants.
        use framed::*;

        // 1. The frame's four rules, each one pixel and pure black. The left
        //    rule is found by asking a column that is inside the frame's rows.
        let left = black_rows_in_column(&g, FRAME_X as usize);
        assert_eq!(left.first().copied(), Some(FRAME_TOP as usize));
        assert_eq!(left.last().copied(), Some(FRAME_BOTTOM as usize));
        assert_eq!(left.len(), (FRAME_BOTTOM - FRAME_TOP + 1) as usize);
        let right = black_rows_in_column(&g, frame_right() as usize);
        assert_eq!(right.len(), left.len(), "the right rule is not the left one mirrored");
        assert_eq!(frame_right(), 1114);
        // And one pixel wide: the column outside each rule is paper.
        assert_eq!(g.at(FRAME_X as usize - 1, 800), 255);
        assert_eq!(g.at(frame_right() as usize + 1, 800), 255);
        // The top and bottom rules run rule to rule and no further.
        let top = black_cols_in_row(&g, FRAME_TOP as usize);
        assert_eq!(top.first().copied(), Some(FRAME_X as usize));
        assert_eq!(top.last().copied(), Some(frame_right() as usize));
        let bottom = black_cols_in_row(&g, FRAME_BOTTOM as usize);
        assert_eq!(bottom.len(), top.len());

        // 2. The heading, centred, cap top at 58. `Sleeping` carries an `l`,
        //    so its ink starts a little above the cap.
        let (hx0, hy0, hx1, hy1) = band_ink(&g, 0, 140).expect("Sleeping");
        cap_top_within(hy0, HEAD_CAP_TOP, "the heading");
        assert!(
            ((hx0 + hx1) as i32 / 2 - CX).abs() <= 2,
            "the heading is centred at {}",
            (hx0 + hx1) / 2
        );
        // And its descenders hang under the baseline and nowhere near the
        // frame: `p` and `g` are the only ink below it.
        assert!(hy1 < FRAME_TOP as usize - 100, "the heading runs into the frame");

        // Frozen screens carry no live battery information.
        assert!(band_ink(&g, 140, 240).is_none());

        // 4. `N% read`, centred, cap top at 1602, and clear of the bottom
        //    edge - which is what the photograph shows and what the brief's
        //    guess of 1330 would not have been.
        let (fx0, fy0, fx1, fy1) = band_ink(&g, (FRAME_BOTTOM + 2) as usize, PANEL_H)
            .expect("5% read");
        cap_top_within(fy0, FOOT_CAP_TOP, "the foot line");
        assert!(((fx0 + fx1) as i32 / 2 - CX).abs() <= 8);
        assert!(fy1 < PANEL_H - 20, "the foot line runs off the bottom edge");

        // 5. The cover, fitted inside the mount and centred there.
        let (mx, my, mw, mh) = mount_box();
        assert_eq!((mx, my, mw, mh), (226, 335, 812, 1129));
        let (dw, dh) = fit(c.w, c.h, mw, mh);
        assert_eq!(dh, mh as usize, "a 0.66 cover in this box is height limited");
        let x0 = mx + (mw - dw as i32) / 2;
        // The cover's own black border says where it landed. DARK rather than
        // pure black, and the difference is the box filter doing its job: the
        // border is one pixel of a picture being scaled by 0.74, so its row is
        // averaged with the grey beside it and comes out at about 9.
        assert!(g.at(x0 as usize, my as usize) < 80, "the cover's top left corner");
        assert!(
            g.at((x0 + dw as i32 - 1) as usize, (my + mh - 1) as usize) < 80,
            "the cover's bottom right corner"
        );
        // And the two pixels just outside it are paper, so the cover is where
        // the arithmetic says and not a pixel either side of it.
        assert_eq!(g.at((x0 - 2) as usize, (my + 40) as usize), 255);
        assert_eq!(g.at((x0 + dw as i32 + 1) as usize, (my + 40) as usize), 255);
        // The middle uses native tones either side of the source grey.
        assert!([119, 136].contains(&g.at((x0 + dw as i32 / 2) as usize, (my + mh / 2) as usize)));
        // And paper between the mount and the rule, on every side.
        assert_eq!(g.at((FRAME_X + 8) as usize, 800), 255);
        assert_eq!(g.at(640, (FRAME_TOP + 8) as usize), 255);
    }

    #[test]
    fn the_framed_page_never_says_the_battery() {
        let f = facts();
        let c = cover();
        for (power, cap) in [
            (Power::Battery(80), false),
            (Power::Charging(92), false),
            (Power::Charged, false),
            (Power::Unknown, false),
        ] {
            let g = compose(&card(&f, Some(&c), power, false));
            let band = band_ink(&g, 140, 240);
            assert_eq!(
                band.is_some(),
                cap,
                "{power:?} drew {} battery line",
                if band.is_some() { "a" } else { "no" }
            );
        }
        // A gauge that says nothing draws nothing rather than "Battery: 0%".
        assert_eq!(Power::Unknown.line(), None);
        assert_eq!(Power::Battery(80).line().as_deref(), Some("Battery: 80%"));
        assert_eq!(Power::Charging(92).line().as_deref(), Some("Charging: 92%"));
        // And a reading that cannot be one is clamped rather than drawn.
        assert_eq!(Power::Battery(4000).line().as_deref(), Some("Battery: 100%"));
    }

    // --- the full plate -----------------------------------------------------

    #[test]
    fn the_plate_geometry_is_photos_md_section_three() {
        use plate::*;
        let f = facts();
        let c = cover();

        // OFF THE CABLE: two lines, rules at 1112 and 1292.
        //
        // Every scan below is restricted to the washed rectangle, and that is
        // not to make it pass: the card lies ON the cover, so a whole-column
        // scan would find the cover's own edges too. Inside the wash it
        // cannot, because white at 75 % over pure black is 191 - which is why
        // the ONLY pure black in that rectangle is a rule.
        let g = compose(&card(&f, Some(&c), Power::Battery(80), true));
        let wash_x = CARD_RIGHT + WASH_INFLATE;
        for (rules, tag) in [(TWO, "two lines")] {
            let (wt, wb) = (rules.top - WASH_INFLATE, rules.bottom + WASH_INFLATE);
            let right = black_rows_between(&g, CARD_RIGHT as usize, wt, wb);
            assert_eq!(right.first().copied(), Some(rules.top as usize), "{tag}");
            assert_eq!(right.last().copied(), Some(rules.bottom as usize), "{tag}");
            assert_eq!(right.len(), (rules.bottom - rules.top + 1) as usize, "{tag}");
            // The card bleeds off the left edge: the top rule reaches column 0
            // and there is no vertical rule anywhere left of the right one.
            let top = black_cols_between(&g, rules.top as usize, 0, wash_x);
            assert_eq!(top.first().copied(), Some(0), "{tag}: the card is cut off at the edge");
            assert_eq!(top.last().copied(), Some(CARD_RIGHT as usize), "{tag}");
            let middle = (rules.top + rules.bottom) / 2;
            assert_eq!(
                black_cols_between(&g, middle as usize, 0, wash_x),
                vec![CARD_RIGHT as usize],
                "{tag}: the card has a rule somewhere other than its right edge"
            );
        }

        // On the cable the frozen composition is exactly the same.
        let g3 = compose(&card(&f, Some(&c), Power::Charging(92), true));
        let right3 = black_rows_between(
            &g3,
            CARD_RIGHT as usize,
            TWO.top - WASH_INFLATE,
            TWO.bottom + WASH_INFLATE,
        );
        assert_eq!(right3.first().copied(), Some(TWO.top as usize));
        assert_eq!(right3.last().copied(), Some(TWO.bottom as usize));
        assert_eq!(THREE.bottom - THREE.top, TWO.bottom - TWO.top + 42);
        assert_eq!(TWO.bottom - TWO.top, 180);
        assert_eq!(THREE.bottom - THREE.top, 222);
        // The two status lines are 53 px apart and the title is 63 above the
        // first of them, which is the three-line column of photos.md 3.4.
        assert_eq!(THREE.foot - THREE.middle.unwrap(), 53);
        assert_eq!(THREE.middle.unwrap() - THREE.head, 63);
        assert_eq!(TWO.foot - TWO.head, 74);

        // The wash: 25 px outside the rules on every side, and 191 over ink.
        let wash_top = (TWO.top - WASH_INFLATE) as usize;
        assert_ne!(
            g.at(200, wash_top - 1),
            g.at(200, wash_top + 1),
            "the wash does not start 25 px above the top rule"
        );
        // The cover under the wash is mid grey 128, so the wash over it is
        // 128 * 0.25 + 255 * 0.75 = 223.
        assert!([221, 238].contains(&g.at(200, (TWO.top + 40) as usize)));
        // And over the cover's own black border it is 191, photos.md's own
        // measurement of the darkest pixel inside stock's wash.
        let (px, py, pw, ph) = plate_box();
        let (dw, _dh) = fit(c.w, c.h, pw, ph);
        let cover_x0 = px + (pw - dw as i32) / 2;
        assert!([187, 204].contains(&g.at(cover_x0 as usize, (TWO.top + 40) as usize)));
        // Outside the wash, to the right of it, the cover is untouched.
        assert!([119, 136].contains(&g.at((CARD_RIGHT + WASH_INFLATE + 2) as usize, (TWO.top + 40) as usize)));

        // The plate: the panel inset 80 on every side, height limited here.
        assert_eq!((px, py, pw, ph), (80, 80, 1104, 1520));
        assert_eq!(_dh, 1520);
        assert_eq!(g.at(cover_x0 as usize, py as usize), 0, "the cover's top left corner");
        assert_eq!(g.at(40, 40), 255, "the panel's own corner is paper");

        // The three lines' ink starts at x 75 and sits on the measured
        // baselines. Read off the picture, in the bands the rules bound.
        //
        // 75 OR 76, which is stock's own pair rather than slack: photos.md 3.3
        // measured the same card's text left edge at 75 for the cap S and 76
        // for the C and the figure 4, because a round shoulder's leftmost
        // column falls under half coverage where a flat stem's does not.
        let head = band_ink(&g, (TWO.top + 6) as usize, (TWO.head + 4) as usize).expect("head");
        assert!(
            (TEXT_X..=TEXT_X + 1).contains(&(head.0 as i32)),
            "the heading's ink starts at {} and not at {TEXT_X}",
            head.0
        );
        let foot =
            band_ink(&g, (TWO.head + 20) as usize, (TWO.bottom - 2) as usize).expect("foot");
        assert!(
            (TEXT_X..=TEXT_X + 1).contains(&(foot.0 as i32)),
            "the foot line's ink starts at {} and not at {TEXT_X}",
            foot.0
        );
    }

    #[test]
    fn the_plate_never_says_charging() {
        use plate::*;
        let f = facts();
        let c = cover();
        // photos.md 3.6: "Charging: NN% only while a cable is in, and no
        // battery line at all when there is not one."
        let rule = |g: &Grey, r: plate::Rules| {
            black_rows_between(g, CARD_RIGHT as usize, r.top - WASH_INFLATE, r.bottom + WASH_INFLATE)
                .len()
        };
        let off = compose(&card(&f, Some(&c), Power::Battery(80), true));
        assert_eq!(rule(&off, TWO), (TWO.bottom - TWO.top + 1) as usize, "the two-line card");
        let on = compose(&card(&f, Some(&c), Power::Charging(92), true));
        assert_eq!(
            rule(&on, TWO),
            (TWO.bottom - TWO.top + 1) as usize,
            "the same two-line card even on the cable"
        );
        // And no gauge at all is the two-line card, like the battery.
        let none = compose(&card(&f, Some(&c), Power::Unknown, true));
        assert_eq!(rule(&none, TWO), (TWO.bottom - TWO.top + 1) as usize);
    }

    // --- the fallbacks ------------------------------------------------------

    #[test]
    fn a_book_with_no_cover_gets_its_title_and_author() {
        let f = facts();
        for full_screen in [false, true] {
            let g = compose(&card(&f, None, Power::Battery(80), full_screen));
            let (bx, by, bw, bh) = if full_screen {
                let (x, y, w, _h) = plate::plate_box();
                (x, y, w, plate::TWO.top - plate::WASH_INFLATE - y)
            } else {
                framed::mount_box()
            };
            // Inside the box only: on the framed page the frame's own left rule
            // runs down every row of it and would be the leftmost ink there.
            let ink = band_ink_in(&g, bx as usize, (bx + bw) as usize, by as usize,
                                  (by + bh) as usize)
                .expect("the title and the author");
            assert!(ink.0 as i32 >= bx, "the words run outside the box on the left");
            assert!((ink.2 as i32) < bx + bw, "and on the right");
            // Both sizes are there: the block is taller than one heading.
            assert!(
                (ink.3 - ink.1) as i32 > serif::TITLE.cap + 20,
                "only one line was set where a title and an author were asked for"
            );
        }
    }

    #[test]
    fn no_face_conf_at_all_is_no_card() {
        let s = Scratch::new("nobook");
        assert!(load(&s.0, &s.0).is_none(), "an empty directory has no book in it");
        // And the caller's fallback is named where a reader will find it.
        assert!(SPLASH_SLEEP.ends_with("splash-sleep.pgm"));
    }

    #[test]
    fn the_facts_come_back_off_the_file_the_reader_writes() {
        // Byte for byte the shape libra2-ui/src/readerface.rs renders.
        let text = "# libra2-linux reader: the book the sleep and powered-off faces are for.\n\
                    path=/mnt/onboard/books/regime-change.epub\n\
                    title=Regime Change\n\
                    author=Maggie Haberman and Jonathan Swan\n\
                    percent=5\n";
        assert_eq!(Facts::parse(text), facts());
        assert_eq!(facts().read_line(), "5% read");
        // A key this build does not know is ignored, and a percentage that
        // cannot be one is clamped.
        let later = Facts::parse("percent=250\nsomething=else\n");
        assert_eq!(later.percent, 100);
        // A percentage that is not a number is reported and read as none.
        assert_eq!(Facts::parse("percent=soon\n").percent, 0);
    }

    #[test]
    fn the_pgm_round_trips() {
        let g = Grey { w: 4, h: 3, px: (0..12u8).collect() };
        let bytes = g.pgm();
        assert!(bytes.starts_with(b"P5\n4 3\n255\n"));
        assert_eq!(read_pgm(&bytes).expect("a 4 by 3 picture"), g);
        // A comment in the header, which netpbm allows and the reader has to.
        let with_comment = b"P5\n# made by something else\n2 2\n255\nabcd";
        let g = read_pgm(with_comment).expect("a commented header");
        assert_eq!((g.w, g.h, &g.px[..]), (2, 2, &b"abcd"[..]));
        // And the refusals, each one sentence rather than a guess.
        assert!(read_pgm(b"P2\n2 2\n255\n1 2 3 4\n").is_err(), "plain PGM");
        assert!(read_pgm(b"P5\n2 2\n65535\nxxxx").is_err(), "sixteen bit");
        assert!(read_pgm(b"P5\n2 2\n255\nab").is_err(), "a body short of its header");
        assert!(read_pgm(b"P5\n0 2\n255\n").is_err(), "no width");
        assert!(read_pgm(b"").is_err(), "nothing at all");
    }

    #[test]
    fn fitting_keeps_the_aspect_and_fills_one_axis() {
        // photos.md 3.2's own arithmetic: a 0.663 cover in a 1104 by 1520 box
        // is height limited and the side margins fall out of the centring.
        assert_eq!(fit(1008, 1520, 1104, 1520), (1008, 1520));
        assert_eq!(fit(1008, 1512, 1104, 1520), (1013, 1520));
        // A wide picture is width limited instead.
        let (w, h) = fit(2000, 1000, 800, 800);
        assert_eq!((w, h), (800, 400));
        // And a box or a picture with no area is no picture.
        assert_eq!(fit(0, 10, 100, 100), (0, 0));
        assert_eq!(fit(10, 10, 0, 100), (0, 0));
    }

    #[test]
    fn resampling_keeps_a_flat_field_flat_and_an_edge_where_it_was() {
        // A flat field cannot develop a texture, whatever the ratio.
        let flat = Grey { w: 300, h: 200, px: vec![137; 300 * 200] };
        let small = resample(&flat, 97, 61);
        assert!(small.px.iter().all(|&p| p == 137), "the box filter moved a flat field");
        // A half and half picture keeps its edge in the middle.
        let mut split = Grey { w: 200, h: 4, px: vec![255; 800] };
        for y in 0..4 {
            for x in 0..100 {
                split.px[y * 200 + x] = 0;
            }
        }
        let out = resample(&split, 50, 4);
        assert_eq!(out.px[0], 0);
        assert_eq!(out.px[24], 0);
        assert_eq!(out.px[25], 255);
        // A one to one resample is the identity.
        assert_eq!(resample(&flat, 300, 200), flat);
    }

    // --- the pre-render -----------------------------------------------------

    #[test]
    fn the_powered_off_face_is_written_atomically_and_says_the_other_word() {
        let s = Scratch::new("prerender");
        let f = facts();
        std::fs::write(
            face_path(&s.0),
            "path=/b.epub\ntitle=Regime Change\nauthor=Two People\npercent=5\n\
             digest=abc123\n",
        )
        .expect("face.conf");
        std::fs::write(cover_path(&s.0), cover().pgm()).expect("cover.pgm");

        let said = prerender(&s.0, &s.0, false, Power::Battery(80));
        assert!(said.contains("Regime Change"), "{said}");
        let bytes = std::fs::read(off_path(&s.0)).expect("face-off.pgm");
        let g = read_pgm(&bytes).expect("a face");
        assert_eq!((g.w, g.h), (PANEL_W, PANEL_H));
        assert!(!s.0.join("face-off.new").exists(), "the temporary file was left behind");

        // It is the SAME PAGE with the other word: every row below the two
        // lines at the top is identical to the sleeping face's.
        let sleeping = compose(&card(&f, Some(&cover()), Power::Battery(80), false));
        let from = 240usize;
        assert_eq!(
            g.px[from * PANEL_W..],
            sleeping.px[from * PANEL_W..],
            "the two faces differ below the heading"
        );
        // And above it they differ, because the word is a different word.
        assert_ne!(g.px[..from * PANEL_W], sleeping.px[..from * PANEL_W]);

        // The record beside it says what it was made from, and it notices
        // the switch moving and the book moving (round 37).
        let before = made(&s.0).expect("a record beside the picture");
        assert!(before.has_book());
        assert!(off_face_is_current(&s.0, &s.0, false));
        assert!(!off_face_is_current(&s.0, &s.0, true), "the switch is part of the picture");
        std::fs::write(face_path(&s.0), "title=Another Book\ndigest=zzz\npercent=9\n")
            .expect("rewrite");
        assert!(!off_face_is_current(&s.0, &s.0, false), "a new book went unnoticed");
    }

    /// Reader round 11: the two files are read off the card when the card has
    /// them, and the pre-render still goes to p1 whichever answer that was.
    #[test]
    fn the_book_is_read_off_the_card_and_the_halt_face_is_still_written_to_p1() {
        let p1 = Scratch::new("resolve-p1");
        let p3 = Scratch::new("resolve-p3");

        // A device upgrading into this round: everything is still on p1 and
        // Home's row has to keep working until the reader carries it across.
        std::fs::write(face_path(&p1.0), "path=/b.epub\ntitle=Old Book\npercent=5\n").unwrap();
        assert_eq!(resolve(true, &p3.0, &p1.0), p1.0, "p1 is the fallback and not a failure");

        // The card is away: what is under the mount point is not the card, so
        // even a face.conf sitting there is not read.
        std::fs::write(face_path(&p3.0), "path=/b.epub\ntitle=New Book\npercent=9\n").unwrap();
        assert_eq!(resolve(false, &p3.0, &p1.0), p1.0, "an unmounted card was trusted");

        // And with the card mounted, the card wins.
        assert_eq!(resolve(true, &p3.0, &p1.0), p3.0);
        assert_eq!(load(&resolve(true, &p3.0, &p1.0), &p1.0).unwrap().facts.title, "New Book");

        // THE PRE-RENDER IS COMPOSED FROM THE CARD AND WRITTEN TO p1, because
        // S21libra2-splash reads that path during a halt and cannot ask.
        let said = prerender(&p3.0, &p1.0, false, Power::Battery(80));
        assert!(said.contains("New Book"), "{said}");
        assert!(off_path(&p1.0).exists(), "the halt has nothing to draw");
        assert!(!off_path(&p3.0).exists(), "the halt face went to the card");

        // The default pair is the one the launcher uses, and the p1 half of it
        // is the path the halt script has hardcoded.
        assert_eq!(dir(false), Path::new(DIR));
        assert_eq!(off_path(Path::new(DIR)).display().to_string(), "/var/lib/libra2/reader/face-off.pgm");
    }

    /// The data directory is the contract's own path for this app, and the two
    /// spellings of it in this crate are one path.
    #[test]
    fn the_two_halves_of_the_data_directory_agree() {
        let want = Path::new(crate::sysfs::BOOKS_MOUNT)
            .join(crate::prefs::MACHINERY)
            .join(Path::new(DIR).file_name().unwrap());
        assert_eq!(Path::new(DATA_DIR), want);
    }

    /// ROUND 37. The reader reads one key out of the launcher's own file, so
    /// the path and the word have to be the launcher's own path and the
    /// launcher's own word.
    #[test]
    fn the_home_conf_path_and_its_switch_are_the_launchers_own() {
        let want = crate::prefs::dir(Path::new(crate::sysfs::BOOKS_MOUNT))
            .join(crate::prefs::FILE);
        assert_eq!(Path::new(HOME_CONF), want);

        let s = Scratch::new("covers");
        let path = s.0.join(crate::prefs::FILE);
        for on in [true, false] {
            let mut p = crate::prefs::HomePrefs::default();
            p.covers_full_screen = on;
            std::fs::write(&path, p.render()).expect("home.conf");
            assert_eq!(
                covers_full_screen(&path),
                on,
                "the reader reads the file the launcher wrote"
            );
            // And the launcher's own parser agrees with it, which is what
            // stops two dialects of one key.
            let text = std::fs::read_to_string(&path).unwrap();
            assert_eq!(crate::prefs::HomePrefs::parse(&text).covers_full_screen, on);
        }
        // A file that is not there is the framed composition, which is stock's
        // default and HomePrefs::default's.
        assert!(!covers_full_screen(&s.0.join("no-such-file")));
        assert!(!crate::prefs::HomePrefs::default().covers_full_screen);
    }

    /// ROUND 37: what the launcher does on the way back from an app, and the
    /// four states it can find.
    #[test]
    fn the_powered_off_face_is_composed_only_when_the_book_or_the_page_moved() {
        let s = Scratch::new("made");
        let facts = |digest: &str, percent: u32| {
            format!("path=/books/a.epub\ntitle=A Book\ndigest={digest}\npercent={percent}\n")
        };

        // Nothing at all: no book, no face, nothing to do.
        assert!(off_face_is_current(&s.0, &s.0, false), "no book is no work");

        // A book, and no picture yet.
        std::fs::write(face_path(&s.0), facts("abc123", 5)).expect("face.conf");
        assert!(!off_face_is_current(&s.0, &s.0, false));
        assert!(prerender(&s.0, &s.0, false, Power::Unknown).contains("A Book"));
        assert!(off_face_is_current(&s.0, &s.0, false), "and now it is made");

        // THE CASE THE ROUND EXISTS FOR: the reader has come out of the same
        // book at the same page. Nothing is composed.
        std::fs::write(face_path(&s.0), facts("abc123", 5)).expect("face.conf again");
        assert!(
            off_face_is_current(&s.0, &s.0, false),
            "rewriting face.conf with the same facts is not a change"
        );

        // The page moved, so the face says the wrong percentage.
        std::fs::write(face_path(&s.0), facts("abc123", 6)).expect("face.conf");
        assert!(!off_face_is_current(&s.0, &s.0, false));
        prerender(&s.0, &s.0, false, Power::Unknown);
        assert!(off_face_is_current(&s.0, &s.0, false));

        // The switch moved, and it is a different picture of the same book.
        assert!(!off_face_is_current(&s.0, &s.0, true));

        // The book changed.
        std::fs::write(face_path(&s.0), facts("def456", 6)).expect("face.conf");
        assert!(!off_face_is_current(&s.0, &s.0, false));

        // A face.conf from before round 37 carries no digest and can never
        // match, which costs one compose and never draws the wrong book.
        std::fs::write(face_path(&s.0), "path=/books/a.epub\ntitle=A Book\npercent=6\n")
            .expect("an old face.conf");
        assert!(!off_face_is_current(&s.0, &s.0, false));

        // The picture taken away by hand is composed again whatever the
        // record says.
        std::fs::write(face_path(&s.0), facts("def456", 6)).expect("face.conf");
        prerender(&s.0, &s.0, false, Power::Unknown);
        assert!(off_face_is_current(&s.0, &s.0, false));
        std::fs::remove_file(off_path(&s.0)).expect("remove the picture");
        assert!(!off_face_is_current(&s.0, &s.0, false));
    }

    /// Round 14j: a sleep has one picture or it has none, and every answer is
    /// the picture the round says it is.
    ///
    /// The three states a device can be in, walked with no panel and no
    /// reader: a book has been read here, no book has been read here, and an
    /// image that is missing the asset for the second. What is asserted about
    /// the middle one is the whole of the round's second claim - the no-book
    /// face is the ASSET, byte for byte, and not a composition of it.
    #[test]
    fn a_sleep_draws_the_book_or_the_asset_or_nothing_at_all() {
        let s = Scratch::new("sleeping");
        let data = s.0.join("card");
        let cache = s.0.join("p1");
        std::fs::create_dir_all(&data).expect("card");
        std::fs::create_dir_all(&cache).expect("p1");
        let splash = s.0.join("splash-sleep.pgm");
        let size = (PANEL_W, PANEL_H);

        // A device with no book and no asset draws nothing, which since round
        // 14j is the whole of the fallback: there is no text card behind this.
        assert!(
            sleeping(&data, &cache, &splash, size, false, Power::Battery(99)).is_none(),
            "no book and no asset is no frame"
        );

        // The asset, standing in for what tools/gen-splash.py writes: this
        // module cannot generate the splash, and what it has to prove is that
        // whatever the file holds reaches the glass unchanged.
        let asset = Grey {
            w: PANEL_W,
            h: PANEL_H,
            px: (0..PANEL_W * PANEL_H).map(|i| (i % 251) as u8).collect(),
        };
        std::fs::write(&splash, asset.pgm()).expect("the asset");
        let drawn = sleeping(&data, &cache, &splash, size, false, Power::Battery(99))
            .expect("no book, so the asset");
        assert_eq!(
            (drawn.w, drawn.h, &drawn.px),
            (asset.w, asset.h, &asset.px),
            "the no-book face is the asset itself, not a picture composed from it"
        );

        // A book, and now the asset is not looked at: the face is the last
        // book read, in the composition the switch chooses.
        std::fs::write(
            face_path(&data),
            "path=/books/a.epub\ntitle=A Book\nauthor=A Writer\ndigest=abc\npercent=42\n",
        )
        .expect("face.conf");
        let framed = sleeping(&data, &cache, &splash, size, false, Power::Battery(99))
            .expect("a book, so a composition");
        assert_eq!((framed.w, framed.h), (PANEL_W, PANEL_H));
        assert_ne!(framed.px, asset.px, "the book's face is not the splash");
        // And the switch really chooses between two pictures rather than
        // being carried and ignored.
        let plate = sleeping(&data, &cache, &splash, size, true, Power::Battery(99))
            .expect("a book, full screen");
        assert_ne!(framed.px, plate.px, "the covers switch changed nothing");

        // A surface that is not this panel's has no face at all, and neither
        // has an asset at the wrong size. Both are broken images rather than
        // states a reader reaches: the launcher takes no landscape layout.
        assert!(sleeping(&data, &cache, &splash, (600, 800), false, Power::Unknown).is_none());
        let _ = std::fs::remove_file(face_path(&data));
        let small = Grey { w: 4, h: 3, px: vec![0u8; 12] };
        std::fs::write(&splash, small.pgm()).expect("a small asset");
        assert!(sleeping(&data, &cache, &splash, size, false, Power::Unknown).is_none());
        std::fs::write(&splash, b"not a greymap").expect("a broken asset");
        assert!(sleeping(&data, &cache, &splash, size, false, Power::Unknown).is_none());
    }

    /// The record round trips, and an unknown key from a later build costs
    /// nothing.
    #[test]
    fn what_a_face_was_made_from_reads_back_as_it_was_written() {
        let m = Made { digest: "abc".into(), percent: 42, full_screen: true, without_text: false };
        assert_eq!(Made::parse(&m.render()), m);
        assert!(m.has_book());
        assert!(!Made::default().has_book());
        let later = format!("{}woven=yes\n", m.render());
        assert_eq!(Made::parse(&later), m);
        // And a percentage nobody could have measured is held to a hundred.
        assert_eq!(Made::parse("digest=a\npercent=900\n").percent, 100);
    }

    #[test]
    fn a_device_that_has_read_nothing_has_its_stale_face_taken_away() {
        let s = Scratch::new("stale");
        std::fs::write(face_path(&s.0), "title=A Book\npercent=1\n").expect("face.conf");
        assert!(prerender(&s.0, &s.0, false, Power::Unknown).contains("A Book"));
        assert!(off_path(&s.0).exists());

        // The book goes: the powered-off face must go with it, or a device
        // switched off shows a book it no longer has.
        std::fs::remove_file(face_path(&s.0)).expect("remove face.conf");
        let said = prerender(&s.0, &s.0, false, Power::Unknown);
        assert!(said.contains("removed"), "{said}");
        assert!(!off_path(&s.0).exists(), "the last book's face is still there");
        assert!(!made_path(&s.0).exists(), "and neither is the record of it");
        assert!(wanted(&s.0, false).is_none());
        // And doing it twice is not an error just because there was nothing
        // to remove.
        assert!(prerender(&s.0, &s.0, false, Power::Unknown).contains("splash"));
    }

    /// Round 14o part B: the face is composed before the press, so something
    /// has to say whether the one being kept is still the one this moment
    /// wants. Every field that can move the picture moves the recipe, and
    /// nothing else does.
    #[test]
    fn the_recipe_moves_when_the_picture_moves_and_not_otherwise() {
        let s = Scratch::new("recipe");
        let size = (PANEL_W, PANEL_H);
        let facts = |digest: &str, percent: u32| {
            format!("path=/books/a.epub\ntitle=A Book\ndigest={digest}\npercent={percent}\n")
        };
        std::fs::write(face_path(&s.0), facts("abc123", 5)).expect("face.conf");

        let base = recipe(true, &s.0, false, Power::Battery(84), size);
        assert_eq!(
            base,
            recipe(true, &s.0, false, Power::Battery(84), size),
            "the same four things compose the same picture"
        );

        // Rewriting face.conf with the same facts is not a change, which is
        // round 37's rule and the reason a modification time could not do this
        // job: the reader rewrites that file on the way out of every book.
        std::fs::write(face_path(&s.0), facts("abc123", 5)).expect("face.conf again");
        assert_eq!(base, recipe(true, &s.0, false, Power::Battery(84), size));

        // The page moved, so the face says a different percentage.
        std::fs::write(face_path(&s.0), facts("abc123", 6)).expect("face.conf");
        assert_ne!(base, recipe(true, &s.0, false, Power::Battery(84), size));
        std::fs::write(face_path(&s.0), facts("abc123", 5)).expect("face.conf back");

        // The book changed.
        std::fs::write(face_path(&s.0), facts("def456", 5)).expect("another book");
        assert_ne!(base, recipe(true, &s.0, false, Power::Battery(84), size));
        std::fs::write(face_path(&s.0), facts("abc123", 5)).expect("face.conf back");

        // The covers switch moved: the same book, the other composition.
        assert_ne!(base, recipe(true, &s.0, true, Power::Battery(84), size));

        // Battery changes cannot invalidate a face that displays no battery.
        assert_eq!(base, recipe(true, &s.0, false, Power::Battery(83), size));
        assert_eq!(
            base,
            recipe(true, &s.0, false, Power::Charging(84), size),
            "plugging in does not change a frozen screen"
        );

        // The card came out, so the facts would be read from p1 instead.
        assert_ne!(base, recipe(false, &s.0, false, Power::Battery(84), size));

        // And the panel: a face composed for another geometry is not a face.
        assert_ne!(base, recipe(true, &s.0, false, Power::Battery(84), (600, 800)));

        // A device that has read no book has a recipe too, and it is the one
        // the splash is kept under.
        std::fs::remove_file(face_path(&s.0)).expect("remove face.conf");
        let none = recipe(true, &s.0, false, Power::Battery(84), size);
        assert!(none.made.is_none(), "no face.conf is the splash, and it is still a recipe");
        assert_eq!(none, recipe(true, &s.0, false, Power::Battery(84), size));
        assert_ne!(none, base);
    }

    #[test]
    fn both_words_are_the_two_the_splash_carries() {
        // Part A put these two under the mark; the faces here put the same two
        // over a cover, so a device says the same word whichever it is
        // wearing. DEVIATIONS 405's build script carries the same literals.
        assert_eq!(Word::Sleeping.as_str(), "Sleeping");
        assert_eq!(Word::PoweredOff.as_str(), "Powered off");
        assert_eq!(Word::Restarting.as_str(), "Restarting");
    }
}
