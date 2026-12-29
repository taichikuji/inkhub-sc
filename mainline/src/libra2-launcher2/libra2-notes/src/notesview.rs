//! The Notes app's window, published (round 41c).
//!
//! The half of `libra2-notes/src/lib.rs` that turns a [`crate::notesapp::App`] into
//! the properties `ui/notes.slint` draws, and the geometry those properties
//! are placed on.
//!
//! # Why it is a module and not part of the binary
//!
//! `libra2-files/src/view.rs`'s own rule: a hit test that built its own screen would
//! prove a chain the app does not use. `libra2-hittest/src/main.rs` taps the window
//! this module publishes, through the placement this module put under the
//! finger, so a control that moves moves the tap with it; `libra2-preview/src/main.rs`
//! shoots the same window. Three programs, one screen.
//!
//! Nothing here decides anything. `libra2-notes/src/notesapp.rs` owns the state and
//! `libra2-notes/src/notestore.rs` owns the card; this hands the window a finished
//! screen.

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use slint::Model;

use crate::{fb, keyboard, notesapp as app, notesread as read, notesui, refresh, twotone};

/// The word on the rename sheet's commit key.
pub const COMMIT_RENAME: &str = "Rename";

/// And the word on it in the EDITOR, where the same key is a return.
///
/// ONE BOARD, TWO WORDS, and the word is what tells them apart. `Kind::Commit`
/// sends `Key::Return`, and what a focused input does with a return is what
/// that input is: the rename sheet's field turns it into `accepted`, and the
/// editor's multi-line input starts a new line. A key that said `Rename` over
/// a page of prose would be a key that promises the wrong thing, so the board
/// is built again when the word changes - which is exactly what the Terminal
/// page does with `Keyboard::with_strip` and for the same reason.
pub const COMMIT_NEWLINE: &str = "Return";

/// Which of the two the board should be carrying right now.
pub fn commit_word(sheet: &app::Sheet) -> &'static str {
    match sheet {
        app::Sheet::Rename { .. } => COMMIT_RENAME,
        app::Sheet::Title { .. } => "Save",
        _ => COMMIT_NEWLINE,
    }
}

/// The keyboard's rows, as this root's generated struct.
///
/// `libra2-launcher/src/board.rs` does the same for the launcher, `libra2-files/src/view.rs` for the
/// Files app and `libra2-calculator/src/calcview.rs` for the Calculator, and none can be
/// reused: the eight Slint roots each generate their own `KeyCap`, so a cap
/// built for one is not the type another takes. The FIELDS are
/// `libra2-ui/src/keyboard.rs`'s in all of them, which is the thing that must not be
/// said twice, and it is not.
pub fn key_caps(caps: &[keyboard::Cap], pressed: i32) -> Vec<notesui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| notesui::KeyCap {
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
            locked: c.locked,
            pressed: i as i32 == pressed,
        })
        .collect()
}

/// Hand a repeater its rows, and hand it a NEW MODEL only when it has to have
/// one.
///
/// `libra2-files/src/view.rs` carries the measurement and the argument at length, and
/// it is the same one: `set_rows(Rc::new(..).into())` resets a repeater
/// wholesale however few rows differ, because Slint compares models by
/// identity. On a keyboard that is forty six caps redrawn for one key going
/// down, which on this panel is the whole band handed to the driver for a
/// single keystroke. Hold the model, write the rows that moved, and a
/// keystroke dirties two caps.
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

/// Is the card under /mnt/onboard right now?
///
/// `/proc/mounts` and not the existence of the directory, for the reason
/// `libra2-ui/src/prefs.rs` gives at length: with the card gone that path is an ordinary
/// directory on p1 and every read of it succeeds, quietly, on the wrong
/// partition.
///
/// A HARNESS THAT WAS POINTED SOMEWHERE ELSE IS MOUNTED. `LIBRA2_NOTES_DIR` is
/// how the preview and the hit test are given a folder to work in, and a bench
/// with no card is not a device with no card.
pub fn card_is_mounted() -> bool {
    if libra2_ui::platform::storage::SharedStorage::from_env().notes.is_some() {
        return true;
    }
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    crate::sysfs::is_mounted(&mounts, crate::sysfs::BOOKS_MOUNT)
}

