//! Dark Mode: the page and the chrome inverted, in one pass over the frame.
//!
//! Reader round 8, `fb-120625`'s `Dark Mode:` row.
//!
//! # Why the inversion happens to the FRAME and not to the page
//!
//! Round 7 put the wash and the reversed block into the 8 bit page buffer
//! (`libra2-reader/src/marks.rs`) because they are pixels OF the page: a rectangle
//! drawn over the page in the scene would cover the words it is marking. Dark
//! Mode is the opposite case. It is not about the page at all: the bars, the
//! bands, the slider, every sheet and every panel go dark with it, and the
//! only surface that carries all of them is the frame the software renderer
//! has just drawn.
//!
//! Image regions are counter-inverted before composition, so photographs keep
//! their normal tones while overlays and text follow the dark palette.
//! The inversion is one pass over the composited RGB565 frame, between the
//! render and the blit: `ui/reader.slint`
//! is untouched, `libra2-reader/src/marks.rs` is untouched, and the page that reaches
//! `page_on_glass` in `libra2-preview/src/main.rs` is still byte for byte what round 4
//! measured. A scene that had to carry a second palette would have been a
//! second colour at every one of several hundred call sites and a second thing
//! to keep right.
//!
//! # The arithmetic, and why it is exactly a complement
//!
//! The frame is `Rgb565Pixel`, and `libra2-ui/src/grey.rs`'s table puts a grey
//! level `g` in it as `((g >> 3) << 11) | ((g >> 2) << 5) | (g >> 3)`: the top
//! five bits of `g` in red and blue and the top six in green. Complementing
//! the whole 16 bit word complements each field in place - `31 - r`, `63 - g`,
//! `31 - b` - which is the RGB565 of `255 - level` for every one of the 256
//! levels, because `31 - (g >> 3)` is `(255 - g) >> 3` and `63 - (g >> 2)` is
//! `(255 - g) >> 2`. So `!word` is exact rather than approximate, and
//! [`inverts_every_grey_level_exactly`] walks all 256 to say so.
//!
//! Round 7 measured the same complement on the page's own bytes: 20,064 of the
//! 20,160 pixels inside `fb-114806`'s reversed block are `255 - v` of the same
//! pixel in `fb-114418`. A selection inside a dark page therefore comes out as
//! the ordinary page again, which is what it should be: a reversed block is
//! reversed against whatever it is on.
//!
//! # It is put back
//!
//! `MinimalSoftwareWindow` is created with `RepaintBufferType::ReusedBuffer`,
//! so the renderer is entitled to assume the buffer still holds the frame it
//! last drew and to repaint only the damage. An inverted buffer left behind
//! would make the next partial frame the inverse of itself in every rectangle
//! that did not change. So the reader inverts the union of the damage, blits,
//! and inverts the same rectangle back: two passes over what changed and never
//! over what did not.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason: `libra2-reader/tests/reader-pure.rs` pulls it in on its
//! own, so the complement and the union below are walked by the crate's
//! ordinary `cargo test` with no panel and no renderer.

/// Counter-invert the union of image rectangles before scene composition.
/// The final frame inversion then restores photographs while UI overlays still
/// use the dark palette. Clipping and union membership avoid double inversion
/// for overlapping images without allocating a page-sized mask.
pub fn preserve_pictures(px: &mut [u8], stride: usize, rects: &[(usize, usize, usize, usize)]) {
    if stride == 0 { return; }
    for row in 0..px.len() / stride {
        let mut cursor = 0;
        while cursor < stride {
            let next = rects.iter().filter(|&&(x, y, w, h)|
                row >= y && row < y.saturating_add(h) && w > 0 &&
                x < stride && x.saturating_add(w) > cursor)
                .map(|&(x, _, w, _)| (x.max(cursor), x.saturating_add(w).min(stride)))
                .min_by_key(|&(x, _)| x);
            let Some((start, end)) = next else { break };
            for level in &mut px[row * stride + start..row * stride + end] { *level = !*level; }
            cursor = end;
        }
    }
}

