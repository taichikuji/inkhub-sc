//! Where a finger landed, and what that means to a page.
//!
//! Three thirds and a slop, and nothing else. There is no chrome on this page
//! and no gesture in this reader, so the whole of the touch decision is: is
//! this a tap rather than a drag, and which third of the width did it land in.
//!
//! # Why this file imports nothing at all
//!
//! It is the half of the reader that can be tested on the bench with no panel,
//! no book and no engine, so it is kept free of every launcher type on purpose:
//! `libra2-reader/tests/reader-pure.rs` pulls this file in by path, on its own, and the tests
//! at the bottom therefore run in the crate's ordinary `cargo test` without the
//! `reader` feature and without dragging `libra2-ui/src/fb.rs` and its own test suite in
//! behind them. The composition with the real rotation happens in
//! `libra2-reader/src/app.rs`, one line at the call site.
//!
//! # The arithmetic, and where it comes from
//!
//! `panel_point` and `mirror` are `main.rs`'s `to_logical` closure, restated.
//! That closure lives inside the launcher's event loop and cannot be pulled in
//! by path, so this is the one piece of the launcher the reader had to write
//! out again rather than call. It is written to the same three rules and the
//! reasons are the launcher's own:
//!
//!   - the axis range comes off the node (`input::Input`'s x_min..x_max), not
//!     from a number anyone remembers;
//!   - the touch frame is MIRRORED along X against the framebuffer's, measured
//!     on the unit and carried by stock as `touch_mirrored_x`
//!     (DEVIATIONS 5858);
//!   - and only then is the point turned into the portrait surface by
//!     `fb::Framebuffer::touch_to_logical`, which is the algebraic inverse of
//!     the blit's own `map_xy`.

/// How far a finger may travel between landing and lifting and still be a tap.
///
/// The launcher has no constant of this kind to pull: its taps are dispatched
/// into Slint and a `TouchArea` decides what a click is, inside the scene. The
/// reader has no scene, so it owns the question, and this is the number.
///
/// 24 logical pixels is about 2 mm on a 300 dpi panel. Below it a resting
/// thumb's wobble would start cancelling page turns; well above it a short
/// drag over the text would turn a page instead. It is deliberately generous
/// in the direction of the reader: this page has nothing to drag.
pub const TAP_SLOP_PX: usize = 24;

/// What a tap in a third of the page means.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    /// The left third: the page before.
    Back,
    /// The middle third: the bars, since round 4. Round 3 left it doing
    /// nothing on purpose, so that there would be no habit to unteach.
    Nothing,
    /// The right third: the page after.
    Forward,
}

/// Which of stock's four onscreen-control arrangements is chosen.
///
/// `fb-120625` draws all four as small device outlines with `<`, `>` and a
/// menu glyph placed inside them, and the first of them carries the heavy
/// border that says it is the selection. Reading them left to right:
///
/// 1. back left, menu centre, forward right;
/// 2. back left, forward right, menu at the foot of the middle;
/// 3. forward left, back right, menu at the foot of the middle;
/// 4. back top, menu middle, forward bottom, stacked.
///
/// **The drawings are schematic and the thirds below are round 3's own.** The
/// first drawing's own two dividers sit at 0.391 and 0.773 of the device's
/// interior width, which would make its outer regions 0.391 and 0.227 - two
/// different sizes for the two page turns. Round 3 shipped exact thirds, they
/// were measured on the unit, and a drawing in a settings page is a picture of
/// an arrangement rather than a map of it. So every layout below cuts on the
/// same exact thirds [`zone`] has always used, and
/// `docs/reader/round-8-settings.md` lists this as the decision it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Layout {
    /// Stock's own selection on the survey unit, and round 3's arrangement.
    #[default]
    Thirds,
    /// Back on the left, forward everywhere else, the bars at the foot of the
    /// middle third.
    Sides,
    /// The same with the two page turns the other way round.
    SidesSwapped,
    /// Back at the top, the bars across the middle, forward at the foot.
    Stacked,
}

impl Layout {
    pub const ALL: [Layout; 4] =
        [Layout::Thirds, Layout::Sides, Layout::SidesSwapped, Layout::Stacked];

    pub fn as_str(self) -> &'static str {
        match self {
            Layout::Thirds => "thirds",
            Layout::Sides => "sides",
            Layout::SidesSwapped => "sides-swapped",
            Layout::Stacked => "stacked",
        }
    }

    pub fn parse(v: &str) -> Option<Layout> {
        Layout::ALL.iter().copied().find(|l| l.as_str() == v.trim())
    }

    /// Its place in the row of four drawings, which is the order `fb-120625`
    /// draws them in and the order the file's own word list follows.
    pub fn cell(self) -> usize {
        Layout::ALL.iter().position(|l| *l == self).unwrap_or(0)
    }
}

