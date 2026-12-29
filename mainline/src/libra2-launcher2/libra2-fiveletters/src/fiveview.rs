//! The Five letters app's window, published (round 41d).
//!
//! The half of `libra2-fiveletters/src/lib.rs` that turns a [`crate::fivegame::Game`],
//! a [`crate::fivelayout::Layout`] and the reader's own keyboard into the
//! properties `ui/fiveletters.slint` draws. `libra2-calculator/src/calcview.rs`'s own
//! arrangement and its reason.
//!
//! # The marks, and where each of the three is drawn
//!
//! A slot carries a number rather than three booleans, because the three are
//! exclusive and a slot with two of them set would be a picture nobody chose:
//! [`MARK_NONE`], [`MARK_MISS`], [`MARK_ELSEWHERE`], [`MARK_RIGHT`].
//!
//! THE KEYBOARD'S CAPS TAKE THE SAME MARKS, which is the brief's own
//! instruction, and they take them through the board's own drawing rather than
//! a second one: a letter in the right place is a FILLED cap, which is exactly
//! what `ui/keyboard.slint` already draws for the commit key and a latched
//! modifier. The letter that is somewhere else is the one mark that component
//! has no idea of, so this file publishes a RING for it: a rectangle the same
//! size as the cap, drawn over the band by `ui/fiveletters.slint` and by
//! nothing else. That is one new mark in one app rather than a new field on
//! the shared `KeyCap` and an edit to every screen in this tree that has a key
//! on it.

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use slint::Model;

use crate::{
    fivegame as game, fivelayout as layout, fivepaint as paint, fiveui, fb, keyboard, refresh,
    twotone,
};

/// No cap is under a finger.
pub const NONE: i32 = paint::NONE;

/// What a slot of the board carries. The .slint switches on these.
pub const MARK_NONE: i32 = 0;
pub const MARK_MISS: i32 = 1;
pub const MARK_ELSEWHERE: i32 = 2;
pub const MARK_RIGHT: i32 = 3;

/// One mark, as the number the .slint switches on.
pub fn mark_number(mark: game::Mark) -> i32 {
    match mark {
        game::Mark::Miss => MARK_MISS,
        game::Mark::Elsewhere => MARK_ELSEWHERE,
        game::Mark::Right => MARK_RIGHT,
    }
}

/// The board's thirty slots, as this root's generated struct.
pub fn slots(l: &layout::Layout, g: &game::Game) -> Vec<fiveui::Slot> {
    let rows = g.rows();
    let mut out = Vec::with_capacity(layout::SLOTS);
    for row in 0..game::GUESSES {
        for i in 0..crate::fivewords::LEN {
            let r = l.slot_rect(row * crate::fivewords::LEN + i);
            let (letter, mark) = match g.guesses.get(row) {
                Some(word) => (
                    word.chars().nth(i).map(|c| c.to_ascii_uppercase()).unwrap_or(' '),
                    mark_number(rows[row][i]),
                ),
                None if row == g.guesses.len() => (
                    g.typing.chars().nth(i).map(|c| c.to_ascii_uppercase()).unwrap_or(' '),
                    MARK_NONE,
                ),
                None => (' ', MARK_NONE),
            };
            out.push(fiveui::Slot {
                x: r.x as f32,
                y: r.y as f32,
                w: r.w as f32,
                h: r.h as f32,
                letter: if letter == ' ' {
                    slint::SharedString::new()
                } else {
                    letter.to_string().into()
                },
                mark,
                // A BOOLEAN AND NOT A SIZE. See `layout::SMALL_CELL`.
                small: l.cell < layout::SMALL_CELL,
            });
        }
    }
    out
}