// ---------------------------------------------------------------------------
// where everything on the list goes, on whichever surface this is

/// Where the ellipsis at the end of the chip row sits.
pub fn over_at(sw: f32) -> (f32, f32) {
    (app::OVER_X + app::dx(sw), app::OVER_Y)
}

/// Where the notice line sits: one line above the foot of the surface.
pub fn notice_y(sh: f32) -> f32 {
    sh - 100.0
}

/// Where a row's own menu goes, and which way its pointer faces.
///
/// `libra2-launcher/src/library.rs`'s `menu_at`, which is the same box on the same panel: to
/// the right of the ellipsis with the pointer on the box's left edge for as
/// long as it fits, to the left with the pointer turned over when it does not,
/// held inside the page either way.
///
/// `slot` is the row's place on the page, which since round 41c-3 is its place
/// in the model: the New note row that used to be slot zero is gone, so the
/// first note of the page is the first row of it.
pub fn row_menu_at(slot: usize, sw: f32, sh: f32) -> (f32, f32, f32, i32, f32) {
    let anchor_y = app::LIST_TOP + (slot as f32 + 0.5) * app::LIST_ROW;
    let anchor_x = app::CONTENT_RIGHT + app::dx(sw) - app::VALUE_INSET;
    let w = app::MENU_W;
    let h = 2.0 * app::MENU_BORDER
        + 2.0 * app::MENU_PAD
        + app::RowAction::ALL.len() as f32 * app::MENU_ROW_H;
    let edge_right = app::EDGE_RIGHT + app::dx(sw);
    let right_of = anchor_x + app::DOTS_HALF + app::MENU_GAP;
    let (x, notch) = if right_of + w <= edge_right {
        (right_of, 2)
    } else {
        ((anchor_x - app::DOTS_HALF - app::MENU_GAP - w).max(app::EDGE), 3)
    };
    let y = (anchor_y - h / 2.0).clamp(app::STATUS_H, sh - h - app::MARGIN);
    (x, y, w, notch, (anchor_y - y).clamp(20.0, h - 20.0))
}

/// And where a box hung off the chip row goes: under the chip row with its
/// pointer on top, aligned to whatever opened it.
///
/// `libra2-launcher/src/library.rs`'s `drop_at`, with this list's own chip row. `right` says
/// the box is aligned to the page's right-hand edge rather than to the anchor,
/// which is what the overflow does and the chip does not.
pub fn drop_at(rows: usize, sw: f32, right: bool) -> (f32, f32, f32, i32, f32) {
    let dx = app::dx(sw);
    let w = app::MENU_W;
    let edge_right = app::EDGE_RIGHT + dx;
    let y = app::CHIP_Y + app::CHIP_H - app::MENU_BORDER;
    let points_at = if right {
        app::OVER_X + dx + app::DOTS_HALF
    } else {
        app::EDGE + 100.0
    };
    let x = if right { edge_right - w } else { app::EDGE };
    let x = x.min(edge_right - w).max(app::EDGE);
    let _ = rows;
    (x, y, w, 1, (points_at - x).clamp(20.0, w - 20.0))
}

/// Where the rename sheet's box goes on this surface.
///
/// THE BOARD IS UNDER IT AND THE BOARD MOVES WITH THE SURFACE. On the portrait
/// the keyboard starts at 1040 and Theme's own 300 leaves 270 px of air under
/// the box; on the landscape it starts at 624 and a box left at 300 would be
/// half covered by the keys. So the box is centred in whatever room there is
/// above the board, and on the portrait that is clamped back to the number
/// Theme has always used, so the sheet a reader knows does not move.
pub fn sheet_box_y(sh: f32, keyboard_top: f32) -> f32 {
    const RENAME_H: f32 = 470.0;
    const RENAME_Y: f32 = 300.0;
    if sh >= app::PAGE_H {
        return RENAME_Y;
    }
    ((keyboard_top - RENAME_H) / 2.0).max(0.0)
}