/// Which third of a surface a point is in, under the chosen layout.
///
/// [`zone`] is this at [`Layout::Thirds`] and is kept as its own function
/// because three of this reader's other callers ask about the width alone.
pub fn zone_at(layout: Layout, x: usize, y: usize, width: usize, height: usize) -> Zone {
    if width == 0 || height == 0 {
        return Zone::Nothing;
    }
    let column = zone(x, width);
    let row = zone(y, height);
    match layout {
        Layout::Thirds => column,
        // The bars live at the foot of the middle column, which is where the
        // second and third drawings put the menu glyph; everything else in
        // those two is one page turn or the other.
        Layout::Sides => match (column, row) {
            (Zone::Nothing, Zone::Forward) => Zone::Nothing,
            (Zone::Back, _) => Zone::Back,
            _ => Zone::Forward,
        },
        Layout::SidesSwapped => match (column, row) {
            (Zone::Nothing, Zone::Forward) => Zone::Nothing,
            (Zone::Forward, _) => Zone::Back,
            _ => Zone::Forward,
        },
        // The fourth drawing is the first one turned a quarter: the same three
        // bands, read down the page instead of across it.
        Layout::Stacked => row,
    }
}

/// A gesture that travelled, and which page turn it asks for.
///
/// Stock's `Page forward and back by` offers `Tapping or swiping` and
/// `Swiping only` (IMG_2512), so a swipe has to turn a page under both of
/// them. `None` means the gesture was not a swipe at all: it did not travel
/// far enough, or it travelled further up and down than side to side, which is
/// a reader scrolling their finger over the words rather than turning.
///
/// RIGHT TO LEFT IS FORWARD, which is the direction every touch reader on this
/// hardware uses and the direction a page of English turns. No frame in the
/// survey shows a swipe, so this is ours and is listed as such.
pub fn swipe(down: (usize, usize), up: (usize, usize)) -> Option<Zone> {
    let dx = up.0 as i64 - down.0 as i64;
    let dy = up.1 as i64 - down.1 as i64;
    if dx.unsigned_abs() as usize <= SWIPE_MIN_PX {
        return None;
    }
    if dx.unsigned_abs() <= dy.unsigned_abs() {
        return None;
    }
    Some(if dx < 0 { Zone::Forward } else { Zone::Back })
}

/// The same gesture read down the glass instead of across it.
///
/// [`swipe`]'s twin, turned a quarter, on the same threshold and the same
/// "further one way than the other" rule, so one finger can be one of the two
/// and never both. [`Zone::Forward`] is a finger that went UP, because that is
/// the direction the words move under it: the note card pages on with a swipe
/// up, exactly as a list does.
///
/// OURS. The reading page has no vertical gesture at all and no frame in the
/// survey shows one; this exists for the note card, which is round 12's, and
/// the launcher's own list swipe is the same idea in `libra2-ui/src/press.rs`.
pub fn swipe_up_down(down: (usize, usize), up: (usize, usize)) -> Option<Zone> {
    let dx = up.0 as i64 - down.0 as i64;
    let dy = up.1 as i64 - down.1 as i64;
    if dy.unsigned_abs() as usize <= SWIPE_MIN_PX {
        return None;
    }
    if dy.unsigned_abs() <= dx.unsigned_abs() {
        return None;
    }
    Some(if dy < 0 { Zone::Forward } else { Zone::Back })
}

/// How far a finger has to travel across the page to be a swipe.
///
/// Four times the tap slop, which puts a clear band of nothing between the two
/// gestures: under 24 px is a tap, over 96 px is a swipe, and in between is a
/// finger that did neither and gets neither. OURS; no frame measures it.
pub const SWIPE_MIN_PX: usize = TAP_SLOP_PX * 4;

/// How far in from the left edge the brightness swipe lives.
///
/// `Swipe left edge to adjust brightness` (`fb-120625`) says which edge and
/// nothing about how wide it is. 120 px is about 10 mm on this panel: wide
/// enough to find with a thumb and narrow enough that it is not the back third
/// of the page, which starts at 421. OURS.
pub const EDGE_BAND_PX: usize = 120;

/// Did this gesture start in the left edge band?
pub fn on_left_edge(x: usize) -> bool {
    x < EDGE_BAND_PX
}

