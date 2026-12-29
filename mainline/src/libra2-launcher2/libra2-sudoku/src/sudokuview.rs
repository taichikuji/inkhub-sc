//! The Sudoku app's window, published (round 41b).
//!
//! The half of `libra2-sudoku/src/lib.rs` that turns a [`crate::sudokugame::Game`]
//! and a [`crate::sudokulayout::Layout`] into the properties
//! `ui/sudoku.slint` draws. `libra2-calculator/src/calcview.rs`'s own arrangement and its
//! reason: `libra2-hittest/src/main.rs` taps this window through these rectangles and
//! `libra2-preview/src/main.rs` shoots it, so three programs draw one screen.

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use slint::Model;

use crate::{fb, refresh, sudokugame as game, sudokugrid as grid, sudokulayout as layout,
    sudokuui, twotone};

/// No cell is chosen and no cap is under a finger.
pub const NONE: i32 = -1;

/// The cells, as this root's generated struct.
pub fn grid_cells(l: &layout::Layout, g: &game::Game) -> Vec<sudokuui::GridCell> {
    let wrong = g.wrong();
    (0..grid::CELLS)
        .map(|i| {
            let cell = l.cell_rect(i);
            let hit = l.cell_target(i);
            let v = g.at(i);
            let marks = g.marks(i);
            let has = |d: u8| marks & (1 << (d - 1)) != 0;
            sudokuui::GridCell {
                x: cell.x as f32,
                y: cell.y as f32,
                w: cell.w as f32,
                h: cell.h as f32,
                hx: hit.x as f32,
                hy: hit.y as f32,
                hw: hit.w as f32,
                hh: hit.h as f32,
                digit: if v == 0 { String::new() } else { v.to_string() }.into(),
                given: g.is_given(i),
                selected: g.selected == Some(i),
                wrong: wrong.contains(&i),
                // NINE FIELDS AND NOT A MASK, because a .slint reads a model
                // field and does no arithmetic on one. `ui/sudoku.slint` says
                // why at length.
                m1: has(1),
                m2: has(2),
                m3: has(3),
                m4: has(4),
                m5: has(5),
                m6: has(6),
                m7: has(7),
                m8: has(8),
                m9: has(9),
            }
        })
        .collect()
}

/// The nine digits and the five controls, as this root's generated `KeyCap`.
///
/// `libra2-calculator/src/calcview.rs::key_caps`'s note applies word for word: the seven
/// Slint roots each generate their own `KeyCap`, and the FIELDS are
/// `ui/keyboard.slint`'s in all of them.
pub fn key_caps(caps: &[layout::Cap], pressed: i32) -> Vec<sudokuui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| sudokuui::KeyCap {
            x: c.x as f32,
            y: c.y as f32,
            w: c.w as f32,
            h: c.h as f32,
            hx: c.hx as f32,
            hy: c.hy as f32,
            hw: c.hw as f32,
            hh: c.hh as f32,
            label: c.label.as_str().into(),
            glyph: crate::keyboard::GLYPH_NONE,
            filled: c.filled,
            // The pencil is a modifier that is ON rather than one that is
            // LATCHED: there is nothing here that lasts for one press only, so
            // the board's second mark has nothing to say and is not drawn.
            locked: false,
            pressed: i as i32 == pressed,
        })
        .collect()
}

/// Hand a repeater its rows, and hand it a NEW MODEL only when it has to have
/// one. `libra2-calculator/src/calcview.rs`'s macro and its measurement, which matter
/// more over 81 cells than over 24 keys.
macro_rules! sync {
    ($win:expr, $get:ident, $set:ident, $fresh:expr) => {{
        let fresh = $fresh;
        let showing = $win.$get();
        if showing.row_count() != fresh.len() {
            $win.$set(Rc::new(slint::VecModel::from(fresh)).into());
        } else {
            for (i, row) in fresh.into_iter().enumerate() {
                if showing.row_data(i).as_ref() != Some(&row) {
                    showing.set_row_data(i, row);
                }
            }
        }
    }};
}

/// Put the page's shape on the window. Called once on entry and again on a
/// turn, and nowhere else.
pub fn publish_page(win: &sudokuui::SudokuWindow, l: &layout::Layout) {
    win.set_surface_w(l.w as f32);
    win.set_surface_h(l.h as f32);
    win.set_grid_x(l.grid_x as f32);
    win.set_grid_y(l.grid_y as f32);
    win.set_grid_cell(l.cell as f32);
    win.set_message_x(l.message.x as f32);
    win.set_message_y(l.message.y as f32);
    win.set_message_w(l.message.w as f32);
    win.set_message_h(l.message.h as f32);
}

/// Put the puzzle on the window.
pub fn publish(win: &sudokuui::SudokuWindow, l: &layout::Layout, g: &game::Game, down: i32) {
    sync!(win, get_cells, set_cells, grid_cells(l, g));
    sync!(win, get_caps, set_caps, key_caps(&l.caps, down));
    win.set_message(g.message().into());
}

/// Which cap is under a finger right now.
pub fn press_caps(win: &sudokuui::SudokuWindow, l: &layout::Layout, down: i32) {
    sync!(win, get_caps, set_caps, key_caps(&l.caps, down));
}

/// Render the scene and put what changed on the glass, in ONE update.
///
/// `libra2-calculator/src/calcview.rs::draw`, word for word and deliberately.
pub fn draw(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut [Rgb565Pixel],
    lw: usize,
    reason: refresh::Reason,
) {
    let refresh = refresh::for_reason(reason);
    panel.paint(refresh, |paint| {
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            let region = renderer.render(frame, lw);
            for (origin, size) in region.iter() {
                let x0 = origin.x.max(0) as usize;
                let y0 = origin.y.max(0) as usize;
                paint.rect_quantised(
                    frame,
                    lw,
                    x0,
                    y0,
                    size.width as usize,
                    size.height as usize,
                    twotone::Quantise::Off,
                );
            }
        });
        // Restore unchanged pixels covered by sleep artwork too.
        if refresh.flashes() {
            paint.frame(frame, lw);
        }
    });
}
