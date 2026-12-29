//! Home's geometry in Rust, and the five rows of its long-press menu.
//!
//! Round 21. `ui/theme.slint` holds the same numbers for the scene, and every
//! one of them was measured off
//! `~/Downloads/kobostockui/reader2/png/screen_012.png` and `fb-121407.png` -
//! real framebuffer captures of stock's Home at this panel's own size, 1264 by
//! 1680. `docs/round-21-home.md` section 2 is the table.
//!
//! # Why the numbers are spelled twice
//!
//! They already were: `hittest.rs` has carried a typed copy of every
//! coordinate it taps since round 6b, on the argument written at the top of
//! that file - a hit test that asked the .slint where a control was would pass
//! whatever the .slint believed, including a control that had moved off the
//! page. What this module changes is that the second spelling is now in ONE
//! place rather than one per harness, and that the launcher itself reads it
//! too: the menu's position is arithmetic on the row's geometry, and arithmetic
//! is Rust's.
//!
//! # Why it imports nothing
//!
//! `libra2-ui/src/zones.rs`'s reason. Everything here is a number and a function
//! of numbers, so the crate's ordinary `cargo test` walks it, and `hittest`
//! and `preview` pull it in by path and tap and shoot exactly the boxes the
//! launcher believes in.

/// The five rows of the long-press menu on a book, in stock's own order
/// (fb-121407).
///
/// Stock's seven are Read now, View Details, Add to collection, Mark as
/// unread, Mark as finished, Remove, Annotations. Two are OUT and both for the
/// same reason - there is nothing here for them to act on: there are no
/// collections, and nothing keeps an unread flag to clear. The five that
/// remain keep stock's order and stock's words.
pub const MENU: [&str; 5] =
    ["Read now", "View Details", "Mark as finished", "Remove", "Annotations"];

/// What each row does, as the launcher's own vocabulary.
///
/// An index and not a string at the call site, because the menu is drawn from
/// [`MENU`] and a second list of words would be a second thing to keep in
/// step. `open-to` is the contract's word for where in the book to land
/// (docs/apps.md section 4), and an empty one is the ordinary open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Row {
    /// Open the book, at `open-to` or at the page.
    Open(&'static str),
    MarkFinished,
    Remove,
}

pub fn row(i: usize) -> Option<Row> {
    match i {
        0 => Some(Row::Open("")),
        1 => Some(Row::Open("details")),
        2 => Some(Row::MarkFinished),
        3 => Some(Row::Remove),
        4 => Some(Row::Open("annotations")),
        _ => None,
    }
}

/// The panel, portrait.
pub const PAGE_W: f32 = 1264.0;
pub const PAGE_H: f32 = 1680.0;
/// The two bars, which the menu must not open over.
pub const STATUS_H: f32 = 160.0;
pub const NAV_H: f32 = 127.0;

/// The one-pixel grey line a plate is framed in, which is ui/theme.slint's
/// `hairline` said again for the programs that have to measure a frame: a
/// plate is its picture plus one of these on each of the four sides, and the
/// border is drawn OVER the outermost ring of the picture rather than outside
/// it (ui/screens.slint, `Plate`).
pub const HAIRLINE: f32 = 1.0;

/// The row of recent books: the plate at x 80, y 242, 256 by 339, on a pitch
/// that puts four of them between the same margins the hairlines below use.
pub const MARGIN: f32 = 80.0;
pub const RULE_MARGIN: f32 = 78.0;
pub const COVER_Y: f32 = 242.0;
pub const COVER_W: f32 = 256.0;
pub const COVER_H: f32 = 339.0;
pub const COVER_PITCH: f32 = 283.0;
/// The glyph box on a card at the foot of Home, which is `home-card-glyph` in
/// ui/theme.slint and has been 60 since round 42.
///
/// It is here since round 47 because the Stats card's book form draws a PLATE
/// in that box, and a plate hugs its jacket through [`plate_w`] - which is
/// arithmetic, so it happens in Rust, so the height it is asked for has to be
/// a number Rust holds. `the_card_glyph_is_the_scenes_own_box` at the foot of
/// this file reads ui/theme.slint and holds the two equal.
pub const CARD_GLYPH: f32 = 60.0;

/// The `14% Read` line's box, which takes the press with the plate above it.
pub const PERCENT_Y: f32 = 598.0;
pub const PERCENT_H: f32 = 56.0;

/// The My Books stack and the two lines under it.
pub const STACK_X: f32 = 79.0;
pub const STACK_Y: f32 = 803.0;
/// The stack's own last row, which is what the title's gap is measured from.
pub const STACK_BOTTOM: f32 = STACK_Y + STACK_H;
pub const BOOKS_Y: f32 = 1169.0;
pub const BOOKS_H: f32 = 56.0;
pub const COUNT_Y: f32 = 1233.0;
pub const COUNT_H: f32 = 34.0;

/// The hairline and the two cards under it.
pub const RULE_Y: f32 = 1334.0;
pub const CARD_W: f32 = 543.0;
pub const CARD_GAP: f32 = 22.0;
pub const CARD_HEAD_Y: f32 = 1356.0;
pub const CARD_SUB_Y: f32 = 1468.0;
pub const CARD_SUB_H: f32 = 34.0;

// --- the Read carousel, the second Home layout (round 39) -------------------
//
// Ruled on 6 September 2026: stock's Home stays and becomes one of two layouts
// a reader chooses in Settings, and the other is a Read carousel "like
// CrossInk's" that "must retain our design language". Of the three mocks in
// `docs/design/home-carousel-options.png` the second was chosen: a hero plate
// with the two neighbours half behind it.
//
// WHERE THE NUMBERS COME FROM. Two are the brief's own - the hero is 680 px
// tall and each neighbour 560 - and every other number here is arithmetic on
// those two and on the stock block above, which was measured off screen_012.
// The tests at the foot of this file are that arithmetic written out, so a
// number that stopped following from stock's own is a failing test rather than
// a plate a few pixels off.
//
// THE HEIGHTS ARE FIXED AND THE WIDTHS ARE THE COVERS'. Every plate here is one
// of the two heights, and as wide as the cover in it would be at that height:
// the frame is the cover's outline plus the hairline, which is stock's register
// and round 21's. A fixed width with the artwork fitted inside it was the first
// render of this round and it put a 30 px band of paper down each side of the
// hero. So `plate_w` is the width, `hero_x`, `near_x_before` and `near_x_after`
// are the geometry, and 514 and 422 survive only as the widths of a plate with
// no artwork in it at all.
//
// THE SECTION is the paper between the row stock puts its first plate on (242)
// and the hairline above the two cards (1334), which is what the carousel gets
// in exchange for the row, the My Books stack and its two lines.
pub const CAROUSEL_TOP: f32 = COVER_Y;
pub const CAROUSEL_BOTTOM: f32 = RULE_Y;

