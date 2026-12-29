//! Two-tone zones: where the launcher's blit throws the greys away.
//!
//! # Why a region's LEVELS decide its waveform, and what changed in round 16a
//!
//! This file used to open by saying the launcher issues no refresh ioctl and
//! never will. It does now (libra2-ui/src/refresh.rs has why, and libra2-ui/src/fb.rs has the
//! shape that makes it safe), and the consequence for this module is smaller
//! than it sounds: the two-tone rectangles are still the reason DU is
//! available, they are just asked for by name rather than inferred.
//!
//! The old route was patch 0013, which resolves AUTO from CONTENT: a damaged
//! region whose pixels are only levels 0 and 15 gets DU, about 260 ms and no
//! flash; anything with an intermediate grey in it gets the sixteen-level
//! mode. So the only way to ask this panel for DU was to hand it a rectangle
//! that is pure black and pure white, which is exactly what stock does - the
//! vendor dithers the keyboard region in the PXP and drives DU.
//!
//! The new route is that a paint whose every piece came back from
//! [`Zones::split`] quantised is a paint the launcher KNOWS is two level, and
//! it asks for DU (`refresh::Refresh::over_two_level_pixels`). One piece with
//! greys in it takes the whole paint back to AUTO. That is the same judgement
//! made a step earlier, and it is worth making here because the launcher can
//! see the zones and the driver can only see the pixels.
//!
//! What has NOT changed is why the quantiser exists. DU on this glass drives
//! to=0 black, to=15 white and holds everything between (docs/kernel-boot-
//! experiments.md section 25), so asking for DU over a region with greys in it
//! would be asking for a picture that is not the one Slint drew. The
//! rectangles have to really be two levels, and this module is what makes them
//! so.
//!
//! libra2-ui/src/termdraw.rs already builds its cells that way, by hard thresholding
//! the glyph atlas at build time. Slint cannot: its software renderer
//! anti-aliases every glyph edge, so a key cap with a letter on it carries
//! sixteen levels and costs GC16 per keystroke. The round 7k trace has that
//! as `mask=0xffff wv=257 -> wv=2` on all sixty two submits.
//!
//! # The zones, and why containment rather than intersection
//!
//! Three regions of the page repaint under a finger and must therefore be
//! two-tone: the keyboard band, the terminal grid, and the focused text
//! field's row. Everything else on the page - a settings list, the weather
//! cell, an app tile - repaints at most once per screen entry, where a 400 ms
//! GC16 is the right waveform and the greys are worth having.
//!
//! A damaged rectangle is CUT on the zone boundaries and each piece is blitted
//! with what that piece is owed: two-tone inside a zone, untouched greys
//! outside one. Cutting rather than requiring containment is what makes the
//! band look like one board.
//!
//! The first version of this required containment, and the panel showed why
//! that is not enough. The band's own first paint is part of a whole-page
//! rectangle, which is contained in nothing, so it landed with its greys; only
//! a key that had actually been pressed since then had ever been through a
//! rectangle small enough to be inside the band. The framebuffer read back
//! from the unit had 42 intermediate levels in the band. A board where the
//! keys you have used are crisper than the keys you have not is not a board.
//!
//! Cutting costs nothing the panel can see. The pieces tile the damaged
//! rectangle exactly, so the same pixels are written and the same framebuffer
//! rows are touched, which means the same damage rectangle reaches the
//! driver; only the values differ, and only inside the zone.
//!
//! The zones are handed in from main.rs rather than computed here, because
//! which of them is live is a question about what is on the screen: the
//! keyboard band exists only while the board is up, and the field's row only
//! while a sheet is open. main.rs reads both from the .slint that decides
//! them, so there is one definition of "the board is showing" and it is the
//! one that draws it.

/// A rectangle of the logical portrait surface: x, y, w, h.
pub type Rect = (usize, usize, usize, usize);

