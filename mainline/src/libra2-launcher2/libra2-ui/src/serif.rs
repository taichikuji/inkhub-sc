//! The serif, as the sleeping device's faces set it.
//!
//! Round 17c B3. `build.rs` bakes ui/theme.slint's own body serif at the two
//! sizes `docs/reader-survey/photos.md` section 3.4 measured off stock's sleep
//! card, and this file is the twenty lines that put a string on an 8 bit
//! greymap with it. `libra2-ui/src/face.rs` is the only caller.
//!
//! # Why the faces do not go through Slint
//!
//! The same picture has to reach two places: the glass, while the launcher is
//! still running, and `/var/lib/libra2/reader/face-off.pgm`, which the halt
//! script draws long after the launcher is gone. One composer, two
//! destinations, and the destination that is a file cannot be a Slint scene.
//!
//! And stock's card is specified in rows and columns - a cap top at y 58, a
//! baseline at y 1186, an ink edge at x 75 - where Slint places a LINE BOX and
//! lets the face decide where the cap lands inside it. A geometry table and a
//! Slint layout could not both be right about the same card, so the table won.
//!
//! # What a size is
//!
//! Two tables of glyphs over one table of code points, and one blob of
//! coverage bytes behind both. A glyph's `at` is where its `w * h` bytes start;
//! 0 is paper and 255 is ink, which is fontdue's own sense and the opposite of
//! the greymap's, because coverage is how much ink and a greymap pixel is how
//! much light.
//!
//! # Why this file imports nothing but its own generated module
//!
//! `libra2-ui/src/grey.rs`'s reason. It takes a greymap as a slice and a width, so
//! every measurement below is checked by the crate's ordinary `cargo test` with
//! no panel, no framebuffer and no window anywhere near it.

mod atlas {
    include!(concat!(env!("OUT_DIR"), "/serif_atlas.rs"));
}

/// One size of the face.
pub struct Size {
    glyphs: &'static [atlas::Glyph],
    /// `H`'s own rows at this size, which is the cap height.
    pub cap: i32,
    /// The face's own line box, for text that has to wrap.
    pub line: f32,
    /// The size itself, in pixels of this panel. Read by the tests, which hold
    /// it to photos.md's own measurement, and by nothing on the device: the
    /// glyphs it describes are already baked at it.
    #[allow(dead_code)]
    pub px: f32,
}

/// The heading's size: `Sleeping`, `Powered off`, and a coverless book's title.
pub const TITLE: Size = Size {
    glyphs: &atlas::TITLE_GLYPHS,
    cap: atlas::TITLE_CAP,
    line: atlas::TITLE_LINE,
    px: atlas::TITLE_PX,
};

/// The status lines' size: the battery line, `N% read`, and a coverless book's
/// author.
pub const LINE: Size = Size {
    glyphs: &atlas::LINE_GLYPHS,
    cap: atlas::LINE_CAP,
    line: atlas::LINE_LINE,
    px: atlas::LINE_PX,
};

/// Where a code point sits in the two parallel tables.
fn index(c: char) -> Option<usize> {
    atlas::CODES.binary_search(&(c as u32)).ok()
}

/// What a set string occupies, measured against a pen at x 0 on a baseline at
/// y 0.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Ink {
    /// The leftmost and rightmost columns the ink touches, the right one
    /// exclusive. Both are zero for a string that sets no ink at all.
    pub x0: i32,
    pub x1: i32,
    /// Where the pen ends up, rounded. Wider than the ink by the last glyph's
    /// right side bearing, which is why the centring below uses the INK box:
    /// that is what stock's own measurements are of (photos.md 3.4 gives word
    /// widths, not advances).
    pub advance: i32,
    /// Code points this atlas has no glyph for. Reported by the caller rather
    /// than drawn as anything: a substitute character is a lie about the
    /// book's title, and a hole that nobody counts is worse.
    pub missing: usize,
}

impl Ink {
    pub fn width(&self) -> i32 {
        self.x1 - self.x0
    }
}