/// The hero's height, which is the brief's own number. ITS WIDTH IS THE
/// COVER'S, and is [`plate_w`].
pub const HERO_H: f32 = 680.0;

/// The hero with NO COVER AT ALL, which is the one plate here that has a width
/// of its own.
///
/// A book with no artwork gets the book glyph in a frame, and a glyph has no
/// aspect to hug, so the frame keeps the plate the reader writes: 256 by 339
/// (`recents.rs`, `face.rs`), and 680 x 256 / 339 is 513.5, whose even
/// neighbour is 514. It is [`plate_w`] of no cover and is written out here
/// because the empty state and the harnesses both need the number.
pub const HERO_W: f32 = 514.0;
pub const HERO_X: f32 = (PAGE_W - HERO_W) / 2.0;

/// The narrowest and widest a cover is allowed to make its own plate.
///
/// A JACKET IS TALLER THAN IT IS WIDE, and every one of them this system has
/// seen sits between about 0.6 and 0.72. The two bounds are wider than that on
/// both sides, because they are not a taste: they are what stops a corrupt
/// header, a square placeholder or a landscape scan from putting a plate
/// through the page's margins or squeezing one down to a strip. A cover
/// outside them is drawn at the bound, which is a plate a few pixels off its
/// jacket rather than a row that broke.
pub const ASPECT_MIN: f32 = 0.55;
pub const ASPECT_MAX: f32 = 0.85;

/// How wide a plate `height` tall is for a cover of `w` by `h` pixels.
///
/// THE FRAME HUGS THE COVER, which is stock's own register and round 21's:
/// the frame is the cover's outline plus the hairline, whatever the cover's
/// aspect, and a plate of a fixed width with the artwork fitted inside it
/// leaves bands of paper down both sides that read as a bug in the picture.
/// So the plate is as wide as the cover would be at this height, and the
/// picture fills it.
///
/// ROUNDED TO AN EVEN NUMBER, because half of an even number is a whole number
/// of pixels and both of this layout's rules need that: the hero is centred on
/// a 1264 px page, and each neighbour shows exactly half of itself beyond the
/// hero's edge. A frame on a half pixel is a hairline drawn across two rows.
///
/// `None` is a book with no artwork, whose frame keeps the plate's own aspect
/// per [`HERO_W`].
pub fn plate_w(height: f32, cover: Option<(u32, u32)>) -> f32 {
    let aspect = match cover {
        Some((w, h)) if w > 0 && h > 0 => (w as f32 / h as f32).clamp(ASPECT_MIN, ASPECT_MAX),
        _ => COVER_W / COVER_H,
    };
    even(height * aspect)
}

/// The even number nearest `v`, which is [`plate_w`]'s last step and the
/// reason 680 x 256 / 339 comes out at 514 rather than 513.5.
fn even(v: f32) -> f32 {
    (v / 2.0).round() * 2.0
}

// --- round 39b: the same rule on the row and in the grid ---------------------
//
// [`plate_w`] was the carousel's. It is now every plate's, on all three
// surfaces that draw one: the stock row above, the carousel, and My Library's
// grid. The reader writes `<sha>.thumb.pgm` at the jacket's own size since this
// round (`reader/face.rs`), so the aspect a plate hugs is the jacket's on every
// screen rather than the 0.755 of the paper card the jacket used to be centred
// on.
//
// THE SLOTS DO NOT MOVE. The row's four are still at MARGIN + i * COVER_PITCH
// and the grid's eight are still on its own pitch, because the columns line up
// with the hairlines and the words below them and a slot that moved with its
// cover would make a ragged page out of a tidy one. What changes inside a slot
// is the plate: as wide as its jacket, centred, so a narrow book leaves paper
// on both sides of it and a wide one fills the slot.

/// Where a plate `plate` wide sits inside a slot `slot` wide that starts at
/// `at`.
///
/// CENTRED, and rounded to a whole pixel, because a hairline on a half pixel is
/// a line drawn across two rows. Both of this system's slot widths are even and
/// [`plate_w`] returns an even number, so the rounding never actually fires on
/// a plate this crate composes; it is here because the arithmetic is the same
/// arithmetic whatever a later slot width turns out to be.
///
/// A plate WIDER than its slot is left at the slot's own left edge rather than
/// hung off it: [`ASPECT_MAX`] bounds the width, but a slot narrower than the
/// bound allows would otherwise put artwork through the page's margin.
pub fn slot_plate_x(at: f32, slot: f32, plate: f32) -> f32 {
    if plate >= slot {
        return at;
    }
    at + ((slot - plate) / 2.0).round()
}

/// Where the row's plate `i` starts, which is stock's own pitch and is
/// unchanged by round 39b.
pub fn row_slot_x(i: usize) -> f32 {
    MARGIN + i as f32 * COVER_PITCH
}

/// Where a hero `hero_w` wide starts. CENTRED ON THE PAGE, whatever its width.
pub fn hero_x(hero_w: f32) -> f32 {
    (PAGE_W - hero_w) / 2.0
}

/// The two lines under the hero, on Home's own spacing: the first sits under
/// the plate exactly as `14% Read` sits under a cover in the row (17 px), and
/// the second is the 64 that separates `My Books` from `29 BOOKS`.
pub const HERO_LINE_GAP: f32 = PERCENT_Y - COVER_Y - COVER_H;
pub const HERO_LINE_PITCH: f32 = COUNT_Y - BOOKS_Y;
pub const HERO_LINE_H: f32 = PERCENT_H;

/// The whole hero: the plate and the two lines under it.
pub const HERO_BLOCK_H: f32 = HERO_H + HERO_LINE_GAP + HERO_LINE_PITCH + HERO_LINE_H;

/// Where it begins. The block is centred in the section, and 137 is the floor
/// of the 137.5 that would centre it exactly: a plate frame on a half pixel is
/// a hairline drawn across two rows, and the odd pixel is given to the paper
/// under the block rather than to the frame.
pub const HERO_Y: f32 = 379.0;
pub const HERO_TITLE_Y: f32 = HERO_Y + HERO_H + HERO_LINE_GAP;
pub const HERO_READ_Y: f32 = HERO_TITLE_Y + HERO_LINE_PITCH;

