//! What a selection, a highlight and a bookmark do to the page's own pixels.
//!
//! Everything else in this reader draws chrome OVER the page: a band, a panel,
//! a sheet, all of them Slint elements above the image the engine rendered.
//! These three cannot be, and the reason is one word in the measurement: the
//! wash is BEHIND the glyphs and the selection is the glyphs REVERSED. A
//! rectangle drawn over the page in the scene would cover the words it is
//! supposed to be marking.
//!
//! So they are done here, on the 8 bit buffer `libra2-reader/src/page.rs` owns,
//! between the engine's render and the image the window takes. Every function
//! below takes that buffer and a rectangle the ENGINE gave (through
//! `cre_select`), so nothing here decides where a word is.
//!
//! # The eight levels, and why they are the arithmetic
//!
//! `docs/reader-survey/photos.md` 4.2 measured the body text as antialiased to
//! eight levels only - 0, 36, 73, 109, 146, 182, 219, 255, which is k x 255/7 -
//! and the chrome at full depth. The page this file works on is body text, so
//! its own pixels are on that ramp, and every mark below lands back on it.
//!
//! # Why this file imports nothing but the table
//!
//! `libra2-ui/src/zones.rs`'s reason: `libra2-reader/tests/reader-pure.rs` pulls it in on its
//! own, so the wash, the reverse and the fold are walked by the crate's
//! ordinary `cargo test` with no engine, no panel and no book. It takes
//! `geom::Rect` and the two wash levels from `geom.rs`, which is already in
//! that set.

use crate::geom::{self, Rect};

/// One mark to paint on the page, in the order they are painted.
///
/// An enum and not two lists, because the order matters where they overlap: a
/// reader who selects a word inside their own highlight sees the reversed
/// block and not the wash under it, which is the order stock draws in
/// (`fb-114940` is a highlight tapped and has no reversed block on it at all).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    /// A made highlight: the wash behind the words.
    Wash(Rect),
    /// A live selection: the words reversed.
    Reverse(Rect),
}

/// Paint every mark on a page, in order, and fold the corner if the page is
/// bookmarked.
pub fn paint(page: &mut [u8], w: usize, h: usize, ops: &[Op], bookmarked: bool) {
    for op in ops {
        match *op {
            Op::Wash(rect) => wash(page, w, h, rect),
            Op::Reverse(rect) => reverse(page, w, h, rect),
        }
    }
    if bookmarked {
        dog_ear(page, w, h);
    }
}

/// The eight levels the body's own antialiasing uses.
pub const LEVELS: [u8; 8] = [0, 36, 73, 109, 146, 182, 219, 255];

/// The nearest of the eight to a byte.
///
/// Ties go DOWN, to the darker level, and it is a decision rather than an
/// accident of the loop: a tie only happens at the midpoint of two levels, ink
/// is what a reader is looking at, and a page that rounds towards paper loses
/// the thinnest stems first.
pub fn nearest_level(v: u8) -> u8 {
    let mut best = LEVELS[0];
    let mut how_far = u8::MAX;
    for level in LEVELS {
        let d = level.abs_diff(v);
        if d < how_far {
            how_far = d;
            best = level;
        }
    }
    best
}

/// Which of the two wash levels covers this pixel.
///
/// **The pattern is anchored to the SCREEN and not to the rectangle**, which
/// is measured: the three washes of `fb-115458` start at three different x and
/// all three carry their light pixels in the same columns. One pixel in three
/// is the light one; the phase moves by one on every third row.
///
/// The row rule is the odd half and it is what the frames say. Rows whose y is
/// 2 mod 3 carry the light pixel where x is 2 mod 3; the other two rows of the
/// group carry it where x is 1 mod 3. A cleaner rule - a diagonal, or a 3 by 3
/// tile with one light pixel - is not what stock drew, and this file records
/// stock.
pub fn wash_level(x: usize, y: usize) -> u8 {
    let phase = if y % 3 == 2 { 2 } else { 1 };
    if x % 3 == phase {
        geom::WASH_LIGHT
    } else {
        geom::WASH_DARK
    }
}