/// One RGB565 word, inverted.
///
/// The whole of Dark Mode's arithmetic. See the head of this file for why a
/// bare complement is exact on this format.
pub fn invert_word(w: u16) -> u16 {
    !w
}

/// One rectangle of a frame, inverted in place.
///
/// `stride` is the frame's own row length in pixels. A rectangle that runs off
/// the frame is clipped rather than refused: the damage region comes from the
/// renderer and this is the last place before the panel.
pub fn invert_rect(px: &mut [u16], stride: usize, x: usize, y: usize, w: usize, h: usize) {
    if stride == 0 {
        return;
    }
    let rows = px.len() / stride;
    let x1 = (x + w).min(stride);
    let y1 = (y + h).min(rows);
    for row in y..y1 {
        let base = row * stride;
        for i in base + x..base + x1 {
            px[i] = invert_word(px[i]);
        }
    }
}

/// The bounding box of a set of damage rectangles, or `None` for none at all.
///
/// The UNION and not each rectangle in turn, because two rectangles the
/// renderer hands back may overlap and a pixel inverted twice is a pixel that
/// was not inverted. One box, inverted once, blitted, and inverted back.
pub fn union(rects: &[(usize, usize, usize, usize)]) -> Option<(usize, usize, usize, usize)> {
    let mut out: Option<(usize, usize, usize, usize)> = None;
    for &(x, y, w, h) in rects {
        if w == 0 || h == 0 {
            continue;
        }
        out = Some(match out {
            None => (x, y, w, h),
            Some((ox, oy, ow, oh)) => {
                let x0 = ox.min(x);
                let y0 = oy.min(y);
                let x1 = (ox + ow).max(x + w);
                let y1 = (oy + oh).max(y + h);
                (x0, y0, x1 - x0, y1 - y0)
            }
        });
    }
    out
}

/// How many turns Dark Mode allows between two flashes, whatever the Refresh
/// row says.
///
/// **Two, and it is Plato's own number for the same case.** A dark page is
/// mostly ink, and a partial update over mostly ink is where this panel's
/// ghosting is worst: what is left behind is white text on a black field,
/// which is the one combination the eye reads as a smear rather than as a
/// faint edge. Plato lowers its refresh rate in inverted mode for exactly this
/// reason (`docs/reader-survey/public-sources.md`), and this reader does the
/// same by taking the smaller of the reader's own setting and this number.
///
/// It is a decision and not a measurement: nobody has photographed a dark page
/// on this glass, and `docs/reader-survey/photos.md` 3.7 lists Dark Mode among
/// the things the survey does not show at all.
pub const DARK_FLASH_EVERY: u32 = 2;

#[cfg(test)]
mod tests {
    use super::*;

    /// `libra2-ui/src/grey.rs`'s own arithmetic, restated here so this file can
    /// be walked without importing it: the pure set's rule is that a module
    /// imports nothing, and one line of arithmetic is cheaper than an import.
    fn rgb565(g: u8) -> u16 {
        (((g >> 3) as u16) << 11) | (((g >> 2) as u16) << 5) | ((g >> 3) as u16)
    }

    #[test]
    fn photographs_keep_their_tones_but_surrounding_type_inverts() {
        let original: Vec<u8> = (0..24).map(|i| i * 10).collect();
        let mut px = original.clone();
        let rects = [(1, 1, 3, 2), (2, 1, 4, 1), (5, 2, usize::MAX, usize::MAX)];
        preserve_pictures(&mut px, 6, &rects);
        for (i, level) in px.iter().enumerate() {
            let (x, y) = (i % 6, i / 6);
            let picture = (y == 1 && x >= 1) || (y == 2 && (x >= 1 && x < 4 || x == 5)) || (y == 3 && x == 5);
            let final_word = invert_word(rgb565(*level));
            assert_eq!(final_word, rgb565(if picture { original[i] } else { !original[i] }));
        }
        preserve_pictures(&mut px, 6, &rects);
        assert_eq!(px, original);
        preserve_pictures(&mut px, 0, &rects);
        assert_eq!(px, original);
    }

