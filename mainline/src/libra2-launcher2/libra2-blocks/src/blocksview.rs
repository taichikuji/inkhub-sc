//! The Blocks app's window, published, and its two updates (round 41d).
//!
//! The half of `libra2-blocks/src/lib.rs` that turns a [`crate::blocksgame::Game`] and
//! a [`crate::blockslayout::Layout`] into the properties `ui/blocks.slint`
//! draws, plus the [`draw`] that puts them on the glass.
//!
//! # Why this file has a draw of its own rather than the Calculator's
//!
//! Every other app of ours paints once per pass, over the union of whatever
//! the renderer touched. This one cannot: the field must go down on the fast
//! two-level waveform and the panels beside it must not, and a single paint
//! scope carrying a piece of each would take the whole update off DU
//! (`libra2-ui/src/fb.rs`, `all_two_level`, which is deliberately conservative because
//! DU over a grey is the wrong picture).
//!
//! So a pass here CUTS the renderer's damage on the field's boundary
//! (`libra2-ui/src/twotone.rs::Zones::split`, which is the launcher's own machinery),
//! sorts the pieces into the ones inside the field and the ones outside it,
//! and paints each group in a scope of its own. A step of gravity touches only
//! the field and is therefore one DU partial; a line clear touches both and is
//! two updates, one of each; a new game is a flash over everything.

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use slint::Model;

use crate::{
    blocksboard as board, blocksgame as game, blockslayout as layout, blockspaint as paint,
    blocksui, fb, refresh, twotone,
};

/// No cap is under a finger.
pub const NONE: i32 = paint::NONE;

/// The field's two hundred cells, as this root's generated struct.
pub fn field_cells(l: &layout::Layout, g: &game::Game) -> Vec<blocksui::Cell> {
    let drawn = paint::drawn_field(g);
    let on: Vec<bool> = drawn.chars().map(|c| c == '#').collect();
    (0..layout::FIELD_CELLS)
        .map(|i| {
            let r = l.cell_rect(i);
            blocksui::Cell {
                x: r.x as f32,
                y: r.y as f32,
                w: r.w as f32,
                h: r.h as f32,
                on: on.get(i).copied().unwrap_or(false),
            }
        })
        .collect()
}

/// One piece drawn in a preview panel, centred in it.
///
/// EMPTY IS EMPTY. A panel with nothing held in it publishes no cells at all
/// rather than four switched off, because a model of four off cells and a
/// model of none are the same picture and the shorter one is one less thing
/// for the comparison to be wrong about.
pub fn preview(l: &layout::Layout, panel: &layout::Box, piece: Option<board::Piece>) -> Vec<blocksui::Cell> {
    let Some(piece) = piece else { return Vec::new() };
    let cell = l.preview_cell(panel);
    let cells = piece.cells(0);
    let r0 = cells.iter().map(|c| c.0).min().unwrap_or(0);
    let r1 = cells.iter().map(|c| c.0).max().unwrap_or(0);
    let c0 = cells.iter().map(|c| c.1).min().unwrap_or(0);
    let c1 = cells.iter().map(|c| c.1).max().unwrap_or(0);
    let left = panel.x + (panel.w - (c1 - c0 + 1) * cell) / 2;
    let top = panel.y + (panel.h - (r1 - r0 + 1) * cell) / 2;
    cells
        .into_iter()
        .map(|(r, c)| blocksui::Cell {
            x: (left + (c - c0) * cell) as f32,
            y: (top + (r - r0) * cell) as f32,
            w: cell as f32,
            h: cell as f32,
            on: true,
        })
        .collect()
}