/// And where the delete confirmation's box goes: centred, which is where
/// Theme's own number puts it on the portrait to within twenty pixels.
pub fn confirm_box_y(sh: f32) -> f32 {
    const CONFIRM_H: f32 = 520.0;
    const CONFIRM_Y: f32 = 560.0;
    if sh >= app::PAGE_H {
        return CONFIRM_Y;
    }
    ((sh - CONFIRM_H) / 2.0).max(0.0)
}

// ---------------------------------------------------------------------------
// publishing

/// Push the whole of the app's state at the window.
///
/// IDEMPOTENT, and that is a property the loop depends on rather than a
/// nicety: publishing a state the window is already showing must dirty nothing
/// and therefore send the panel nothing. `libra2-hittest/src/main.rs` counts the
/// updates the driver is handed for a second publish of the same state, and
/// the answer has to be none.
///
/// IT DOES NOT PUBLISH THE NOTE BEING TYPED. `body` is a two-way property and
/// the window is the only copy of it while the editor is up; writing over it
/// here would throw away every character typed since the last pass.
/// [`open_editor`] is the one call that seeds it, and it is made once, when the
/// screen changes.
pub fn publish(win: &notesui::NotesWindow, a: &mut app::App, sw: f32, sh: f32) {
    // THE NOTE IS LAID OUT HERE AND NOWHERE ELSE, and it is laid out once per
    // surface rather than once per pass: `relayout` returns immediately when
    // the column has not changed, so a clock tick does not re-break every line
    // of a long note.
    a.relayout(sw);
    win.set_surface_w(sw);
    win.set_surface_h(sh);
    win.set_screen(a.screen.word().into());
    win.set_mounted(a.mounted);
    win.set_private_storage(a.private_storage);
    win.set_list_top(app::LIST_TOP);
    win.set_body_top(app::BODY_TOP);
    win.set_notice(a.notice.clone().into());
    win.set_notice_y(notice_y(sh));
    win.set_row_text_x(app::ROW_TEXT_X);
    win.set_editor_title(a.open_title.clone().into());
    win.set_read_word(app::READ_WORD.into());
    win.set_edit_word(app::EDIT_WORD.into());

    // --- the Read view --------------------------------------------------------
    //
    // The runs and the marks of THIS page, cut to it by `read::page` exactly
    // as the list's rows are cut to the list's page by Rust: the window is
    // handed a page and never a note.
    let starts = read::page_starts(&a.read_doc, read::page_h(sh));
    let page = a.read_page.min(starts.len().saturating_sub(1));
    let (runs, marks) = if a.screen == app::Screen::Read {
        read::page(&a.read_doc, &starts, page)
    } else {
        (Vec::new(), Vec::new())
    };
    sync!(
        win,
        get_read_runs,
        set_read_runs,
        runs.into_iter()
            .map(|r| notesui::ReadRun {
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
                face: r.face.index(),
                text: r.text.into(),
                underline: r.underline,
            })
            .collect::<Vec<_>>()
    );
    sync!(
        win,
        get_read_marks,
        set_read_marks,
        marks
            .into_iter()
            .map(|m| notesui::ReadMark {
                kind: m.kind.index(),
                x: m.x,
                y: m.y,
                w: m.w,
                h: m.h,
                line: m.line,
            })
            .collect::<Vec<_>>()
    );
    win.set_read_foot(if a.screen == app::Screen::Read {
        read::foot(page, starts.len()).into()
    } else {
        slint::SharedString::new()
    });
    win.set_read_foot_y(sh - read::COL_FOOT + 20.0);

    let (ox, oy) = over_at(sw);
    win.set_over_x(ox);
    win.set_over_y(oy);

    let (cx, thumb_x, track_y, track_h, up_y, down_y) = app::rail(sw, sh);
    win.set_rail_cx(cx);
    win.set_rail_thumb_x(thumb_x);
    win.set_rail_track_y(track_y);
    win.set_rail_track_h(track_h);
    win.set_rail_up_y(up_y);
    win.set_rail_down_y(down_y);

    sync!(
        win,
        get_rows,
        set_rows,
        a.page_notes(sh)
            .into_iter()
            .map(|(_, n)| notesui::NoteRow {
                title: n.title.clone().into(),
                line: n.line.clone().into(),
                modified: n.modified().into(),
            })
            .collect::<Vec<_>>()
    );
    win.set_page(a.page as i32);
    win.set_pages(a.pages(sh) as i32);
    win.set_sort(if a.mounted { app::SORT_LABEL.into() } else { slint::SharedString::new() });
    win.set_empty_head(app::EMPTY_HEAD.into());
    win.set_empty_line(if a.private_storage { "Create a note here. Notes and exported book highlights are saved on this device." } else { app::EMPTY_LINE }.into());

    // The menus. The box is placed by this module's own arithmetic and the
    // geometry - the pitch, the border, the pointer - is My Library's, because
    // there is one menu box in this UI.
    let per = app::slots(sh);
    let (rows, at) = match a.menu {
        app::Menu::None => (Vec::new(), None),
        app::Menu::Row(i) => {
            let rows: Vec<notesui::MenuRow> = app::RowAction::ALL
                .iter()
                .map(|r| notesui::MenuRow {
                    label: r.label().into(),
                    count: "".into(),
                    ticked: false,
                })
                .collect();
            let slot = i.saturating_sub(a.page * per);
            (rows, Some(row_menu_at(slot, sw, sh)))
        }
        app::Menu::Overflow => {
            let rows: Vec<notesui::MenuRow> = app::OVERFLOW_LABELS
                .iter()
                .map(|l| notesui::MenuRow {
                    label: (*l).into(),
                    count: "".into(),
                    ticked: false,
                })
                .collect();
            let n = rows.len();
            (rows, Some(drop_at(n, sw, true)))
        }
        app::Menu::Sort => {
            // ONE ROW, WITH THE TICK ON IT, which is My Apps' own answer to a
            // chip that has one order: a chooser that offered nothing to
            // choose would be worse than no chip, and a word in this register
            // that could not be pressed would be a dead control.
            let rows = vec![notesui::MenuRow {
                label: app::SORT_LABEL.into(),
                count: "".into(),
                ticked: true,
            }];
            (rows, Some(drop_at(1, sw, false)))
        }
    };
    win.set_menu(a.menu.word().into());
    win.set_menu_ticks(matches!(a.menu, app::Menu::Sort));
    sync!(win, get_menu_rows, set_menu_rows, rows);
    if let Some((x, y, w, notch, notch_at)) = at {
        win.set_menu_x(x);
        win.set_menu_y(y);
        win.set_menu_w(w);
        win.set_menu_notch(notch);
        win.set_menu_notch_at(notch_at);
    }

    // The sheets. Which one is up is `Sheet::kind`'s answer and not a second
    // spelling of it: the loop switches a page change on the same word this
    // line publishes, so a sheet added in one place and not the other could
    // not exist.
    win.set_sheet(a.sheet.kind().into());
    win.set_sheet_box_y(sheet_box_y(sh, win.get_keyboard_top()));
    win.set_confirm_box_y(confirm_box_y(sh));
    match &a.sheet {
        app::Sheet::None => {}
        app::Sheet::Title { .. } => {
            win.set_sheet_notice(a.sheet_notice.clone().into());
            win.set_sheet_caret(win.get_sheet_text().len() as i32);
        }
        app::Sheet::Rename { from, .. } => {
            win.set_sheet_notice(a.sheet_notice.clone().into());
            win.set_sheet_caret(crate::files::stem_bytes(from) as i32);
        }
        app::Sheet::Confirm { name, .. } => {
            win.set_sheet_name(name.clone().into());
        }
    }
}

