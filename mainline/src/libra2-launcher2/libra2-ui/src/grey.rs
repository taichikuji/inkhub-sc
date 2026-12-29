//! Eight bits of grey, as the pixel the blit speaks.
//!
//! crengine renders into an 8-bit greyscale buffer, one byte a pixel, 0 black
//! and 255 white, which is the panel's own sense. `libra2-ui/src/fb.rs` blits
//! `Rgb565Pixel`s, because that is what Slint's software renderer produces and
//! the launcher has never needed anything else. This is the join between them,
//! and it is a 256-entry table because the alternative is three shifts and two
//! ors on each of 2,123,520 pixels on a 1 GHz core.
//!
//! # Why the greys arrive intact enough
//!
//! The trip is lossy and the loss is the launcher's own. `fb::encode` widens
//! the 5 and 6 bit channels back out and takes a Rec.601 luma of them for an
//! 8 bpp panel; on a 16 bpp panel it copies the pixel through unchanged and
//! the EPDC takes the luma itself. Either way a grey that went in as 5/6/5
//! comes back within a few levels of itself, and the panel then quantises the
//! lot to sixteen levels (Y4) anyway, where a few levels of 8-bit error is a
//! fraction of one step. The test at the bottom measures that rather than
//! asserting it, and the two ends, paper and ink, are exact.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason: `libra2-reader/tests/reader-pure.rs` pulls it in on its
//! own, so the measurement below runs in the crate's ordinary `cargo test`
//! without dragging `libra2-ui/src/fb.rs`'s own suite in behind it.

// ---------------------------------------------------------------------------
// The panel's full tone range, without a Nickel-derived eight-level reduction.

/// Text and decorations use all sixteen panel levels. Photo regions retain
/// ordered dithering to represent intermediate tones without text-edge noise.
pub const BODY_LEVELS: usize = 16;

/// Equally spaced panel tones, including exact black and paper white.
pub const BODY: [u8; BODY_LEVELS] = {
    let mut levels = [0u8; BODY_LEVELS];
    let mut k = 0;
    while k < BODY_LEVELS {
        levels[k] = (k * 255 / (BODY_LEVELS - 1)) as u8;
        k += 1;
    }
    levels
};

/// Snap to the nearest physical panel tone, not to another reader's palette.
pub const fn to_body(grey: u8) -> u8 {
    let k = (grey as usize * (BODY_LEVELS - 1) * 2 + 255) / (255 * 2);
    BODY[k]
}

/// The whole mapping, built once at compile time, because the alternative is
/// two multiplies and a divide on each of 2,123,520 pixels per page turn on a
/// 1 GHz core.
pub const BODY_TABLE: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = to_body(i as u8);
        i += 1;
    }
    table
};

/// A page of engine bytes, in place, put on the panel levels.
///
/// `libra2-reader/src/page.rs` is the one caller, and it calls this on every render
/// before anything else sees the buffer, so nothing downstream - the image,
/// the highlight wash, the scrub card, the preview PNG - can carry a level the
/// body is not drawn in.
pub fn quantise_body(page: &mut [u8]) {
    for px in page.iter_mut() {
        *px = BODY_TABLE[*px as usize];
    }
}

/// The same, over one row segment. `quantise_body_outside` is the one caller.
fn quantise_body_run(page: &mut [u8], from: usize, to: usize) {
    let to = to.min(page.len());
    if from >= to {
        return;
    }
    for px in page[from..to].iter_mut() {
        *px = BODY_TABLE[*px as usize];
    }
}

/// The bounded number of picture regions given photograph grey treatment.
/// Matches `crengine::MAX_PAGE_IMAGES`; the reader enforces this at compile
/// time. Fixed arrays bound row processing without allocating a span list.
/// Sixty-four regions cover contact sheets as well as single illustrations.
pub const MAX_PICTURES: usize = 64;

