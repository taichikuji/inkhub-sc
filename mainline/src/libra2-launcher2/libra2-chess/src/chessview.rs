//! The Chess app's window, published (round 41b).
//!
//! The half of `libra2-chess/src/lib.rs` that turns a [`crate::chessgame::Game`] and
//! a [`crate::chesslayout::Layout`] into the properties `ui/chess.slint`
//! draws.
//!
//! # Why it is a module and not part of the binary
//!
//! `libra2-calculator/src/calcview.rs`'s own rule: a hit test that built its own screen
//! would prove a chain the app does not use. `libra2-hittest/src/main.rs` taps the
//! window this module publishes, through the rectangles this module handed it,
//! so a square that moves moves the tap with it; `libra2-preview/src/main.rs` shoots
//! the same window. Three programs, one screen.
//!
//! Nothing here decides anything.

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use slint::Model;

use crate::{chessgame as game, chesslayout as layout, chessui, fb, refresh, twotone};

/// No square is picked up and no control is under a finger.
pub const NONE: i32 = -1;

/// The squares, as this root's generated struct.
pub fn board_squares(
    l: &layout::Layout,
    g: &game::Game,
    marked: (i32, i32),
) -> Vec<chessui::BoardSquare> {
    let selected = g.selected;
    let targets = g.targets();
    (0..64u8)
        .map(|sq| {
            let cell = l.square_rect(sq);
            let hit = l.square_target(sq);
            chessui::BoardSquare {
                x: cell.x as f32,
                y: cell.y as f32,
                w: cell.w as f32,
                h: cell.h as f32,
                hx: hit.x as f32,
                hy: hit.y as f32,
                hw: hit.w as f32,
                hh: hit.h as f32,
                piece: g
                    .position()
                    .at(sq)
                    .map(|p| p.glyph().to_string())
                    .unwrap_or_default()
                    .into(),
                dark: layout::is_dark(sq),
                selected: selected == Some(sq),
                target: targets.contains(&sq),
                marked: marked.0 == sq as i32 || marked.1 == sq as i32,
            }
        })
        .collect()
}

/// The controls, as this root's generated `KeyCap`.
///
/// `libra2-calculator/src/calcview.rs::key_caps`'s note applies word for word: the five
/// Slint roots each generate their own `KeyCap`, so a cap built for one is not
/// the type another takes. The FIELDS are `ui/keyboard.slint`'s in all of
/// them, which is the thing that must not be said twice, and it is not.
///
/// `glyph` is always `keyboard::GLYPH_NONE` and `locked` always false: a chess
/// control is a word, and no control here latches.
pub fn key_caps(caps: &[layout::Cap], pressed: i32) -> Vec<chessui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| chessui::KeyCap {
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

/// Hand a repeater its rows, and hand it a NEW MODEL only when it has to have
/// one.
///
/// `libra2-calculator/src/calcview.rs`'s macro and its measurement, which matter more
/// here than there: a chess board is 64 rows, and a piece picked up would
/// otherwise reset all 64 and hand the driver the whole board for one square.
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
pub fn publish_page(win: &chessui::ChessWindow, l: &layout::Layout) {
    win.set_surface_w(l.w as f32);
    win.set_surface_h(l.h as f32);
    win.set_board_x(l.board_x as f32);
    win.set_board_y(l.board_y as f32);
    win.set_board_side((l.square * 8) as f32);
    win.set_wide(l.controls_beside);
    win.set_message_x(l.message.x as f32);
    win.set_message_y(l.message.y as f32);
    win.set_message_w(l.message.w as f32);
    win.set_message_h(l.message.h as f32);
    win.set_moves_x(l.moves.x as f32);
    win.set_moves_y(l.moves.y as f32);
    win.set_moves_w(l.moves.w as f32);
    win.set_moves_h(l.moves.h as f32);
}

/// Put the game on the window: the board, the words and the controls.
pub fn publish(win: &chessui::ChessWindow, l: &layout::Layout, g: &game::Game, down: i32) {
    let marked = match g.last_move() {
        Some(m) => (m.from as i32, m.to as i32),
        None => (NONE, NONE),
    };
    sync!(win, get_squares, set_squares, board_squares(l, g, marked));
    sync!(win, get_controls, set_controls, key_caps(&l.controls, down));
    win.set_message(g.message().into());
    win.set_moves(crate::chesspaint::moves_line(g.notation()).into());
}

/// Which control is under a finger right now.
///
/// ONE AT A TIME AND IN THE MODEL, which is round 7k's own arrangement.
pub fn press_controls(win: &chessui::ChessWindow, l: &layout::Layout, down: i32) {
    sync!(win, get_controls, set_controls, key_caps(&l.controls, down));
}

/// Render the scene and put what changed on the glass, in ONE update.
///
/// `libra2-calculator/src/calcview.rs::draw`, word for word and deliberately: this is
/// what a Slint app on this panel does, `libra2-hittest/src/main.rs` counts the
/// updates the driver is handed after a synthetic tap, and a second copy that
/// differed would be a second answer to how this device paints.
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
        // A SCREEN CHANGE MUST REACH THE GLASS, which is `libra2-launcher/src/lib.rs`'s own
        // guard: a paint scope that blitted nothing sends nothing, and the
        // whole point of asking for a flash is that what is under it has to go.
        // Restore unchanged pixels covered by sleep artwork too.
        if refresh.flashes() {
            paint.frame(frame, lw);
        }
    });
}