/// Paint a made highlight's wash behind whatever is in the rectangle.
///
/// **It is a MULTIPLY and not a fill**, which is the whole of why black glyphs
/// stay black under it. Every pixel is scaled by the wash level over 255 and
/// put back on the eight level ramp: paper (255) becomes the wash's own level,
/// ink (0) stays ink, and the grey of an antialiased stem darkens by one step
/// or two. That reproduces every one of the sixteen level pairs measured
/// between `fb-114418` (the plain page) and `fb-114905` (the same page with
/// the highlight on it).
pub fn wash(page: &mut [u8], w: usize, h: usize, rect: Rect) {
    each_pixel(page, w, h, rect, |x, y, v| {
        let tone = wash_level(x, y) as u32;
        nearest_level(((v as u32 * tone + 127) / 255) as u8)
    });
}

/// Reverse a live selection: pure black behind white glyphs.
///
/// **It is exactly `255 - v`**, and that is a measurement rather than a guess:
/// 20,064 of the 20,160 pixels inside `fb-114806`'s reversed block are the
/// inverse of the same pixel in `fb-114418`, and the 96 that are not are one
/// column at the right edge where stock's own rectangle ends half a pixel
/// further on than ours can.
///
/// The eight levels are symmetrical about 127.5, so an inverted body pixel is
/// still on the ramp and nothing has to be snapped back onto it.
pub fn reverse(page: &mut [u8], w: usize, h: usize, rect: Rect) {
    each_pixel(page, w, h, rect, |_, _, v| 255 - v);
}

/// The bookmark's dog-ear, folded into the top right corner of the page.
///
/// Three pieces, all measured off `fb-121206` re-decoded at the landscape
/// stride: the fold itself, which is a black triangle from 115 px along the
/// top edge to 78 px down the right one; the crease, a two pixel line from the
/// top of the fold to its point; and the sliver of shadow under the flap.
/// What is left white between them is the back of the folded corner.
///
/// It is drawn HERE rather than in the scene for the file's own reason and one
/// more: it is on the page, so it goes away under the top bar when the bars
/// come up, exactly as the page does.
pub fn dog_ear(page: &mut [u8], w: usize, h: usize) {
    if w < geom::DOGEAR_W || h < geom::DOGEAR_TIP_Y {
        return;
    }
    let corner = w as i64 - 1;
    // The fold: (corner - 115, 0), (corner, 0), (corner, 78).
    triangle(
        page,
        w,
        h,
        (corner - geom::DOGEAR_W as i64, 0),
        (corner, 0),
        (corner, geom::DOGEAR_DROP as i64),
    );
    // The sliver: the foot of the fold, the foot of the crease, the point.
    triangle(
        page,
        w,
        h,
        (corner, geom::DOGEAR_DROP as i64),
        (corner - geom::DOGEAR_CREASE_X as i64, geom::DOGEAR_CREASE_Y as i64),
        (corner - geom::DOGEAR_TIP_X as i64, geom::DOGEAR_TIP_Y as i64),
    );
    // The crease, from the top of the fold to its foot.
    line(
        page,
        w,
        h,
        (corner - geom::DOGEAR_W as i64, 0),
        (corner - geom::DOGEAR_CREASE_X as i64, geom::DOGEAR_CREASE_Y as i64),
        geom::DOGEAR_PEN,
    );
}

/// Fill a triangle in ink, by the edge function every rasteriser uses.
fn triangle(page: &mut [u8], w: usize, h: usize, a: (i64, i64), b: (i64, i64), c: (i64, i64)) {
    let x0 = a.0.min(b.0).min(c.0).max(0) as usize;
    let x1 = (a.0.max(b.0).max(c.0) + 1).clamp(0, w as i64) as usize;
    let y0 = a.1.min(b.1).min(c.1).max(0) as usize;
    let y1 = (a.1.max(b.1).max(c.1) + 1).clamp(0, h as i64) as usize;
    let edge = |p: (i64, i64), q: (i64, i64), x: i64, y: i64| {
        (q.0 - p.0) * (y - p.1) - (q.1 - p.1) * (x - p.0)
    };
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as i64, y as i64);
            let e0 = edge(a, b, px, py);
            let e1 = edge(b, c, px, py);
            let e2 = edge(c, a, px, py);
            let inside = (e0 >= 0 && e1 >= 0 && e2 >= 0) || (e0 <= 0 && e1 <= 0 && e2 <= 0);
            if inside {
                page[y * w + x] = 0;
            }
        }
    }
}

