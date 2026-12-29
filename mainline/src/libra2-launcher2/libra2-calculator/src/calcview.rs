//! The Calculator's window, published (round 41a).
//!
//! The half of `libra2-calculator/src/lib.rs` that turns a [`crate::calcengine::Calc`]
//! and a [`crate::calcpad::Pad`] into the properties `ui/calculator.slint`
//! draws.
//!
//! # Why it is a module and not part of the binary
//!
//! `libra2-files/src/view.rs`'s own rule: a hit test that built its own screen would
//! prove a chain the app does not use. `libra2-hittest/src/main.rs` taps the window
//! this module publishes, through the key rectangles this module handed it, so
//! a key that moves moves the tap with it; `libra2-preview/src/main.rs` shoots the same
//! window. Three programs, one screen.
//!
//! Nothing here decides anything. `engine.rs` owns the arithmetic and `pad.rs`
//! owns the geometry; this hands the window a finished screen.

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use slint::Model;

use crate::{calcengine as engine, calcpad as pad, calcui, fb, refresh, twotone};

/// No key is under a finger. `libra2-launcher/src/board.rs::CLEAR` for the board; this is the
/// same idea and the same value, and it is spelled here because the pad is not
/// the board and must not have to declare a keyboard constant to say "none".
pub const NO_KEY: i32 = -1;

/// The keys, as this root's generated struct.
///
/// `libra2-launcher/src/board.rs` does the same for the launcher and `libra2-files/src/view.rs` for
/// the Files app, and neither can be reused: the four Slint roots each
/// generate their own `KeyCap`, so a cap built for one is not the type another
/// takes. The FIELDS are `ui/keyboard.slint`'s in all four, which is the thing
/// that must not be said twice, and it is not.
///
/// `locked` is always false. A calculator has no modifier that latches, and
/// the field is the board's, so it is answered rather than removed.
pub fn key_caps(caps: &[pad::Cap], pressed: i32) -> Vec<calcui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| calcui::KeyCap {
            x: c.x as f32,
            y: c.y as f32,
            w: c.w as f32,
            h: c.h as f32,
            hx: c.hx as f32,
            hy: c.hy as f32,
            hw: c.hw as f32,
            hh: c.hh as f32,
            label: c.label.as_str().into(),
            glyph: c.glyph,
            filled: c.filled,
            locked: false,
            pressed: i as i32 == pressed,
        })
        .collect()
}

/// Hand a repeater its rows, and hand it a NEW MODEL only when it has to have
/// one.
///
/// `libra2-files/src/view.rs` carries the measurement and the argument at length, and
/// it is the same one: `set_keys(Rc::new(..).into())` resets a repeater
/// wholesale however few rows differ, because Slint compares models by
/// identity. On a pad that is 24 keys redrawn for one key going down, which on
/// this panel is the whole band handed to the driver for a single press. Hold
/// the model, write the rows that moved, and a press dirties one key.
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

/// Put the pad on the window: the surface, the band's top and the keys.
///
/// Called once on entry and again on a turn, and nowhere else. The keys
/// themselves move only when the panel does.
pub fn publish_pad(win: &calcui::CalcWindow, p: &pad::Pad) {
    win.set_surface_w(p.w as f32);
    win.set_surface_h(p.h as f32);
    win.set_pad_top(p.top as f32);
    sync!(win, get_keys, set_keys, key_caps(&p.caps, NO_KEY));
}

/// Which key is under a finger right now.
///
/// ONE KEY AT A TIME AND IN THE MODEL, which is round 7k's own arrangement:
/// a `pressed` flag every key compared itself against would make a press
/// invalidate all 24, and the driver would be handed the band for one cap.
pub fn press_keys(win: &calcui::CalcWindow, p: &pad::Pad, down: i32) {
    sync!(win, get_keys, set_keys, key_caps(&p.caps, down));
}

/// Put the calculation on the window: the three lines and nothing else.
pub fn publish(win: &calcui::CalcWindow, c: &engine::Calc) {
    win.set_display(c.display().into());
    win.set_fault(c.is_fault());
    win.set_expression(c.expression().into());
    win.set_memory(c.memory_line().unwrap_or_default().into());
}

/// Render the scene and put what changed on the glass, in ONE update.
///
/// `libra2-files/src/view.rs::draw`, word for word and deliberately: this is what a
/// Slint app on this panel does, `libra2-hittest/src/main.rs` counts the updates the
/// driver is handed after a synthetic tap, and a second copy that differed
/// would be a second answer to how this device paints.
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
        // Sleep artwork may occupy every pixel, even when Slint only changed
        // one key. A full refresh must copy the entire retained buffer.
        if refresh.flashes() {
            paint.frame(frame, lw);
        }
    });
}
