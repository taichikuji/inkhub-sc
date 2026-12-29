//! A bare page turn in one pass over the surface instead of three.
//!
//! # What the three were
//!
//! A page turn with the bars away, on a page of type with no picture and no
//! mark on it, walked 2,628,288 pixels three times to put one page on the
//! glass:
//!
//! 1. `libra2-reader/src/page.rs`'s levels, which is
//!    [`crate::grey::BODY_TABLE`] over the engine's own 8 bpp buffer;
//! 2. the widen in `libra2-reader/src/view.rs`, which writes each of those
//!    bytes out three times into a `SharedPixelBuffer` because `slint::Image`
//!    has no greyscale form;
//! 3. the software renderer's composite of that image into the `Rgb565Pixel`
//!    frame, which reads the three bytes back and returns them to one word
//!    with exactly [`crate::grey::TABLE`]'s arithmetic.
//!
//! The reMarkable 2's own turn line priced the first at 71 ms and the third at
//! 68 ms of a 254 ms turn, off the journal on 17 September 2026.
//!
//! # What the one is
//!
//! `frame[i] = grey::FUSED[page[i]]`, which is `TABLE[BODY_TABLE[b]]` resolved
//! at compile time, with the body's own level going back into the page in the
//! same step so that everything downstream of the turn - the scrub card, the
//! preview PNG, a highlight painted on the next tap, the screenshot - still
//! finds the page on its eight levels and cannot tell that the widen did not
//! happen.
//!
//! # WHAT IT DOES NOT COVER, AND WHY THAT IS THE WHOLE DESIGN
//!
//! [`rows`] is the band of rows the page owns with the bars away: the box the
//! ENGINE was handed, `Geom::box_head` to `Geom::box_foot`, and not
//! `Geom::body`, because the box's head is where a line box begins and its
//! first ink is 35 rows lower - a tall glyph or a heading is drawn between the
//! two and has to be fused like any other pixel.
//!
//! Outside those rows is the page's own margin, which the engine leaves as
//! paper, and it is where every piece of chrome that is drawn with the bars
//! away sits: the running head, the footer and the progress rule. Those are
//! Slint's, they are drawn over that paper, and the fused pass must not touch
//! them - a running head whose words did not change this turn is not redrawn,
//! so a pass that wrote over it would take it off the glass.
//!
//! So the turn is two disjoint halves. Slint renders the band items it
//! damaged, into the margin; this writes the page, into the box. Neither
//! reaches the other, [`margins_are_paper`] is what says so for the page in
//! hand rather than assuming it, and `libra2-preview`'s own
//! `bare_turn_is_the_same_frame` renders one turn both ways and requires the
//! two frames to be equal byte for byte over the whole surface.

use slint::platform::software_renderer::Rgb565Pixel;

use crate::geom::{Bands, Geom, Vertical};
use crate::grey;

/// The rows the page owns with the bars away, as `(top, bottom)`.
///
/// The engine's own box: everything it is allowed to draw in, and nothing
/// else. Above `top` and below `bottom` is the page's margin and the chrome's
/// two pockets, which is where the two bands and the progress rule are drawn.
///
/// The bands and the vertical choice move both ends, because they are what
/// move the box the engine was handed (`libra2-reader/src/book.rs`'s
/// `page_box`), so the same pair has to be asked with the same two arguments
/// or the fused pass and the engine would disagree about where the page is.
pub fn rows(g: &Geom, bands: Bands, vertical: Vertical) -> (usize, usize) {
    let top = g.box_head(bands, vertical).min(g.h);
    let bottom = g.box_foot(bands, vertical).clamp(top, g.h);
    (top, bottom)
}

