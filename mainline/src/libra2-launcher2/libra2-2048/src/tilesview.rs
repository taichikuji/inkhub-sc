//! The 2048 app's window, published (round 41b).
//!
//! The half of `libra2-2048/src/lib.rs` that turns a [`crate::tilesgame::Game`] and a
//! [`crate::tileslayout::Layout`] into the properties `ui/2048.slint` draws.
//! `libra2-calculator/src/calcview.rs`'s own arrangement and its reason.

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use slint::Model;

use crate::{fb, refresh, tilesboard as board, tilesgame as game, tileslayout as layout,
    tilesui, twotone};

/// No cap is under a finger.
pub const NONE: i32 = -1;

/// How many digits a number may have before it is set smaller.
///
/// THREE. `ui/2048.slint` carries two literal font sizes and picks between
/// them on this boolean, for round 41a's own reason: the software renderer
/// bakes glyphs at the sizes it can FOLD out of a font-size binding, so a size
/// arriving as a property folds to nothing at all. Three digits is 512, which
/// is the last tile that fits the big size in the narrower of the two squares.
pub const BIG_DIGITS: usize = 3;

/// The tiles, as this root's generated struct.
pub fn tiles(l: &layout::Layout, g: &game::Game) -> Vec<tilesui::Tile> {
    (0..layout::TILES)
        .map(|i| {
            let cell = l.tile_rect(i);
            let v = g.board.at(i);
            let value = if v == 0 { String::new() } else { v.to_string() };
            tilesui::Tile {
                x: cell.x as f32,
                y: cell.y as f32,
                w: cell.w as f32,
                h: cell.h as f32,
                small: value.len() > BIG_DIGITS,
                value: value.into(),
                reversed: v >= board::REVERSED_FROM,
            }
        })
        .collect()
}

/// The one control, as this root's generated `KeyCap`.
pub fn key_caps(caps: &[layout::Cap], pressed: i32) -> Vec<tilesui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| tilesui::KeyCap {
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
            locked: false,
            pressed: i as i32 == pressed,
        })
        .collect()
}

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

/// The two score lines, composed HERE and not in the .slint, so there is one
/// place the word in front of the number is spelled.
pub fn score_line(g: &game::Game) -> String {
    format!("Score {}", g.score)
}

pub fn best_line(g: &game::Game) -> String {
    format!("Best {}", g.best)
}

/// Put the page's shape on the window.
pub fn publish_page(win: &tilesui::TilesWindow, l: &layout::Layout) {
    win.set_surface_w(l.w as f32);
    win.set_surface_h(l.h as f32);
    win.set_board_x(l.board_x as f32);
    win.set_board_y(l.board_y as f32);
    win.set_board_side((l.cell * 4) as f32);
    win.set_score_x(l.score.x as f32);
    win.set_score_y(l.score.y as f32);
    win.set_score_w(l.score.w as f32);
    win.set_score_h(l.score.h as f32);
    win.set_best_x(l.best.x as f32);
    win.set_best_y(l.best.y as f32);
    win.set_best_w(l.best.w as f32);
    win.set_best_h(l.best.h as f32);
    win.set_message_x(l.message.x as f32);
    win.set_message_y(l.message.y as f32);
    win.set_message_w(l.message.w as f32);
    win.set_message_h(l.message.h as f32);
}

/// Put the game on the window.
pub fn publish(win: &tilesui::TilesWindow, l: &layout::Layout, g: &game::Game, down: i32) {
    sync!(win, get_tiles, set_tiles, tiles(l, g));
    sync!(win, get_caps, set_caps, key_caps(&l.caps, down));
    win.set_score(score_line(g).into());
    win.set_best(best_line(g).into());
    win.set_message(g.message().into());
}

/// Which cap is under a finger right now.
pub fn press_caps(win: &tilesui::TilesWindow, l: &layout::Layout, down: i32) {
    sync!(win, get_caps, set_caps, key_caps(&l.caps, down));
}

/// Render the scene and put what changed on the glass, in ONE update.
///
/// `libra2-calculator/src/calcview.rs::draw`, word for word and deliberately. It is the
/// call `libra2-hittest/src/main.rs` counts to hold this app to one partial update per
/// move, which is the brief's own promise for 2048.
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
        // Sleep artwork may cover unchanged pixels too.
        if refresh.flashes() {
            paint.frame(frame, lw);
        }
    });
}