/// Did this gesture start in the right edge band of a surface `width` wide?
///
/// The warmth edge (round 53, item 2), the same band mirrored, as KOReader
/// puts warmth on the right edge and brightness on the left.
pub fn on_right_edge(x: usize, width: usize) -> bool {
    x + EDGE_BAND_PX >= width
}

/// Which third of a surface `width` wide the point `x` is in.
///
/// The thirds are cut by multiplication rather than by dividing the width
/// first, so a width that is not a multiple of three loses no column: over the
/// panel's 1264 the back third ends at 421 and the forward third begins at
/// 843, and every one of the 1264 columns belongs to exactly one zone.
///
/// A point at or past the right edge is clamped into the last third rather
/// than refused. The panel cannot report one, and a reader who found the
/// single dead column at the edge would have found a bug, not a design.
pub fn zone(x: usize, width: usize) -> Zone {
    if width == 0 {
        return Zone::Nothing;
    }
    if x * 3 < width {
        Zone::Back
    } else if x * 3 < width * 2 {
        Zone::Nothing
    } else {
        Zone::Forward
    }
}

/// Is the gesture from `down` to `up` a tap?
///
/// Distance is measured as the larger of the two axis distances rather than as
/// a hypotenuse. It needs no arithmetic that can overflow or round, and the
/// difference between a square and a circle of the same radius is not
/// something a thumb can tell.
pub fn is_tap(down: (usize, usize), up: (usize, usize)) -> bool {
    down.0.abs_diff(up.0) <= TAP_SLOP_PX && down.1.abs_diff(up.1) <= TAP_SLOP_PX
}

/// One touch axis reading, as a pixel on the panel.
///
/// `raw` is what the node reported, `min` and `max` are that axis's own range
/// as the node declares it, and `res` is the panel's size along the axis. The
/// value is normalised into 0..1 and then scaled to `res - 1`, which is
/// `main.rs`'s arithmetic exactly.
///
/// Everything is clamped rather than trusted: a touch controller that reports
/// a value outside its own declared range is a thing that happens, and the
/// alternative to clamping is a panic or a write off the end of the surface.
pub fn panel_point(raw: i32, min: i32, max: i32, res: usize) -> usize {
    if res == 0 {
        return 0;
    }
    let span = (max - min).max(1) as f32;
    let n = ((raw - min) as f32 / span).clamp(0.0, 1.0);
    let scaled = (n * (res - 1) as f32) as usize;
    scaled.min(res - 1)
}