    #[test]
    fn inverts_every_grey_level_exactly() {
        // The claim the whole of Dark Mode rests on: complementing the word is
        // the RGB565 of the complemented level, for all 256 of them.
        for g in 0..=255u8 {
            assert_eq!(
                invert_word(rgb565(g)),
                rgb565(255 - g),
                "level {g} does not invert to {}",
                255 - g
            );
        }
        // Ink and paper swap, which is the sentence a reader would use.
        assert_eq!(invert_word(rgb565(0)), rgb565(255));
        assert_eq!(invert_word(rgb565(255)), rgb565(0));
        // And it is its own inverse, which is what lets the reader put the
        // buffer back for the renderer.
        for g in 0..=255u8 {
            assert_eq!(invert_word(invert_word(rgb565(g))), rgb565(g));
        }
    }

    #[test]
    fn the_eight_levels_the_body_is_drawn_in_stay_on_their_own_ramp() {
        // The book text is antialiased to eight levels only (photos.md 4.2),
        // and they are symmetrical about 127.5, so an inverted page is still a
        // page of those eight and not of eight new ones.
        let ramp: [u8; 8] = [0, 36, 73, 109, 146, 182, 219, 255];
        for g in ramp {
            let back = 255 - g;
            assert!(
                ramp.iter().any(|r| r.abs_diff(back) <= 1),
                "{g} inverts to {back}, which is off the ramp"
            );
            assert_eq!(invert_word(rgb565(g)), rgb565(back));
        }
    }

    #[test]
    fn a_rectangle_is_inverted_and_nothing_round_it_is() {
        let (stride, rows) = (10usize, 6usize);
        let mut px = vec![rgb565(255); stride * rows];
        invert_rect(&mut px, stride, 2, 1, 3, 2);
        for y in 0..rows {
            for x in 0..stride {
                let inside = (2..5).contains(&x) && (1..3).contains(&y);
                let want = if inside { rgb565(0) } else { rgb565(255) };
                assert_eq!(px[y * stride + x], want, "at {x},{y}");
            }
        }
        // Twice is not at all, which is why the union exists.
        invert_rect(&mut px, stride, 2, 1, 3, 2);
        assert!(px.iter().all(|w| *w == rgb565(255)));
        // A rectangle that runs off the frame is clipped rather than panicking
        // or wrapping onto the next row.
        invert_rect(&mut px, stride, 8, 5, 100, 100);
        assert_eq!(px[5 * stride + 9], rgb565(0));
        assert_eq!(px[5 * stride + 7], rgb565(255));
        // And a zero stride divides by nothing.
        invert_rect(&mut px, 0, 0, 0, 4, 4);
    }

    #[test]
    fn the_union_is_one_box_over_every_damage_rectangle() {
        assert_eq!(union(&[]), None);
        assert_eq!(union(&[(0, 0, 0, 0)]), None, "an empty rectangle is not damage");
        assert_eq!(union(&[(4, 5, 2, 3)]), Some((4, 5, 2, 3)));
        // Two apart.
        assert_eq!(union(&[(0, 0, 10, 10), (100, 200, 5, 5)]), Some((0, 0, 105, 205)));
        // Two that overlap, which is the case the union exists for: inverting
        // both in turn would leave the intersection the right way up.
        assert_eq!(union(&[(0, 0, 10, 10), (5, 5, 10, 10)]), Some((0, 0, 15, 15)));
        // One inside another.
        assert_eq!(union(&[(0, 0, 100, 100), (10, 10, 5, 5)]), Some((0, 0, 100, 100)));
    }

    #[test]
    fn dark_mode_flashes_at_least_every_second_turn() {
        assert_eq!(DARK_FLASH_EVERY, 2);
    }
}