/// The neighbours: the brief's 560, centred on the hero's own middle row, with
/// HALF of each one behind the hero. Each of the two is as wide as its own
/// cover ([`plate_w`]), so the two are not the same width unless the two books
/// happen to be.
pub const NEAR_H: f32 = 560.0;
/// A neighbour with no cover, which is [`HERO_W`]'s number at 560: 422.8, whose
/// even neighbour is 422.
pub const NEAR_W: f32 = 422.0;
pub const NEAR_Y: f32 = HERO_Y + (HERO_H - NEAR_H) / 2.0;
pub const NEAR_X_BEFORE: f32 = HERO_X - NEAR_W / 2.0;
pub const NEAR_X_AFTER: f32 = HERO_X + HERO_W - NEAR_W / 2.0;

/// Where the neighbour BEFORE the hero starts.
///
/// "HALF HIDDEN" IS MEASURED OFF ITS OWN WIDTH, not off the hero's: this plate
/// straddles the hero's left edge, so exactly `near_w / 2` of it shows and the
/// other half is behind the hero, which is drawn over it. Both halves are whole
/// numbers of pixels because [`plate_w`] rounds to an even one.
pub fn near_x_before(hero_w: f32, near_w: f32) -> f32 {
    hero_x(hero_w) - near_w / 2.0
}

/// And the one after it, straddling the hero's right edge by the same rule.
pub fn near_x_after(hero_w: f32, near_w: f32) -> f32 {
    hero_x(hero_w) + hero_w - near_w / 2.0
}

/// Where the long-press menu goes on the hero.
///
/// NOT [`menu_at`]'s rule, and it cannot be: that box goes beside the cover
/// with a notch pointing back at it, and a hero centred on a 1264 px page
/// leaves at most 445 px of paper on each side of it - the narrowest plate a
/// cover is allowed to make ([`ASPECT_MIN`]) - against the 486 the box, its gap
/// and the page's own margin want. So the box is centred on the hero instead,
/// and the notch is not drawn: a notch points from the box back at the thing
/// the menu is about, and this box is ON the thing it is about.
///
/// It takes no width, and that is the point: the hero is centred on the page
/// whatever its cover, so the box centred on the page IS the box centred on the
/// hero for every width [`plate_w`] can return. The test says so over both
/// bounds rather than leaving it in this sentence.
///
/// Vertically it is centred on the plate and then held inside the page, which
/// is [`menu_at`]'s own rule unchanged.
pub fn carousel_menu_at(rows: usize) -> (f32, f32) {
    let h = menu_h(rows);
    let x = (PAGE_W - MENU_W) / 2.0;
    let mid = HERO_Y + HERO_H / 2.0;
    let top = (mid - h / 2.0).max(STATUS_H).min(PAGE_H - NAV_H - h).floor();
    (x, top)
}

// --- ROUND 39D: THE WIDE CAROUSEL, FIVE COVERS ------------------------------
//
// Ruled on 6 September 2026: "add a variant in settings for the Home carousel
// with 5 covers as well". A THIRD layout beside Kobo and Carousel, and it is
// the second one with two neighbours on each side of the hero instead of one:
// the inner pair half behind the hero, the outer pair half behind the inner
// pair, the whole row centred on the page and drawn outermost first.
//
// EVERY RULE OF ROUND 39 IS KEPT. The frame hugs the cover ([`plate_w`]),
// "half hidden" is exactly half and is measured off each plate's OWN width,
// every width is rounded to an even number so both halves are whole pixels,
// the block is centred in the section with the odd pixel under it, and the
// two lines under the hero are Home's own 17 and 64. What is new is one more
// pair of plates and the three heights they are drawn at.
//
// THE BRIEF'S THREE HEIGHTS ARE 680, 560 AND 460, AND THEY DO NOT FIT.
// The row spans exactly the sum of its three widths - each neighbour puts half
// of itself outside the plate it straddles, on both sides - so the widest row
// this layout can ever draw is the three plates at [`ASPECT_MAX`]:
//
//     even(680 x 0.85) + even(560 x 0.85) + even(460 x 0.85)
//       = 578 + 476 + 392 = 1446
//
// against the 1264 - 2 x 80 = 1104 the page's own margins leave. The outer
// plate's left edge would be at (1264 - 1446) / 2 = -91: not a plate a few
// pixels through the margin, but a cover mostly off the glass. So the brief's
// second sentence applies and THE THREE HEIGHTS ARE SCALED TOGETHER, by the
// largest factor of a thousandth whose three even heights keep that worst case
// inside the margins:
//
//     x 0.763 -> 518, 428, 350   worst case 440 + 364 + 298 = 1102, and the
//                                outer plate starts at x 81
//     x 0.764 -> 520, 428, 352   worst case 442 + 364 + 300 = 1106, and the
//                                outer plate starts at x 79, one pixel out
//
// Both of those lines are the test below rather than a claim in a comment.
// The heights are rounded to EVEN numbers so that each neighbour's inset from
// the hero - half the difference of two heights - is a whole row of pixels,
// which is what puts every plate in this row on one middle row.
/// The brief's three heights, before the scale. Written down because the
/// scale is only meaningful beside them and the test derives one from the
/// other.
pub const WIDE_ASKED: [f32; 3] = [680.0, 560.0, 460.0];

/// What they are multiplied by so that the widest row fits the page.
pub const WIDE_SCALE: f32 = 0.763;

/// The three heights: the hero, the inner neighbours, the outer ones.
pub const WIDE_HERO_H: f32 = 518.0;
pub const WIDE_INNER_H: f32 = 428.0;
pub const WIDE_OUTER_H: f32 = 350.0;

/// And the three plates a book with NO ARTWORK gets, which is [`plate_w`] of
/// no cover at each height and is what the empty state draws.
pub const WIDE_HERO_W: f32 = 392.0;
pub const WIDE_INNER_W: f32 = 324.0;
pub const WIDE_OUTER_W: f32 = 264.0;