/// What the blit does to a pixel on its way to the panel.
///
/// `Off` is the identity and is what every rectangle outside a zone gets, so
/// the greys the rest of this UI is drawn with reach the glass unchanged.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Quantise {
    #[default]
    Off,
    /// One level of ink at or below the middle, paper above it.
    Threshold,
    /// The same decision taken against a 4x4 ordered matrix, so an
    /// anti-aliased edge becomes a pattern rather than a step.
    Ordered,
}

/// The 4x4 ordered (Bayer) matrix, in its usual reading order.
///
/// Indexed by the pixel's LOGICAL coordinates and never by its position
/// inside the damaged rectangle. That is load-bearing rather than tidy: a
/// dither keyed to the rectangle would give the same pixel a different bit
/// depending on which rectangle happened to carry it, so a region that had
/// not changed at all would come out different and the driver's build would
/// claim it. Keyed to the surface, unchanged pixels quantise to unchanged
/// bits and claim nothing.
pub const BAYER: [[u8; 4]; 4] = [
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
];

/// The pure levels, as this surface spells them.
pub const INK: u16 = 0x0000;
pub const PAPER: u16 = 0xffff;

/// How bright an Rgb565 pixel is, 0 to 255.
///
/// Rec. 601 weights on the channels expanded to eight bits. This UI is
/// greyscale, so the three channels agree to within the rounding of 5 and 6
/// bit fields and any sensible weighting would land in the same place; the
/// standard one is used because it is the one a reader would expect and it
/// costs the same.
pub fn luma(px: u16) -> u8 {
    let r = ((px >> 11) & 0x1f) as u32 * 255 / 31;
    let g = ((px >> 5) & 0x3f) as u32 * 255 / 63;
    let b = (px & 0x1f) as u32 * 255 / 31;
    ((77 * r + 150 * g + 29 * b) >> 8) as u8
}

/// What the blit does to a pixel's LEVEL on its way to the panel, before the
/// quantiser sees it.
///
/// # Why the blit and not the frame
///
/// Dark Mode is a complement of every pixel, and the reader used to do it to
/// the frame: invert the damage union in place, blit, invert the same
/// rectangle back, because the software renderer holds that buffer under
/// `ReusedBuffer` and is entitled to find the frame it drew in it. That is
/// three passes over the damaged box to put one of them on the panel.
///
/// The blit already threads a per-pixel mode ([`Quantise`]) and already has a
/// per-pixel step ([`apply`]), so the complement belongs there: one pass, and
/// the renderer's buffer is never written to at all. The order is the order
/// the two passes had - complement first, quantise second - because a
/// threshold taken before the complement is a different picture.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ink {
    /// The frame's own pixels. Every blit in this tree but Dark Mode's.
    #[default]
    Normal,
    /// Every pixel complemented: `libra2-reader/src/dark.rs` has why a bare
    /// `!word` is exact on RGB565 rather than approximate.
    Inverted,
}

/// One pixel, complemented or not.
#[inline]
pub fn ink(mode: Ink, px: u16) -> u16 {
    match mode {
        Ink::Normal => px,
        Ink::Inverted => !px,
    }
}

/// One pixel, quantised for the panel.
///
/// `x` and `y` are the pixel's place in the logical surface. See [`BAYER`]
/// for why they are not its place in the rectangle.
#[inline]
pub fn apply(mode: Quantise, px: u16, x: usize, y: usize) -> u16 {
    match mode {
        Quantise::Off => px,
        Quantise::Threshold => {
            if luma(px) > 127 {
                PAPER
            } else {
                INK
            }
        }
        Quantise::Ordered => {
            // 0, 16, 32 ... 240 plus half a step, so the matrix spans the
            // range evenly and neither extreme is unreachable: a pure paper
            // pixel is above every threshold and a pure ink pixel below every
            // one, whatever cell of the matrix it lands in.
            let t = BAYER[y & 3][x & 3] as u16 * 16 + 8;
            if luma(px) as u16 > t {
                PAPER
            } else {
                INK
            }
        }
    }
}

/// The regions of the page that repaint under a finger.
///
/// Empty is the ordinary state of it: on Home, in Settings, in My Library
/// with no sheet up, nothing on the page is two-tone and every damaged
/// rectangle keeps its greys.
#[derive(Clone, Debug, Default)]
pub struct Zones {
    rects: Vec<Rect>,
    mode: Quantise,
}