/// The six controls, as this root's generated `KeyCap`.
pub fn key_caps(caps: &[layout::Cap], pressed: i32, paused: bool) -> Vec<blocksui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| blocksui::KeyCap {
            x: c.x as f32,
            y: c.y as f32,
            w: c.w as f32,
            h: c.h as f32,
            hx: c.hx as f32,
            hy: c.hy as f32,
            hw: c.hw as f32,
            hh: c.hh as f32,
            label: layout::label_of(c.control, paused).as_str().into(),
            glyph: c.glyph,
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


/// Put a string on the window ONLY IF IT IS NOT THE ONE THAT IS THERE.
///
/// It is not an optimisation, it is the difference between one update and two.
/// Slint's `Property::set` marks its dependants dirty whether or not the value
/// changed, so a `set_score` with the same score on every pass would dirty the
/// score's Text, put its rectangle into the renderer's damage, and give a step
/// of gravity a SECOND update over a piece of the page outside the field.
/// `sync!` above already compares row by row for the same reason.
macro_rules! set_if {
    ($win:expr, $get:ident, $set:ident, $fresh:expr) => {{
        let fresh: String = $fresh;
        if $win.$get().as_str() != fresh.as_str() {
            $win.$set(fresh.into());
        }
    }};
}

/// The three numbers in the rail, composed HERE and not in the .slint, so
/// there is one place the word in front of each number is spelled.
pub fn score_line(g: &game::Game) -> String {
    format!("Score {}", g.score)
}

pub fn lines_line(g: &game::Game) -> String {
    format!("Lines {}", g.lines)
}

pub fn level_line(g: &game::Game) -> String {
    format!("Level {}\nBest {}", g.level(), g.best)
}

/// Put the page's shape on the window.
pub fn publish_page(win: &blocksui::BlocksWindow, l: &layout::Layout) {
    let f = l.field();
    win.set_surface_w(l.w as f32);
    win.set_surface_h(l.h as f32);
    win.set_field_x(f.x as f32);
    win.set_field_y(f.y as f32);
    win.set_field_w(f.w as f32);
    win.set_field_h(f.h as f32);

    win.set_hold_caption_x(l.hold_caption.x as f32);
    win.set_hold_caption_y(l.hold_caption.y as f32);
    win.set_hold_caption_w(l.hold_caption.w as f32);
    win.set_hold_caption_h(l.hold_caption.h as f32);

    win.set_hold_panel_x(l.hold_panel.x as f32);
    win.set_hold_panel_y(l.hold_panel.y as f32);
    win.set_hold_panel_w(l.hold_panel.w as f32);
    win.set_hold_panel_h(l.hold_panel.h as f32);

    win.set_next_caption_x(l.next_caption.x as f32);
    win.set_next_caption_y(l.next_caption.y as f32);
    win.set_next_caption_w(l.next_caption.w as f32);
    win.set_next_caption_h(l.next_caption.h as f32);

    win.set_next_panel_x(l.next_panel.x as f32);
    win.set_next_panel_y(l.next_panel.y as f32);
    win.set_next_panel_w(l.next_panel.w as f32);
    win.set_next_panel_h(l.next_panel.h as f32);

    win.set_score_x(l.score.x as f32);
    win.set_score_y(l.score.y as f32);
    win.set_score_w(l.score.w as f32);
    win.set_score_h(l.score.h as f32);

    win.set_lines_x(l.lines.x as f32);
    win.set_lines_y(l.lines.y as f32);
    win.set_lines_w(l.lines.w as f32);
    win.set_lines_h(l.lines.h as f32);

    win.set_level_x(l.level.x as f32);
    win.set_level_y(l.level.y as f32);
    win.set_level_w(l.level.w as f32);
    win.set_level_h(l.level.h as f32);

    win.set_message_x(l.message.x as f32);
    win.set_message_y(l.message.y as f32);
    win.set_message_w(l.message.w as f32);
    win.set_message_h(l.message.h as f32);
}

/// Put the game on the window.
pub fn publish(win: &blocksui::BlocksWindow, l: &layout::Layout, g: &game::Game, down: i32) {
    sync!(win, get_cells, set_cells, field_cells(l, g));
    sync!(win, get_hold, set_hold, preview(l, &l.hold_panel, g.hold));
    sync!(
        win,
        get_next,
        set_next,
        preview(l, &l.next_panel, if g.over { None } else { Some(g.next) })
    );
    sync!(win, get_caps, set_caps, key_caps(&l.caps, down, g.paused));
    set_if!(win, get_score, set_score, score_line(g));
    set_if!(win, get_lines, set_lines, lines_line(g));
    set_if!(win, get_level, set_level, level_line(g));
    set_if!(win, get_message, set_message, g.message());
}

/// The two-tone zones of this screen: the field, and nothing else.
///
/// `twotone::for_page`'s question asked of this app, and it has one answer.
/// The field repaints five times a second at level 10 and is two levels by
/// construction; everything else on the page is ordinary greys that change
/// every few seconds, and quantising those would make the numbers beside the
/// field harder to read for nothing at all.
pub fn zones(l: &layout::Layout, mode: twotone::Quantise) -> twotone::Zones {
    let mut z = twotone::Zones::new(mode);
    z.add(l.field_zone());
    z
}

/// Render the scene and put what changed on the glass.
///
/// Returns how many updates the driver was handed and the marker of the last
/// of them, which is what the loop waits on before it sends another.
pub fn draw(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut [Rgb565Pixel],
    lw: usize,
    lh: usize,
    zones: &twotone::Zones,
    reason: refresh::Reason,
) -> (usize, Option<u32>) {
    let refresh = refresh::for_reason(reason);

    // The render happens OUTSIDE any paint scope, because nothing may reach
    // the panel until it is known which side of the field's boundary it is on.
    let mut touched: Vec<twotone::Rect> = Vec::new();
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        let region = renderer.render(frame, lw);
        for (origin, size) in region.iter() {
            // Clamped, not cast: a negative origin cast straight to usize is a
            // slice panic, and this binary aborts on panic.
            let x0 = origin.x.max(0) as usize;
            let y0 = origin.y.max(0) as usize;
            let x1 = (x0 + size.width.max(0) as usize).min(lw);
            let y1 = (y0 + size.height.max(0) as usize).min(lh);
            if x1 > x0 && y1 > y0 {
                touched.push((x0, y0, x1 - x0, y1 - y0));
            }
        }
    });

    if refresh.flashes() {
        // A flash drives every pixel of the panel, and every one of them had
        // better be the page that is up: the whole surface goes down rather
        // than the damage, exactly as the reader's own page change does.
        let marker = panel.paint(refresh, |p| p.frame(frame, lw));
        return (1, marker);
    }

    let mut inside: Vec<(twotone::Rect, twotone::Quantise)> = Vec::new();
    let mut outside: Vec<twotone::Rect> = Vec::new();
    for rect in &touched {
        for (piece, mode) in zones.split(*rect) {
            if mode == twotone::Quantise::Off {
                outside.push(piece);
            } else {
                inside.push((piece, mode));
            }
        }
    }

    let mut updates = 0;
    let mut marker = None;
    if !inside.is_empty() {
        let sent = panel.paint(refresh, |p| {
            for ((x, y, w, h), mode) in &inside {
                p.rect_quantised(frame, lw, *x, *y, *w, *h, *mode);
            }
        });
        if sent.is_some() {
            updates += 1;
            marker = sent;
        }
    }
    if !outside.is_empty() {
        let sent = panel.paint(refresh, |p| {
            for (x, y, w, h) in &outside {
                p.rect_quantised(frame, lw, *x, *y, *w, *h, twotone::Quantise::Off);
            }
        });
        if sent.is_some() {
            updates += 1;
            marker = sent;
        }
    }
    (updates, marker)
}

/// Settings pause play without resetting the board. Closing Light leaves Resume explicit.
pub fn open_light(win: &blocksui::BlocksWindow, game: &mut game::Game) {
    game.set_paused(true);
    win.set_light_open(true);
}