/// Walk a string once, handing every glyph's placed box to `f`.
///
/// ONE WALK FOR MEASURING AND FOR DRAWING, so a string cannot measure one width
/// and draw another. The pen is an `f32` and only its rounded value reaches a
/// pixel, which is what keeps the advances of a proportional face from
/// accumulating a rounding error across a word.
fn walk(size: &Size, text: &str, mut f: impl FnMut(&atlas::Glyph, i32)) -> Ink {
    let mut pen = 0.0f32;
    let mut ink = Ink { x0: i32::MAX, x1: i32::MIN, advance: 0, missing: 0 };
    for c in text.chars() {
        let Some(i) = index(c) else {
            ink.missing += 1;
            continue;
        };
        let g = &size.glyphs[i];
        if g.w > 0 && g.h > 0 {
            let x0 = pen.round() as i32 + g.xmin as i32;
            ink.x0 = ink.x0.min(x0);
            ink.x1 = ink.x1.max(x0 + g.w as i32);
            f(g, x0);
        }
        pen += g.adv;
    }
    ink.advance = pen.round() as i32;
    if ink.x0 > ink.x1 {
        ink.x0 = 0;
        ink.x1 = 0;
    }
    ink
}

/// What this string would occupy, without drawing it.
pub fn measure(size: &Size, text: &str) -> Ink {
    walk(size, text, |_, _| {})
}

/// Put one line of type on a greymap.
///
/// `pen_x` is where the pen starts and `baseline` is the row the glyphs sit
/// on. `dst` is `w` by `h`, one byte a pixel, 255 paper and 0 ink; whatever is
/// under the type shows through its antialiased edges, which is how the card's
/// words sit on a cover in stock's own composition.
pub fn draw(
    dst: &mut [u8],
    w: usize,
    h: usize,
    size: &Size,
    text: &str,
    pen_x: i32,
    baseline: i32,
) -> Ink {
    let mut painted = |g: &atlas::Glyph, gx: i32| {
        let x0 = pen_x + gx;
        // fontdue's `ymin` is the ink box's bottom against the baseline, so the
        // top row is the baseline less the box's height and less that offset.
        let y0 = baseline - (g.h as i32 + g.ymin as i32);
        let at = g.at as usize;
        for row in 0..g.h as i32 {
            let y = y0 + row;
            if y < 0 || y >= h as i32 {
                continue;
            }
            for col in 0..g.w as i32 {
                let x = x0 + col;
                if x < 0 || x >= w as i32 {
                    continue;
                }
                let a = atlas::COVERAGE[at + (row as usize) * (g.w as usize) + col as usize];
                if a == 0 {
                    continue;
                }
                let i = (y as usize) * w + x as usize;
                // Ink is pure black, so the pixel keeps the fraction of what
                // was under it that the coverage leaves. Rounded, so full
                // coverage over paper is 0 and no coverage is untouched.
                let under = dst[i] as u32;
                dst[i] = ((under * (255 - a as u32) + 127) / 255) as u8;
            }
        }
    };
    walk(size, text, |g, gx| painted(g, gx))
}

/// One line, its ink box centred on `cx` and its cap top on `cap_top`.
///
/// The two rules stock's card is measured by (photos.md 3.3 and 3.4) and the
/// two this composer places every centred line with.
pub fn draw_centred(
    dst: &mut [u8],
    w: usize,
    h: usize,
    size: &Size,
    text: &str,
    cx: i32,
    cap_top: i32,
) -> Ink {
    let ink = measure(size, text);
    let pen = cx - ink.width() / 2 - ink.x0;
    draw(dst, w, h, size, text, pen, cap_top + size.cap)
}

/// One line, its ink starting at column `ink_x` and sitting on `baseline`.
///
/// The card in the full-plate composition is laid out this way because that is
/// how it was measured: photos.md 3.3 gives the TEXT LEFT EDGE as x 75 for the
/// cap S and x 76 for `C` and the figure `4`, measured from the panel's left
/// edge, because the card's own left edge is off-screen.
pub fn draw_ink_left(
    dst: &mut [u8],
    w: usize,
    h: usize,
    size: &Size,
    text: &str,
    ink_x: i32,
    baseline: i32,
) -> Ink {
    let ink = measure(size, text);
    draw(dst, w, h, size, text, ink_x - ink.x0, baseline)
}