/// Seed the editor with the note that has just been opened.
///
/// THE ONE PLACE `body` IS WRITTEN FROM RUST, and it is called once per note
/// rather than once per pass, for [`publish`]'s reason: the window is the only
/// copy of the text while the editor is up.
pub fn open_editor(win: &notesui::NotesWindow, text: &str) {
    let empty = crate::notestore::empty_note();
    let text = if text.is_empty() { empty.as_str() } else { text };
    let offset = crate::notestore::body_offset(text);
    win.set_document_prefix(text[..offset].into());
    win.set_body(text[offset..].into());
    let words = text[offset..].split_whitespace().count();
    win.set_save_status(format!("Saved · {words} {}", if words == 1 { "word" } else { "words" }).into());
}

/// What the reader has typed, which is the only copy of it.
pub fn typed(win: &notesui::NotesWindow) -> String {
    format!("{}{}", win.get_document_prefix(), win.get_body())
}

/// Put the board on the window, or put one key under a finger.
pub fn press_keys(win: &notesui::NotesWindow, caps: &[keyboard::Cap], down: i32) {
    sync!(win, get_keys, set_keys, key_caps(caps, down));
}

/// What the panel is owed, as the panel's own word for it.
///
/// [`app::Frame::None`] has no answer here on purpose: a pass that owes
/// nothing does not reach the panel at all, and a `Reason` for it would be a
/// refresh nobody asked for.
pub fn reason_for(frame: app::Frame) -> Option<refresh::Reason> {
    match frame {
        app::Frame::None => None,
        app::Frame::InPage => Some(refresh::Reason::InPage),
        app::Frame::Screen => Some(refresh::Reason::ScreenChange),
    }
}