/// A straight line in ink, `pen` pixels wide, by the same method: a line is a
/// thin quadrilateral and this walks its own box.
fn line(page: &mut [u8], w: usize, h: usize, a: (i64, i64), b: (i64, i64), pen: usize) {
    let dx = b.0 - a.0;
    let dy = b.1 - a.1;
    let steps = dx.abs().max(dy.abs()).max(1);
    for i in 0..=steps {
        let x = a.0 + dx * i / steps;
        let y = a.1 + dy * i / steps;
        for p in 0..pen as i64 {
            let px = x + p;
            if px >= 0 && (px as usize) < w && y >= 0 && (y as usize) < h {
                page[y as usize * w + px as usize] = 0;
            }
        }
    }
}

/// Every pixel of a rectangle that is actually on the page, through one
/// function of its own position and level.
///
/// The clipping is here rather than at three call sites because a rectangle
/// the engine gave can reach past the page: a line's own box can start a pixel
/// above the body and a selection at the foot of a page can end a pixel below
/// it, and neither is a fault worth refusing to draw over.
fn each_pixel<F>(page: &mut [u8], w: usize, h: usize, rect: Rect, f: F)
where
    F: Fn(usize, usize, u8) -> u8,
{
    if w == 0 || h == 0 || page.len() < w * h {
        return;
    }
    let x0 = rect.x.min(w);
    let x1 = rect.right().min(w);
    let y0 = rect.y.min(h);
    let y1 = rect.bottom().min(h);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = y * w + x;
            page[i] = f(x, y, page[i]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paper(w: usize, h: usize) -> Vec<u8> {
        vec![255u8; w * h]
    }

    #[test]
    fn the_wash_is_one_light_pixel_in_three_and_it_is_anchored_to_the_screen() {
        // The three rectangles `fb-115458` measures, at their own x, and the
        // claim the frame makes about them: the light pixels of all three land
        // in the same columns, because the pattern belongs to the screen.
        let (w, h) = (1264, 1680);
        let mut page = paper(w, h);
        for rect in [
            Rect { x: 619, y: 812, w: 550, h: 96 },
            Rect { x: 96, y: 952, w: 1073, h: 96 },
            Rect { x: 96, y: 1092, w: 694, h: 96 },
        ] {
            wash(&mut page, w, h, rect);
        }
        // Row 812 is 2 mod 3, so its light pixels are at x 2 mod 3.
        assert_eq!(page[812 * w + 620], geom::WASH_LIGHT, "620 is 2 mod 3");
        assert_eq!(page[812 * w + 621], geom::WASH_DARK);
        assert_eq!(page[812 * w + 622], geom::WASH_DARK);
        assert_eq!(page[812 * w + 623], geom::WASH_LIGHT);
        // Row 813 is 0 mod 3, so they move to x 1 mod 3.
        assert_eq!(page[813 * w + 622], geom::WASH_LIGHT, "622 is 1 mod 3");
        assert_eq!(page[813 * w + 620], geom::WASH_DARK);
        // And the second rectangle, 140 rows down and 523 px to the left,
        // carries the pattern the SCREEN has in those columns rather than one
        // of its own: two rows of three light at 97 and the third at 98,
        // which is the tile fb-115458 draws over the whole of it.
        assert_eq!(page[952 * w + 97], geom::WASH_LIGHT, "952 is 1 mod 3");
        assert_eq!(page[953 * w + 98], geom::WASH_LIGHT, "953 is 2 mod 3");
        assert_eq!(page[953 * w + 97], geom::WASH_DARK);
        assert_eq!(page[954 * w + 97], geom::WASH_LIGHT, "954 is 0 mod 3");
        // Exactly a third of a row of a wash is the light level.
        let light = (96..1169).filter(|x| page[952 * w + x] == geom::WASH_LIGHT).count();
        assert_eq!(light, 358, "one in three of the 1073 pixels stock lit");
    }

    #[test]
    fn the_wash_darkens_a_grey_by_a_step_and_leaves_ink_alone() {
        // The sixteen pairs measured between fb-114418 and fb-114905, as the
        // majority level of each. This is the table the multiply has to
        // reproduce and the reason it is a multiply.
        let want: [(u8, u8, u8); 16] = [
            (geom::WASH_LIGHT, 255, 219),
            (geom::WASH_LIGHT, 219, 182),
            (geom::WASH_LIGHT, 182, 146),
            (geom::WASH_LIGHT, 146, 109),
            (geom::WASH_LIGHT, 109, 109),
            (geom::WASH_LIGHT, 73, 73),
            (geom::WASH_LIGHT, 36, 36),
            (geom::WASH_LIGHT, 0, 0),
            (geom::WASH_DARK, 255, 182),
            (geom::WASH_DARK, 219, 146),
            (geom::WASH_DARK, 182, 146),
            (geom::WASH_DARK, 146, 109),
            (geom::WASH_DARK, 109, 73),
            (geom::WASH_DARK, 73, 36),
            (geom::WASH_DARK, 36, 36),
            (geom::WASH_DARK, 0, 0),
        ];
        for (tone, from, to) in want {
            // One pixel wide page, so the column can be chosen to give the
            // phase the pair is about.
            let (w, h) = (9usize, 1usize);
            let mut page = vec![from; w * h];
            wash(&mut page, w, h, Rect { x: 0, y: 0, w, h });
            let x = (0..w).find(|x| wash_level(*x, 0) == tone).expect("both tones in nine columns");
            assert_eq!(
                page[x], to,
                "a {from} under the {tone} half of the wash should come out {to}"
            );
        }
    }

    #[test]
    fn a_selection_is_the_page_inverted_and_inverting_it_twice_is_the_page() {
        let (w, h) = (64, 32);
        let mut page: Vec<u8> = (0..w * h).map(|i| LEVELS[i % 8]).collect();
        let was = page.clone();
        let rect = Rect { x: 8, y: 4, w: 20, h: 10 };
        reverse(&mut page, w, h, rect);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if rect.contains(x, y) {
                    assert_eq!(page[i], 255 - was[i], "{x},{y} should be reversed");
                    assert!(LEVELS.contains(&page[i]), "and still on the ramp");
                } else {
                    assert_eq!(page[i], was[i], "{x},{y} is outside the selection");
                }
            }
        }
        reverse(&mut page, w, h, rect);
        assert_eq!(page, was, "twice is the page it started as");
    }

    #[test]
    fn a_rectangle_reaching_past_the_page_is_clipped_rather_than_refused() {
        let (w, h) = (32, 16);
        let mut page = paper(w, h);
        wash(&mut page, w, h, Rect { x: 24, y: 12, w: 100, h: 100 });
        assert_ne!(page[12 * w + 31], 255, "the corner inside the page is washed");
        assert_eq!(page[11 * w + 31], 255, "and the row above it is not");
        // A rectangle wholly off the page changes nothing and does not panic.
        let clean = paper(w, h);
        let mut page = paper(w, h);
        wash(&mut page, w, h, Rect { x: 90, y: 90, w: 4, h: 4 });
        assert_eq!(page, clean);
    }

    #[test]
    fn the_dog_ear_is_folded_into_the_corner_and_nowhere_else() {
        let (w, h) = (1264, 1680);
        let mut page = paper(w, h);
        dog_ear(&mut page, w, h);
        let corner = w - 1;
        // The fold itself: ink along the top edge from 115 px in, and down the
        // right edge to row 78.
        assert_eq!(page[corner - geom::DOGEAR_W + 1], 0, "the top edge of the fold");
        assert_eq!(page[corner - geom::DOGEAR_W - 4], 255, "and paper before it");
        assert_eq!(page[70 * w + corner], 0, "the right edge, above the fold's foot");
        assert_eq!(page[120 * w + corner], 255, "and paper below it");
        // The flap's own back is white, between the crease and the fold.
        assert_eq!(page[60 * w + (corner - 60)], 255, "the back of the folded corner");
        // Nothing below the point, and nothing left of the crease.
        for y in geom::DOGEAR_TIP_Y + 2..200 {
            for x in corner - 200..=corner {
                assert_eq!(page[y * w + x], 255, "ink at {x},{y}, under the fold");
            }
        }
        // And the whole of the rest of the page is untouched.
        let mut ink = 0usize;
        for y in 0..h {
            for x in 0..w {
                if page[y * w + x] != 255 {
                    ink += 1;
                    assert!(y < geom::DOGEAR_TIP_Y + 1, "ink at {x},{y}");
                    assert!(x >= w - geom::DOGEAR_W - 1, "ink at {x},{y}");
                }
            }
        }
        assert!(ink > 3000, "the fold is a filled triangle, not an outline: {ink} px");
    }

    #[test]
    fn a_page_too_small_to_carry_a_fold_is_left_alone() {
        let (w, h) = (40, 40);
        let mut page = paper(w, h);
        dog_ear(&mut page, w, h);
        assert!(page.iter().all(|v| *v == 255));
    }
}
