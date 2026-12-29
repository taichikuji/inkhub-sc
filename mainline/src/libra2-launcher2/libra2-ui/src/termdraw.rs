//! The terminal grid, rasterised straight into the render surface.
//!
//! # Why this is not a Slint element
//!
//! The brief's architecture was "rasterise the grid into a `SharedPixelBuffer`
//! and show it as one `slint::Image`, swapped per frame". That is the right
//! shape for a screen, and it is the wrong shape for THIS screen, for a reason
//! the brief itself supplies two paragraphs later: the refresh policy is per
//! damaged cell row.
//!
//! Slint's damage tracking is per ELEMENT. Assigning a new buffer to an Image
//! marks the whole Image dirty, so the renderer redraws all 1224x756 pixels of
//! the grid and hands back a damage rectangle covering every one of them. On
//! this panel that rectangle IS the refresh - nothing here issues an ioctl and
//! the driver resolves what was written (DEVIATIONS 235 and 238) - so one
//! echoed character would cost a whole-grid write and a whole-grid update,
//! which is the exact cost the damage policy exists to avoid.
//!
//! So the grid is drawn where Slint is not looking. The terminal page leaves
//! its middle empty, this module writes cells into the same `Rgb565` surface
//! Slint renders into, and main.rs blits the cell rectangles [`term::damage`]
//! produced. Under `RepaintBufferType::ReusedBuffer` the surface persists
//! between frames and the renderer only touches what its own scene dirtied, so
//! the two never fight over the same pixels - and when Slint DOES paint over
//! the grid, because a quick-settings card opened over it or the panel came
//! back from an app, main.rs sees the overlap in the render's own damage
//! region and redraws the whole grid. See DEVIATIONS 257.
//!
//! # The glyphs
//!
//! One bit per pixel, baked by build.rs from Droid Sans Mono at 29 px, hard
//! thresholded. No anti-aliasing, and not for want of a rasteriser: a grey
//! edge makes a cell rectangle more than two-level, and the driver's AUTO
//! resolves anything but a two-level rectangle to GC16. A crisp black-on-white
//! cell costs DU; the same cell with soft edges costs a full flashing
//! waveform, per character.

use slint::platform::software_renderer::Rgb565Pixel;

use crate::term::{Cell, Grid, Rect};

mod atlas {
    include!(concat!(env!("OUT_DIR"), "/glyph_atlas.rs"));
}

pub use atlas::{BASELINE, CELL_H, CELL_W, GLYPH_PX};

/// The left margin, in panel pixels.
///
/// 20, not Theme.margin's 64, and the trade is stated rather than hidden: at
/// 64 the grid would line up with every settings list on the device and hold
/// 63 columns; at 20 it holds 68, which is docs/terminal-survey.md's own
/// target and five more columns of `ls -l`. A terminal is a grid of characters
/// before it is a page, so the columns win. It is the same argument the
/// keyboard's own SIDE makes, and lands on almost the same number.
pub const GRID_LEFT: usize = 20;

/// The top of the grid, in panel pixels.
///
/// 280: 16 px under the page rule at Theme.head-rule-y, which is where a
/// settings page starts its first band.
pub const GRID_TOP: usize = 280;

pub const GRID_W: usize = crate::term::COLS as usize * CELL_W;
pub const GRID_H: usize = crate::term::ROWS as usize * CELL_H;

/// Where a cell rectangle lands on the page, in logical pixels: x, y, w, h.
pub fn pixels(r: Rect) -> (usize, usize, usize, usize) {
    pixels_at(r, (GRID_LEFT, GRID_TOP))
}

/// The same, on a grid whose top-left corner is somewhere else.
///
/// The constants above are the Kobo's, measured against its 1264 px panel.
/// A board that scales the shared UI puts the page rule and the keyboard
/// band somewhere else, so it works out its own origin with [`fit`] and
/// passes it here.
pub fn pixels_at(r: Rect, origin: (usize, usize)) -> (usize, usize, usize, usize) {
    (
        origin.0 + r.col0 as usize * CELL_W,
        origin.1 + r.row0 as usize * CELL_H,
        (r.col1 - r.col0) as usize * CELL_W,
        (r.row1 - r.row0) as usize * CELL_H,
    )
}

