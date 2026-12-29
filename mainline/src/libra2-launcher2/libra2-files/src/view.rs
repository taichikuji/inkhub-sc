//! The Files app's window, published (round 26).
//!
//! The half of `libra2-files/src/lib.rs` that turns [`crate::browse::Browser`] into
//! the properties `ui/files.slint` draws, and the geometry those properties
//! are placed on.
//!
//! # Why it is a module and not part of the binary
//!
//! `libra2-hittest/src/main.rs`'s own rule: a hit test that built its own screen would
//! prove a chain the app does not use. The harness taps the window this module
//! publishes, through the callbacks this module's own placement put under the
//! finger, so a control that moves moves the tap with it. `libra2-reader/src/view.rs`
//! is the same arrangement for the reading view and for the same reason.
//!
//! Nothing here decides anything: `libra2-ui/src/browse.rs` owns the state and
//! this hands the window a finished screen.

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, Rgb565Pixel};
use slint::Model;

use crate::{apps, browse, fb, files, filesui, keyboard, refresh, sysfs, twotone};

/// The word on the rename sheet's commit key.
pub const COMMIT_RENAME: &str = "Rename";
/// And on the new folder sheet's.
pub const COMMIT_MAKE: &str = "Make";

/// The keyboard's rows, as this root's generated struct.
///
/// `libra2-launcher/src/board.rs` does the same for the launcher and `libra2-reader/src/view.rs` for
/// the reading view, and neither can be reused: the three Slint roots each
/// generate their own `KeyCap`, so a cap built for one is not the type another
/// takes. The FIELDS are `libra2-ui/src/keyboard.rs`'s in all three, which is the thing
/// that must not be said twice, and it is not.
pub fn key_caps(caps: &[keyboard::Cap], pressed: i32) -> Vec<filesui::KeyCap> {
    caps.iter()
        .enumerate()
        .map(|(i, c)| filesui::KeyCap {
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

// ---------------------------------------------------------------------------
// publishing

/// Hand a repeater its rows, and hand it a NEW MODEL only when it has to have
/// one (round 26b).
///
/// # The bug this exists for
///
/// `set_rows(Rc::new(VecModel::from(..)).into())` resets a repeater wholesale
/// however few rows differ, because Slint compares models by identity and a
/// fresh `Rc` is never the one the window is holding. Round 26's loop did that
/// on every pass, so an idle pass with nothing moved at all dirtied every row
/// on the page and the driver was handed the whole panel:
/// `(0, 0, 1680, 1264)`, measured on the bench. `libra2-launcher/src/board.rs` carries the
/// same measurement for the keyboard and the same answer, which is this one:
/// hold the model, write the rows that moved, and a pass that moved none
/// writes nothing and dirties nothing.
///
/// It is not only a repaint. A press and a release are two passes of the loop,
/// and the item the press landed on is destroyed and built again by the
/// republish in between, so Slint has nothing left to deliver the release to
/// and the click never happens. Driven through `libra2-hittest/src/main.rs` with the
/// old publish put back, a tap on a row's ellipsis reports `row -1`: the menu
/// the bench said "sometimes never triggers" never being asked for at all.
///
/// A row COUNT that changed is a different list rather than the same one with
/// different words on it, and that does take a new model.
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
pub fn card_is_mounted() -> bool {
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    sysfs::is_mounted(&mounts, sysfs::BOOKS_MOUNT)
}

/// The separator between a file's type and its size.
///
/// U+00B7 MIDDLE DOT, and it is a named constant for `libra2-launcher/src/lib.rs`'s reason:
/// the software renderer only embeds characters it can see in a .slint
/// literal, so a non-ASCII character Rust composes at run time draws as a blank
/// gap unless the .slint declares it. `ui/files.slint` carries it in the
/// `FilesRow` documentation and the coverage test walks it.
pub const MID_DOT: char = '\u{b7}';

/// Push the whole of the browser's state at the window.
///
/// IDEMPOTENT, and that is a property the loop depends on rather than a nicety:
/// publishing a state the window is already showing must dirty nothing and
/// therefore send the panel nothing. `libra2-hittest/src/main.rs` counts the updates
/// the driver is handed for a second publish of the same state, and the answer
/// has to be none.
pub fn publish(win: &filesui::FilesWindow, b: &browse::Browser, apps: &[apps::InstalledApp]) {
    sync!(
        win,
        get_rows,
        set_rows,
        b.entries
            .iter()
            .map(|e| filesui::FilesRow {
                name: e.name.clone().into(),
                is_dir: e.is_dir,
                meta: e.right_column(MID_DOT).into(),
                claimed: !e.is_dir && apps::claimant(apps, &e.ext()).is_some(),
            })
            .collect::<Vec<_>>()
    );
    let label=if win.get_private_storage() {"Books"} else {files::CARD_LABEL};
    win.set_path(files::breadcrumb(&b.root,&b.here,label).into());
    win.set_parent_label(files::parent(&b.root, &b.here)
        .map(|p| files::breadcrumb(&b.root, &p, label))
        .unwrap_or_default().into());
    win.set_mounted(b.mounted);
    win.set_notice(b.notice.clone().into());
    win.set_page(b.page as i32);
    win.set_pages(b.pages() as i32);

    // The menus. The box is placed by `libra2-launcher/src/library.rs`'s own arithmetic on the
    // device; here the two anchors are this screen's, and the geometry - the
    // pitch, the border, the pointer - is My Library's, because there is one
    // menu box in this UI.
    let (name, rows, at) = match b.menu {
        browse::Menu::None => ("", Vec::new(), None),
        browse::Menu::Row(i) => {
            let rows: Vec<filesui::MenuRow> = browse::RowAction::ALL
                .iter()
                .map(|a| filesui::MenuRow {
                    label: a.label().into(),
                    count: "".into(),
                    ticked: false,
                })
                .collect();
            ("row", rows, Some(row_menu_at(b, i)))
        }
        browse::Menu::Overflow => {
            let rows: Vec<filesui::MenuRow> = browse::overflow_labels(b.hidden)
                .iter()
                .map(|l| filesui::MenuRow {
                    label: (*l).into(),
                    count: "".into(),
                    ticked: false,
                })
                .collect();
            ("over", rows, Some(overflow_menu_at()))
        }
    };
    win.set_menu(name.into());
    sync!(win, get_menu_rows, set_menu_rows, rows);
    if let Some((x, y, w, notch, notch_at)) = at {
        win.set_menu_x(x);
        win.set_menu_y(y);
        win.set_menu_w(w);
        win.set_menu_notch(notch);
        win.set_menu_notch_at(notch_at);
    }

    // The sheets. Which one is up is `browse::sheet_kind`'s answer and not a
    // second spelling of it: the loop switches a page change on the same word
    // this line publishes, so a sheet that was added in one place and not the
    // other could not exist.
    win.set_sheet(browse::sheet_kind(&b.sheet).into());
    match &b.sheet {
        browse::Sheet::None => {}
        browse::Sheet::Rename { from, is_dir, .. } => {
            win.set_sheet_title(
                if *is_dir { "Rename this folder" } else { "Rename this file" }.into(),
            );
            win.set_sheet_commit(COMMIT_RENAME.into());
            win.set_sheet_is_dir(*is_dir);
            win.set_sheet_notice(b.sheet_notice.clone().into());
            win.set_sheet_caret(files::stem_bytes(from) as i32);
        }
        browse::Sheet::NewFolder => {
            win.set_sheet_title("New folder".into());
            win.set_sheet_commit(COMMIT_MAKE.into());
            win.set_sheet_is_dir(true);
            win.set_sheet_notice(b.sheet_notice.clone().into());
            win.set_sheet_caret(0);
        }
        browse::Sheet::Confirm { name, is_dir, .. } => {
            win.set_sheet_name(name.clone().into());
            win.set_sheet_is_dir(*is_dir);
        }
        browse::Sheet::Move { name, folders, page, .. } => {
            win.set_sheet_name(name.clone().into());
            let pages = browse::pages(folders.len());
            sync!(
                win,
                get_move_folders,
                set_move_folders,
                folders
                    .iter()
                    .map(|f| filesui::MoveRow {
                        label: if win.get_private_storage() {
                            f.label.strip_prefix(files::CARD_LABEL).map(|tail|format!("Books{tail}")).unwrap_or_else(||f.label.clone()).into()
                        } else {f.label.clone().into()},
                        current: f.current,
                    })
                    .collect::<Vec<_>>()
            );
            win.set_move_page((*page).min(pages - 1) as i32);
            win.set_move_pages(pages as i32);
        }
        browse::Sheet::Details { name, facts, .. } => {
            win.set_sheet_name(name.clone().into());
            sync!(
                win,
                get_details_facts,
                set_details_facts,
                facts
                    .iter()
                    .map(|f| filesui::Fact {
                        label: f.label.clone().into(),
                        value: if win.get_private_storage() {
                            f.value.strip_prefix(files::CARD_LABEL).map(|tail|format!("Books{tail}")).unwrap_or_else(||f.value.clone()).into()
                        } else {f.value.clone().into()},
                    })
                    .collect::<Vec<_>>()
            );
        }
    }
}

/// Where a row's own menu goes, and which way its pointer faces.
///
/// `libra2-launcher/src/library.rs`'s `menu_at`, which is the same box on the same panel: to
/// the right of the ellipsis with the pointer on the box's left edge for as
/// long as it fits, to the left with the pointer turned over when it does not,
/// held inside the page either way.
pub fn row_menu_at(b: &browse::Browser, i: usize) -> (f32, f32, f32, i32, f32) {
    let on_page = i.saturating_sub(b.page * browse::ROWS);
    let anchor_y = LIST_TOP + (on_page as f32 + 0.5) * ROW_H;
    let anchor_x = PAGE_W - MARGIN - ACTION_W / 2.0;
    let w = MENU_W;
    let h = 2.0 * MENU_BORDER + 2.0 * MENU_PAD + browse::RowAction::ALL.len() as f32 * MENU_ROW_H;
    let right_of = anchor_x + DOTS_HALF + MENU_GAP;
    let (x, notch) = if right_of + w <= PAGE_W - MARGIN {
        (right_of, 2)
    } else {
        ((anchor_x - DOTS_HALF - MENU_GAP - w).max(MARGIN), 3)
    };
    let y = (anchor_y - h / 2.0).clamp(STATUS_H, PAGE_H - h - MARGIN);
    (x, y, w, notch, (anchor_y - y).clamp(20.0, h - 20.0))
}

/// And where the overflow's box goes: hung off the ellipsis at the end of the
/// title row, aligned to the page's own right margin, pointer on top. My
/// Library's overflow is placed the same way and for the same reason.
pub fn overflow_menu_at() -> (f32, f32, f32, i32, f32) {
    let w = MENU_W;
    let x = PAGE_W - MARGIN - w;
    let y = OVER_Y + 60.0;
    let points_at = PAGE_W - MARGIN - DOTS_HALF;
    (x, y, w, 1, (points_at - x).clamp(20.0, w - 20.0))
}

// The geometry this app lays out on. Every one of them is `ui/theme.slint`'s
// own, written here because Rust cannot read a .slint and both harnesses need
// the same numbers: `libra2-launcher/src/library.rs` keeps the launcher's the same way and
// says so at greater length.
pub const PAGE_W: f32 = 1264.0;
pub const PAGE_H: f32 = 1680.0;
pub const STATUS_H: f32 = 160.0;
pub const MARGIN: f32 = 64.0;
pub const ACTION_W: f32 = 132.0;
pub const LIST_TOP: f32 = 295.0;
pub const LIST: crate::listgeom::List = crate::listgeom::List {
    top: 2_950, floor: 13_830, pitch: 1_360, head: 2_830,
};
pub const ROW_H: f32 = 136.0;
pub const OVER_Y: f32 = 171.0;
/// Where a row's right-hand column ends, and how far inside it the ellipsis
/// sits. My Library's own two numbers, and they are the same two here for one
/// reason: the paging bar's upper chevron has a 130 px target from x 1128, so
/// an ellipsis against the bezel would be under it on the first row of every
/// page and the bar would take the press.
pub const CONTENT_RIGHT: f32 = 1143.0;
pub const VALUE_INSET: f32 = 20.0;
pub const DOTS_HALF: f32 = 13.0;
pub const MENU_W: f32 = 380.0;
pub const MENU_BORDER: f32 = 3.0;
pub const MENU_PAD: f32 = 6.0;
pub const MENU_ROW_H: f32 = 91.0;
pub const MENU_GAP: f32 = 28.0;

/// Does a vertical swipe page this listing?
///
/// Not while a menu or a sheet is up: those have taken the page's own
/// gestures, and a swipe over an open box that paged the list underneath it
/// would be a page turn nobody asked for.
pub fn pages_by_swipe(win: &filesui::FilesWindow) -> bool {
    win.get_menu().is_empty()
        && win.get_sheet().is_empty()
        && !win.get_keyboard_showing()
        && !win.get_light_open()
        && win.get_pages() > 1
}

/// What a row's menu row does.
pub fn row_action(win: &filesui::FilesWindow, b: &mut browse::Browser, row: usize, chosen: usize) {
    let Some(e) = b.entries.get(row).cloned() else { return };
    match browse::RowAction::of_row(chosen) {
        Some(browse::RowAction::Rename) => {
            // Seed only when opening, never during publish: failed edits retain their typing.
            win.set_sheet_text(e.name.clone().into());
            b.sheet_notice.clear();
            b.sheet = browse::Sheet::Rename {
                row,
                from: e.name.clone(),
                id: e.id(),
                is_dir: e.is_dir,
            };
        }
        Some(browse::RowAction::Move) => {
            let here = b.here.clone();
            let mut folders = b.folders(&here);
            if win.get_private_storage() && !b.hidden {
                folders.retain(|f|!f.path.components().any(|c|c.as_os_str().to_string_lossy().ends_with(".sdr")));
            }
            b.sheet = browse::Sheet::Move { row, name: e.name.clone(), folders, page: 0 };
        }
        Some(browse::RowAction::Delete) => {
            b.sheet = browse::Sheet::Confirm {
                row,
                name: e.name.clone(),
                id: e.id(),
                is_dir: e.is_dir,
            };
        }
        Some(browse::RowAction::Details) => {
            let facts = b.facts(row);
            b.sheet = browse::Sheet::Details { row, name: e.name.clone(), facts };
        }
        None => {}
    }
}

/// Commit whichever sheet is up. `true` means it can close.
///
/// A REFUSAL KEEPS THE SHEET OPEN with the typing still in it, which is the
/// launcher's own rule: a refusal that closed the sheet would throw the name
/// away and tell the reader to type it again.
pub fn commit(
    b: &mut browse::Browser,
    win: &filesui::FilesWindow,
    kb: &mut keyboard::Keyboard,
) -> bool {
    let typed = win.get_sheet_text().to_string();
    let taken = std::mem::replace(&mut b.sheet, browse::Sheet::None);
    match taken {
        browse::Sheet::Rename { row, from, id, is_dir } => {
            let here = b.here.clone();
            match crate::moves::run(&here.join(&from),&here.join(&typed),||
                files::rename(&here,&from,&typed,id).map_err(|e|e.message())) {
                Ok(()) => {
                    say!("libra2-files: renamed {from:?} to {typed:?} in {}", here.display());
                    b.sheet_notice.clear();
                    true
                }
                Err(e) if files::id_of(&here.join(&from)) != Some(id) => {
                    b.notice=e;true
                }
                Err(e) => {
                    say!("libra2-files: {from:?} was not renamed: {e:?}");
                    b.sheet_notice = e;
                    b.sheet = browse::Sheet::Rename { row, from, id, is_dir };
                    false
                }
            }
        }
        browse::Sheet::NewFolder => match b.new_folder(&typed) {
            Ok(()) => {
                say!("libra2-files: made {typed:?} in {}", b.here.display());
                b.sheet_notice.clear();
                true
            }
            Err(why) => {
                b.sheet_notice = why;
                b.sheet = browse::Sheet::NewFolder;
                false
            }
        },
        browse::Sheet::Confirm { row, name, id, is_dir } => {
            let _ = (row, is_dir);
            let path = b.here.join(&name);
            match files::delete(&path, id) {
                Ok(()) => {
                    say!("libra2-files: deleted {}", path.display());
                    b.notice.clear();
                }
                Err(e) => {
                    say!("libra2-files: {} was not deleted: {e:?}", path.display());
                    b.notice = e.message();
                }
            }
            true
        }
        // The move chooser and the details sheet have no commit: the chooser
        // acts on a row and the sheet acts on nothing.
        other => {
            b.sheet = other;
            let _ = kb;
            true
        }
    }
}

// ---------------------------------------------------------------------------
// the board, the chooser's own pager, and the one paint (round 26b)

/// Put the board on the window, or put one key under a finger.
///
/// `libra2-launcher/src/board.rs`'s arrangement, in the type this root generates: the model is
/// written a row at a time rather than replaced, so a press dirties the key
/// going down and the key coming up and not all forty six. Round 26's app
/// handed the window a fresh model per keystroke, which is exactly the
/// whole-band repaint round 7k measured and removed from the launcher.
///
/// It cannot BE `libra2-launcher/src/board.rs`: the three Slint roots each generate their own
/// `KeyCap` and a cap built for one is not the type another takes. The FIELDS
/// are `libra2-ui/src/keyboard.rs`'s in both, which is the thing that must not be said
/// twice, and [`key_caps`] is where it is said.
pub fn press_keys(win: &filesui::FilesWindow, caps: &[keyboard::Cap], down: i32) {
    sync!(win, get_keys, set_keys, key_caps(caps, down));
}

/// Take the move chooser's own paging back off the window.
///
/// The chooser's `PagingBar` writes `move-page` straight through the two-way
/// binding, so the page it is showing lives in the window until this folds it
/// back into the sheet. Without it the state and the glass disagree, and the
/// pass that noticed nothing had changed would leave the reader looking at a
/// page the app does not think it is on.
pub fn take_move_page(win: &filesui::FilesWindow, b: &mut browse::Browser) {
    if let browse::Sheet::Move { page, folders, .. } = &mut b.sheet {
        let showing = win.get_move_page().max(0) as usize;
        let last = browse::pages(folders.len()) - 1;
        *page = showing.min(last);
    }
}

/// What the panel is owed, as the panel's own word for it.
///
/// [`browse::Frame::None`] has no answer here on purpose: a pass that owes
/// nothing does not reach the panel at all, and a `Reason` for it would be a
/// refresh nobody asked for.
pub fn reason_for(frame: browse::Frame) -> Option<refresh::Reason> {
    match frame {
        browse::Frame::None => None,
        browse::Frame::InPage => Some(refresh::Reason::InPage),
        browse::Frame::Screen => Some(refresh::Reason::ScreenChange),
    }
}

/// Render the scene and put what changed on the glass, in ONE update.
///
/// It is here rather than in `libra2-files/src/lib.rs` for this module's own reason:
/// `libra2-hittest/src/main.rs` counts the updates the driver is handed after a
/// synthetic tap, and a harness that painted through its own copy of this
/// would be proving a chain the app does not use.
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
        // Restore all pixels after sleep, including unchanged rows.
        if refresh.flashes() {
            paint.frame(frame, lw);
        }
    });
}

/// Take the board down and give the field's focus back.
pub fn close_board(win: &filesui::FilesWindow) {
    // Slint shows the board while a TextInput has focus, so the sheet going is
    // what takes it down. Nothing here has to hide it, and this exists so that
    // every route out says so in one place.
    let _ = win;
}