/// Is every byte of this page outside `top..bottom` paper?
///
/// THE CONDITION THE FUSED TURN IS ALLOWED ON, and it is measured here rather
/// than argued from the margins the engine was handed. Two things rest on it.
///
/// The first is the page going on: outside those rows the fused pass writes
/// nothing, so the frame keeps what the last one left there, and that is only
/// the same picture if this page's margin is the paper the last page's margin
/// was.
///
/// The second is the page coming off: the image Slint is still holding is the
/// page BEFORE this one, and the band items it redraws this turn are composited
/// over it. Paper under a band is paper whichever page it came from; a fold, a
/// plate that overran or a wash that reached the margin is not, and a turn
/// away from a page like that has to go the whole way round.
pub fn margins_are_paper(page: &[u8], stride: usize, top: usize, bottom: usize) -> bool {
    if stride == 0 {
        return false;
    }
    let rows = page.len() / stride;
    let top = top.min(rows);
    let bottom = bottom.clamp(top, rows);
    let head = &page[..top * stride];
    let foot = &page[bottom * stride..];
    head.iter().all(|b| *b == 0xff) && foot.iter().all(|b| *b == 0xff)
}

/// One bare turn: the engine's bytes into the frame, and the body's own levels
/// back into the page, in one pass over `top..bottom`.
///
/// `stride` is the surface's width in pixels, which is the page's pitch and
/// the frame's stride both: the page is the size of the surface and the image
/// it replaces was drawn at 0,0 unscaled, which is what makes one index serve
/// for both.
///
/// # Why the page is written as well as read
///
/// Because `libra2-reader/src/page.rs`'s levels pass is one of the three this
/// replaces, and the buffer it used to leave behind is read by everything that
/// happens after a turn: the scrub card scales it, `--preview` encodes it, a
/// highlight is painted into a copy of it, the screenshot is taken off it. So
/// the body's own level goes back into the page in the same step, and the
/// buffer this leaves is the buffer `grey::quantise_body_outside` would have
/// left - exactly, for a page whose margins are paper, because `BODY_TABLE` is
/// the identity on paper and the rows this skips hold nothing else.
///
/// A rectangle outside the buffer is clamped rather than refused: `rows`
/// answers in the surface's own coordinates and a surface that has just been
/// rotated is the one case where the two can be a frame apart.
pub fn fuse(
    page: &mut [u8],
    frame: &mut [Rgb565Pixel],
    stride: usize,
    top: usize,
    bottom: usize,
) {
    if stride == 0 {
        return;
    }
    let rows = (page.len() / stride).min(frame.len() / stride);
    let top = top.min(rows);
    let bottom = bottom.clamp(top, rows);
    let from = top * stride;
    let to = bottom * stride;
    let page = &mut page[from..to];
    let frame = &mut frame[from..to];
    for (px, level) in frame.iter_mut().zip(page.iter_mut()) {
        let b = *level as usize;
        *px = Rgb565Pixel(grey::FUSED[b]);
        *level = grey::BODY_TABLE[b];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page with every byte an engine can draw in the box and paper round
    /// it, which is the shape [`margins_are_paper`] is about.
    fn page_of(w: usize, h: usize, top: usize, bottom: usize) -> Vec<u8> {
        let mut page = vec![0xffu8; w * h];
        for y in top..bottom {
            for x in 0..w {
                page[y * w + x] = ((y * 7 + x * 3) % 256) as u8;
            }
        }
        page
    }

    /// The three passes, written out: the levels, the widen, and the
    /// composite's own arithmetic for a full-surface image drawn at 0,0
    /// unscaled.
    ///
    /// The third is `Rgb565Pixel::from_rgb` and not a guess at it: the module
    /// note in `libra2-reader/src/view.rs` names the three shifts and the two
    /// ors, and `grey::to_rgb565` is the same five operations, which
    /// `paper_and_ink_survive_exactly` in that file holds.
    fn the_three_passes(page: &mut [u8], frame: &mut [Rgb565Pixel], stride: usize) {
        grey::quantise_body(page);
        let mut rgb = vec![0u8; page.len() * 3];
        for (px, level) in rgb.chunks_exact_mut(3).zip(page.iter()) {
            px[0] = *level;
            px[1] = *level;
            px[2] = *level;
        }
        for (i, px) in rgb.chunks_exact(3).enumerate() {
            let _ = stride;
            frame[i] = Rgb565Pixel(grey::to_rgb565(px[1]));
        }
    }

    #[test]
    fn the_fused_pass_and_the_three_passes_leave_the_same_frame_and_the_same_page() {
        // The two surfaces this port draws on, and the box the shipping
        // settings put on each of them.
        for (w, h) in [(1264usize, 1680usize), (1404, 1872), (1680, 1264)] {
            let g = Geom::new(w, h);
            for bands in [
                Bands { header: true, footer: true },
                Bands { header: false, footer: true },
                Bands { header: true, footer: false },
                Bands { header: false, footer: false },
            ] {
                for vertical in [Vertical::Kobo, Vertical::Compact] {
                    let (top, bottom) = rows(&g, bands, vertical);
                    let page = page_of(w, h, top, bottom);
                    assert!(
                        margins_are_paper(&page, w, top, bottom),
                        "{w}x{h} {bands:?} {vertical:?}: the fixture is not the shape the \
                         test is about"
                    );

                    let mut slow_page = page.clone();
                    let mut slow = vec![Rgb565Pixel(0); w * h];
                    the_three_passes(&mut slow_page, &mut slow, w);

                    // The fused frame starts from the frame the LAST turn
                    // left, which for the margin is the same paper, and for
                    // the box is the previous page. Noise in the box is what
                    // catches a pass that does not cover it.
                    let mut fast_page = page.clone();
                    let mut fast = vec![Rgb565Pixel(0); w * h];
                    for y in 0..h {
                        for x in 0..w {
                            fast[y * w + x] = if y < top || y >= bottom {
                                Rgb565Pixel(grey::TABLE[255])
                            } else {
                                Rgb565Pixel(((y * 31 + x * 17) % 65536) as u16)
                            };
                        }
                    }
                    fuse(&mut fast_page, &mut fast, w, top, bottom);

                    assert_eq!(
                        fast, slow,
                        "{w}x{h} {bands:?} {vertical:?}: the fused frame is not the \
                         composite's frame"
                    );
                    assert_eq!(
                        fast_page, slow_page,
                        "{w}x{h} {bands:?} {vertical:?}: the fused pass did not leave the \
                         page on the body's own eight levels"
                    );
                }
            }
        }
    }

    #[test]
    fn a_margin_that_is_not_paper_is_said_to_be_not_paper() {
        let (w, h) = (64usize, 32usize);
        let (top, bottom) = (4usize, 28usize);
        let mut page = page_of(w, h, top, bottom);
        assert!(margins_are_paper(&page, w, top, bottom));
        // One byte of ink in the head, and one in the foot, each on its own.
        page[3 * w + 17] = 0xfe;
        assert!(!margins_are_paper(&page, w, top, bottom));
        page[3 * w + 17] = 0xff;
        page[(h - 1) * w] = 0;
        assert!(!margins_are_paper(&page, w, top, bottom));
        // And the degenerate calls no caller should make.
        assert!(!margins_are_paper(&page, 0, top, bottom));
        assert!(margins_are_paper(&[], 8, 0, 0));
    }

    #[test]
    fn the_fused_pass_touches_nothing_outside_its_own_rows() {
        let (w, h) = (64usize, 32usize);
        let (top, bottom) = (4usize, 28usize);
        let mut page = page_of(w, h, top, bottom);
        let was = page.clone();
        let mut frame = vec![Rgb565Pixel(0xbeef); w * h];
        fuse(&mut page, &mut frame, w, top, bottom);
        for y in 0..h {
            for x in 0..w {
                let i = y * w + x;
                if y < top || y >= bottom {
                    assert_eq!(frame[i].0, 0xbeef, "the pass reached {x},{y}");
                    assert_eq!(page[i], was[i], "the pass reached the page at {x},{y}");
                } else {
                    assert_eq!(frame[i].0, grey::FUSED[was[i] as usize]);
                    assert_eq!(page[i], grey::BODY_TABLE[was[i] as usize]);
                }
            }
        }
        // Rows the buffers do not have, a stride of nothing, and a box the
        // wrong way up: clamped, and nothing written.
        fuse(&mut page, &mut frame, w, 0, h + 99);
        fuse(&mut page, &mut frame, 0, top, bottom);
        fuse(&mut page, &mut frame, w, bottom, top);
    }

    /// What a bare page turn pays for its pixels, each way, on this machine.
    ///
    /// RAM TO RAM AND SAID AS SUCH, which is the rule the two benchmarks in
    /// `libra2-ui/src/fb.rs` are written under and for the same reason:
    /// neither number is the device's, and what the pair is worth is the shape
    /// - three passes over the surface against one - and the ratio between
    /// them. The device's own figures are the turn line's `greys` and
    /// `composite` spans, on the bench.
    #[test]
    fn bench_the_fused_turn_against_the_three_passes() {
        // This board: 1404x1872 portrait, the shipping bands and the Kobo box.
        let (w, h) = (1404usize, 1872usize);
        let g = Geom::new(w, h);
        let (top, bottom) = rows(&g, Bands::default(), Vertical::Kobo);
        let page = page_of(w, h, top, bottom);
        let mut frame = vec![Rgb565Pixel(0); w * h];

        // BLACK BOXES ROUND EVERY ONE OF THEM, and they are not decoration:
        // without them the optimiser sees that the widen feeds only the
        // composite and the composite writes only pixels the fused pass then
        // overwrites, and both passes measure 0.00 ms because neither happens.
        // The device's compiler would be just as entitled and the device's
        // renderer is not.
        use std::hint::black_box;
        let runs = 15;
        let mut levels_best = std::time::Duration::MAX;
        let mut widen_best = std::time::Duration::MAX;
        let mut composite_best = std::time::Duration::MAX;
        let mut fused_best = std::time::Duration::MAX;
        let mut rgb = vec![0u8; w * h * 3];
        for _ in 0..runs {
            let mut slow = page.clone();
            let t = std::time::Instant::now();
            grey::quantise_body(black_box(&mut slow));
            levels_best = levels_best.min(t.elapsed());
            black_box(&slow);

            let t = std::time::Instant::now();
            for (px, level) in black_box(&mut rgb).chunks_exact_mut(3).zip(slow.iter()) {
                px[0] = *level;
                px[1] = *level;
                px[2] = *level;
            }
            widen_best = widen_best.min(t.elapsed());
            black_box(&rgb);

            // The composite's own arithmetic over the whole surface, which is
            // what the renderer does for a full-surface image at 0,0 with
            // nothing over it. It is the FLOOR of that pass and not the whole
            // of it: the renderer also walks its scene and its damage, which
            // is why the turn line's own `composite` span is the number to
            // read and this is only the shape.
            let t = std::time::Instant::now();
            for (i, px) in black_box(&rgb).chunks_exact(3).enumerate() {
                frame[i] = Rgb565Pixel(grey::to_rgb565(px[1]));
            }
            composite_best = composite_best.min(t.elapsed());
            black_box(&frame);

            let mut fast = page.clone();
            let t = std::time::Instant::now();
            fuse(black_box(&mut fast), black_box(&mut frame), w, top, bottom);
            fused_best = fused_best.min(t.elapsed());
            black_box(&fast);
            black_box(&frame);
        }

        let ms = |d: std::time::Duration| d.as_secs_f64() * 1000.0;
        println!(
            "\n\
             a bare turn, one {w}x{h} surface, best of {runs}.\n\
             \n\
             \x20 levels     BODY_TABLE over the page              {:.2} ms\n\
             \x20 widen      one byte out as three                 {:.2} ms\n\
             \x20 composite  three bytes back to one word          {:.2} ms\n\
             \x20 the three  together                              {:.2} ms\n\
             \x20 fused      FUSED over the box, in one pass       {:.2} ms\n\
             \n\
             \x20 The three walk all {} pixels of the surface; the fused pass\n\
             \x20 walks rows {top}..{bottom}, which is {} of them.\n\
             \x20 RAM to RAM on the build machine, not the device.\n",
            ms(levels_best),
            ms(widen_best),
            ms(composite_best),
            ms(levels_best + widen_best + composite_best),
            ms(fused_best),
            w * h,
            (bottom - top) * w,
        );
    }
}