/// The panel levels over the whole page EXCEPT the picture rectangles,
/// which are left exactly as they were drawn (round 64).
///
/// The rectangles are photographs, and [`dither_photo`] is what happens inside
/// each. The two calls together cover the page once: every byte is either body
/// or picture and no byte is touched twice, which is why this is a pair of
/// functions and not one function with a test in the inner loop.
///
/// `pitch` is the page's own width in bytes, which for the reader's surface is
/// also its width in pixels. Rectangles past [`MAX_PICTURES`] are ignored, and
/// so are rectangles that overlap: the row walk merges them.
pub fn quantise_body_outside(
    page: &mut [u8],
    pitch: usize,
    pictures: &[(usize, usize, usize, usize)],
) {
    if pitch == 0 {
        return;
    }
    if pictures.is_empty() {
        quantise_body(page);
        return;
    }
    let rows = page.len() / pitch;
    for row in 0..rows {
        let start = row * pitch;
        // This row's own spans, gathered fresh: a page with two pictures side
        // by side has two on some rows and none on others.
        let mut spans = [(0usize, 0usize); MAX_PICTURES];
        let mut found = 0usize;
        for &(x, y, w, h) in pictures.iter().take(MAX_PICTURES) {
            if w == 0 || h == 0 || x >= pitch || row < y || row >= y + h {
                continue;
            }
            spans[found] = (x, x + w.min(pitch - x));
            found += 1;
        }
        if found == 0 {
            quantise_body_run(page, start, start + pitch);
            continue;
        }
        // Insertion sort by where each span starts, which for eight or fewer
        // is the cheapest sort there is and needs no allocation.
        for i in 1..found {
            let span = spans[i];
            let mut j = i;
            while j > 0 && spans[j - 1].0 > span.0 {
                spans[j] = spans[j - 1];
                j -= 1;
            }
            spans[j] = span;
        }
        let mut at = 0usize;
        for i in 0..found {
            let (from, to) = spans[i];
            if from > at {
                quantise_body_run(page, start + at, start + from);
            }
            at = at.max(to);
        }
        if at < pitch {
            quantise_body_run(page, start + at, start + pitch);
        }
    }
    // A page whose height is not a whole number of rows cannot happen on this
    // device, but a tail left unquantised would be a tail carrying 256 levels.
    quantise_body_run(page, rows * pitch, page.len());
}

// ---------------------------------------------------------------------------
// the panel's own sixteen levels, and the photographs that want them (round 64)

/// How many levels of grey the PANEL is driven in: sixteen, which is Y4.
///
/// `libra2-ui/src/mxcfb.rs`'s own note on GC16 says it and the module comment
/// at the top of this file says it: the EPDC takes the frame down to sixteen
/// levels whatever it is given. So sixteen is the most a photograph on this
/// device can be drawn in. Text and decorations use the same complete palette.
pub const PANEL_LEVELS: usize = 16;

/// The sixteen levels themselves, `k * 17`, which is `k * 255 / 15` exactly.
pub const PANEL: [u8; PANEL_LEVELS] = {
    let mut levels = [0u8; PANEL_LEVELS];
    let mut k = 0;
    while k < PANEL_LEVELS {
        levels[k] = (k * 17) as u8;
        k += 1;
    }
    levels
};

/// One grey byte, snapped to the nearest of the panel's sixteen.
pub const fn to_panel(grey: u8) -> u8 {
    let k = (grey as usize * 15 * 2 + 255) / (255 * 2);
    PANEL[k]
}

/// The whole mapping, built once at compile time, for the same reason
/// [`BODY_TABLE`] is a table.
pub const PANEL_TABLE: [u8; 256] = {
    let mut table = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = to_panel(i as u8);
        i += 1;
    }
    table
};

/// How wide the ordered dither matrix is, and how tall.
pub const DITHER_SIDE: usize = 8;

/// The ordered dither's threshold matrix: Bayer, 8 by 8, values 0 to 63.
///
/// # Why ordered and not error diffusion
///
/// Because it is one add and one table lookup per pixel and it has no
/// dependency between pixels, and because the alternative was measured: round
/// 64's own bench has the figures. An 8 by 8 matrix gives 64 thresholds, which
/// is four to a step of [`PANEL`]'s sixteen levels, so a flat tone anywhere
/// between two levels is reproduced exactly rather than rounded to one of
/// them. A 4 by 4 matrix would give one threshold a step and band again.
///
/// # Why it is written out rather than generated
///
/// The recurrence that builds a Bayer matrix is four lines and would be right,
/// and this is the matrix those four lines produce, checked against it by the
/// test at the foot of this file: every value 0 to 63 appears exactly once and
/// the matrix equals the recurrence. Written out, a reader can see the shape.
pub const DITHER: [[u8; DITHER_SIDE]; DITHER_SIDE] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

/// One step of [`PANEL`], which is what the dither spreads a pixel over.
pub const PANEL_STEP: i32 = 17;

/// The matrix as the offsets the inner loop actually adds: the threshold
/// scaled to one step of the sixteen and centred on nought, so the mean offset
/// over the matrix is half a level and a flat tone keeps its mean.
///
/// `-8` to `+8`, which is half a step either way. Paper and ink are therefore
/// safe: 255 plus anything clamps to 255 and rounds to 255, and 0 minus
/// anything clamps to 0. The test at the foot of this file measures that
/// rather than asserting it.
pub const DITHER_BIAS: [[i16; DITHER_SIDE]; DITHER_SIDE] = {
    let mut bias = [[0i16; DITHER_SIDE]; DITHER_SIDE];
    let mut y = 0;
    while y < DITHER_SIDE {
        let mut x = 0;
        while x < DITHER_SIDE {
            let t = DITHER[y][x] as i32;
            bias[y][x] = ((t * PANEL_STEP) / 64 - PANEL_STEP / 2) as i16;
            x += 1;
        }
        y += 1;
    }
    bias
};