/// The two-tone zones of whichever screen is up (round 41c-2).
///
/// `twotone::for_page`'s question, asked of this app: which parts of the page
/// repaint UNDER A FINGER and must therefore go down as two levels, so the
/// driver can be asked for DU - about 260 ms and no flash - instead of the
/// sixteen level mode.
///
/// TWO OF THEM, and both are that file's own criterion rather than a new one.
/// The keyboard band is the launcher's own zone, below the band's own rule for
/// the reason `twotone::for_page` gives at length: `grey-rule` thresholds to
/// paper, and a zone that started at the top of the band would quietly delete
/// the one line that separates the keys from the page. The editor's text box
/// is the FOCUSED TEXT FIELD, which is the third thing that file names, in the
/// same face at the same size the rename sheet's own field is quantised at -
/// it is just a page of them rather than one line.
///
/// The Read view is NOT a zone. Nothing on it repaints under a finger: it is
/// turned a page at a time and a page change is cleaned, so the greys the
/// headings and the body are drawn with are worth having there.
pub fn zones(
    a: &app::App,
    keyboard_top: f32,
    mode: twotone::Quantise,
    lw: usize,
    lh: usize,
) -> twotone::Zones {
    let mut z = twotone::Zones::new(mode);
    let board_up = a.screen == app::Screen::Editor
        || matches!(a.sheet, app::Sheet::Rename { .. } | app::Sheet::Title { .. });
    if board_up {
        let top = (keyboard_top as usize + 1).min(lh);
        z.add((0, top, lw, lh - top));
    }
    if matches!(a.sheet, app::Sheet::Rename { .. } | app::Sheet::Title { .. }) {
        // RenameSheet uses a centred 880px box, 40px inset, and its field at
        // y=140, height=96. Keep only the editable field in the fast region.
        let x = ((lw as f32 - 880.0) / 2.0 + 40.0).max(0.0) as usize;
        let y = (sheet_box_y(lh as f32, keyboard_top) + 140.0) as usize;
        z.add((x, y, 800.min(lw.saturating_sub(x)), 96.min(lh.saturating_sub(y))));
    }
    if a.screen == app::Screen::Editor {
        let x = app::BODY_X as usize;
        let y = app::BODY_TOP as usize;
        let h = (keyboard_top as usize).saturating_sub(y);
        z.add((x, y, lw.saturating_sub(2 * x), h));
    }
    z
}