/// The whole grid, as a pixel rectangle. What main.rs watches for overlap.
pub fn area() -> (usize, usize, usize, usize) {
    (GRID_LEFT, GRID_TOP, GRID_W, GRID_H)
}

/// Where the grid goes on one board's panel, and how many cells fit in it.
///
/// # Why this is derived and not four more constants
///
/// [`GRID_LEFT`], [`GRID_TOP`], `term::COLS` and `term::ROWS` are all
/// derived numbers already: the margin is the bezel's, the top is 16 px
/// under the page rule, and the two counts are whole cells across the
/// panel and down to the keyboard band. What they are derived FROM is the
/// Kobo's 1264 by 1680 panel, and both reMarkables are 1404 by 1872 with
/// the shared UI scaled to fill.
///
/// So the same arithmetic is done again against the panel in front of it.
/// On the board the numbers were measured on this returns exactly them -
/// `the_design_board_gets_its_own_constants_back` is that assertion - and
/// on a bigger panel it returns a bigger grid rather than the Kobo's grid
/// in the corner of it. The cell itself never changes: the atlas is baked
/// one bit per pixel at 18 by 36 and a scaled glyph is a grey edge, which
/// costs a flashing waveform per character.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Fit {
    pub left: usize,
    pub top: usize,
    pub cols: u16,
    pub rows: u16,
}

impl Fit {
    /// The whole grid as one cell rectangle.
    pub fn whole(&self) -> Rect {
        Rect { row0: 0, col0: 0, row1: self.rows, col1: self.cols }
    }

    /// The grid's own pixel rectangle: x, y, w, h.
    pub fn area(&self) -> (usize, usize, usize, usize) {
        (
            self.left,
            self.top,
            self.cols as usize * CELL_W,
            self.rows as usize * CELL_H,
        )
    }

    /// How many rows a swipe pages by: one screen less two lines of
    /// overlap, which is `term::SCROLL_STEP`'s own rule.
    pub fn scroll_step(&self) -> usize {
        (self.rows as usize).saturating_sub(2).max(1)
    }
}

/// The grid for a panel `panel_w` pixels across, with the shared UI drawn
/// at `scale`.
///
/// `scale` is `inkhub_platform::ui_scale`: 1 on the board the screens were
/// drawn on and the ratio on a board that fills. The page rule and the
/// keyboard band move with it, so the margin, the top and the band are all
/// taken through it and the cells are counted in the room that is left.
pub fn fit(panel_w: usize, scale: f32) -> Fit {
    let at = |logical: usize| (logical as f32 * scale).round() as usize;
    let left = at(GRID_LEFT);
    let top = at(GRID_TOP);
    let band = at(crate::keyboard::STRIP_TOP.max(0) as usize);
    Fit {
        left,
        top,
        cols: ((panel_w.saturating_sub(2 * left)) / CELL_W).max(1) as u16,
        rows: ((band.saturating_sub(top)) / CELL_H).max(1) as u16,
    }
}

/// Is this rectangle worth putting on the panel?
///
/// docs/eink-prior-art.md's rule, carried over from the survey: a damage
/// rectangle with a side of one pixel or less is dropped, because the EPDC
/// pays a whole update for it and a one pixel line is not something a reader
/// can see change. The smallest rectangle this module can produce is one cell,
/// 18x36, so it never fires here - which is worth having as a check rather
/// than a comment, because the day someone draws a hairline into the grid it
/// will.
pub fn worth_blitting(w: usize, h: usize) -> bool {
    w > 1 && h > 1
}

/// The box drawn for a character the atlas has no glyph for: which cell rows
/// carry its top and bottom rules. Sized off the face's own ink rather than
/// the whole cell, so it sits on the line with the letters beside it.
const BOX_TOP: usize = BASELINE - 20;
const BOX_BOTTOM: usize = BASELINE - 1;

