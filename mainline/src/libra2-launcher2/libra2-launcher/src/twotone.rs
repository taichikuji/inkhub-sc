//! The two-tone quantiser, and the launcher page it is asked about.
//!
//! # Why this crate has a module of this name at all
//!
//! `libra2_ui::twotone` is the whole of it except the part below, and the part
//! below is here because it is typed against THIS crate's generated Slint
//! module: `ui/app.slint` is compiled by this crate's build script, so
//! `MainWindow` and every struct on it exist here and nowhere else. The glob
//! re-export is what keeps `crate::twotone::` naming the same things it named
//! when the launcher, the reader and every app were one crate.

pub use libra2_ui::twotone::*;

/// The zones for whatever page is on the screen right now.
///
/// Every rectangle is read from the .slint that decides it rather than worked
/// out again here. `keyboard-showing` is the same expression that draws the
/// board, `field-*` are Theme's own numbers republished, and the grid's
/// rectangle comes from libra2-ui/src/termdraw.rs. A launcher that reasoned its way to
/// a second answer would quantise a region with no keyboard under it, and
/// what that looks like on the glass is a page whose greys have gone hard.
///
/// It lives here rather than in main.rs so that libra2-preview/src/main.rs measures
/// the launcher's zones and not a transcription of them.
pub fn for_page(
    ui: &crate::MainWindow,
    mode: Quantise,
    lw: usize,
    lh: usize,
) -> Zones {
    let mut z = Zones::new(mode);
    // THE CLOCK, ON EVERY SCREEN AND ALWAYS.
    //
    // The other three zones are raised with a surface: the keyboard band while
    // the board is up, the field's row while a sheet is open, the grid while
    // the terminal is. This one is permanent, because the thing it exists for
    // is permanent - round 9a's clock repaints once a minute for as long as the
    // launcher runs, on whatever screen the reader happens to be looking at.
    // A 402 ms GC16 and a full inversion of the top left corner every sixty
    // seconds is not something a reader would put up with; two levels in that
    // rectangle is what asks the driver for DU instead.
    //
    // The numbers are Theme's own, republished by MainWindow, so the rectangle
    // Rust quantises is the rectangle ui/chrome.slint draws the clock in.
    z.add((
        ui.get_clock_x() as usize,
        ui.get_clock_y() as usize,
        ui.get_clock_w() as usize,
        ui.get_clock_h() as usize,
    ));
    if ui.get_keyboard_showing() {
        // BELOW THE BAND'S OWN RULE, and that one pixel is the reason this is
        // not just the band. ui/keyboard.slint draws a Theme.grey-rule
        // hairline across the full width at the top of the band, which is the
        // one line stock draws to separate the keyboard from what it belongs
        // to. #cdcdcd thresholds to paper, so a zone that started at the top
        // of the band would quietly delete it for as long as the board was
        // up. Everything under the rule is keys and paper.
        let rule = ui.get_hairline() as usize;
        let top = (ui.get_keyboard_top() as usize + rule).min(lh);
        z.add((0, top, lw, lh - top));
    }
    if ui.get_field_showing() {
        z.add((
            ui.get_field_x() as usize,
            ui.get_field_y() as usize,
            ui.get_field_w() as usize,
            ui.get_field_h() as usize,
        ));
    }
    if ui.get_screen() == "terminal" {
        z.add(crate::termdraw::area());
    }
    z
}