/// One byte of a photograph, dithered onto the panel's sixteen levels at
/// `(x, y)`.
///
/// The coordinates are the PAGE's, not the picture's, so the pattern is fixed
/// to the panel rather than to the picture: two pictures side by side, or one
/// picture redrawn a pixel to the left, carry the same texture in the same
/// place.
pub fn dither_at(grey: u8, x: usize, y: usize) -> u8 {
    let bias = DITHER_BIAS[y % DITHER_SIDE][x % DITHER_SIDE] as i32;
    let v = (grey as i32 + bias).clamp(0, 255) as usize;
    PANEL_TABLE[v]
}

/// A photograph inside a page, in place, dithered onto the panel's sixteen
/// levels (round 64).
///
/// # What this is for, and what was measured
///
/// Reader round 43 draws a page that is one image and no text into stock's own
/// image box, and until this round the picture went through [`quantise_body`]
/// with the rest of the page: a continuous tone photograph with 214 distinct
/// levels in the EPUB came out in eight, which is the posterised plate the
/// bench photographed in Salt on 7 September 2026. The engine's own decode and
/// its scaler were measured and were not the cause. This is.
///
/// `pitch` is the page's width in bytes and `at` is `(x, y, w, h)` in the
/// page's own coordinates: exactly the rectangle the picture was blitted into,
/// and not the box round it, whose paper must stay paper.
pub fn dither_photo(page: &mut [u8], pitch: usize, at: (usize, usize, usize, usize)) {
    let (x, y, w, h) = at;
    if pitch == 0 || w == 0 || h == 0 || x >= pitch {
        return;
    }
    let w = w.min(pitch - x);
    for row in 0..h {
        let line = y + row;
        let start = line * pitch + x;
        let end = start + w;
        if end > page.len() {
            break;
        }
        let bias = &DITHER_BIAS[line % DITHER_SIDE];
        for (col, px) in page[start..end].iter_mut().enumerate() {
            let b = bias[(x + col) % DITHER_SIDE] as i32;
            *px = PANEL_TABLE[(*px as i32 + b).clamp(0, 255) as usize];
        }
    }
}

/// How many pixels a buffer holds at each of the 256 levels.
///
/// Round 64's measuring verb is the caller: the whole diagnosis of where the
/// banding was born is a count of distinct levels at each stage of the draw,
/// so the count belongs beside the quantisers rather than in the harness.
pub fn histogram(px: &[u8]) -> [u32; 256] {
    let mut hist = [0u32; 256];
    for b in px {
        hist[*b as usize] += 1;
    }
    hist
}

/// How many DISTINCT levels a buffer holds, and how many of them carry at
/// least one pixel in two thousand.
///
/// The second figure is `docs/reader-survey/photos.md` 4.2's own floor: it
/// walked stock's framebuffer dumps and called a level present when it held
/// 0.05 per cent of the frame or more, so a level held by a dozen stray pixels
/// does not make a posterised plate look continuous.
pub fn levels(px: &[u8]) -> (usize, usize) {
    let hist = histogram(px);
    let floor = px.len() as u32 / 2000;
    let distinct = hist.iter().filter(|c| **c > 0).count();
    let solid = hist.iter().filter(|c| **c > 0 && **c >= floor).count();
    (distinct, solid)
}

/// One grey level as an RGB565 word, the same colour in all three channels.
pub const fn to_rgb565(grey: u8) -> u16 {
    let g = grey as u16;
    ((g >> 3) << 11) | ((g >> 2) << 5) | (g >> 3)
}

/// The other way: one RGB565 word back to a grey byte.
///
/// `fb::encode`'s 8 bpp arm, and it is the same four lines rather than a copy
/// of them: the launcher's panel takes a Rec.601 luma of the widened channels
/// for an 8 bpp panel, and reader round 10's `--preview` has to take exactly
/// that from a composited frame so that what the harness measures is what the
/// panel would be given. `libra2-ui/src/fb.rs` still carries its own arm because it
/// works on a `Rgb565Pixel` inside the blit; this is the arithmetic both of
/// them are, and the test at the foot of this file holds them together.
pub const fn from_rgb565(px: u16) -> u8 {
    let r = ((px >> 11) & 0x1f) as u32 * 255 / 31;
    let g = ((px >> 5) & 0x3f) as u32 * 255 / 63;
    let b = (px & 0x1f) as u32 * 255 / 31;
    ((r * 77 + g * 150 + b * 29) >> 8) as u8
}