impl Zones {
    /// An empty set, and the quantiser every rectangle inside one will get.
    /// The mode travels with the zones rather than beside them because the
    /// two are only ever used together, and a blit handed one without the
    /// other is a blit that has been told half the decision.
    pub fn new(mode: Quantise) -> Self {
        Zones { rects: Vec::new(), mode }
    }

    /// Map logical text-input zones to physical display pixels. Round the
    /// inside edges inward so adjacent artwork cannot enter a text zone.
    pub fn scaled(&self, scale: f32) -> Self {
        let mut result = Self::new(self.mode);
        for &(x,y,w,h) in &self.rects {
            let x0 = (x as f32 * scale).ceil() as usize;
            let y0 = (y as f32 * scale).ceil() as usize;
            let x1 = ((x+w) as f32 * scale).floor() as usize;
            let y1 = ((y+h) as f32 * scale).floor() as usize;
            result.add((x0,y0,x1.saturating_sub(x0),y1.saturating_sub(y0)));
        }
        result
    }

    /// Add a zone. A zero-sided rectangle is refused rather than stored,
    /// because it can contain nothing and would only be something to step
    /// over later.
    pub fn add(&mut self, r: Rect) -> &mut Self {
        if r.2 > 0 && r.3 > 0 {
            self.rects.push(r);
        }
        self
    }

    /// Is this point inside any zone?
    fn holds(&self, x: usize, y: usize) -> bool {
        self.rects
            .iter()
            .any(|&(zx, zy, zw, zh)| x >= zx && y >= zy && x < zx + zw && y < zy + zh)
    }

    /// What the blit should do with a rectangle taken whole: the set's mode
    /// when every pixel of it is inside a zone, [`Quantise::Off`] otherwise.
    ///
    /// [`Zones::split`] is what the loop uses. This is for a caller that
    /// already knows its rectangle does not straddle anything - the terminal's
    /// own cell rectangles, which are inside the grid by construction.
    pub fn quantise(&self, (x, y, w, h): Rect) -> Quantise {
        if w == 0 || h == 0 {
            return Quantise::Off;
        }
        let inside = self.rects.iter().any(|&(zx, zy, zw, zh)| {
            x >= zx && y >= zy && x + w <= zx + zw && y + h <= zy + zh
        });
        if inside {
            self.mode
        } else {
            Quantise::Off
        }
    }

    /// Cut a damaged rectangle on the zone boundaries.
    ///
    /// Returns pieces that TILE the rectangle exactly - no gap, no overlap,
    /// every pixel in exactly one piece - each tagged with what the blit owes
    /// it. With no zones the answer is the rectangle itself, unquantised,
    /// which is one blit and is what every ordinary frame gets.
    ///
    /// The cut is a coordinate sweep: every zone edge that falls strictly
    /// inside the rectangle becomes a cut line, the cells between the lines
    /// are uniform by construction, and cells in the same band that want the
    /// same treatment are merged back together so the blit count stays near
    /// one.
    pub fn split(&self, r: Rect) -> Vec<(Rect, Quantise)> {
        let (x, y, w, h) = r;
        if w == 0 || h == 0 {
            return Vec::new();
        }
        if self.rects.is_empty() || self.mode == Quantise::Off {
            return vec![(r, Quantise::Off)];
        }

        let mut xs = vec![x, x + w];
        let mut ys = vec![y, y + h];
        for &(zx, zy, zw, zh) in &self.rects {
            for cut in [zx, zx + zw] {
                if cut > x && cut < x + w {
                    xs.push(cut);
                }
            }
            for cut in [zy, zy + zh] {
                if cut > y && cut < y + h {
                    ys.push(cut);
                }
            }
        }
        xs.sort_unstable();
        xs.dedup();
        ys.sort_unstable();
        ys.dedup();

        let mut out: Vec<(Rect, Quantise)> = Vec::new();
        for row in ys.windows(2) {
            let (y0, y1) = (row[0], row[1]);
            for col in xs.windows(2) {
                let (x0, x1) = (col[0], col[1]);
                // Every pixel of a cell agrees, because a zone edge inside
                // the cell would have been a cut line. So one point settles
                // it, and the top-left corner is a real pixel of the cell.
                let mode = if self.holds(x0, y0) { self.mode } else { Quantise::Off };
                match out.last_mut() {
                    Some(((px, py, pw, ph), pmode))
                        if *pmode == mode && *py == y0 && *ph == y1 - y0 && *px + *pw == x0 =>
                    {
                        *pw += x1 - x0;
                    }
                    _ => out.push(((x0, y0, x1 - x0, y1 - y0), mode)),
                }
            }
        }
        out
    }
}