/// Break a string into lines that each fit `max_w`, on spaces.
///
/// A word longer than the box is left long rather than broken mid-word, and
/// the caller clips it: a title hyphenated by a launcher would be a title
/// nobody wrote.
pub fn wrap(size: &Size, text: &str, max_w: i32) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        let candidate =
            if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && measure(size, &candidate).width() > max_w {
            out.push(std::mem::take(&mut line));
            line = word.to_string();
        } else {
            line = candidate;
        }
    }
    if !line.is_empty() {
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A greymap of paper, for a test to draw on.
    fn paper(w: usize, h: usize) -> Vec<u8> {
        vec![255u8; w * h]
    }

    /// The ink box of everything on a greymap, or None for a blank one.
    fn ink_box(map: &[u8], w: usize, h: usize) -> Option<(i32, i32, i32, i32)> {
        let (mut x0, mut y0, mut x1, mut y1) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
        for y in 0..h {
            for x in 0..w {
                if map[y * w + x] < 128 {
                    x0 = x0.min(x as i32);
                    y0 = y0.min(y as i32);
                    x1 = x1.max(x as i32 + 1);
                    y1 = y1.max(y as i32 + 1);
                }
            }
        }
        if x0 > x1 {
            None
        } else {
            Some((x0, y0, x1, y1))
        }
    }

    #[test]
    fn the_two_sizes_are_the_ones_stock_was_measured_at() {
        // photos.md 3.4, and build.rs asserts the same thing from the other
        // side so that a face swap fails the BUILD rather than this test.
        assert_eq!(TITLE.px, 55.0);
        assert_eq!(LINE.px, 29.0);
        assert!((TITLE.cap - 39).abs() <= 2, "the heading's cap is {}", TITLE.cap);
        assert!((LINE.cap - 21).abs() <= 2, "the status line's cap is {}", LINE.cap);
        // "The title is about 1.9 times the status lines."
        let ratio = TITLE.px / LINE.px;
        assert!((1.7..2.1).contains(&ratio), "the two sizes are {ratio} apart");
    }

    #[test]
    fn a_capital_h_is_exactly_the_cap_height() {
        // The definition the atlas is built on, proved on the raster rather
        // than trusted: H has a flat top and a flat bottom, so the rows its
        // RASTER occupies are the cap height.
        //
        // The ink box is read at a 50 % threshold and lands within one row of
        // it, which is not slack in the placement: an outline whose top edge
        // falls part way through a pixel row rasterises that row at partial
        // coverage, so the top row of a 40 row H can be a light grey. That is
        // the antialiasing the whole face depends on and it is measured here
        // rather than thresholded away.
        for size in [&TITLE, &LINE] {
            let cap = size.cap;
            let (w, h) = (200usize, 200usize);
            let mut map = paper(w, h);
            draw_centred(&mut map, w, h, size, "H", 100, 40);
            let (_, y0, _, y1) = ink_box(&map, w, h).expect("an H sets ink");
            assert!((y0 - 40).abs() <= 1, "the cap top is at {y0} and was asked for at 40");
            assert!(
                (y1 - y0 - cap).abs() <= 1,
                "H is {} rows at {} px and the cap is {cap}",
                y1 - y0,
                size.px
            );
            // The baseline is exact, because a serif's foot is a flat edge on
            // a whole row: nothing of an H may hang below it.
            assert!(y1 <= 40 + cap, "H hangs {} rows under its baseline", y1 - 40 - cap);
        }
    }

    #[test]
    fn a_centred_line_is_centred_on_its_ink() {
        let (w, h) = (400usize, 200usize);
        let mut map = paper(w, h);
        draw_centred(&mut map, w, h, &TITLE, "Sleeping", 200, 40);
        let (x0, _, x1, _) = ink_box(&map, w, h).expect("Sleeping sets ink");
        // Within a pixel, because an odd ink width cannot straddle a column.
        assert!(((x0 + x1) / 2 - 200).abs() <= 1, "centred at {}", (x0 + x1) / 2);
    }

    #[test]
    fn an_ink_left_line_starts_exactly_where_it_was_put() {
        let (w, h) = (500usize, 200usize);
        // 75 OR 76, and the pixel of difference is stock's own: photos.md 3.3
        // measured the text left edge at x 75 for the cap S and x 76 for the C
        // and the figure 4, on the same card in the same frame. A round
        // shoulder's leftmost column is lighter than half coverage where a
        // flat stem's is not, which is exactly the pixel this reproduces.
        for word in ["Sleeping", "Powered off", "Charging: 92%", "4% read"] {
            let mut map = paper(w, h);
            draw_ink_left(&mut map, w, h, &LINE, word, 75, 120);
            let (x0, _, _, y1) = ink_box(&map, w, h).unwrap_or_else(|| panic!("{word}"));
            assert!((75..=76).contains(&x0), "{word} starts at {x0} and not at 75 or 76");
            // And it sits ON the baseline: no ink below it but a descender's.
            assert!(y1 <= 120 + 8, "{word} hangs {} rows under the baseline", y1 - 120);
        }
    }

    #[test]
    fn the_measurement_and_the_drawing_are_the_same_walk() {
        let (w, h) = (600usize, 200usize);
        for word in ["Sleeping", "Powered off", "Battery: 80%", "5% read"] {
            let ink = measure(&TITLE, word);
            let mut map = paper(w, h);
            let drawn = draw(&mut map, w, h, &TITLE, word, 100, 150);
            assert_eq!(ink, drawn, "{word} measures one width and draws another");
            let (x0, _, x1, _) = ink_box(&map, w, h).unwrap_or_else(|| panic!("{word}"));
            // The greymap's own box, against the walk's, allowing for the
            // faintest antialiased column falling under the 128 threshold.
            assert!((x0 - (100 + ink.x0)).abs() <= 1, "{word} left edge");
            assert!((x1 - (100 + ink.x1)).abs() <= 1, "{word} right edge");
        }
    }

    #[test]
    fn sleeping_measures_what_stock_measured() {
        // photos.md 3.4: `Sleeping` is 201 px wide on stock at this size, and
        // `Charging: 92%` is 193 and `4% read` is 107. Ours is a different
        // face - Noto Serif rather than Nickel's Georgia-like one - so the
        // tolerance is generous and the point is that the SIZE is right: a
        // word half again as wide would mean the em had drifted.
        let sleeping = measure(&TITLE, "Sleeping").width();
        assert!(
            (170..=240).contains(&sleeping),
            "Sleeping sets {sleeping} px wide and stock's is 201"
        );
        let charging = measure(&LINE, "Charging: 92%").width();
        assert!(
            (160..=230).contains(&charging),
            "Charging: 92% sets {charging} px wide and stock's is 193"
        );
        let read = measure(&LINE, "4% read").width();
        assert!((85..=135).contains(&read), "4% read sets {read} px wide and stock's is 107");
        // And `Powered off` is the longer of the two words the faces set, so
        // the card's fixed right rule at x 444 has to hold it: it starts at
        // x 75, so it may be 369 px wide at the very most.
        let off = measure(&TITLE, "Powered off").width();
        assert!(off < 444 - 75, "Powered off sets {off} px and the card's rule is at 444");
    }

    #[test]
    fn the_greys_are_kept() {
        // photos.md 3.1 measured stock's own `Sleeping` at 240 distinct grey
        // levels. The terminal's atlas is hard thresholded and this one must
        // not be, so the raster has to carry levels that are neither paper
        // nor ink.
        let (w, h) = (400usize, 200usize);
        let mut map = paper(w, h);
        draw_centred(&mut map, w, h, &TITLE, "Sleeping", 200, 40);
        let mut levels = std::collections::BTreeSet::new();
        for p in &map {
            levels.insert(*p);
        }
        assert!(levels.len() > 32, "the type is drawn in {} levels", levels.len());
        assert!(levels.contains(&0), "no pure ink");
        assert!(levels.contains(&255), "no paper");
    }

    #[test]
    fn a_word_the_atlas_has_no_glyph_for_is_counted_and_not_invented() {
        let ink = measure(&LINE, "a \u{5350} b");
        assert_eq!(ink.missing, 1, "the unknown character was not counted");
        // And it costs no width, rather than a substitute glyph's.
        let plain = measure(&LINE, "a  b");
        assert_eq!(ink.width(), plain.width());
    }

    #[test]
    fn a_publishers_punctuation_is_all_there() {
        // A book's title and author are set on the card of a book with no
        // cover, and publishers do not use the typewriter forms.
        for c in ['\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2013}', '\u{2014}',
                  '\u{2026}', '\u{e9}', '\u{fc}', '\u{f1}'] {
            assert_eq!(
                measure(&LINE, &c.to_string()).missing,
                0,
                "the atlas has no {c:?}, which a title can carry"
            );
        }
    }

    #[test]
    fn wrapping_breaks_on_spaces_and_keeps_every_word() {
        let title = "Inside the Imperial Presidency of Donald Trump";
        let lines = wrap(&TITLE, title, 400);
        assert!(lines.len() > 1, "a 45 character title fitted 400 px at 55 px");
        for l in &lines {
            let one_word = !l.contains(' ');
            assert!(
                one_word || measure(&TITLE, l).width() <= 400,
                "{l:?} is {} px wide",
                measure(&TITLE, l).width()
            );
        }
        assert_eq!(lines.join(" "), title, "a word was lost or moved");
        // A word too long for the box is left long rather than broken.
        let long = wrap(&TITLE, "Antidisestablishmentarianism", 100);
        assert_eq!(long, vec!["Antidisestablishmentarianism".to_string()]);
        assert!(wrap(&TITLE, "   ", 400).is_empty(), "nothing but spaces is no lines");
    }
}