/// The X mirror, applied on the panel's own axis before the rotation.
///
/// `on` is false when `LIBRA2_TOUCH_MIRROR_X=0`, which is the launcher's own
/// escape hatch for a unit that does not need it.
pub fn mirror(fx: usize, xres: usize, on: bool) -> usize {
    if on {
        xres.saturating_sub(1 + fx)
    } else {
        fx
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel this reader is for, portrait.
    const W: usize = 1264;

    #[test]
    fn the_page_is_cut_in_three_and_every_column_belongs_to_one_of_them() {
        // 1264 columns: 0..=421 back, 422..=842 nothing, 843..=1263 forward.
        assert_eq!(zone(0, W), Zone::Back);
        assert_eq!(zone(421, W), Zone::Back);
        assert_eq!(zone(422, W), Zone::Nothing);
        assert_eq!(zone(842, W), Zone::Nothing);
        assert_eq!(zone(843, W), Zone::Forward);
        assert_eq!(zone(W - 1, W), Zone::Forward);

        // No column is in two zones and none is in none: walk the lot.
        let mut back = 0;
        let mut nothing = 0;
        let mut forward = 0;
        for x in 0..W {
            match zone(x, W) {
                Zone::Back => back += 1,
                Zone::Nothing => nothing += 1,
                Zone::Forward => forward += 1,
            }
        }
        assert_eq!(back + nothing + forward, W);
        // 1264 is not a multiple of three, so the thirds cannot all be equal.
        // What must be true is that no third is more than a column off.
        let widest = back.max(nothing).max(forward);
        let narrowest = back.min(nothing).min(forward);
        assert!(widest - narrowest <= 1, "{back} {nothing} {forward}");
    }

    #[test]
    fn a_tap_past_the_edge_still_turns_the_page() {
        // The clamp above, stated as the behaviour it exists for.
        assert_eq!(zone(W, W), Zone::Forward);
        assert_eq!(zone(usize::MAX / 4, W), Zone::Forward);
    }

    #[test]
    fn a_zero_width_surface_does_nothing_rather_than_dividing_by_it() {
        assert_eq!(zone(0, 0), Zone::Nothing);
        assert_eq!(zone(500, 0), Zone::Nothing);
    }

    #[test]
    fn a_tap_is_a_finger_that_did_not_travel() {
        assert!(is_tap((600, 800), (600, 800)));
        assert!(is_tap((600, 800), (600 + TAP_SLOP_PX, 800)));
        assert!(is_tap((600, 800), (600, 800 - TAP_SLOP_PX)));
        assert!(!is_tap((600, 800), (600 + TAP_SLOP_PX + 1, 800)));
        assert!(!is_tap((600, 800), (600, 800 + TAP_SLOP_PX + 1)));
        // A swipe across the page is not a page turn, whichever way it goes.
        assert!(!is_tap((1100, 800), (200, 810)));
        assert!(!is_tap((200, 800), (1100, 810)));
    }

    #[test]
    fn an_axis_reading_lands_where_the_launcher_puts_it() {
        // The dev unit's own axes, read off the node (DEVIATIONS 5858): the
        // touch frame is the framebuffer's landscape 1680x1264 in range.
        assert_eq!(panel_point(0, 0, 1679, 1680), 0);
        assert_eq!(panel_point(1679, 0, 1679, 1680), 1679);
        assert_eq!(panel_point(840, 0, 1679, 1680), 840);
        // Out of range in both directions, clamped rather than wrapped.
        assert_eq!(panel_point(-50, 0, 1679, 1680), 0);
        assert_eq!(panel_point(9999, 0, 1679, 1680), 1679);
        // A node that declares a degenerate range must not divide by zero.
        assert_eq!(panel_point(5, 7, 7, 1680), 0);
    }

    /// The panel, portrait, both ways.
    const H: usize = 1680;

    #[test]
    fn the_four_layouts_are_the_four_drawings_and_every_point_belongs_to_one() {
        // 1. Stock's own selection, and round 3's: thirds across.
        assert_eq!(zone_at(Layout::Thirds, 100, 100, W, H), Zone::Back);
        assert_eq!(zone_at(Layout::Thirds, 632, 100, W, H), Zone::Nothing);
        assert_eq!(zone_at(Layout::Thirds, 1100, 100, W, H), Zone::Forward);
        // The y makes no difference to it at all.
        assert_eq!(zone_at(Layout::Thirds, 632, 1600, W, H), Zone::Nothing);

        // 2. Back left, forward right, the bars at the foot of the middle.
        assert_eq!(zone_at(Layout::Sides, 100, 100, W, H), Zone::Back);
        assert_eq!(zone_at(Layout::Sides, 100, 1600, W, H), Zone::Back);
        assert_eq!(zone_at(Layout::Sides, 632, 100, W, H), Zone::Forward);
        assert_eq!(zone_at(Layout::Sides, 632, 1600, W, H), Zone::Nothing);
        assert_eq!(zone_at(Layout::Sides, 1100, 1600, W, H), Zone::Forward);

        // 3. The same with the two turns swapped, which is what the third
        // drawing puts the `>` on the left for.
        assert_eq!(zone_at(Layout::SidesSwapped, 100, 100, W, H), Zone::Forward);
        assert_eq!(zone_at(Layout::SidesSwapped, 1100, 100, W, H), Zone::Back);
        assert_eq!(zone_at(Layout::SidesSwapped, 632, 1600, W, H), Zone::Nothing);
        assert_eq!(zone_at(Layout::SidesSwapped, 632, 100, W, H), Zone::Forward);

        // 4. Stacked: the first drawing turned a quarter.
        assert_eq!(zone_at(Layout::Stacked, 632, 100, W, H), Zone::Back);
        assert_eq!(zone_at(Layout::Stacked, 632, 840, W, H), Zone::Nothing);
        assert_eq!(zone_at(Layout::Stacked, 632, 1600, W, H), Zone::Forward);
        assert_eq!(zone_at(Layout::Stacked, 100, 100, W, H), Zone::Back);

        // No point is in two zones and none is in none, in any layout: walk a
        // grid over the whole panel.
        for layout in Layout::ALL {
            let mut seen = [0usize; 3];
            for y in (0..H).step_by(7) {
                for x in (0..W).step_by(7) {
                    match zone_at(layout, x, y, W, H) {
                        Zone::Back => seen[0] += 1,
                        Zone::Nothing => seen[1] += 1,
                        Zone::Forward => seen[2] += 1,
                    }
                }
            }
            assert!(seen.iter().all(|n| *n > 0), "{layout:?} has an empty zone");
            // And the bars are reachable in every one of them, which is the
            // property that matters: a layout with no menu zone would be a
            // reader who cannot get the bars back.
            assert!(seen[1] > 0, "{layout:?} has nowhere to bring the bars up");
        }

        // A degenerate surface does nothing rather than dividing by it.
        assert_eq!(zone_at(Layout::Sides, 1, 1, 0, 0), Zone::Nothing);
    }

    #[test]
    fn every_layout_has_a_word_and_the_word_comes_back() {
        for l in Layout::ALL {
            assert_eq!(Layout::parse(l.as_str()), Some(l));
        }
        assert_eq!(Layout::parse("corners"), None);
        assert_eq!(Layout::default(), Layout::Thirds, "stock's own on the survey unit");
        assert_eq!(Layout::Thirds.cell(), 0);
        assert_eq!(Layout::Stacked.cell(), 3);
    }

    #[test]
    fn a_swipe_is_a_finger_that_travelled_across_and_not_down() {
        // Right to left is forward, which is the way a page of English turns.
        assert_eq!(swipe((1000, 800), (200, 810)), Some(Zone::Forward));
        assert_eq!(swipe((200, 800), (1000, 810)), Some(Zone::Back));
        // A tap is not a swipe, and neither is a finger that barely moved.
        assert_eq!(swipe((600, 800), (600, 800)), None);
        assert_eq!(swipe((600, 800), (600 + SWIPE_MIN_PX, 800)), None);
        assert_eq!(swipe((600, 800), (600 + SWIPE_MIN_PX + 1, 800)), Some(Zone::Back));
        // A finger dragged down the page is not a page turn however far it
        // also went sideways.
        assert_eq!(swipe((600, 200), (500, 1400)), None);
        assert_eq!(swipe((600, 200), (100, 700)), None, "the diagonal is a draw");
        // And the two gestures cannot both fire on one finger: the swipe
        // minimum is well past the tap slop.
        assert!(SWIPE_MIN_PX > TAP_SLOP_PX);
        assert!(!is_tap((600, 800), (600 + SWIPE_MIN_PX + 1, 800)));
    }

    #[test]
    fn a_swipe_down_the_glass_is_the_same_gesture_turned_a_quarter() {
        // Up is on, which is the way the words move under the finger.
        assert_eq!(swipe_up_down((600, 1000), (610, 200)), Some(Zone::Forward));
        assert_eq!(swipe_up_down((600, 200), (610, 1000)), Some(Zone::Back));
        // A tap is not a swipe, and neither is a finger that barely moved.
        assert_eq!(swipe_up_down((600, 800), (600, 800)), None);
        assert_eq!(swipe_up_down((600, 800), (600, 800 + SWIPE_MIN_PX)), None);
        assert_eq!(swipe_up_down((600, 800), (600, 800 + SWIPE_MIN_PX + 1)), Some(Zone::Back));
        // A finger dragged across the page is not a page of the card.
        assert_eq!(swipe_up_down((1000, 800), (200, 810)), None);
        // And the two swipes cannot both fire on one finger: each wants to
        // have travelled further along its own axis than the other's.
        for gesture in [((100, 100), (900, 900)), ((900, 900), (100, 100))] {
            let across = swipe(gesture.0, gesture.1);
            let down = swipe_up_down(gesture.0, gesture.1);
            assert!(across.is_none() || down.is_none(), "{gesture:?} is both");
        }
    }

    #[test]
    fn the_brightness_band_is_the_left_edge_and_not_the_back_third() {
        assert!(on_left_edge(0));
        assert!(on_left_edge(EDGE_BAND_PX - 1));
        assert!(!on_left_edge(EDGE_BAND_PX));
        // And the right band, mirrored on the panel's own width (round 53).
        assert!(on_right_edge(1263, 1264));
        assert!(on_right_edge(1264 - EDGE_BAND_PX, 1264));
        assert!(!on_right_edge(1264 - EDGE_BAND_PX - 1, 1264));
        assert!(!on_right_edge(EDGE_BAND_PX, 1264), "the left band is not the right one");
        // It is well inside the back third, so a reader who wanted a page turn
        // and got a brightness change had to start at the very edge.
        assert!(EDGE_BAND_PX < W / 3);
    }

    #[test]
    fn the_mirror_is_an_involution_and_is_off_when_it_is_told_to_be() {
        assert_eq!(mirror(0, 1680, true), 1679);
        assert_eq!(mirror(1679, 1680, true), 0);
        assert_eq!(mirror(mirror(413, 1680, true), 1680, true), 413);
        assert_eq!(mirror(413, 1680, false), 413);
    }
}