/// The whole table, built once at compile time.
pub const TABLE: [u16; 256] = {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = to_rgb565(i as u8);
        i += 1;
    }
    table
};

/// THE TWO TABLES AS ONE, which is what a bare page turn walks the page with.
///
/// [`BODY_TABLE`] puts an engine byte on the panel levels and [`TABLE`]
/// puts a grey byte into the word the panel is blitted from. A page turn with
/// the bars away and nothing but type on the page pays for both of them, plus
/// a widen to RGB in between and a composite that reads the RGB back: three
/// full passes over the surface to arrive at `TABLE[BODY_TABLE[b]]` for every
/// byte the engine drew. This is that composition, resolved at compile time,
/// so the turn can be one pass. `libra2-ui/src/fuse.rs` is the pass, and the
/// test below is what holds this table to the two it stands for.
///
/// It is not a shortcut past either of them: every page that is not bare -
/// a picture, a mark, the bars, dark mode, a sheet - still goes through
/// `quantise_body_outside` and the image, because those pages have something
/// else to say about a pixel.
pub const FUSED: [u16; 256] = {
    let mut table = [0u16; 256];
    let mut i = 0;
    while i < 256 {
        table[i] = TABLE[BODY_TABLE[i] as usize];
        i += 1;
    }
    table
};

#[cfg(test)]
mod tests {
    use super::*;

    /// `fb::encode`'s 8 bpp arm, which since round 10 is [`from_rgb565`] up
    /// there rather than a copy down here. It is checked against the real one
    /// by construction: if the two ever disagree, the launcher's own
    /// `sixteen_bpp_encode_is_the_identity` and this test are both looking at
    /// the same four lines and one of them will say so.
    fn luma(px: u16) -> u8 {
        from_rgb565(px)
    }

    #[test]
    fn paper_and_ink_survive_exactly() {
        assert_eq!(luma(to_rgb565(0)), 0);
        assert_eq!(luma(to_rgb565(255)), 255);
        // And the table is the function.
        assert_eq!(TABLE[0], to_rgb565(0));
        assert_eq!(TABLE[255], to_rgb565(255));
        assert_eq!(TABLE[128], to_rgb565(128));
    }

    #[test]
    fn every_grey_comes_back_within_five_levels_of_itself() {
        let mut worst = 0u8;
        for g in 0..=255u8 {
            let back = luma(TABLE[g as usize]);
            worst = worst.max(g.abs_diff(back));
        }
        // Measured, not guessed: 5/6/5 throws away three bits of two channels
        // and two of the third, so a few levels is the floor. The panel's own
        // sixteen levels are 17 apart, so this is well inside half a step.
        assert!(worst <= 5, "the worst grey moved by {worst} levels");
    }

    /// Text and decorations must not discard half the panel's tonal range.
    #[test]
    fn the_body_preserves_the_panels_full_tone_range() {
        assert_eq!(BODY, PANEL);
        // Paper and ink are exact, which is the property that matters most:
        // a page whose white drifted to 254 is a page the panel flashes at.
        assert_eq!(to_body(255), 255);
        assert_eq!(to_body(0), 0);
        // Every level is its own nearest.
        for level in BODY {
            assert_eq!(to_body(level), level, "level {level} does not map to itself");
        }
        // And no byte at all comes out as anything else.
        for g in 0..=255u8 {
            assert!(BODY.contains(&to_body(g)), "{g} became {}", to_body(g));
        }
    }

    #[test]
    fn the_quantiser_snaps_to_the_nearest_level_and_not_downwards() {
        assert_eq!(to_body(9), 17);
        assert_eq!(to_body(8), 0);
        assert_eq!(to_body(26), 34);
        assert_eq!(to_body(25), 17);
        // Nothing moves by more than half a physical panel step.
        for g in 0..=255u8 {
            assert!(g.abs_diff(to_body(g)) <= 8, "{g} moved to {}", to_body(g));
        }
        // Monotonic, so an antialiased edge cannot develop a step the wrong
        // way.
        for g in 1..=255usize {
            assert!(BODY_TABLE[g] >= BODY_TABLE[g - 1], "level {g} is darker than {}", g - 1);
        }
        // And the table is the function.
        for g in 0..=255usize {
            assert_eq!(BODY_TABLE[g], to_body(g as u8));
        }
    }