/// The atlas row for a character, or none if it is not in the set.
fn glyph(ch: char) -> Option<&'static [u32; CELL_H]> {
    let code = ch as u32;
    atlas::CODES.binary_search(&code).ok().map(|i| &atlas::ROWS[i])
}

/// Draw one rectangle of cells into `frame`.
///
/// `stride` is the surface's pixel width, and the rectangle is in CELLS. Every
/// pixel of every cell in it is written, ground included, so there is nothing
/// to clear first and no way for a shorter character to leave part of a longer
/// one behind.
pub fn draw(frame: &mut [Rgb565Pixel], stride: usize, grid: &Grid, r: Rect, dark: bool) {
    draw_at(frame, stride, grid, r, dark, (GRID_LEFT, GRID_TOP));
}

/// The same, on a grid whose top-left corner is somewhere else. See [`fit`].
pub fn draw_at(
    frame: &mut [Rgb565Pixel],
    stride: usize,
    grid: &Grid,
    r: Rect,
    dark: bool,
    origin: (usize, usize),
) {
    let paper = if dark { Rgb565Pixel(0x0000) } else { Rgb565Pixel(0xffff) };
    let ink = if dark { Rgb565Pixel(0xffff) } else { Rgb565Pixel(0x0000) };

    for row in r.row0..r.row1.min(grid.rows) {
        for col in r.col0..r.col1.min(grid.cols) {
            let cell = grid.at(row, col);
            cell_into(frame, stride, row, col, cell, paper, ink, origin);
        }
    }
}

/// Fill the whole grid area with paper. What a page entry and a restart start
/// from, so no part of whatever was underneath shows through a space.
pub fn clear(frame: &mut [Rgb565Pixel], stride: usize, dark: bool) {
    clear_at(frame, stride, dark, (GRID_LEFT, GRID_TOP, GRID_W, GRID_H));
}

/// The same, over a grid area worked out by [`fit`].
pub fn clear_at(
    frame: &mut [Rgb565Pixel],
    stride: usize,
    dark: bool,
    area: (usize, usize, usize, usize),
) {
    let paper = if dark { Rgb565Pixel(0x0000) } else { Rgb565Pixel(0xffff) };
    let (x, y0, w, h) = area;
    for y in y0..y0 + h {
        let base = y * stride + x;
        if base + w > frame.len() {
            return;
        }
        frame[base..base + w].fill(paper);
    }
}