/// The two controls, as this root's generated `KeyCap`.
pub fn key_caps(caps: &[layout::Cap], pressed: i32) -> Vec<fiveui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| fiveui::KeyCap {
            x: c.x as f32,
            y: c.y as f32,
            w: c.w as f32,
            h: c.h as f32,
            hx: c.hx as f32,
            hy: c.hy as f32,
            hw: c.hw as f32,
            hh: c.hh as f32,
            label: c.label.as_str().into(),
            glyph: keyboard::GLYPH_NONE,
            filled: c.filled,
            locked: false,
            pressed: i as i32 == pressed,
        })
        .collect()
}

/// The letter a keyboard cap types, if it types one.
///
/// One character and a letter: the mode keys say `#&+`, the commit key says
/// `Enter` and the arrows say nothing at all, and none of those is a letter of
/// the answer.
pub fn cap_letter(cap: &keyboard::Cap) -> Option<char> {
    let mut chars = cap.label.chars();
    let c = chars.next()?;
    if chars.next().is_some() || !c.is_ascii_alphabetic() {
        return None;
    }
    Some(c.to_ascii_lowercase())
}

/// The reader's own keyboard, with this game's marks on it.
pub fn keys(caps: &[keyboard::Cap], g: &game::Game, pressed: i32) -> Vec<fiveui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| {
            let right = cap_letter(c).and_then(|l| g.key_mark(l)) == Some(game::Mark::Right);
            fiveui::KeyCap {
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
                // A LETTER IN THE RIGHT PLACE IS A FILLED CAP, which is the
                // board's own mark for it and the one this component already
                // draws.
                filled: c.filled || right,
                locked: c.locked,
                pressed: i as i32 == pressed,
            }
        })
        .collect()
}

/// The rings over the caps whose letter is in the answer somewhere else.
///
/// The one mark `ui/keyboard.slint` has no idea of, published as rectangles of
/// its own so that no shared component has to grow a field for it.
pub fn rings(caps: &[keyboard::Cap], g: &game::Game) -> Vec<fiveui::Ring> {
    caps.iter()
        .filter(|c| cap_letter(c).and_then(|l| g.key_mark(l)) == Some(game::Mark::Elsewhere))
        .map(|c| fiveui::Ring {
            x: c.x as f32,
            y: c.y as f32,
            w: c.w as f32,
            h: c.h as f32,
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

/// Put the page's shape on the window.
pub fn publish_page(win: &fiveui::FiveWindow, l: &layout::Layout) {
    win.set_surface_w(l.w as f32);
    win.set_surface_h(l.h as f32);
    win.set_keyboard_top(l.keyboard_top as f32);
    win.set_note_x(l.note.x as f32);
    win.set_note_y(l.note.y as f32);
    win.set_note_w(l.note.w as f32);
    win.set_note_h(l.note.h as f32);
}

/// Put the round on the window.
pub fn publish(
    win: &fiveui::FiveWindow,
    l: &layout::Layout,
    keyboard_caps: &[keyboard::Cap],
    g: &game::Game,
    down: i32,
    key_down: i32,
) {
    sync!(win, get_slots, set_slots, slots(l, g));
    sync!(win, get_caps, set_caps, key_caps(&l.caps, down));
    sync!(win, get_keys, set_keys, keys(keyboard_caps, g, key_down));
    sync!(win, get_rings, set_rings, rings(keyboard_caps, g));
    // Set only if it changed, for `sync!`'s own reason: Slint's `Property::set`
    // marks its dependants dirty whether or not the value changed, and this
    // sentence is the width of the rail.
    let note = g.message();
    if win.get_note().as_str() != note.as_str() {
        win.set_note(note.into());
    }
}

/// Render the scene and put what changed on the glass, in ONE update.
///
/// `libra2-calculator/src/calcview.rs::draw`, word for word and deliberately, down to the
/// `Quantise::Off`: this app is typed on rather than animated, a keystroke is
/// one slot and one cap, and the greys the sentence and the board's rules are
/// drawn with are worth having. The Blocks app beside it is the one screen in
/// this round that needs the fast waveform, and it is the one with something
/// moving on it five times a second.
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