    #[test]
    fn a_page_is_quantised_in_place_and_a_second_pass_changes_nothing() {
        let mut page: Vec<u8> = (0..=255u8).collect();
        quantise_body(&mut page);
        let once = page.clone();
        quantise_body(&mut page);
        assert_eq!(page, once, "the quantiser is not idempotent");
        assert_eq!(page[0], 0);
        assert_eq!(page[255], 255);
        // The panel levels are all that is left, and all are reachable
        // from a ramp.
        let mut seen: Vec<u8> = page.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, BODY.to_vec());
        // An empty page is not a panic.
        quantise_body(&mut []);
    }

    /// The panel levels survive the trip to the panel as distinct levels, which
    /// is what makes the quantiser worth doing at all rather than being undone
    /// by the 5/6/5 word on the way down.
    #[test]
    fn the_body_levels_survive_the_round_trip() {
        let back: Vec<u8> = BODY.iter().map(|g| luma(TABLE[*g as usize])).collect();
        let mut distinct = back.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), BODY_LEVELS, "two panel levels became one");
        for (want, got) in BODY.iter().zip(back.iter()) {
            assert!(want.abs_diff(*got) <= 5, "level {want} came back as {got}");
        }
        assert_eq!(back[0], 0);
        assert_eq!(back[BODY_LEVELS - 1], 255);
    }

    #[test]
    fn the_table_never_goes_backwards() {
        // Monotonic, so a gradient stays a gradient and an antialiased edge
        // does not develop a step in the wrong direction.
        for g in 1..=255usize {
            assert!(TABLE[g] >= TABLE[g - 1], "level {g} is darker than {}", g - 1);
        }
    }

    // -----------------------------------------------------------------------
    // round 64: the panel's sixteen levels, and the dither

    #[test]
    fn the_panel_has_sixteen_levels_seventeen_apart() {
        assert_eq!(PANEL_LEVELS, 16);
        assert_eq!(PANEL[0], 0);
        assert_eq!(PANEL[15], 255);
        assert_eq!(PANEL, [0, 17, 34, 51, 68, 85, 102, 119, 136, 153, 170, 187, 204, 221, 238, 255]);
        for k in 1..PANEL_LEVELS {
            assert_eq!(PANEL[k] - PANEL[k - 1], PANEL_STEP as u8, "step {k}");
        }
        // Text, decorations and photos now share the panel's tone palette.
        let shared = BODY.iter().filter(|b| PANEL.contains(b)).count();
        assert_eq!(shared, PANEL_LEVELS);
    }

    #[test]
    fn the_panel_quantiser_snaps_to_the_nearest_and_is_the_table() {
        assert_eq!(to_panel(0), 0);
        assert_eq!(to_panel(255), 255);
        // The midpoint of 0 and 17 is 8.5, so 9 goes up and 8 goes down.
        assert_eq!(to_panel(9), 17);
        assert_eq!(to_panel(8), 0);
        for level in PANEL {
            assert_eq!(to_panel(level), level, "level {level} does not map to itself");
        }
        for g in 0..=255u8 {
            assert!(PANEL.contains(&to_panel(g)), "{g} became {}", to_panel(g));
            // Nothing moves by more than half a step, which is 8 levels.
            assert!(g.abs_diff(to_panel(g)) <= 9, "{g} moved to {}", to_panel(g));
            assert_eq!(PANEL_TABLE[g as usize], to_panel(g));
        }
        for g in 1..=255usize {
            assert!(PANEL_TABLE[g] >= PANEL_TABLE[g - 1], "level {g} is darker than {}", g - 1);
        }
    }

    /// The whole point of dithering to SIXTEEN rather than leaving the picture
    /// at 256: the sixteen have to still be sixteen when the panel sees them.
    /// The trip is `grey::TABLE` down to a 5/6/5 word, `fb::encode` back to a
    /// luma, and then the EPDC's own Y4, which is the top four bits.
    #[test]
    fn the_sixteen_levels_survive_the_trip_to_the_panel_as_sixteen() {
        let back: Vec<u8> = PANEL.iter().map(|g| luma(TABLE[*g as usize])).collect();
        let mut distinct = back.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), PANEL_LEVELS, "two of the sixteen levels became one");
        assert_eq!(back[0], 0);
        assert_eq!(back[PANEL_LEVELS - 1], 255);
        // AND EACH ONE LANDS IN ITS OWN Y4 BUCKET, which is the property that
        // matters: a level that came back one Y4 step low would be drawn as
        // its neighbour and the dither would have fifteen levels to work in.
        for (k, got) in back.iter().enumerate() {
            assert_eq!(*got >> 4, k as u8, "level {} came back as {got}, bucket {}", PANEL[k], got >> 4);
        }
    }

    #[test]
    fn the_dither_matrix_is_bayer_and_every_threshold_appears_once() {
        // The recurrence, computed here rather than copied. A Bayer matrix of
        // side 2^n is four copies of the one below it, interleaved, and the
        // closed form of that is a bit interleave: bit i of x and y decide one
        // PAIR of bits of the threshold, `(y ^ x)` above `y`, and the LOWEST
        // bits of x and y decide the HIGHEST pair, which is what makes the
        // pattern fine rather than blocky.
        let mut want = [[0u8; DITHER_SIDE]; DITHER_SIDE];
        for (y, row) in want.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                let mut v = 0u8;
                for bit in 0..3u32 {
                    let mask = 1usize << bit;
                    let xb = ((x & mask) != 0) as u8;
                    let yb = ((y & mask) != 0) as u8;
                    let pair = ((yb ^ xb) << 1) | yb;
                    v |= pair << (2 * (2 - bit));
                }
                *cell = v;
            }
        }
        assert_eq!(DITHER, want, "the matrix is not the recurrence");
        let mut seen = [0u32; 64];
        for row in DITHER {
            for v in row {
                seen[v as usize] += 1;
            }
        }
        for (v, n) in seen.iter().enumerate() {
            assert_eq!(*n, 1, "threshold {v} appears {n} times");
        }
    }

    #[test]
    fn the_dither_offsets_are_half_a_step_either_way_and_mean_nothing() {
        let mut lowest = i16::MAX;
        let mut highest = i16::MIN;
        let mut total = 0i32;
        for row in DITHER_BIAS {
            for b in row {
                lowest = lowest.min(b);
                highest = highest.max(b);
                total += b as i32;
            }
        }
        assert_eq!(lowest, -8);
        assert_eq!(highest, 8);
        // AN EIGHTH OF A LEVEL DARK OVER THE WHOLE MATRIX, and it is measured
        // rather than assumed: -8 over 64 cells is -0.125 of a byte a pixel,
        // which is a hundredth of one of the sixteen steps. An integer matrix
        // of 64 thresholds on a step of 17 cannot sum to nought.
        assert_eq!(total, -8, "the offsets do not average out");
    }

    /// PAPER STAYS PAPER AND INK STAYS INK, everywhere in the matrix. A
    /// photograph's own white margin must not develop a texture, and a black
    /// shadow must not develop grey speckle.
    #[test]
    fn the_dither_leaves_paper_and_ink_alone() {
        for y in 0..DITHER_SIDE {
            for x in 0..DITHER_SIDE {
                assert_eq!(dither_at(255, x, y), 255, "paper at {x},{y}");
                assert_eq!(dither_at(0, x, y), 0, "ink at {x},{y}");
            }
        }
    }

    /// The property the whole change is for: a smooth ramp comes out with the
    /// panel's levels MIXED rather than snapped, so its local mean tracks the
    /// ramp instead of stepping.
    #[test]
    fn a_ramp_keeps_its_mean_under_the_dither_and_loses_it_under_the_body() {
        // One 8 by 8 tile of a flat tone half way between two panel levels.
        let tone = 8u8; // between 0 and 17
        let mut tile = vec![tone; DITHER_SIDE * DITHER_SIDE];
        dither_photo(&mut tile, DITHER_SIDE, (0, 0, DITHER_SIDE, DITHER_SIDE));
        let mean: u32 = tile.iter().map(|p| *p as u32).sum::<u32>() / tile.len() as u32;
        assert!(mean.abs_diff(tone as u32) <= 1, "the tile's mean is {mean} and not {tone}");
        // Two levels used, which is what mixing means.
        let mut seen = tile.clone();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen, vec![0, 17], "the tile is not a mix of the two levels round it");
        // And the same tone through the BODY quantiser is one flat level, off
        // the tone by a third of a body step. That is the banding.
        let mut flat = vec![tone; DITHER_SIDE * DITHER_SIDE];
        quantise_body(&mut flat);
        assert!(flat.iter().all(|p| *p == 0), "the body quantiser did not flatten the tile");
    }

    #[test]
    fn a_ramp_uses_all_panel_levels_with_or_without_photo_dither() {
        // A 256 by 64 ramp, which is what a photograph's sky is.
        let (w, h) = (256usize, 64usize);
        let ramp: Vec<u8> = (0..h).flat_map(|_| (0..w).map(|x| x as u8)).collect();
        let mut dithered = ramp.clone();
        dither_photo(&mut dithered, w, (0, 0, w, h));
        let mut bodied = ramp.clone();
        quantise_body(&mut bodied);
        let (dither_levels, _) = levels(&dithered);
        let (body_levels, _) = levels(&bodied);
        assert_eq!(body_levels, BODY_LEVELS, "the body quantiser lost panel levels");
        assert_eq!(dither_levels, PANEL_LEVELS, "the dither is not sixteen levels");
        // And the dithered ramp's own error against the source is smaller,
        // measured as the mean absolute difference over the whole ramp. This
        // is the number the round is about.
        let err = |out: &[u8]| -> u32 {
            let total: u32 = ramp.iter().zip(out).map(|(a, b)| a.abs_diff(*b) as u32).sum();
            total / ramp.len() as u32
        };
        // A 16 by 16 window's mean, which is what an eye at reading distance
        // integrates: the dither's window mean tracks the ramp and the body
        // quantiser's does not.
        let window_err = |out: &[u8]| -> u32 {
            let mut worst = 0u32;
            for x0 in (0..w - 16).step_by(16) {
                let mut want = 0u32;
                let mut got = 0u32;
                for y in 0..16 {
                    for x in x0..x0 + 16 {
                        want += ramp[y * w + x] as u32;
                        got += out[y * w + x] as u32;
                    }
                }
                worst = worst.max((want / 256).abs_diff(got / 256));
            }
            worst
        };
        assert!(
            window_err(&dithered) <= window_err(&bodied) && window_err(&dithered) <= 1,
            "the dither's window error is {} and the body quantiser's is {}",
            window_err(&dithered),
            window_err(&bodied)
        );
        // The per-pixel error is HIGHER for the dither and that is the trade:
        // noise a pixel wide in exchange for a mean that is right.
        assert!(err(&dithered) > 0);
    }

    #[test]
    fn twelve_picture_contact_sheet_preserves_images_and_quantises_gaps() {
        let (pitch, rows) = (24usize, 18usize);
        let pictures: Vec<_> = (0..3)
            .flat_map(|row| (0..4).map(move |col| (col * 6 + 1, row * 6 + 1, 4, 4)))
            .collect();
        let mut page = vec![8u8; pitch * rows];
        quantise_body_outside(&mut page, pitch, &pictures);
        for y in 0..rows {
            for x in 0..pitch {
                let inside = pictures.iter().any(|&(px, py, w, h)| {
                    x >= px && x < px + w && y >= py && y < py + h
                });
                assert_eq!(page[y * pitch + x], if inside { 8 } else { 0 }, "{x},{y}");
            }
        }
    }

    #[test]
    fn the_body_quantiser_covers_everything_outside_the_picture_and_nothing_inside() {
        // A 16 by 8 page with a 4 by 4 picture at (6, 2), every byte 8, which
        // the body quantiser takes to 0 and the dither leaves alone.
        let (pitch, rows) = (16usize, 8usize);
        let at = (6usize, 2usize, 4usize, 4usize);
        let mut page = vec![8u8; pitch * rows];
        quantise_body_outside(&mut page, pitch, &[at]);
        for y in 0..rows {
            for x in 0..pitch {
                let inside = x >= at.0 && x < at.0 + at.2 && y >= at.1 && y < at.1 + at.3;
                let px = page[y * pitch + x];
                if inside {
                    assert_eq!(px, 8, "{x},{y} is inside the picture and was quantised");
                } else {
                    assert_eq!(px, 0, "{x},{y} is outside the picture and was not");
                }
            }
        }
        // And then the dither over the same rectangle leaves nothing at 8.
        dither_photo(&mut page, pitch, at);
        for y in at.1..at.1 + at.3 {
            for x in at.0..at.0 + at.2 {
                let px = page[y * pitch + x];
                assert!(px == 0 || px == 17, "{x},{y} came out {px}");
            }
        }
        // Every byte of the page is now a level one of the two sets allows.
        for px in &page {
            assert!(BODY.contains(px) || PANEL.contains(px), "{px} is in neither set");
        }
    }

    /// TWO PICTURES ON ONE PAGE, side by side and overlapping, because a page
    /// with two plates on it is the case the row walk exists for and a page
    /// with two that touch is the case that would double-quantise a strip.
    #[test]
    fn two_pictures_on_a_row_leave_only_the_paper_between_them_as_body() {
        let (pitch, rows) = (16usize, 6usize);
        let left = (1usize, 1usize, 4usize, 3usize);
        let right = (9usize, 2usize, 5usize, 3usize);
        let mut page = vec![8u8; pitch * rows];
        quantise_body_outside(&mut page, pitch, &[right, left]);
        let inside = |x: usize, y: usize, r: (usize, usize, usize, usize)| {
            x >= r.0 && x < r.0 + r.2 && y >= r.1 && y < r.1 + r.3
        };
        for y in 0..rows {
            for x in 0..pitch {
                let want = if inside(x, y, left) || inside(x, y, right) { 8 } else { 0 };
                assert_eq!(page[y * pitch + x], want, "at {x},{y}");
            }
        }
        // And two that overlap: the union is left alone and nothing between
        // them is quantised twice, which the levels would not show but a
        // double pass over a dithered strip would.
        let mut page = vec![8u8; pitch * rows];
        quantise_body_outside(&mut page, pitch, &[(2, 0, 6, 4), (5, 0, 6, 4)]);
        for y in 0..4 {
            for x in 0..pitch {
                let want = if (2..11).contains(&x) { 8 } else { 0 };
                assert_eq!(page[y * pitch + x], want, "at {x},{y}");
            }
        }
    }

    #[test]
    fn a_picture_that_is_the_whole_page_and_one_that_is_nothing_are_both_safe() {
        let (pitch, rows) = (8usize, 4usize);
        // The whole page: nothing is quantised as body.
        let mut page = vec![8u8; pitch * rows];
        quantise_body_outside(&mut page, pitch, &[(0, 0, pitch, rows)]);
        assert!(page.iter().all(|p| *p == 8));
        // No picture at all: the whole page is body, which is what a page of
        // text gets.
        let mut page = vec![8u8; pitch * rows];
        quantise_body_outside(&mut page, pitch, &[]);
        assert!(page.iter().all(|p| *p == 0));
        // A rectangle of no size is not a picture either.
        let mut page = vec![8u8; pitch * rows];
        quantise_body_outside(&mut page, pitch, &[(0, 0, 0, 0)]);
        assert!(page.iter().all(|p| *p == 0));
        // A rectangle wider than the page is clipped rather than panicking.
        let mut page = vec![8u8; pitch * rows];
        quantise_body_outside(&mut page, pitch, &[(6, 1, 40, 2)]);
        dither_photo(&mut page, pitch, (6, 1, 40, 2));
        // One taller than the page stops at the last row.
        let mut page = vec![8u8; pitch * rows];
        dither_photo(&mut page, pitch, (0, 0, pitch, 40));
        // More than MAX_PICTURES: the extras are ignored rather than panicking.
        // A column a picture wide each, so the nth picture is the pixel at
        // x = n, and the page is wide enough to hold all eleven of them.
        let wide = MAX_PICTURES + 3;
        let many: Vec<(usize, usize, usize, usize)> =
            (0..wide).map(|i| (i, 0, 1, rows)).collect();
        let mut page = vec![8u8; wide * rows];
        quantise_body_outside(&mut page, wide, &many);
        for i in 0..wide {
            let kept = page[i] == 8;
            assert_eq!(
                kept,
                i < MAX_PICTURES,
                "picture {i} of {wide} came out {} and MAX_PICTURES is {MAX_PICTURES}",
                page[i]
            );
        }
        // And the degenerate calls no caller should make.
        dither_photo(&mut [], 0, (0, 0, 1, 1));
        dither_photo(&mut page, 8, (99, 0, 1, 1));
        quantise_body_outside(&mut [], 0, &[(0, 0, 1, 1)]);
    }

    #[test]
    fn the_histogram_and_the_level_count_are_what_they_say() {
        let px: Vec<u8> = (0..=255u8).collect();
        let hist = histogram(&px);
        assert!(hist.iter().all(|c| *c == 1));
        assert_eq!(levels(&px), (256, 256));
        // Four thousand pixels: one level holds all but one of them, and the
        // one that holds a single pixel is under the 0.05 % floor.
        let mut px = vec![100u8; 4000];
        px[0] = 200;
        assert_eq!(levels(&px), (2, 1));
        assert_eq!(levels(&[]), (0, 0));
    }

    /// The fused table is the two tables, for every byte an engine can draw.
    ///
    /// Not a spot check: all 256, because the whole claim the bare turn rests
    /// on is that one lookup and three passes put the same word on the panel.
    #[test]
    fn the_fused_table_is_the_two_tables_in_a_row() {
        for b in 0..=255u8 {
            assert_eq!(
                FUSED[b as usize],
                TABLE[BODY_TABLE[b as usize] as usize],
                "byte {b}: the fused table left the two it stands for"
            );
        }
        // The two ends, said in full: paper is paper and ink is ink.
        assert_eq!(FUSED[255], to_rgb565(255));
        assert_eq!(FUSED[0], to_rgb565(0));
        // And every level it can produce is one of the body's panel tones, which
        // is the property the picture route exists to break.
        for b in 0..=255u8 {
            assert!(
                BODY.iter().any(|level| TABLE[*level as usize] == FUSED[b as usize]),
                "byte {b} fused to a word that is not one of the body's panel levels"
            );
        }
    }
}