#[allow(clippy::too_many_arguments)]
fn cell_into(
    frame: &mut [Rgb565Pixel],
    stride: usize,
    row: u16,
    col: u16,
    cell: Cell,
    paper: Rgb565Pixel,
    ink: Rgb565Pixel,
    origin: (usize, usize),
) {
    let x0 = origin.0 + col as usize * CELL_W;
    let y0 = origin.1 + row as usize * CELL_H;
    // Reverse video swaps the two, which is the whole of it: there is no
    // colour here to invert and none to lose.
    let (ground, mark) = if cell.inverse { (ink, paper) } else { (paper, ink) };

    // A character the atlas does not carry is drawn as a hollow box rather
    // than as a blank. The blank is what the rest of this project keeps
    // getting caught by - a glyph the font cannot draw renders as a hole and
    // nobody can tell it from a space - and a box says "something is here and
    // this device cannot show it", which is true and is what an xterm does.
    let bitmap = glyph(cell.ch);
    let tofu = bitmap.is_none() && cell.ch != ' ' && !cell.ch.is_control();
    // The underline sits two pixels under the baseline, which is where the
    // face's own metrics put it and is inside the cell at this size.
    let under = if cell.underline { Some((BASELINE + 2).min(CELL_H - 1)) } else { None };

    for gy in 0..CELL_H {
        let base = y0 + gy;
        let start = base * stride + x0;
        if start + CELL_W > frame.len() {
            return;
        }
        let bits = bitmap.map_or(0, |b| b[gy]);
        let row_is_underline = under == Some(gy);
        // The box: inset two pixels from each edge of the cell, so two of them
        // side by side read as two boxes rather than as a ladder.
        const IN: usize = 2;
        let box_top = tofu && gy == BOX_TOP;
        let box_bottom = tofu && gy == BOX_BOTTOM;
        let box_side = tofu && gy > BOX_TOP && gy < BOX_BOTTOM;
        for gx in 0..CELL_W {
            let on = if row_is_underline {
                true
            } else if box_top || box_bottom {
                (IN..CELL_W - IN).contains(&gx)
            } else if box_side {
                gx == IN || gx == CELL_W - IN - 1
            } else {
                bits & (1 << gx) != 0
            };
            frame[start + gx] = if on { mark } else { ground };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::{Grid, COLS, ROWS};

    fn surface() -> (Vec<Rgb565Pixel>, usize) {
        let stride = crate::keyboard::PANEL_W as usize;
        (vec![Rgb565Pixel(0x1234); stride * crate::keyboard::PANEL_H as usize], stride)
    }

    #[test]
    fn the_atlas_carries_every_character_the_keyboard_can_type() {
        // The same rule ui/app.slint's glyph-coverage block states for Slint,
        // held here for the grid: a character that can be typed, sent, and
        // echoed back must be one this module can draw. It went wrong on the
        // Slint side twice already.
        for def in crate::keyboard::layout(true) {
            for out in def.out.iter() {
                for ch in out.chars() {
                    assert!(
                        glyph(ch).is_some(),
                        "the board can type {ch:?} and the grid cannot draw it"
                    );
                }
            }
        }
    }

    #[test]
    fn a_character_puts_ink_on_paper_and_a_space_does_not() {
        let (mut frame, stride) = surface();
        let mut g = Grid::blank(ROWS, COLS);
        g.cells[0].ch = 'M';
        draw(&mut frame, stride, &g, Rect { row0: 0, col0: 0, row1: 1, col1: 2 }, false);

        let count = |cx: usize| {
            let mut n = 0;
            for y in 0..CELL_H {
                for x in 0..CELL_W {
                    let p = frame[(GRID_TOP + y) * stride + GRID_LEFT + cx * CELL_W + x];
                    if p.0 == 0x0000 {
                        n += 1;
                    }
                }
            }
            n
        };
        assert!(count(0) > 40, "an M is more than a smudge: {} px", count(0));
        assert_eq!(count(1), 0, "the space beside it is paper");
    }

    #[test]
    fn reverse_video_is_the_same_ink_the_other_way_round() {
        let (mut frame, stride) = surface();
        let mut g = Grid::blank(ROWS, COLS);
        g.cells[0].ch = 'M';
        let mut inv = g.clone();
        inv.cells[0].inverse = true;
        let one = Rect { row0: 0, col0: 0, row1: 1, col1: 1 };

        draw(&mut frame, stride, &g, one, false);
        let plain: Vec<u16> = (0..CELL_H)
            .flat_map(|y| {
                (0..CELL_W).map(move |x| (y, x))
            })
            .map(|(y, x)| frame[(GRID_TOP + y) * stride + GRID_LEFT + x].0)
            .collect();

        draw(&mut frame, stride, &inv, one, false);
        let reversed: Vec<u16> = (0..CELL_H)
            .flat_map(|y| (0..CELL_W).map(move |x| (y, x)))
            .map(|(y, x)| frame[(GRID_TOP + y) * stride + GRID_LEFT + x].0)
            .collect();

        assert_eq!(plain.len(), reversed.len());
        for (a, b) in plain.iter().zip(reversed.iter()) {
            assert_eq!(*a == 0x0000, *b == 0xffff, "every pixel swapped, and only swapped");
        }
    }

    #[test]
    fn only_two_levels_ever_reach_the_surface() {
        // The load-bearing property: a rectangle with a grey in it is resolved
        // to GC16 by the driver, so every cell this module writes has to be
        // pure black or pure white.
        let (mut frame, stride) = surface();
        let mut g = Grid::blank(ROWS, COLS);
        for (i, ch) in "gjWQ@#%_|".chars().enumerate() {
            g.cells[i].ch = ch;
            g.cells[COLS as usize + i].ch = ch;
            g.cells[COLS as usize + i].inverse = true;
            g.cells[2 * COLS as usize + i].ch = ch;
            g.cells[2 * COLS as usize + i].underline = true;
        }
        draw(&mut frame, stride, &g, Rect { row0: 0, col0: 0, row1: 3, col1: 12 }, false);
        for y in GRID_TOP..GRID_TOP + 3 * CELL_H {
            for x in GRID_LEFT..GRID_LEFT + 12 * CELL_W {
                let v = frame[y * stride + x].0;
                assert!(v == 0x0000 || v == 0xffff, "a grey at {x},{y}: {v:#06x}");
            }
        }
    }

    #[test]
    fn a_character_the_atlas_has_no_glyph_for_draws_a_box_rather_than_a_hole() {
        let (mut frame, stride) = surface();
        let mut g = Grid::blank(ROWS, COLS);
        g.cells[0].ch = '\u{2588}'; // a full block, which this face has not
        draw(&mut frame, stride, &g, Rect { row0: 0, col0: 0, row1: 1, col1: 1 }, false);
        let mut ink = 0;
        for y in 0..CELL_H {
            for x in 0..CELL_W {
                if frame[(GRID_TOP + y) * stride + GRID_LEFT + x].0 == 0x0000 {
                    ink += 1;
                }
            }
        }
        assert!(ink > 0, "an undrawable character must not render as a space");
    }

    #[test]
    fn every_cell_of_the_rectangle_is_written_ground_included() {
        let (mut frame, stride) = surface();
        let g = Grid::blank(ROWS, COLS);
        let r = Rect { row0: 2, col0: 3, row1: 4, col1: 7 };
        draw(&mut frame, stride, &g, r, false);
        let (px, py, pw, ph) = pixels(r);
        for y in py..py + ph {
            for x in px..px + pw {
                assert_eq!(frame[y * stride + x].0, 0xffff, "left unwritten at {x},{y}");
            }
        }
        // And nothing outside it was touched.
        assert_eq!(frame[(py - 1) * stride + px].0, 0x1234);
        assert_eq!(frame[py * stride + px - 1].0, 0x1234);
    }

    #[test]
    fn dark_mode_is_the_same_grid_the_other_way_up() {
        let (mut frame, stride) = surface();
        let mut g = Grid::blank(ROWS, COLS);
        g.cells[0].ch = 'M';
        draw(&mut frame, stride, &g, Rect { row0: 0, col0: 0, row1: 1, col1: 1 }, true);
        assert_eq!(frame[GRID_TOP * stride + GRID_LEFT].0, 0x0000, "the ground is ink");
    }

    #[test]
    fn a_cell_rectangle_is_always_big_enough_to_be_worth_a_refresh() {
        let (_, _, w, h) = pixels(Rect { row0: 0, col0: 0, row1: 1, col1: 1 });
        assert!(worth_blitting(w, h), "one cell is {w}x{h} and must survive the filter");
        assert!(!worth_blitting(1, 40));
        assert!(!worth_blitting(40, 1));
    }

    #[test]
    fn the_cell_the_atlas_baked_is_the_cell_the_page_was_laid_out_for() {
        // build.rs measures the face and fails the build if it does not fit;
        // this is the other half, that the numbers it emitted are the ones the
        // page geometry was worked out from.
        assert_eq!(CELL_W, 18);
        assert_eq!(CELL_H, 36);
        assert_eq!(GLYPH_PX, 29.0);
        assert_eq!(GRID_W, 1224);
        // 612, not the 756 it was before round 7h: the terminal key strip
        // takes one 120 px row off the top of the keyboard band and the grid
        // is the only thing on that page with room to give. See term::ROWS,
        // which derives the count, and DEVIATIONS 268.
        assert_eq!(GRID_H, 612);
        assert_eq!(GRID_TOP + GRID_H, 892);
    }

    #[test]
    fn the_design_board_gets_its_own_constants_back() {
        // `fit` is the arithmetic the four constants above were worked out
        // by, done again against whatever panel is in front of it. On the
        // Kobo, which is the panel they were measured on, it has to come
        // back with exactly them, or the reMarkable path and the Kobo path
        // are two different terminals.
        let kobo = fit(1264, 1.0);
        assert_eq!(kobo.left, GRID_LEFT);
        assert_eq!(kobo.top, GRID_TOP);
        assert_eq!(kobo.cols, crate::term::COLS);
        assert_eq!(kobo.rows, crate::term::ROWS);
        assert_eq!(kobo.area(), area());
        assert_eq!(kobo.scroll_step(), crate::term::SCROLL_STEP);
        assert_eq!(kobo.whole(),
            Rect { row0: 0, col0: 0, row1: crate::term::ROWS, col1: crate::term::COLS });
    }

    #[test]
    fn a_bigger_panel_gets_a_bigger_grid_and_the_same_cell() {
        // Both reMarkables: 1404 across, the shared UI scaled to fill from
        // the 1264 it was drawn at. The margin, the page rule and the
        // keyboard band all move with the scale; the cell does not, because
        // the atlas is one bit per pixel and a scaled glyph is a grey edge.
        let scale = 1404.0 / 1264.0;
        let rm = fit(1404, scale);
        assert_eq!(rm.left, (GRID_LEFT as f32 * scale).round() as usize);
        assert_eq!(rm.top, (GRID_TOP as f32 * scale).round() as usize);
        assert!(rm.cols > crate::term::COLS, "{} columns", rm.cols);
        assert!(rm.rows > crate::term::ROWS, "{} rows", rm.rows);
        // The grid fits inside the panel with its margin on both sides, and
        // it stops above the keyboard band rather than under it.
        let (x, y, w, h) = rm.area();
        assert!(x + w + rm.left <= 1404, "{x}+{w} runs into the right bezel");
        let band = (crate::keyboard::STRIP_TOP as f32 * scale).round() as usize;
        assert!(y + h <= band, "{y}+{h} runs into the keyboard at {band}");
        assert!(band - (y + h) < CELL_H, "a whole cell of paper is going spare");
        // AND THE FOUR NUMBERS BY NAME, because the record quotes them and a
        // record nothing checks drifts: docs/ports/remarkable-2.md, "the
        // Terminal". 22 in from each bezel, 311 down, 1022 at the keyboard.
        assert_eq!((rm.left, rm.top), (22, 311));
        assert_eq!((rm.cols, rm.rows), (75, 19), "the reMarkable grid");
    }

    #[test]
    fn a_grid_drawn_at_an_origin_lands_at_that_origin() {
        let (mut frame, stride) = surface();
        let mut g = Grid::blank(1, 1);
        g.cells[0].ch = 'M';
        let origin = (GRID_LEFT + 4 * CELL_W, GRID_TOP + 3 * CELL_H);
        draw_at(&mut frame, stride, &g, Rect { row0: 0, col0: 0, row1: 1, col1: 1 },
            false, origin);
        let ink = (0..CELL_H).any(|gy| {
            (0..CELL_W).any(|gx| frame[(origin.1 + gy) * stride + origin.0 + gx].0 == 0x0000)
        });
        assert!(ink, "the M is at the origin it was given");
        assert_eq!(pixels_at(Rect { row0: 3, col0: 4, row1: 4, col1: 5 },
            (GRID_LEFT, GRID_TOP)).0, origin.0);
        // And nothing was written where the Kobo's own origin is: the
        // fixture's own fill is still there.
        assert_eq!(frame[GRID_TOP * stride + GRID_LEFT].0, 0x1234);
    }
}