/// The hero and its two lines, centred in the same section the three-cover
/// carousel is centred in, by the same rule: 437 px of paper over a block of
/// 655, and the odd pixel goes under the block rather than on to a frame.
pub const WIDE_BLOCK_H: f32 = WIDE_HERO_H + HERO_LINE_GAP + HERO_LINE_PITCH + HERO_LINE_H;
pub const WIDE_HERO_Y: f32 = 460.0;
pub const WIDE_TITLE_Y: f32 = WIDE_HERO_Y + WIDE_HERO_H + HERO_LINE_GAP;
pub const WIDE_READ_Y: f32 = WIDE_TITLE_Y + HERO_LINE_PITCH;

/// The four neighbours, all four centred on the hero's own middle row.
pub const WIDE_INNER_Y: f32 = WIDE_HERO_Y + (WIDE_HERO_H - WIDE_INNER_H) / 2.0;
pub const WIDE_OUTER_Y: f32 = WIDE_HERO_Y + (WIDE_HERO_H - WIDE_OUTER_H) / 2.0;

/// Where the row stands with five books that carry no artwork at all, which is
/// the arrangement the properties in `ui/screens.slint` default to.
pub const WIDE_HERO_X: f32 = (PAGE_W - WIDE_HERO_W) / 2.0;
pub const WIDE_INNER_X_BEFORE: f32 = WIDE_HERO_X - WIDE_INNER_W / 2.0;
pub const WIDE_INNER_X_AFTER: f32 = WIDE_HERO_X + WIDE_HERO_W - WIDE_INNER_W / 2.0;
pub const WIDE_OUTER_X_BEFORE: f32 = WIDE_INNER_X_BEFORE - WIDE_OUTER_W / 2.0;
pub const WIDE_OUTER_X_AFTER: f32 =
    WIDE_INNER_X_AFTER + WIDE_INNER_W - WIDE_OUTER_W / 2.0;

/// Where the OUTER neighbour before the hero starts.
///
/// The inner pair are [`near_x_before`] and [`near_x_after`] unchanged - a
/// plate straddling the hero's edge by half of itself is the same arithmetic
/// at any height - and this is that rule again one plate further out: the
/// outer plate straddles the inner plate's outer edge by half of ITS own
/// width, so exactly half of it shows and the other half is behind the plate
/// drawn over it.
pub fn wide_outer_x_before(hero_w: f32, inner_w: f32, outer_w: f32) -> f32 {
    near_x_before(hero_w, inner_w) - outer_w / 2.0
}

/// And the one after it, straddling the inner plate's right edge.
pub fn wide_outer_x_after(hero_w: f32, inner_w: f32, outer_w: f32) -> f32 {
    near_x_after(hero_w, inner_w) + inner_w - outer_w / 2.0
}

/// How wide the whole row is: the three widths, and nothing else.
///
/// Each neighbour contributes exactly half of itself beyond the plate it
/// straddles, on each side, so the span from the outer plate's left edge to
/// the other one's right edge is the sum of the three. It is written here
/// because it is the one number the page's margins have anything to say about.
pub fn wide_span(hero_w: f32, inner_w: f32, outer_w: f32) -> f32 {
    hero_w + inner_w + outer_w
}

/// Where the long-press menu goes on the wide carousel's hero.
///
/// [`carousel_menu_at`]'s box, on this layout's own hero: centred on the page,
/// which is centred on the hero, with no notch. The argument for not putting
/// it beside the cover is a different one here and lands in the same place -
/// the paper beside this hero is not paper at all but the four neighbours, so
/// a box out there would open on top of the books it is not about.
pub fn wide_menu_at(rows: usize) -> (f32, f32) {
    let h = menu_h(rows);
    let x = (PAGE_W - MENU_W) / 2.0;
    let mid = WIDE_HERO_Y + WIDE_HERO_H / 2.0;
    let top = (mid - h / 2.0).max(STATUS_H).min(PAGE_H - NAV_H - h).floor();
    (x, top)
}

/// The My Books stack's plate, which is what round 24's tile was measured
/// against and what the app plate's aspect still comes from.
pub const STACK_W: f32 = 264.0;
pub const STACK_H: f32 = 350.0;

// --- MY APPS IS A LIST NOW (round 40d) ---------------------------------------
//
// Ruled on 6 September 2026: "best to reuse the design language layout and tabs
// from My Library instead for My Apps". Round 24's grid and round 40's rows of
// tiles are gone, and with them every number this file held about them: the
// row's span, its chevrons, its columns, its 180 by 239 plate, its band and its
// pitch, and the arithmetic that put a long-press menu beside a tile.
//
// WHAT REPLACED THEM IS libra2-launcher/src/library.rs's OWN BLOCK. My Apps stands on
// `LIST_TOP` and `LIST_ROW`, its tabs on `TAB_Y`, its menu is placed by
// `library::menu_at` off a row's own ellipsis, and its pages are
// `library::pages`. There is nothing left here for the two screens to disagree
// about, which is the point of the round.

/// The long-press menu (fb-121407).
pub const MENU_W: f32 = 380.0;
pub const MENU_BORDER: f32 = 3.0;
pub const MENU_PAD: f32 = 6.0;
pub const MENU_ROW_H: f32 = 91.0;
/// The gap between the cover's edge and the box, which is what the notch lives
/// in: stock's cover ends at 335 and its box begins at 363.
pub const MENU_GAP: f32 = 28.0;

/// How tall a menu of `rows` rows is.
pub fn menu_h(rows: usize) -> f32 {
    2.0 * MENU_BORDER + 2.0 * MENU_PAD + rows as f32 * MENU_ROW_H
}