/// Render the scene and put on the glass EXACTLY what changed.
///
/// # The 48 per cent, and what was really in it
///
/// Round 41c measured one keystroke at one update over 48 per cent of the
/// panel and called the number honest, which it was, and blamed it on the
/// union of the text box and a key cap 700 px apart, which was only half true.
/// The key cap is 157 by 100. THE TEXT BOX IS THE OTHER 47 PER CENT: Slint
/// invalidates an element WHOLE when anything in it changes, and the editor's
/// text box is the page's width by everything between the head rule and the
/// board. A letter typed into a page of prose damages a letter, and Slint has
/// no unit smaller than the box it is in to say so with.
///
/// So this keeps the surface it last put on the glass, renders into a second
/// one, and compares them over the rectangles the renderer says it touched.
/// What comes out is the rows that REALLY differ, folded into bands by
/// `app::bands`: for a keystroke, the line of type the letter landed on and
/// the key cap under the thumb, which measure about two per cent and five per
/// cent of the panel. Each band is one update, so a band inside the keyboard's
/// two-tone zone is driven with DU and a band of greys is not - which is why
/// there is a paint scope per band rather than one round all of them.
///
/// A PAGE CHANGE IS STILL THE WHOLE SURFACE, blitted and flashed, and it is
/// blitted whole rather than by its damage: the flash drives every pixel of
/// the panel and every one of them had better be the page that is up.
///
/// Returns how many updates the driver was handed and the marker of the last
/// of them, which is what the loop waits on before it sends another.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    window: &Rc<MinimalSoftwareWindow>,
    panel: &fb::Framebuffer,
    frame: &mut [Rgb565Pixel],
    last: &mut [Rgb565Pixel],
    lw: usize,
    lh: usize,
    zones: &twotone::Zones,
    reason: refresh::Reason,
) -> (usize, Option<u32>) {
    let refresh = refresh::for_reason(reason);

    // The render happens OUTSIDE any paint scope, because nothing may reach
    // the panel until it is known what actually changed.
    let mut touched: Vec<(usize, usize, usize, usize)> = Vec::new();
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        let region = renderer.render(frame, lw);
        for (origin, size) in region.iter() {
            // Clamped, not cast: a negative origin cast straight to usize is a
            // slice panic, and these binaries abort on panic.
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
        let marker = panel.paint(refresh, |paint| paint.frame(frame, lw));
        last.copy_from_slice(frame);
        return (1, marker);
    }

    // What the renderer touched, by row, so the comparison below walks each
    // row once however many rectangles came back.
    let mut spans: Vec<Option<(usize, usize)>> = vec![None; lh];
    for &(x, y, w, h) in &touched {
        for row in spans.iter_mut().take((y + h).min(lh)).skip(y) {
            *row = Some(match *row {
                None => (x, x + w),
                Some((a, b)) => (a.min(x), b.max(x + w)),
            });
        }
    }

    let mut rows: Vec<app::ChangedRow> = Vec::new();
    for (y, span) in spans.iter().enumerate() {
        let Some((x0, x1)) = *span else { continue };
        let at = y * lw;
        let mut first = None;
        let mut last_x = x0;
        for x in x0..x1 {
            if frame[at + x].0 != last[at + x].0 {
                if first.is_none() {
                    first = Some(x);
                }
                last_x = x;
            }
        }
        // The panel now holds this row, whether or not it is driven: the
        // pixels that did not change were already what is on the glass.
        last[at + x0..at + x1].copy_from_slice(&frame[at + x0..at + x1]);
        if let Some(x) = first {
            rows.push((y, x, last_x + 1));
        }
    }

    let mut sent = 0usize;
    let mut marker = None;
    let bands = app::bands(&rows, app::BAND_GAP);
    // Shared-surface owners take an immutable frame per submission. Sending
    // each band separately serialises complete vendor drives for one key.
    if panel.panel_is_shared() && !bands.is_empty() {
        let marker = panel.paint(refresh, |paint| {
            for &band in &bands {
                for ((x, y, w, h), mode) in zones.split(band) {
                    paint.rect_quantised(frame, lw, x, y, w, h, mode);
                }
            }
        });
        return (1, marker);
    }
    for band in bands {
        marker = panel.paint(refresh, |paint| {
            // Cut on the zone boundaries, so the part of the band that
            // repaints under a finger goes down two-tone and the rest keeps
            // its greys. The cut also decides the waveform: a band whose every
            // piece came back quantised is a band the app knows is two level,
            // and that is the one it can ask for DU on.
            for ((px, py, pw, ph), mode) in zones.split(band) {
                paint.rect_quantised(frame, lw, px, py, pw, ph, mode);
            }
        });
        sent += 1;
    }
    (sent, marker)
}