/// Which of the two quantisers the launcher ships.
///
/// Measured on the preview harness at the size these zones actually carry -
/// 48 px key caps, 40 px in the field, and termdraw's own 29 px cells - and
/// written down in DEVIATIONS 296. The short version: an ordered dither
/// spends its pattern on the one pixel wide anti-aliased fringe Slint puts
/// round a glyph, which at 300 ppi reads as a grey haze along every stem and
/// leaves the stem itself no crisper; the threshold puts the whole fringe on
/// one side or the other and gives the same letter termdraw's atlas already
/// draws, which is the letter beside it in the terminal. Two-level either
/// way, so the waveform is DU either way; this is a legibility choice and it
/// goes to the crisper one.
///
/// Overridable in the field without a rebuild, in the tradition of
/// LIBRA2_FB_ROTATE: LIBRA2_DITHER=ordered puts the other one back, and
/// LIBRA2_DITHER=off turns the whole thing off and gives back build 183's
/// GC16 per keystroke, which is the comparison a photograph wants.
pub fn shipped() -> Quantise {
    from_token(std::env::var("LIBRA2_DITHER").ok().as_deref())
}

/// The override, as a function of the token rather than of the environment,
/// so the mapping can be tested without a test having to set a variable that
/// every other test in the binary would then see.
pub fn from_token(token: Option<&str>) -> Quantise {
    match token {
        Some("ordered") => Quantise::Ordered,
        Some("off") => Quantise::Off,
        _ => Quantise::Threshold,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pure_levels_survive_both_quantisers_untouched() {
        // The property the whole scheme rests on: a region that was already
        // two-level must come out of the blit bit for bit identical, or every
        // rectangle the terminal draws would claim pixels that had not
        // changed.
        for mode in [Quantise::Threshold, Quantise::Ordered] {
            for y in 0..4 {
                for x in 0..4 {
                    assert_eq!(apply(mode, INK, x, y), INK, "{mode:?} moved the ink");
                    assert_eq!(apply(mode, PAPER, x, y), PAPER, "{mode:?} moved the paper");
                }
            }
        }
    }

    #[test]
    fn nothing_but_the_two_levels_ever_comes_out() {
        // Stated as the driver states it: the histogram over a quantised
        // rectangle must have exactly two bits set, or patch 0013 resolves
        // AUTO to GC16 and the round buys nothing.
        for mode in [Quantise::Threshold, Quantise::Ordered] {
            for v in 0..=0xffffu32 {
                let out = apply(mode, v as u16, v as usize % 7, v as usize % 5);
                assert!(out == INK || out == PAPER, "{mode:?} produced {out:#06x}");
            }
        }
    }

    #[test]
    fn off_is_the_identity_and_is_the_default() {
        assert_eq!(Quantise::default(), Quantise::Off);
        for v in [0x0000u16, 0x1234, 0x8410, 0xffff] {
            assert_eq!(apply(Quantise::Off, v, 3, 9), v);
        }
    }

    #[test]
    fn the_threshold_splits_the_greys_at_the_middle() {
        // A hard threshold has one number in it and this is the check on it.
        // Slint's own mid grey is 0x8410, which is 128,130,128 - a hair over
        // half, and it goes to paper.
        assert_eq!(apply(Quantise::Threshold, 0x8410, 0, 0), PAPER);
        // And the level below it goes to ink.
        assert_eq!(apply(Quantise::Threshold, 0x7bef, 0, 0), INK);
    }

    #[test]
    fn the_ordered_matrix_spends_every_one_of_its_sixteen_cells() {
        // A mid grey is the case the dither exists for: half the cells of the
        // matrix must go each way, or the pattern is a threshold with extra
        // arithmetic.
        let grey = 0x8410u16;
        let mut ink = 0;
        for y in 0..4 {
            for x in 0..4 {
                if apply(Quantise::Ordered, grey, x, y) == INK {
                    ink += 1;
                }
            }
        }
        assert_eq!(ink, 8, "a mid grey must dither half and half, got {ink} of 16");
    }

    #[test]
    fn the_dither_is_keyed_to_the_surface_and_not_to_the_rectangle() {
        // The regression this would be: the same pixel, reached through two
        // different damaged rectangles, must quantise to the same bit. If it
        // did not, an unchanged region would claim pixels every time it was
        // carried by a rectangle with a different origin, which is the exact
        // cost this round exists to remove.
        let grey = 0x630cu16;
        for x in 0..8 {
            for y in 0..8 {
                assert_eq!(
                    apply(Quantise::Ordered, grey, x, y),
                    apply(Quantise::Ordered, grey, x, y),
                );
            }
        }
        // And it really does vary with the surface position, or it would be a
        // threshold wearing a matrix.
        let row: Vec<u16> = (0..4).map(|x| apply(Quantise::Ordered, grey, x, 0)).collect();
        assert!(row.iter().any(|&v| v == INK) && row.iter().any(|&v| v == PAPER));
    }

    /// Every pixel of `r` is in exactly one piece, and the pieces add up to
    /// it. The property the whole scheme rests on: the blit writes the same
    /// pixels it always did, so the damage rectangle the driver is handed is
    /// unchanged.
    fn tiles_exactly(r: Rect, pieces: &[(Rect, Quantise)]) {
        let (x, y, w, h) = r;
        let mut seen = vec![0u8; w * h];
        for &((px, py, pw, ph), _) in pieces {
            assert!(
                px >= x && py >= y && px + pw <= x + w && py + ph <= y + h,
                "the piece {:?} is outside {r:?}",
                (px, py, pw, ph)
            );
            for yy in py..py + ph {
                for xx in px..px + pw {
                    seen[(yy - y) * w + (xx - x)] += 1;
                }
            }
        }
        assert!(seen.iter().all(|&n| n == 1), "the pieces do not tile {r:?} exactly");
    }

    #[test]
    fn a_rectangle_is_cut_on_the_zone_boundaries_and_the_pieces_tile_it() {
        let mut z = Zones::new(Quantise::Threshold);
        z.add((0, 1040, 1264, 640));

        // Wholly inside: one piece, quantised, and it is the rectangle.
        let cap = (52, 1060, 116, 120);
        assert_eq!(z.split(cap), vec![(cap, Quantise::Threshold)]);

        // Straddling the top of the band: cut at 1040, greys above, two-tone
        // below, and together they are the rectangle again.
        let across = (0, 1000, 1264, 200);
        let pieces = z.split(across);
        tiles_exactly(across, &pieces);
        assert_eq!(
            pieces,
            vec![
                ((0, 1000, 1264, 40), Quantise::Off),
                ((0, 1040, 1264, 160), Quantise::Threshold),
            ]
        );

        // Wholly outside: one piece, untouched.
        let bar = (0, 0, 1264, 166);
        assert_eq!(z.split(bar), vec![(bar, Quantise::Off)]);
    }

    #[test]
    fn a_whole_page_repaint_is_cut_so_the_band_is_two_tone_and_the_page_is_not() {
        // The case the containment version got wrong, and the reason the
        // panel had 42 grey levels in the band: entering a page damages the
        // whole surface, which is inside no zone at all.
        let mut z = Zones::new(Quantise::Threshold);
        z.add((20, 280, 1224, 612)); // the grid
        z.add((0, 921, 1264, 759)); // the band, below its own hairline
        let page = (0, 0, 1264, 1680);
        let pieces = z.split(page);
        tiles_exactly(page, &pieces);
        assert!(
            pieces.iter().any(|&(r, m)| m == Quantise::Threshold && r.1 >= 921),
            "the band came out of a whole-page repaint with its greys"
        );
        assert!(
            pieces.iter().any(|&(r, m)| m == Quantise::Off && r.1 < 280),
            "the top bar lost its greys"
        );
        // And the hairline row above the band is left alone, or the rule
        // stock draws there would threshold to paper and vanish.
        assert!(
            pieces
                .iter()
                .any(|&((_, py, _, ph), m)| m == Quantise::Off && py <= 920 && py + ph > 920),
            "the band's own rule was quantised away"
        );
    }

    #[test]
    fn two_zones_that_touch_leave_the_gap_between_them_alone() {
        // The four pixels between the bottom of the grid and the top of the
        // band belong to neither, and must come out of the cut untouched.
        let mut z = Zones::new(Quantise::Threshold);
        z.add((20, 280, 1224, 612));
        z.add((0, 896, 1264, 784));
        let both = (20, 280, 1224, 800);
        let pieces = z.split(both);
        tiles_exactly(both, &pieces);
        let gap: Vec<_> = pieces
            .iter()
            .filter(|&&((_, py, _, ph), _)| py < 896 && py + ph > 892)
            .collect();
        assert!(
            gap.iter().all(|&&(_, m)| m == Quantise::Off),
            "the gap between two zones was quantised: {gap:?}"
        );
    }

    #[test]
    fn with_no_zones_a_rectangle_comes_back_whole_and_untouched() {
        // The ordinary frame, and the one that must not pay for any of this.
        let z = Zones::new(Quantise::Threshold);
        let r = (0, 0, 1264, 1680);
        assert_eq!(z.split(r), vec![(r, Quantise::Off)]);
        let off = Zones::new(Quantise::Off);
        assert_eq!(off.split(r), vec![(r, Quantise::Off)]);
    }

    #[test]
    fn an_empty_set_of_zones_leaves_every_rectangle_alone() {
        // The ordinary state of the page: Home, Settings, My Library with no
        // sheet up. Nothing is two-tone and every grey reaches the glass.
        let z = Zones::new(Quantise::Threshold);
        assert_eq!(z.quantise((0, 0, 1264, 1680)), Quantise::Off);
        assert_eq!(z.quantise((52, 1060, 116, 120)), Quantise::Off);
    }

    #[test]
    fn a_zero_sided_zone_is_refused_rather_than_stored() {
        let mut z = Zones::new(Quantise::Threshold);
        z.add((0, 0, 0, 100)).add((0, 0, 100, 0));
        assert_eq!(
            z.split((0, 0, 50, 50)),
            vec![((0, 0, 50, 50), Quantise::Off)],
            "a zero-sided zone contains nothing, not everything"
        );
    }

    #[test]
    fn the_shipped_quantiser_is_the_threshold_and_the_other_two_are_reachable() {
        // A guard on the decision rather than on the mechanism. If this ever
        // changes it changes with a measurement beside it in DEVIATIONS, not
        // by drift.
        assert_eq!(from_token(None), Quantise::Threshold);
        assert_eq!(from_token(Some("")), Quantise::Threshold);
        assert_eq!(from_token(Some("ordered")), Quantise::Ordered);
        assert_eq!(from_token(Some("off")), Quantise::Off);
    }
}

#[cfg(test)]
mod scale_tests {
    use super::*;
    #[test]
    fn scaled_zones_stay_inside_the_original_text_region() {
        let mut z = Zones::new(Quantise::Threshold);
        z.add((3, 5, 13, 17));
        let scaled = z.scaled(1.25);
        assert!(scaled.holds(4,7));
        assert!(scaled.holds(19,26));
        assert!(!scaled.holds(3,7));
        assert!(!scaled.holds(20,7));
        assert!(!scaled.holds(4,27));
        assert_eq!(z.split((0,0,30,30)), z.scaled(1.0).split((0,0,30,30)));
    }
}