/// Where the long-press menu goes, given the book it was opened on.
///
/// Stock puts it to the RIGHT of the cover with a notch on its left edge
/// pointing back at the book: in fb-121407 the cover ends at x 335 and the box
/// begins at 363. Ours does the same for as long as the box fits between the
/// cover and the right margin, and goes to the LEFT of the cover when it does
/// not - which is the third and fourth books of a four-book row. The notch
/// turns over with it, so it always points at the book the menu is about.
///
/// Vertically it is centred on the plate and then held inside the page, so a
/// menu can never open with rows off the top or under the navigation bar.
///
/// Returns the top-left corner and whether the notch is on the left.
pub fn menu_at(index: usize, rows: usize) -> (f32, f32, bool) {
    let cover_x = MARGIN + index as f32 * COVER_PITCH;
    let h = menu_h(rows);
    let right = cover_x + COVER_W + MENU_GAP;
    let notch_left = right + MENU_W <= PAGE_W - RULE_MARGIN;
    let x = if notch_left { right } else { cover_x - MENU_GAP - MENU_W };
    let mid = COVER_Y + COVER_H / 2.0;
    let top = (mid - h / 2.0).max(STATUS_H).min(PAGE_H - NAV_H - h);
    (x, top, notch_left)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The four plates land between the same two margins the hairlines below
    /// them use, with equal paper between them. That is what settles the
    /// pitch, because screen_012 has one book on the row and cannot.
    #[test]
    fn four_plates_fill_the_row_between_the_margins() {
        let last = MARGIN + 3.0 * COVER_PITCH + COVER_W;
        assert!(
            (last - (PAGE_W - RULE_MARGIN - 1.0)).abs() <= 1.0,
            "the fourth plate ends on the hairline's own right edge, not {last}"
        );
        let gap = COVER_PITCH - COVER_W;
        assert_eq!(gap, 27.0, "and the paper between two plates is even");
    }

    /// The two cards and the hairline share one grid: two columns and a
    /// gutter, on the rule's own margins.
    #[test]
    fn the_two_cards_span_the_rule() {
        assert_eq!(RULE_MARGIN * 2.0 + CARD_W * 2.0 + CARD_GAP, PAGE_W);
    }

    /// The words drawn and the acts performed are one list, row for row.
    #[test]
    fn every_row_of_the_menu_does_something_and_no_row_does_two_things() {
        let acts: Vec<Row> = (0..MENU.len()).map(|i| row(i).expect("a row")).collect();
        assert_eq!(
            acts,
            vec![
                Row::Open(""),
                Row::Open("details"),
                Row::MarkFinished,
                Row::Remove,
                Row::Open("annotations"),
            ]
        );
        assert_eq!(row(MENU.len()), None, "there is no sixth row");
        // The three landings are the three the reader knows (sheets::Landing),
        // and `stats` is the Stats card's rather than a menu row's.
        for act in acts {
            if let Row::Open(to) = act {
                assert!(matches!(to, "" | "details" | "annotations"), "{to:?}");
            }
        }
    }

    /// Round 40d: the app plate keeps the My Books stack's own aspect, at the
    /// book plate's own box.
    ///
    /// The stack is 264 by 350 on screen_012 and the list row's plate is 124 by
    /// 164 (`library::PLATE_W` and `PLATE_H`, measured off screen_002). The
    /// two are the same shape to within half a pixel, which is why an app's
    /// glyph in a book's plate does not read as a different box.
    #[test]
    fn the_app_plate_is_the_book_plate_and_keeps_the_stacks_aspect() {
        let want = crate::library::PLATE_W * STACK_H / STACK_W;
        assert!(
            (crate::library::PLATE_H - want).abs() <= 2.0,
            "the plate is {} against {want}",
            crate::library::PLATE_H
        );
    }

    /// Round 39: the hero and its two neighbours are the brief's two heights,
    /// and everything else follows from stock.
    #[test]
    fn the_carousel_is_the_brief_two_heights_and_the_plate_own_aspect() {
        // The brief's two heights, which are the only two numbers here that
        // were not worked out from something else.
        assert_eq!(HERO_H, 680.0);
        assert_eq!(NEAR_H, 560.0);

        // A book with NO COVER keeps the plate the reader writes, to within
        // half a pixel of the even number beside it.
        let want = HERO_H * COVER_W / COVER_H;
        assert!((HERO_W - want).abs() <= 0.5, "the hero is {HERO_W} against {want}");
        assert_eq!(HERO_W, plate_w(HERO_H, None), "which is what plate_w answers");
        assert_eq!(NEAR_W, plate_w(NEAR_H, None));
        assert_eq!(HERO_X, 375.0, "and it is centred on the page");
        assert_eq!(HERO_X + HERO_W, PAGE_W - HERO_X, "on both sides");

        // The block is centred in the section, to the pixel below.
        let free = (CAROUSEL_BOTTOM - CAROUSEL_TOP) - HERO_BLOCK_H;
        assert_eq!(free, 275.0, "the paper the section has over the hero block");
        assert_eq!(
            HERO_Y,
            (CAROUSEL_TOP + free / 2.0).floor(),
            "the block is centred and the odd pixel goes under it"
        );
        assert_eq!(HERO_Y - CAROUSEL_TOP, 137.0);
        assert_eq!(CAROUSEL_BOTTOM - (HERO_READ_Y + HERO_LINE_H), 138.0);

        // The two lines are Home's own spacing, not a second set of numbers.
        assert_eq!(HERO_LINE_GAP, 17.0, "`14% Read` under a cover in the row");
        assert_eq!(HERO_LINE_PITCH, 64.0, "`29 BOOKS` under `My Books`");
        assert_eq!(HERO_TITLE_Y, 1076.0);
        assert_eq!(HERO_READ_Y, 1140.0);

        // The neighbours sit on the hero's own middle row, which is the one
        // number of theirs that is not worked out from a cover.
        assert_eq!(NEAR_Y, 439.0);
        assert_eq!(NEAR_Y + NEAR_H / 2.0, HERO_Y + HERO_H / 2.0, "one middle row");
        // And a row of three coverless books is the arrangement those three
        // constants describe: 422 wide at 164 and 678, exactly half hidden.
        assert_eq!(near_x_before(HERO_W, NEAR_W), NEAR_X_BEFORE);
        assert_eq!(near_x_after(HERO_W, NEAR_W), NEAR_X_AFTER);
        assert_eq!(NEAR_X_BEFORE, 164.0);
        assert_eq!(NEAR_X_AFTER, 678.0);
        assert_eq!(
            NEAR_X_BEFORE,
            PAGE_W - (NEAR_X_AFTER + NEAR_W),
            "and three plates of one width are symmetrical about the page"
        );
    }

    /// Round 39, fixed after the first render: THE FRAME HUGS THE COVER.
    ///
    /// The plate is as wide as the cover would be at the plate's height, so a
    /// 0.65 jacket and a 0.75 one get frames of different widths and neither
    /// gets a band of paper down its sides. This is the rule; 514 and 422 are
    /// no longer the answer for anything but a book with no artwork at all.
    #[test]
    fn a_plate_is_as_wide_as_the_cover_in_it() {
        // The two aspects the harnesses draw, and the arithmetic in full.
        assert_eq!(plate_w(HERO_H, Some((650, 1000))), 442.0, "680 x 0.65");
        assert_eq!(plate_w(NEAR_H, Some((650, 1000))), 364.0, "560 x 0.65");
        assert_eq!(plate_w(HERO_H, Some((750, 1000))), 510.0, "680 x 0.75");
        assert_eq!(plate_w(NEAR_H, Some((750, 1000))), 420.0, "560 x 0.75");
        // The plate the reader writes today, which is 256 by 339 and lands on
        // the coverless width because that IS the plate's own aspect.
        assert_eq!(plate_w(HERO_H, Some((256, 339))), HERO_W);
        assert_eq!(plate_w(NEAR_H, Some((256, 339))), NEAR_W);

        // EVERY WIDTH IS EVEN, at both heights, right across the two bounds and
        // past them: half of it has to be a whole number of pixels or the hero
        // is centred on a half pixel and a neighbour is half hidden by half of
        // one.
        for h in [HERO_H, NEAR_H] {
            for w in 100..=1200u32 {
                let got = plate_w(h, Some((w, 1000)));
                assert_eq!(got % 2.0, 0.0, "a {w} by 1000 cover gives {got} at {h}");
            }
        }

        // A COVER THAT IS NOT A JACKET IS HELD AT THE BOUND rather than allowed
        // through it: a square placeholder, a landscape scan, a header of
        // zeroes. None of the four breaks the row.
        assert_eq!(plate_w(HERO_H, Some((1000, 1000))), even(HERO_H * ASPECT_MAX));
        assert_eq!(plate_w(HERO_H, Some((2000, 1000))), even(HERO_H * ASPECT_MAX));
        assert_eq!(plate_w(HERO_H, Some((100, 1000))), even(HERO_H * ASPECT_MIN));
        assert_eq!(plate_w(HERO_H, Some((0, 0))), HERO_W, "and no size is no cover");

        // AND NOTHING THE TWO BOUNDS ALLOW LEAVES THE PAGE. Every combination
        // of a hero and a neighbour inside them is checked rather than the two
        // corners, because the worst case is one wide plate beside the other
        // and it is cheaper to try them all than to argue about which it is.
        let widths = |h: f32| -> Vec<f32> {
            (55..=85).map(|p| plate_w(h, Some((p as u32 * 10, 1000)))).collect()
        };
        for hero in widths(HERO_H) {
            let hx = hero_x(hero);
            assert_eq!(hx + hero, PAGE_W - hx, "a hero of {hero} is centred");
            for near in widths(NEAR_H) {
                let before = near_x_before(hero, near);
                let after = near_x_after(hero, near);
                // Exactly half of each neighbour shows, measured off ITS width.
                assert_eq!(hx - before, near / 2.0, "{hero} and {near}: the left half");
                assert_eq!(
                    after + near - (hx + hero),
                    near / 2.0,
                    "{hero} and {near}: the right half"
                );
                // And both plates are inside the page's own margins.
                assert!(before >= MARGIN, "{hero} and {near}: the left one at {before}");
                assert!(
                    after + near <= PAGE_W - RULE_MARGIN,
                    "{hero} and {near}: the right one ends at {}",
                    after + near
                );
            }
        }
    }

    /// Round 39d: the wide carousel is the brief's three heights, scaled by
    /// the one factor that makes the widest row this layout can draw fit
    /// between the page's own margins.
    #[test]
    fn the_wide_carousel_is_the_brief_three_heights_scaled_to_the_page() {
        // The brief's own three, and the two the three-cover carousel already
        // draws at: this layout adds a height rather than restating two.
        assert_eq!(WIDE_ASKED, [680.0, 560.0, 460.0]);
        assert_eq!(WIDE_ASKED[0], HERO_H);
        assert_eq!(WIDE_ASKED[1], NEAR_H);

        // THE SCALE IS APPLIED TO ALL THREE AND THE RESULT IS ROUNDED EVEN, so
        // half the difference of any two of them is a whole row of pixels.
        let heights = [WIDE_HERO_H, WIDE_INNER_H, WIDE_OUTER_H];
        for (i, h) in heights.iter().enumerate() {
            assert_eq!(*h, even(WIDE_ASKED[i] * WIDE_SCALE), "height {i}");
            assert_eq!(h % 2.0, 0.0, "height {i} is even");
        }
        assert_eq!(heights, [518.0, 428.0, 350.0]);

        // THE WORST CASE IS THE THREE PLATES AT THE WIDEST ASPECT ALLOWED,
        // because the row spans exactly the sum of its three widths. The
        // brief's own heights are 1446 wide there, against the 1104 the
        // margins leave, which is why they are scaled at all.
        let widest = |h: f32| plate_w(h, Some((850, 1000)));
        let room = PAGE_W - 2.0 * MARGIN;
        assert_eq!(room, 1104.0);
        assert_eq!(
            wide_span(widest(680.0), widest(560.0), widest(460.0)),
            1446.0,
            "the brief's three heights are 342 px too wide for the page"
        );
        let span = wide_span(widest(WIDE_HERO_H), widest(WIDE_INNER_H), widest(WIDE_OUTER_H));
        assert_eq!(span, 1102.0, "440 + 364 + 298");
        assert!(span <= room, "and it is inside the margins");
        assert_eq!((PAGE_W - span) / 2.0, 81.0, "one pixel of paper past the margin");

        // AND THE NEXT THOUSANDTH UP IS NOT, which is what says this factor is
        // the largest one rather than a number somebody liked.
        let up = WIDE_SCALE + 0.001;
        let taller: Vec<f32> = WIDE_ASKED.iter().map(|h| even(h * up)).collect();
        assert_eq!(taller, vec![520.0, 428.0, 352.0]);
        assert_eq!(
            wide_span(widest(taller[0]), widest(taller[1]), widest(taller[2])),
            1106.0,
            "which would put the outer plate a pixel through the margin"
        );

        // A BOOK WITH NO ARTWORK gets the plate the reader writes at each of
        // the three heights, which is what the empty state and the harnesses
        // draw and what the .slint's properties default to.
        assert_eq!(WIDE_HERO_W, plate_w(WIDE_HERO_H, None));
        assert_eq!(WIDE_INNER_W, plate_w(WIDE_INNER_H, None));
        assert_eq!(WIDE_OUTER_W, plate_w(WIDE_OUTER_H, None));
        assert_eq!([WIDE_HERO_W, WIDE_INNER_W, WIDE_OUTER_W], [392.0, 324.0, 264.0]);

        // THE BLOCK IS CENTRED IN THE SAME SECTION, by round 39's own rule:
        // the odd pixel goes to the paper under the block and not on to a
        // frame.
        assert_eq!(WIDE_BLOCK_H, 655.0);
        let free = (CAROUSEL_BOTTOM - CAROUSEL_TOP) - WIDE_BLOCK_H;
        assert_eq!(free, 437.0);
        assert_eq!(WIDE_HERO_Y, (CAROUSEL_TOP + free / 2.0).floor());
        assert_eq!(WIDE_HERO_Y, 460.0);
        assert_eq!(CAROUSEL_BOTTOM - (WIDE_READ_Y + HERO_LINE_H), 219.0);
        assert_eq!(WIDE_TITLE_Y, 995.0);
        assert_eq!(WIDE_READ_Y, 1059.0);

        // ALL FIVE PLATES SIT ON ONE MIDDLE ROW, and that row is a whole
        // pixel because the three heights are even.
        let mid = WIDE_HERO_Y + WIDE_HERO_H / 2.0;
        assert_eq!(WIDE_INNER_Y + WIDE_INNER_H / 2.0, mid);
        assert_eq!(WIDE_OUTER_Y + WIDE_OUTER_H / 2.0, mid);
        assert_eq!([WIDE_INNER_Y, WIDE_OUTER_Y], [505.0, 544.0]);
        assert_eq!(mid, 719.0, "which is the three-cover hero's middle row too");

        // And the row five coverless books stand in, to the pixel.
        assert_eq!(WIDE_HERO_X, 436.0);
        assert_eq!(WIDE_INNER_X_BEFORE, 274.0);
        assert_eq!(WIDE_INNER_X_AFTER, 666.0);
        assert_eq!(WIDE_OUTER_X_BEFORE, 142.0);
        assert_eq!(WIDE_OUTER_X_AFTER, 858.0);
        assert_eq!(WIDE_INNER_X_BEFORE, near_x_before(WIDE_HERO_W, WIDE_INNER_W));
        assert_eq!(WIDE_INNER_X_AFTER, near_x_after(WIDE_HERO_W, WIDE_INNER_W));
        assert_eq!(
            WIDE_OUTER_X_BEFORE,
            wide_outer_x_before(WIDE_HERO_W, WIDE_INNER_W, WIDE_OUTER_W)
        );
        assert_eq!(
            WIDE_OUTER_X_AFTER,
            wide_outer_x_after(WIDE_HERO_W, WIDE_INNER_W, WIDE_OUTER_W)
        );
        assert_eq!(
            WIDE_OUTER_X_BEFORE,
            PAGE_W - (WIDE_OUTER_X_AFTER + WIDE_OUTER_W),
            "five plates of one width are symmetrical about the page"
        );
    }

    /// Round 39d: and nothing five covers of ANY allowed aspect can do puts a
    /// plate through the margins or hides more than half of a neighbour.
    #[test]
    fn the_wide_row_holds_its_rule_at_every_aspect_the_clamp_allows() {
        let widths = |h: f32| -> Vec<f32> {
            (55..=85).map(|p| plate_w(h, Some((p as u32 * 10, 1000)))).collect()
        };
        // Every combination of a hero and a pair, rather than the corners:
        // the two sides are placed independently off their own widths, so the
        // worst case is one wide plate beside another and it is cheaper to try
        // them all than to argue about which it is.
        for hero in widths(WIDE_HERO_H) {
            let hx = hero_x(hero);
            assert_eq!(hx + hero, PAGE_W - hx, "a hero of {hero} is centred");
            for inner in widths(WIDE_INNER_H) {
                let ib = near_x_before(hero, inner);
                let ia = near_x_after(hero, inner);
                assert_eq!(hx - ib, inner / 2.0, "{hero}/{inner}: the inner left half");
                assert_eq!(
                    ia + inner - (hx + hero),
                    inner / 2.0,
                    "{hero}/{inner}: the inner right half"
                );
                for outer in widths(WIDE_OUTER_H) {
                    let ob = wide_outer_x_before(hero, inner, outer);
                    let oa = wide_outer_x_after(hero, inner, outer);
                    // HALF OF EACH OUTER PLATE SHOWS, measured off its own
                    // width against the inner plate's outer edge.
                    assert_eq!(ib - ob, outer / 2.0, "{hero}/{inner}/{outer}: the left half");
                    assert_eq!(
                        oa + outer - (ia + inner),
                        outer / 2.0,
                        "{hero}/{inner}/{outer}: the right half"
                    );
                    // AND BOTH ENDS ARE INSIDE THE PAGE'S OWN MARGINS.
                    assert!(ob >= MARGIN, "{hero}/{inner}/{outer}: the left one at {ob}");
                    assert!(
                        oa + outer <= PAGE_W - MARGIN,
                        "{hero}/{inner}/{outer}: the right one ends at {}",
                        oa + outer
                    );
                    // The span is the sum of the three, which is what the
                    // margin arithmetic above is allowed to assume.
                    assert_eq!(oa + outer - ob, wide_span(hero, inner, outer));
                }
            }
        }
    }

    /// Round 39d: the menu on the wide hero is the three-cover carousel's box,
    /// on this layout's own plate.
    #[test]
    fn the_menu_on_the_wide_hero_is_centred_on_it_too() {
        let rows = MENU.len();
        let h = menu_h(rows);
        let (x, y) = wide_menu_at(rows);
        assert_eq!(x, (PAGE_W - MENU_W) / 2.0, "centred on the page, as the hero is");
        assert!(x >= RULE_MARGIN && x + MENU_W <= PAGE_W - RULE_MARGIN);
        assert!(y >= STATUS_H && y + h <= PAGE_H - NAV_H, "and clear of both bars");
        // THE BOX CENTRED ON THE PAGE IS THE BOX CENTRED ON THIS HERO for
        // every width a cover can give it, which is why this function takes no
        // width either.
        for p in 55..=85u32 {
            let w = plate_w(WIDE_HERO_H, Some((p * 10, 1000)));
            assert_eq!(x, hero_x(w) + w / 2.0 - MENU_W / 2.0, "a hero of {w}");
        }
        // The two heroes share a middle row, so the two carousels open the
        // same box on the same rows. That is arithmetic and not a coincidence
        // worth relying on, so it is written down where a height that moved
        // would show up.
        assert_eq!((x, y), carousel_menu_at(rows));
        assert_eq!(y, 482.0);
    }

    /// Round 39b: the same rule on Home's stock row and in My Library's grid,
    /// and the slots do not move.
    #[test]
    fn the_row_and_the_grid_hug_their_jackets_in_slots_that_stay_put() {
        // THE ROW. Stock's plate is 339 tall, so a book with no artwork keeps
        // the 256 screen_012 measures and a jacket takes its own width.
        assert_eq!(plate_w(COVER_H, None), COVER_W, "no artwork keeps stock's own box");
        assert_eq!(plate_w(COVER_H, Some((650, 1000))), 220.0, "339 x 0.65");
        assert_eq!(plate_w(COVER_H, Some((750, 1000))), 254.0, "339 x 0.75");

        // THE GRID. My Library's plate is 336 tall (libra2-launcher/src/library.rs's COVER_H,
        // measured off stock's own cover view), and the same arithmetic gives
        // the slot's own 254 for a book with no artwork.
        assert_eq!(plate_w(336.0, None), 254.0, "the grid's own box");
        assert_eq!(plate_w(336.0, Some((650, 1000))), 218.0, "336 x 0.65");

        // THE SLOTS DO NOT MOVE. Four plates on stock's pitch from stock's
        // margin, whatever is in them.
        assert_eq!(row_slot_x(0), MARGIN);
        assert_eq!(row_slot_x(3), MARGIN + 3.0 * COVER_PITCH);
        assert_eq!(row_slot_x(3), 929.0, "screen_012's fourth column");

        // AND A NARROWER PLATE IS CENTRED IN ITS SLOT, so the columns line up
        // under covers of different widths.
        assert_eq!(slot_plate_x(MARGIN, COVER_W, 220.0), MARGIN + 18.0);
        assert_eq!(slot_plate_x(MARGIN, COVER_W, COVER_W), MARGIN, "a full slot is flush");
        assert_eq!(
            slot_plate_x(MARGIN, COVER_W, 300.0),
            MARGIN,
            "and a plate wider than its slot is not hung off the left of it"
        );
        // Every width the bounds allow, centred to a whole pixel and inside
        // its own slot.
        for w in 100..=254u32 {
            let x = slot_plate_x(MARGIN, COVER_W, w as f32);
            assert_eq!(x, x.round(), "a hairline on a half pixel is two rows of grey");
            assert!(x >= MARGIN && x + w as f32 <= MARGIN + COVER_W, "inside the slot");
        }
    }

    /// Round 39: the menu on the hero is centred on it, because there is no
    /// room beside a hero of ANY width for stock's own arrangement.
    #[test]
    fn the_menu_on_the_hero_is_centred_because_it_cannot_go_beside_it() {
        let rows = MENU.len();
        let h = menu_h(rows);
        // The premise, stated as a check rather than in a comment, and stated
        // over every width a cover can give the hero rather than over one:
        // neither side has room for the box stock puts beside a cover, and the
        // widest paper there can ever be beside a hero is the narrowest plate's.
        for p in 55..=85u32 {
            let w = plate_w(HERO_H, Some((p * 10, 1000)));
            let x = hero_x(w);
            assert!(x + w + MENU_GAP + MENU_W > PAGE_W - RULE_MARGIN, "a hero of {w}");
            assert!(x - MENU_GAP - MENU_W < RULE_MARGIN, "a hero of {w}");
            // AND THE BOX CENTRED ON THE PAGE IS THE BOX CENTRED ON THIS HERO,
            // which is why carousel_menu_at takes no width at all.
            assert_eq!(
                (PAGE_W - MENU_W) / 2.0,
                x + w / 2.0 - MENU_W / 2.0,
                "a hero of {w} is centred on the page, so its box is too"
            );
        }

        let (x, y) = carousel_menu_at(rows);
        assert_eq!(x, (PAGE_W - MENU_W) / 2.0, "centred on the page, as the hero is");
        assert!(x >= RULE_MARGIN && x + MENU_W <= PAGE_W - RULE_MARGIN);
        assert!(y >= STATUS_H && y + h <= PAGE_H - NAV_H, "and clear of both bars");
        assert_eq!(y, 482.0, "centred on the hero's plate, on a whole row");
        // A box of one row is still centred on the hero and still inside the
        // page, which is the arithmetic rather than the five rows it is used
        // with.
        let (_, y1) = carousel_menu_at(1);
        assert!(y1 > y, "fewer rows sit lower, because the middle is the middle");
    }

    /// Round 21: the menu opens beside the book it is about, on whichever side
    /// it fits, and never over either bar.
    #[test]
    fn the_menu_lands_beside_the_book_it_is_about() {
        let rows = 5;
        let h = menu_h(rows);
        assert_eq!(h, 473.0, "five of stock's seven rows in stock's own box");

        let mut sides = Vec::new();
        for i in 0..4 {
            let (x, y, notch_left) = menu_at(i, rows);
            sides.push(notch_left);
            assert!(x >= RULE_MARGIN, "book {i}: the box starts at {x}");
            assert!(
                x + MENU_W <= PAGE_W - RULE_MARGIN,
                "book {i}: the box ends at {}",
                x + MENU_W
            );
            assert!(y >= STATUS_H, "book {i}: the box starts at {y}");
            assert!(y + h <= PAGE_H - NAV_H, "book {i}: the box ends at {}", y + h);
            let cover_x = MARGIN + i as f32 * COVER_PITCH;
            if notch_left {
                assert_eq!(x, cover_x + COVER_W + MENU_GAP, "book {i}: right of the cover");
            } else {
                assert_eq!(x + MENU_W + MENU_GAP, cover_x, "book {i}: left of the cover");
            }
        }
        // The first two fit to the right, which is stock's arrangement; the
        // last two would run off the margin and turn over.
        assert_eq!(sides, vec![true, true, false, false]);

        // Stock's own box, to the pixel: the cover ends at 335 and the box
        // begins at 363.
        let (x, _, _) = menu_at(0, rows);
        assert_eq!(x, 364.0, "one past stock's 363, because our plate is 256 at x 80");
    }

    /// The card's glyph box is a number in two files since round 47, and this
    /// holds them together: the scene lays the mark out in `home-card-glyph`
    /// and Rust sizes the Stats card's plate against [`CARD_GLYPH`]. A change
    /// to one without the other would draw a plate that does not fill its own
    /// box, with nothing to say so.
    #[test]
    fn the_card_glyph_is_the_scenes_own_box() {
        const THEME: &str = include_str!("../ui/theme.slint");
        let want = format!("home-card-glyph: {}px;", CARD_GLYPH as i32);
        assert!(
            THEME.contains(&want),
            "ui/theme.slint must declare {want:?} so the plate and the sky glyph share a box"
        );
    }
}
