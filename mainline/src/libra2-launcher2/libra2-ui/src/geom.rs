//! Where every piece of the reading view sits, in panel pixels.
//!
//! THIS FILE IS A MEASUREMENT, not a design. Every number in it was read off
//! the framebuffer dumps in `~/Downloads/kobostockui/reader2/png/` with the
//! scratchpad decoder, and the frame each one came from is named beside it.
//! `docs/reader/round-4-bars.md` carries the same table in prose with the
//! measurement method; this is the copy the code and the tests share, so a
//! number cannot be right in one place and wrong in the other.
//!
//! # The one rule the whole layout rests on
//!
//! **The bars are overlays with fixed pockets and the body never moves.**
//! `fb-114501` (bars shown) and `fb-114418` (bars hidden) are the same page
//! of the same book, and their body ink is identical to the pixel: rows 256 to
//! 1317, x 96 to 1172. So the engine's page box is the same in both states and
//! the chrome draws over the pockets above and below it. [`Geom::body`] is
//! that box, and `bars_do_not_move_the_body` is the test that pins it.
//!
//! ROUND 56 CHANGED WHAT THE POCKET COVERS AND NOT THE RULE. The box's foot is
//! 1465 and the footer's hairline is at 1344, so with the bars up the chrome
//! stands over the last 121 rows of the page. It covers them in paper first
//! ([`Geom::foot_pocket`]), the way the Aa band covers the page in
//! `fb-120401`, and they come back when the bars go away. The body still does
//! not move.
//!
//! # Why the numbers are offsets and not constants
//!
//! Because the same table has to serve both orientations. `screen_008` is the
//! landscape frame of the same view at 1680 by 1264, and every measurement in
//! it is the portrait one re-anchored: the status clock and the back arrow are
//! at the same x from the LEFT, the five bar icons at the same x from the
//! RIGHT, the body's top at the same y, and the whole footer at the same y
//! from the BOTTOM. Not one number had to be scaled. So this file holds edge
//! offsets and [`Geom`] resolves them against a surface, and the landscape
//! table in the tests is the portrait table with two different edges rather
//! than a second set of measurements.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason, in full: `libra2-reader/tests/reader-pure.rs` pulls it in
//! on its own, so the table below is checked by the crate's ordinary
//! `cargo test` with no `reader` feature, no engine and no panel.

// ---------------------------------------------------------------------------
// the status strip (bars shown), from fb-114501 and screen_008

/// First and last row of ink in the status strip. Measured 20 to 45 in both
/// orientations.
pub const STATUS_TOP: usize = 20;
pub const STATUS_BOTTOM: usize = 45;

/// The clock's own ink: left edge, and the rows its digits occupy.
///
/// `11:45` in `fb-114501` runs x 53 to 124 and rows 23 to 43, so the cap
/// height is 21 px, which is the sans at 29 px on this panel
/// (`Theme.size-status`, cap 0.714 em).
pub const CLOCK_X: usize = 53;
pub const CLOCK_CAP_TOP: usize = 23;
pub const CLOCK_CAP_H: usize = 21;

/// The grabber: the short rule stock draws near the middle of the strip.
///
/// It is NOT centred, and that is measured rather than assumed: it runs x 621
/// to 670 on the 1264 panel and x 829 to 878 on the 1680 one, which is the
/// same 11 px left of centre in both. One pixel tall, pure black, 50 wide.
pub const GRABBER_W: usize = 50;
pub const GRABBER_LEFT_OF_CENTRE: usize = 11;
pub const GRABBER_Y: usize = 34;

/// The battery gauge's ink centre, as an offset from the RIGHT edge, and its
/// glyph box.
///
/// Ink 1171 to 1225 by rows 20 to 45 in portrait and 1587 to 1641 in
/// landscape: 55 by 26 both times, centred 66 px in from the right edge. 70 px
/// is the box that draws that ink through `IcBattery`, which is the shell's
/// own `Theme.bar-icon` and was set from the same gauge in IMG_2517.
///
/// THE INK IS WHAT IS RECORDED HERE, not the box, and the difference matters
/// by three pixels: `IcBattery` draws its body between 7.9 and 16.1 of its own
/// 24 unit grid, so a 70 px box whose ink lands on row 20 has its top edge
/// three rows ABOVE the panel. The box is placed from these numbers in
/// `ui/reader.slint`, where a negative offset is ordinary, and everything that
/// asks a question about the gauge - the tests, the hit test, the pixel
/// comparison - asks about the ink.
pub const BATTERY_FROM_RIGHT: usize = 66;
pub const BATTERY_BOX: usize = 70;
pub const BATTERY_INK_W: usize = 55;
pub const BATTERY_INK_H: usize = 26;

// ---------------------------------------------------------------------------
// the top bar (bars shown), from fb-114501, screen_006 and screen_008

/// The bar's ink rows, and the centre line every glyph in it sits on.
pub const BAR_TOP: usize = 84;
pub const BAR_BOTTOM: usize = 131;
pub const BAR_MID: usize = 108;

/// The back arrow's ink: 35 to 69 by 93 to 122, so 35 by 30 centred on x 52.
pub const BACK_ARROW_CX: usize = 52;
pub const BACK_ARROW_INK_W: usize = 35;

/// `Back to My Books`: ink from x 108, cap top 96, cap height 24, which is the
/// sans-bold at 34 px. The label is the same in landscape, at the same x.
pub const BACK_LABEL_X: usize = 108;
pub const BACK_LABEL_CAP_TOP: usize = 96;
pub const BACK_LABEL_CAP_H: usize = 24;

/// The five bar icons, as ink-centre offsets from the RIGHT edge, in the order
/// stock draws them: rotate lock, brightness, Aa, gear, overflow.
///
/// Measured in portrait (1264) and confirmed in landscape (1680): 841, 931.5,
/// 1017, 1103.5, 1198.5 become 1257, 1347.5, 1433, 1519.5, 1614.5, which is
/// the same five offsets to the half pixel. The halves are dropped here
/// because a glyph box is placed on whole pixels; the drop is at most one
/// pixel and it is the same pixel in both orientations.
pub const ICON_ROTATE_FROM_RIGHT: usize = 423;
pub const ICON_LIGHT_FROM_RIGHT: usize = 332;
pub const ICON_AA_FROM_RIGHT: usize = 247;
pub const ICON_GEAR_FROM_RIGHT: usize = 160;
pub const ICON_MORE_FROM_RIGHT: usize = 65;

/// The hairline under the top bar: one pixel, pure black, full width, y = 158.
pub const BAR_RULE_Y: usize = 158;

/// The disc an icon becomes while its panel is open.
///
/// 80 px across, centred on the icon's own ink centre, with the glyph knocked
/// out of it in paper. Measured on the two frames that have a panel open:
/// `fb-120911` (rotate) x 801 to 880 and `fb-120519` (brightness) x 892 to
/// 971, both rows 68 to 147.
///
/// SCREEN_006's OVERFLOW DISC IS 70 AND IS NOT THIS. That frame was taken by
/// a menu action, so the ellipsis is caught in its PRESSED state with no panel
/// under it (`docs/reader-survey/photos.md` 4.0). This round draws no pressed
/// state, so 80 is what ships and the 70 is recorded here so the next round
/// that draws a press does not have to measure it again.
pub const OPEN_DISC: usize = 80;
pub const PRESSED_DISC: usize = 70;

// ---------------------------------------------------------------------------
// the body, in both states, from fb-114501 and fb-114418

/// The page box's own margins, as insets from the surface's edges.
///
/// Body ink x 96 to 1172 on the 1264 panel and 97 to 1588 on the 1680 one, so
/// the left margin is 96 and the right is 92 in both. Top 256. The engine is
/// handed exactly these four numbers, so its own page area IS this box and the
/// page image is a full-surface picture with the text already in the right
/// place.
///
/// # THE BOTTOM IS 215 AND WAS 336, WHICH IS ROUND 56
///
/// The bench, 6 September 2026: "why so much empty space on each book page at
/// the bottom?" Stock's own chapter opener (`fb-120330`) sets a third line of
/// the paragraph at rows 1340 to 1406, where this reader stopped after two
/// because its box ended at 1344. So 336 was never the box: it is where stock
/// draws a HAIRLINE with the bars up, which round 4 read as the box's foot
/// because the page it measured has eight lines ending at 1317 and nothing
/// below them.
///
/// 215 is the same 1465 round 43 measured for a full page plate off
/// `fb-120134` ([`IMAGE_BOX_FROM_BOTTOM`]), and the two agreeing is the reason
/// to believe it: one measurement of stock's page box taken from a cover and
/// one from a paragraph, on two frames, giving the same last row.
///
/// **The page it was checked against does not move.** 221 to 1465 is 1244 px,
/// which is eight lines of 140 with 124 to spare and NOT nine, so round 10's
/// page is the same eight lines with the same baselines; what changes is a
/// page whose ninth piece is shorter than a line, which is what a chapter
/// opener has.
///
/// [`TEXT_RULE_FROM_BOTTOM`] stays at its own measured 336 and says what the
/// hairline covers.
pub const MARGIN_LEFT: usize = 96;
pub const MARGIN_RIGHT: usize = 92;
pub const MARGIN_TOP: usize = 256;
pub const MARGIN_BOTTOM: usize = 215;

/// The CSS reference resolution: a CSS `px` is a ninety sixth of an inch
/// whatever the panel, which is what the specification says and what every
/// modern renderer does.
///
/// RULING OF 18 SEPTEMBER 2026, which supersedes round 57's. Round 57 handed
/// the engine this 96 as its render DPI so that a CSS pixel was one dot of
/// the panel, because two stock Kobo captures showed Nickel inking a `2px`
/// border as two rows and a `double 7px` as eight. That made every fixed
/// pixel length in a book a third of its intended size on a 300 dpi panel
/// and less than half on a 226 dpi one: an Elsevier textbook's
/// `#CN { width: 230px }` chapter box came out an inch wide and "CHAPTER 1"
/// wrapped into three lines. Justin's ruling: a book renders by the
/// specification and for speed, never for parity with Nickel; the parity
/// rule is the launcher's own screens' alone. So the engine is handed the
/// panel's real resolution again (`libra2-reader/src/book.rs`,
/// `render_dpi`), and this constant is the reference that ratio is taken
/// against. A `1px` rule is three dots on the Kobo and two on the
/// reMarkables, which is what a ninety sixth of an inch is at those
/// densities; the two stock captures are what Nickel did, not a target.
pub const CSS_DPI: u32 = 96;

/// The Kobo Libra 2's panel in dots per inch, which is what the engine is
/// handed on that board; the reMarkables answer 226 through their profile.
pub const PANEL_DPI: u32 = 300;

/// A CSS length in `px` as device pixels on a panel of `dpi` dots per inch,
/// rounded to the nearest dot: the engine's own `scaleForRenderDPI` and its
/// rounding, written out so that a test can walk the claim.
pub const fn css_px_at(len: u32, dpi: u32) -> u32 {
    (len * dpi + CSS_DPI / 2) / CSS_DPI
}

/// [`css_px_at`] on the Kobo's own panel.
pub const fn css_px(len: u32) -> u32 {
    css_px_at(len, PANEL_DPI)
}

/// How a `border-style: double` of `width` device pixels is split into two
/// bands and the gap between them, as `(band, gap, band)`.
///
/// Round 44b's own arithmetic, in the engine patch this repository carries
/// (`mainline/src/crengine-shim/patches/0001-inline-borders-are-drawn.patch`,
/// `DrawInlineFragmentBorder`), restated here so the round's numbers can be
/// checked without a book, a font or a page. A block's own double border is
/// split the same way by `DrawBorder`.
///
/// At the width Regime Change asks for - `double 7px`, which at [`CSS_DPI`] is
/// seven device pixels - this is 3, 1, 3. Stock inks 3, 2, 3 on `fb-120330`,
/// one pixel taller over all.
pub const fn double_border_bands(width: u32) -> (u32, u32, u32) {
    if width == 0 {
        return (0, 0, 0);
    }
    let mut band = if width > 2 { (width + 2) / 3 } else { 1 };
    if 2 * band > width {
        band = if width / 2 > 0 { width / 2 } else { 1 };
    }
    (band, width - 2 * band, band)
}

/// The paper the page's own edge keeps above the header band's ink, and the
/// mirror of it under the footer's (round 56).
///
/// It is [`HEADER_CAP_TOP`] and is written as that rather than as 48: the
/// header's caps begin 48 rows down from the top edge, so 48 is the clearance
/// stock's own layout keeps between the edge of the panel and the first thing
/// drawn on it. A band that is turned off leaves that clearance and nothing
/// else, so the box takes its place and stops there; see [`Geom::body_in`].
pub const BAND_CLEARANCE: usize = HEADER_CAP_TOP;

/// How far below the top of its own line box the first line's ink starts.
///
/// READER ROUND 10, AND IT IS THE DIFFERENCE BETWEEN A BOX AND ITS INK.
/// `MARGIN_TOP` above is where stock's first ASCENDER is, measured off
/// `fb-114501` and `fb-114418`; it is not where stock's engine was told its
/// page begins. A line box is taller than the ink in it - the leading is
/// distributed above and below, and the face's own ascent leaves room above
/// the tallest letter as well - so an engine handed 256 as its top margin puts
/// its first ink well below 256, which is exactly what round 4 shipped and
/// what `tools/reader-compare.py` measured at +30 px.
///
/// 35 px, MEASURED, at the default face, size and leading: Gelasio at 65 px on
/// a 169 % leading, which is the page `docs/reader/round-10-body.md` compares
/// against stock. Ten previews of ten different pages of the same book put the
/// first ascender at row 259 with a top margin of 224, and never anywhere
/// else; a line whose first word has no ascender in it starts at 263, which is
/// the x-height and not the box. So the ascender is 35 px below the box's top
/// and this is that number.
///
/// It is not a constant of the universe and it does not pretend to be: a
/// reader who moves the Font Size or the Line Spacing slider moves it too, and
/// the first ink row moves with them, exactly as it does on stock. What it
/// fixes is the page a book OPENS at, which is the page stock is measured
/// against.
///
/// And the box it leaves is the right box for a different reason as well.
/// `ENGINE_MARGIN_TOP` to `H - MARGIN_BOTTOM` is 1123 px, which is eight lines
/// of 140 with three pixels to spare, and eight is what stock puts on that
/// page. The 256 round 4 measured leaves 1088, which is seven lines and 108 px
/// of nothing, and seven lines is what round 4 through round 9 drew.
pub const FIRST_LINE_LEAD: usize = 35;

/// The top margin the ENGINE is handed, as opposed to where the ink lands.
///
/// `libra2-reader/src/book.rs`'s `page_box` is the one caller. The other three
/// margins need no such adjustment: the left and the right are ink extents of
/// a justified line, which start at the margin, and the bottom is a drawn
/// hairline at `MARGIN_BOTTOM` that the page must not cross.
pub const ENGINE_MARGIN_TOP: usize = MARGIN_TOP - FIRST_LINE_LEAD;

/// Which vertical box a book is set in: the Margins sheet's own choice, and
/// round 56's second half.
///
/// Stock leaves the space above the text and under it, and the bench asked
/// whether that is a restriction. It is not: the panel is uniform to its
/// edges, and the space is stock's own clearance around the two bands. So the
/// reader offers the clearance as a choice, and the default is stock's.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Vertical {
    /// Stock's own box: [`ENGINE_MARGIN_TOP`] to [`MARGIN_BOTTOM`], which is
    /// rows 221 to 1465 on this panel.
    #[default]
    Kobo,
    /// The box pulled up to the bands: it stops [`BAND_CLEARANCE`] short of
    /// the header's caps and of the footer's, which is rows 117 to 1562.
    Compact,
}

impl Vertical {
    /// The two, in the order the sheet draws them.
    pub const ALL: [Vertical; 2] = [Vertical::Kobo, Vertical::Compact];

    /// The words on the glass. `Kobo` is the maker's name because the box is
    /// theirs and this reader is not going to claim it.
    pub fn label(self) -> &'static str {
        match self {
            Vertical::Kobo => "Standard",
            Vertical::Compact => "Compact",
        }
    }

    /// The word the record takes, in both files.
    pub fn as_str(self) -> &'static str {
        match self {
            Vertical::Kobo => "kobo",
            Vertical::Compact => "compact",
        }
    }

    pub fn parse(v: &str) -> Option<Vertical> {
        match v.trim() {
            "kobo" => Some(Vertical::Kobo),
            "compact" => Some(Vertical::Compact),
            _ => None,
        }
    }

    /// The cell the sheet draws selected, 0 or 1.
    pub fn cell(self) -> usize {
        match self {
            Vertical::Kobo => 0,
            Vertical::Compact => 1,
        }
    }

    /// The choice one cell of the sheet stands for. Anything that is not the
    /// second cell is the default, which is what an out of range index from a
    /// scene has to mean.
    pub fn of_cell(i: usize) -> Vertical {
        if i == 1 {
            Vertical::Compact
        } else {
            Vertical::Kobo
        }
    }
}

/// Whether each band draws at all, which is what the box's head and foot
/// depend on (round 56).
///
/// The SETTING and not the sentence: `header=time` on a device with no reading
/// record puts nothing on the glass, and a box that grew for it would repaginate
/// the book the moment the record became usable. `bands::Value::draws` is what
/// fills this in, and it answers for the setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Bands {
    pub header: bool,
    pub footer: bool,
}

impl Default for Bands {
    /// Stock's shipping settings: both bands on.
    fn default() -> Bands {
        Bands { header: true, footer: true }
    }
}

// ---------------------------------------------------------------------------
// the bands (bars hidden), from fb-114418 and fb-120134

/// The header caps: rows 48 to 68, 21 px of cap height, centred.
pub const HEADER_CAP_TOP: usize = 48;
pub const HEADER_CAP_H: usize = 21;

/// The footer caps, as an offset from the bottom edge: rows 1610 to 1630 on
/// the 1680 panel, so the cap top is 70 up from the bottom.
pub const FOOTER_CAP_FROM_BOTTOM: usize = 70;

/// The book progress bar: a one-pixel full-width track 17 rows up from the
/// bottom edge (y = 1663), with a five-pixel fill over it, rows 1661 to 1665,
/// running from x = 0.
pub const PROGRESS_TRACK_FROM_BOTTOM: usize = 17;
pub const PROGRESS_FILL_H: usize = 5;

// ---------------------------------------------------------------------------
// the footer (bars shown), from fb-114501 and screen_008
//
// Every one of these is an offset from the BOTTOM edge, because that is what
// the landscape frame proves them to be: 1344, 1410, 1488, 1580 in portrait
// are 928, 994, 1072, 1164 in landscape, which is 336, 270, 192 and 100 up
// from the bottom in both.

/// The hairline under the text block: one pixel, pure black, full width, 336
/// up from the foot.
///
/// A MEASUREMENT OF ITS OWN AND NO LONGER `MARGIN_BOTTOM` (round 56). It was
/// written as the body box's own bottom edge, and 336 was taken to be the box
/// because this is the row `fb-114501` inks; the box is 215 and the two are
/// different things. The hairline is the LID OF THE CHROME'S POCKET: with the
/// bars up, everything from this row down is the footer's, and the reader
/// paints it in paper before drawing on it ([`Geom::foot_pocket`]), which is
/// what the frame shows the bar doing to the page under the Aa band.
///
/// So a page whose text reaches past 1344 has its last rows covered for as
/// long as the bars are up, and comes back when they go away. The alternative
/// was to move the hairline to 1465, which would leave the progress line at
/// 1410 and the whole slider inside the text block with nothing behind them.
pub const TEXT_RULE_FROM_BOTTOM: usize = 336;

/// Where a full page image's box ENDS, as an offset from the bottom edge
/// (round 43).
///
/// 215, so the box's last row is 1465 on this panel. Measured off
/// `~/Downloads/kobostockui/reader2/png/fb-120134.png`, stock's own capture of
/// the cover of Regime Change: the cover there runs rows 221 to 1465 and
/// columns 218 to 1045. It is a MEASUREMENT and not arithmetic on the text
/// box, which is exactly why it has a constant of its own: 1465 is 145 rows
/// above the footer caps at 1610, where [`MARGIN_BOTTOM`]'s own foot is
/// 1344 - the text block ends well above a full page plate does, and stock
/// draws the two differently on purpose.
pub const IMAGE_BOX_FROM_BOTTOM: usize = 215;

/// Where a picture `iw` by `ih` lands inside `box`, fitted with its aspect
/// kept and centred (round 43).
///
/// The same rule the shim uses to draw it, said again on this side so a test
/// can hold the drawn box against stock's without an engine: the axis that
/// binds fills the box, the other is centred, and the arithmetic is in i64 so
/// a large picture cannot overflow the comparison.
///
/// A picture with no pixels in it, or a box with none, is a rectangle of no
/// size at the box's own top left. Nothing draws it, and returning the box
/// itself would be a picture stretched to fill a page.
pub fn fit_centred(box_: Rect, iw: u32, ih: u32) -> Rect {
    if iw == 0 || ih == 0 || box_.w == 0 || box_.h == 0 {
        return Rect { x: box_.x, y: box_.y, w: 0, h: 0 };
    }
    let (bw, bh) = (box_.w as i64, box_.h as i64);
    let (sw, sh) = (iw as i64, ih as i64);
    let (mut w, mut h) = if sw * bh <= sh * bw {
        (((sw * bh) + sh / 2) / sh, bh)
    } else {
        (bw, ((sh * bw) + sw / 2) / sw)
    };
    w = w.clamp(1, bw);
    h = h.clamp(1, bh);
    Rect {
        x: box_.x + ((bw - w) / 2) as usize,
        y: box_.y + ((bh - h) / 2) as usize,
        w: w as usize,
        h: h as usize,
    }
}

/// The progress line (`PAGE 109 OF 501`): cap top 270 up from the foot, 21 px
/// of cap height, centred.
pub const PROGRESS_LINE_FROM_BOTTOM: usize = 270;
pub const PROGRESS_LINE_CAP_H: usize = 21;

/// The slider's centre line: 168 up from the foot, which puts the track on
/// y = 1512 in portrait and the thumb's circles either side of it.
pub const SLIDER_MID_FROM_BOTTOM: usize = 168;

/// The track: one pixel, and 130 px in from BOTH edges.
///
/// x 130 to 1133 on the 1264 panel and 130 to 1549 on the 1680 one, so the
/// two insets are the same number and the same number as each other. Held as
/// an exclusive right edge here, which is why the constant is 130 and the last
/// inked column is one less than the surface less 130.
pub const TRACK_LEFT: usize = 130;
pub const TRACK_FROM_RIGHT: usize = 130;

/// The `|<` end: a two-pixel bar 28 tall at x 73, and a chevron 14 by 26 at
/// x 81. `>|` is the mirror of it against the right edge.
pub const END_BAR_X: usize = 73;
pub const END_BAR_W: usize = 2;
pub const END_BAR_H: usize = 28;
pub const END_CHEVRON_X: usize = 81;
pub const END_CHEVRON_W: usize = 14;
pub const END_CHEVRON_H: usize = 26;

/// The thumb: two concentric hollow circles, 48 px and 30 px across, on the
/// slider's centre line.
///
/// Both were read along the thumb's own centre column in `fb-114501`: the
/// outer edge at rows 1488 and 1535, the inner at 1497 and 1526.
pub const THUMB_OUTER: usize = 48;
pub const THUMB_INNER: usize = 30;
/// Both circles' pen, measured across the outer ring at the thumb's own
/// centre row in `fb-114501`: columns 335 and 336 either side of the paper.
pub const THUMB_STROKE: usize = 2;

/// Where the thumb's centre can go: 22 px in from the track's left end and 23
/// in from its right.
///
/// MEASURED AS A LINE THROUGH THREE FRAMES rather than assumed from the
/// track. `fb-120253` is page 1 of 501 and its thumb centre is 151.5,
/// `fb-120911` is page 25 at 197.5 and `fb-114501` is page 109 at 358.5:
/// 1.916667 px per page in both intervals, exactly. Extrapolated to page 501
/// that is 1109.83, so the travel is 152 to 1110 on this panel, which is the
/// track's ends less these two insets. The one-pixel asymmetry is stock's own
/// and is kept rather than tidied, because tidying it would move the thumb.
pub const THUMB_INSET_LEFT: usize = 22;
pub const THUMB_INSET_RIGHT: usize = 23;

/// The bottom row of the footer: ink rows 100 up from the foot to 53 up.
pub const FOOT_ROW_TOP_FROM_BOTTOM: usize = 100;
pub const FOOT_ROW_BOTTOM_FROM_BOTTOM: usize = 53;

/// The list glyph on the left of it: ink x 74 to 111 by 90 to 58 up from the
/// foot. Three dots in a column at x 74 and three rules beside them at x 86.
pub const LIST_GLYPH_X: usize = 74;
pub const LIST_GLYPH_W: usize = 38;
pub const LIST_GLYPH_TOP_FROM_BOTTOM: usize = 90;
pub const LIST_GLYPH_H: usize = 33;

/// `Chapter 10`: ink from x 144, cap top 85 up from the foot, cap height 24,
/// the same sans-bold as the back label.
pub const CHAPTER_X: usize = 144;
pub const CHAPTER_CAP_FROM_BOTTOM: usize = 85;

/// The two glyphs on the right of it, as ink-centre offsets from the right
/// edge, both 48 px of ink on the same centre line 76 up from the foot.
pub const ANNOT_FROM_RIGHT: usize = 170;
pub const MAGNIFIER_FROM_RIGHT: usize = 90;
pub const FOOT_GLYPH_CENTRE_FROM_BOTTOM: usize = 76;
pub const FOOT_GLYPH_INK: usize = 48;

// ---------------------------------------------------------------------------
// the panels, from fb-120911 (rotate) and fb-120519 (brightness)

/// The rotate menu: 396 by 290, a three-pixel border, three rows.
///
/// x 643 to 1038 by y 162 to 451 in `fb-120911`. Its horizontal centre is
/// 840.5 and the rotate icon's ink centre is 841, so the menu is centred on
/// its own icon; its top is four pixels under the bar's hairline. The two row
/// separators are one pixel, full width of the box, at y 261 and 352, which is
/// 99 and 190 down from the top.
pub const ROTATE_MENU_W: usize = 396;
pub const ROTATE_MENU_H: usize = 290;
pub const PANEL_BORDER: usize = 3;
pub const PANEL_TOP_UNDER_RULE: usize = 4;
pub const ROTATE_SEP_1: usize = 99;
pub const ROTATE_SEP_2: usize = 190;
/// The row glyph's centre, from the box's left edge, and the label's own x.
/// The active row's disc is the bar's own 80 px one.
pub const ROTATE_GLYPH_CX: usize = 53;
pub const ROTATE_LABEL_X: usize = 137;

/// The brightness panel: 803 by 852 with the same three-pixel border, x 451 to
/// 1253 by y 162 to 1013 in `fb-120519`, with its two hairlines at y 495 and
/// 912.
pub const LIGHT_PANEL_W: usize = 803;
pub const LIGHT_PANEL_H: usize = 852;
pub const LIGHT_SEP_1: usize = 333;
pub const LIGHT_SEP_2: usize = 750;

/// How close a panel's edge may come to the surface's.
///
/// The rotate menu is centred on its icon and does not reach an edge. The
/// brightness panel would: centred on the sun at 931.5 it would run 530 to
/// 1333, which is 70 px off the right of a 1264 panel, and what stock draws
/// instead ends at 1253. So a panel is centred on its icon and then pushed
/// back inside a ten-pixel inset, which is the rule that produces both frames
/// from one arrangement.
pub const PANEL_SCREEN_INSET: usize = 10;

/// The notch that points a panel at its icon: 24 wide, 8 tall.
///
/// Measured on the brightness panel's own, where the paper gap in the bar's
/// hairline is 5 px at y = 158 and the triangle is 21 px across the box's
/// bottom border row at y = 164.
pub const NOTCH_W: usize = 24;
pub const NOTCH_H: usize = 8;

// ---------------------------------------------------------------------------
// the Aa panel (reader round 5), from fb-120401 and screen_007
//
// Two frames of the same panel three minutes apart, and they agree on every
// pixel of it: `screen_007` was taken by a NickelMenu action, so its overflow
// ellipsis is caught pressed, and `fb-120401` is the resting one. Everything
// below was read off `fb-120401`'s raw dump with the same decoder round 4
// used, and `screen_007` differs from it in 4,124 pixels, all of them in the
// ellipsis and the clock.
//
// THE PANEL IS NOT A DROP PANEL. It has no box, no border and no notch: it is
// a full-width band of paper from under the bar's own hairline at y 158 down
// to a second hairline at y 720, with the page clipped underneath it. The body
// text in the frame is cut in half at row 721, which is how we know the band
// is opaque and where its foot is.

/// The hairline that closes the panel: one pixel, pure black, full width.
pub const AA_RULE_Y: usize = 720;

/// Every label's ink starts here, and every one of the five is the sans at
/// 34 px with a 24 px cap (`Font Face:` runs x 88 to 243, rows 247 to 270).
/// `Justification:` reaches x 86 because its `J` overhangs, which is the
/// face's own and not a second left edge.
pub const AA_LABEL_X: usize = 88;
pub const AA_LABEL_CAP_H: usize = 24;

/// The cap top of each of the five labels, measured one by one off the first
/// capital of each: 247, 337, 429, 521 and 614.
///
/// THEY ARE NOT ON A GRID and they are not made into one. The four gaps are
/// 90, 92, 92 and 93 px, and stock's own controls beside them are on a
/// near-uniform 92.75 px pitch (control centres 258.5, 351.5, 444.5, 536.5 and
/// 629.5). A single pitch would move three of the five labels by up to three
/// pixels, which is a third of a stem, so the five measurements ship as five.
pub const AA_LABEL_CAP_TOP: [usize; 5] = [247, 337, 429, 521, 614];

/// The dropdown box: x 271 to 742 and rows 219 to 298, a 2 px border.
pub const AA_BOX_X: usize = 271;
pub const AA_BOX_Y: usize = 219;
pub const AA_BOX_W: usize = 472;
pub const AA_BOX_H: usize = 80;
pub const AA_BOX_BORDER: usize = 2;
/// Where the value's ink starts inside it, 30 px in from the box's own left.
pub const AA_BOX_TEXT_X: usize = 301;
/// The chevron at its right end: ink x 691 to 714 by rows 253 to 265, so 24 by
/// 13 with its right edge 28 px inside the box. Its top row is measured rather
/// than centred: centring a 13 px mark in an 80 px box would put it at 252.
pub const AA_CHEVRON_W: usize = 24;
pub const AA_CHEVRON_H: usize = 13;
pub const AA_CHEVRON_FROM_BOX_RIGHT: usize = 52;
pub const AA_CHEVRON_Y: usize = 253;

/// `Advanced`, in the semibold sans at the same 34 px: ink x 793 to 954 on the
/// dropdown's own cap line. Its stems are 5 to 6 px against the labels' 3,
/// which is how the weight was read rather than guessed.
pub const AA_ADVANCED_X: usize = 793;
pub const AA_ADVANCED_INK_W: usize = 162;

/// The three sliders' centre lines: the one-pixel track sits on each of these,
/// and the thumb's 48 px circle spans `mid - 24` to `mid + 23`.
pub const AA_SLIDER_MID: [usize; 3] = [352, 445, 537];

/// The track, which is the same length under all three: the thick fill starts
/// at x 483 and the thin rule ends at x 1112.
pub const AA_TRACK_LEFT: usize = 483;
pub const AA_TRACK_FROM_RIGHT: usize = 151;
/// The fill over the track, five pixels tall and centred on the track.
pub const AA_FILL_H: usize = 5;

/// The minus and the plus: 23 by 2 and 23 by 23, both with a 2 px pen.
///
/// The minus inks rows `mid - 2` and `mid - 1` across x 409 to 431; the plus is
/// the same rule with a 2 px bar down rows `mid - 12` to `mid + 10`. The one
/// pixel by which the glyphs sit above the track is stock's own rounding of a
/// 2 px pen and is kept.
pub const AA_MINUS_CX: usize = 420;
pub const AA_PLUS_FROM_RIGHT: usize = 89;
pub const AA_PM_W: usize = 23;
pub const AA_PM_PEN: usize = 2;

/// THE TRAVEL IS THE WHOLE TRACK, and it is the one thing on this panel that
/// no frame can give.
///
/// Each slider appears once, at one position, so there is no line through
/// three frames the way round 4 had for the page slider's thumb. What the
/// frame DOES give is a symmetry: the minus's ink ends at x 431 and the plus's
/// begins at 1164, and a thumb whose centre travelled the track's own ends
/// would reach 459 and 1136 - 28 px clear of each of them, the same number
/// twice. So the travel is taken as the track, and the symmetry is the
/// argument. If it is wrong it is wrong by a thumb's radius at each end.
pub const AA_CELLS_LEFT: usize = 392;
/// The segmented control's exclusive right edge, 61 px in from the surface's.
pub const AA_CELLS_FROM_RIGHT: usize = 61;
pub const AA_CELLS_TOP: usize = 589;
pub const AA_CELLS_H: usize = 82;
/// The paper gap between two cells. Stock's are 1 px and 2 px, which one
/// number cannot be; 2 is taken, and the cost is that our first cell is 2 px
/// narrower than the frame's and our second starts a pixel later.
pub const AA_CELL_GAP: usize = 2;
/// The selected cell's fill, which is NOT pure black: it measures level 38
/// across all 19,502 of its own pixels, where the two unselected cells measure
/// 217.
pub const AA_CELL_SELECTED: u8 = 38;
pub const AA_CELL_FILL: u8 = 217;
/// The two alignment glyphs, 38 by 30 of ink centred in their cells.
pub const AA_CELL_GLYPH_W: usize = 38;
pub const AA_CELL_GLYPH_H: usize = 30;

// ---------------------------------------------------------------------------
// the font list (reader round 5), from IMG_2504
//
// A PHOTOGRAPH AND NOT A DUMP, so every number here carries about ten panel
// pixels of doubt and says so. It was calibrated against the panel behind it,
// which IS a dump: the `Font Face:` label's ink at x 88 and `Advanced`'s at
// 793 fix the horizontal scale at 1.645 panel pixels per photograph pixel, and
// the cap tops of `Font Face:` at 247 and `Justification:` at 614 fix the
// vertical one at 1.681. Both were checked against a third measurement each
// and landed within a pixel.

/// The list is the dropdown's own box, grown downwards: same left edge, same
/// width, same top. Measured 277 and 764 against the box's 271 and 742, which
/// is inside the photograph's error, so the box's own numbers ship.
pub const FONT_LIST_ROW_H: usize = 92;
/// The pad between the panel's top and the first row.
///
/// The photograph puts the first hairline at y 328 where the rows' own 92 px
/// pitch from the box's top would put it at 313. 17 px is that difference, and
/// it is one of the two numbers on this panel that a framebuffer dump would
/// settle in a minute.
pub const FONT_LIST_TOP_PAD: usize = 17;
/// How many rows one page of the list holds. Twelve is what the photograph
/// shows, with a chevron under them saying there are more.
pub const FONT_LIST_ROWS: usize = 12;
/// The tick on the current row: 22 by 18 of ink centred 64 px in from the
/// panel's left edge.
pub const FONT_LIST_TICK_CX: usize = 64;
pub const FONT_LIST_TICK_W: usize = 22;
pub const FONT_LIST_TICK_H: usize = 18;
/// Where a name's ink starts, 111 px in from the panel's left edge, which is
/// 81 px further in than the dropdown's own value at 30.
pub const FONT_LIST_NAME_X: usize = 111;
/// The chevron in the row under the last one: 25 by 14, centred.
pub const FONT_LIST_CHEVRON_W: usize = 25;
pub const FONT_LIST_CHEVRON_H: usize = 14;

// ---------------------------------------------------------------------------
// the Advanced sheet (reader round 5), from fb-120449
//
// A DIALOG AND NOT A DROP PANEL, which photos.md 4.2 measured for the whole
// set: 25 px in on all four sides, a one-pixel pure black frame at x 25, x
// 1238, y 25 and y 1654, over a backdrop of level 77. That was checked again
// here on this frame and it is exact.

pub const DIALOG_INSET: usize = 25;
/// The backdrop the dialog floats on: level 77, which is 30 % white.
pub const DIALOG_BACKDROP: u8 = 77;
/// The content column, inset 74 px inside the dialog's interior on BOTH sides:
/// x 100 to 1163 on this panel, which is 74 in from 26 and 74 in from 1237.
pub const ADV_COLUMN_INSET: usize = 74;

/// `Font Settings`, in the serif, centred: ink rows 71 to 91, a 21 px cap.
pub const ADV_TITLE_CAP_TOP: usize = 71;
/// The X: 30 by 30 of ink at x 1168 to 1197, rows 66 to 95.
pub const ADV_CLOSE_INK: usize = 30;
pub const ADV_CLOSE_FROM_RIGHT: usize = 82;
pub const ADV_CLOSE_MID: usize = 81;
/// `Advanced`, the sheet's own heading, in the serif at a 38 px cap: ink
/// x 122 to 159 for the `A`, rows 199 to 236.
pub const ADV_HEAD_CAP_TOP: usize = 199;
/// The `TYPEGENIUS` band: rows 272 to 318, level 217, with a one-pixel PURE
/// BLACK rule along its own top row. The caps in it are the sans at a 21 px
/// cap, ink from x 125.
pub const ADV_BAND_Y: usize = 272;
pub const ADV_BAND_H: usize = 47;
pub const ADV_BAND_TEXT_INSET: usize = 25;
pub const ADV_BAND_CAP_TOP: usize = 285;
/// The one sentence under it, in the serif at a 24 px cap: ink rows 349 to 372.
pub const ADV_SENTENCE_CAP_TOP: usize = 349;
/// The dropdown: x 322 to 1163, rows 413 to 492, the same 80 px box and 2 px
/// border the Aa panel's has, and its right edge is the content column's.
pub const ADV_BOX_X: usize = 322;
pub const ADV_BOX_Y: usize = 413;
pub const ADV_BOX_H: usize = 80;
/// The label column: `Font Face:` and `Weight:` ink from x 126, cap tops 441
/// and 611.
pub const ADV_LABEL_X: usize = 126;
pub const ADV_LABEL_CAP_TOP: [usize; 3] = [441, 533, 624];
/// The two sliders' centre lines, and the same shapes the Aa panel's sliders
/// have at their own coordinates.
pub const ADV_SLIDER_MID: [usize; 2] = [544, 635];
pub const ADV_TRACK_LEFT: usize = 421;
pub const ADV_TRACK_FROM_RIGHT: usize = 199;
pub const ADV_MINUS_CX: usize = 350;
pub const ADV_PLUS_FROM_RIGHT: usize = 137;
/// The two preview panes: one box x 100 to 1163 by rows 696 to 1453 with a
/// 2 px border and a 2 px divider down the middle at x 632, and a level-217
/// caption band rows 698 to 743 inside its top border.
pub const ADV_PANES_Y: usize = 696;
pub const ADV_PANES_H: usize = 758;
pub const ADV_PANE_BORDER: usize = 2;
pub const ADV_CAPTION_H: usize = 46;
pub const ADV_CAPTION_TEXT_INSET: usize = 24;
pub const ADV_CAPTION_CAP_TOP: usize = 710;
/// `Revert` and `Apply`: two level-217 fills, rows 1524 to 1603, x 865 to 1026
/// and 1037 to 1187, so 162 and 151 wide with a 10 px gap and 50 px of air to
/// the dialog's own interior on the right and under them.
pub const ADV_BUTTON_Y: usize = 1524;
pub const ADV_BUTTON_H: usize = 80;
pub const ADV_BUTTON_GAP: usize = 10;
pub const ADV_BUTTON_FROM_RIGHT: usize = 77;
pub const ADV_APPLY_W: usize = 151;
pub const ADV_REVERT_W: usize = 162;

// ---------------------------------------------------------------------------
// the Margins sheet (round 56)
//
// OURS, AND IT SAYS SO. There is no stock frame of it: stock has no such
// control, because stock has one vertical box and this reader now has two. So
// every number below is the Advanced sheet's own, at the Advanced sheet's own
// rows, which is this project's rule for a surface it has to design: the
// dialog shell of `fb-120449` (25 px inset, the 1 px frame, the level 77
// backdrop), its title line, its heading, its band, its sentence, and the Aa
// panel's own segmented cells for the choice.
//
// It hangs off the `Margins:` label on the Aa panel. The label is stock's and
// is not moved or redrawn; what round 56 adds is a press on it, so the panel
// compares against `fb-120401` pixel for pixel exactly as it did.

/// The two cells, `Kobo` and `Compact`, in the content column.
pub const VERT_CELLS_TOP: usize = 470;
pub const VERT_CELLS_H: usize = AA_CELLS_H;
/// The sentence that names the rows the box is on, under the cells.
pub const VERT_ROWS_CAP_TOP: usize = 620;

// ---------------------------------------------------------------------------
// the sheets (reader round 6)
//
// THE DIALOG IS THE ADVANCED SHEET'S, and that is a measurement rather than a
// convenience: `fb-114721` (the table of contents) has its one pixel pure
// black frame at x 25, x 1238, y 25 and y 1654 over a level 77 backdrop, to
// the pixel, which is what `photos.md` 4.2 measured for every full screen
// sheet in the stock set and what round 5 already put in DIALOG_INSET. So the
// three sheets this round adds reuse it, and the title and the X reuse the
// Advanced sheet's rows as well: `fb-114721`'s X is 30 px of ink at x 1168 to
// 1197, rows 66 to 95, which is ADV_CLOSE exactly.
//
// Every number below was read off the raw dumps with the same decoder round 4
// used, and the frame each came from is named beside it.

/// The content column inside a sheet, as an inset from the dialog's INTERIOR
/// on both sides.
///
/// The rule under the tabs runs x 72 to 1191 in an interior of 26 to 1237
/// (`fb-114721`), so it is 46 in from each. The Advanced sheet's own column is
/// 74 in (ADV_COLUMN_INSET); the two sheets differ and both are measured.
pub const SHEET_COLUMN_INSET: usize = 46;

/// The sheet's title, in the serif, centred: `Regime Change`'s own `R` runs
/// rows 71 to 91 in `fb-114721`, which is the Advanced sheet's own cap top and
/// cap height.
pub const SHEET_TITLE_CAP_TOP: usize = ADV_TITLE_CAP_TOP;
pub const SHEET_TITLE_CAP_H: usize = 21;

// --- the two tabs, from fb-114721 and fb-115829 ----------------------------

/// The tabs' cap top and cap height: `T` and `A` both run rows 167 to 189.
pub const TAB_CAP_TOP: usize = 167;
pub const TAB_CAP_H: usize = 23;

/// The underline under the SELECTED tab: six pure black rows, 213 to 218,
/// sitting directly on the rule below.
pub const TAB_UNDERLINE_Y: usize = 213;
pub const TAB_UNDERLINE_H: usize = 6;

/// The one pixel rule under the whole tab row, full width of the content
/// column.
pub const TAB_RULE_Y: usize = 219;

/// The air a tab's underline carries either side of its own ink.
///
/// `fb-114721`: `Table of Contents` inks x 85 to 356 and its underline runs 72
/// to 371, so 13 on the left and 15 on the right. `fb-115829`: `Annotations`
/// inks 405 to 592 with its underline at 393 to 606, so 12 and 14. One number
/// cannot be all four, and 14 is taken because it is the largest and a tab
/// that is a pixel wide of its label is better than one that clips it. The
/// cost is that the SECOND tab's right edge lands three pixels past the
/// frame's, which is one pixel of the first tab's overshoot and two of its
/// own.
pub const TAB_PAD: usize = 14;

/// The paper between two tabs: the first underline ends at 371 and the second
/// begins at 393.
pub const TAB_GAP: usize = 22;

/// The two tabs' own ink widths, MEASURED ON STOCK and not on our render.
///
/// `Table of Contents` inks x 85 to 356 in `fb-114721` and `Annotations` inks
/// 405 to 592 in `fb-115829`. The boxes below are therefore stock's own and
/// the label is centred in whichever box it lands in, which is the same
/// arrangement round 4 used for the bands: stock's geometry, our face.
pub const TAB_INK: [usize; 2] = [272, 188];

// --- the list idiom, from fb-114721 and fb-114619 --------------------------

/// One row of a paged list. Sixteen of them, on an exact 82 px pitch: the
/// hairlines in `fb-114721` are at 301, 383, 465 and so on to 1531.
pub const LIST_ROW_H: usize = 82;
pub const LIST_ROWS: usize = 16;

/// The hairline under each row: one pixel at LEVEL 170, x 93 to 1117.
pub const LIST_RULE_LEVEL: u8 = 170;
pub const LIST_RULE_LEFT: usize = 93;
pub const LIST_RULE_FROM_RIGHT: usize = 146;

/// Where a top level entry's ink starts, and how far one level of nesting
/// moves it.
///
/// `fb-114721` puts `Cover`, `Part I: Whirlwind` and the rest at x 199 and
/// `Chapter 1` to `Chapter 8` at 271; `fb-114619` puts `Part II: Retribution`
/// back at 200 with the chapters either side of it at 271. So depth 1 is 199
/// and each further level is 72 px in.
pub const LIST_TEXT_X: usize = 199;
pub const LIST_INDENT: usize = 72;

/// The cap top of a row's text, from the rule ABOVE it, and the cap height.
///
/// Measured on eight rows of `fb-114721` whose first letter is flat topped:
/// 328 - 301, 410 - 383, 492 - 465, 656 - 629 are all 27. The two that read 28
/// begin with a `C` and an `N`, whose round and pointed tops sit a pixel low.
pub const LIST_CAP_FROM_RULE: usize = 27;
pub const LIST_CAP_H: usize = 24;

/// The scroll area the thumb runs in: y 331 to 1517 in `fb-114721`.
pub const SCROLL_TOP: usize = 331;
pub const SCROLL_BOTTOM: usize = 1518;
/// The track, two pixels of pure black, and the thumb over it: a hollow
/// rounded rectangle 13 px across with a 2 px pen, x 1161 to 1173.
pub const SCROLL_TRACK_W: usize = 2;
pub const SCROLL_THUMB_W: usize = 13;
/// The scrollbar's own centre, as an offset from the right edge: the track
/// inks columns 1167 and 1168 on the 1264 panel.
pub const SCROLL_FROM_RIGHT: usize = 96;

/// The two paging chevrons, at the ends of the scrollbar column: 26 px across
/// and 13 tall, hollow, apex up at y 264 and apex down at y 1572.
///
/// THE ONE THAT CANNOT BE USED IS GREY, which is measured rather than chosen:
/// on page one of the table of contents (`fb-114721`) the upper chevron is
/// drawn at level 170 and on page two (`fb-114619`) it is pure black. It is
/// the second place stock greys a control, after the slider's `|<` end, and it
/// is drawn as stock draws it for that reason.
pub const CHEVRON_W: usize = 26;
pub const CHEVRON_H: usize = 13;
pub const CHEVRON_UP_Y: usize = 264;
pub const CHEVRON_DOWN_Y: usize = 1572;
pub const CHEVRON_GREY: u8 = 170;

// --- the Annotations tab, from fb-115829 and IMG_2492 ----------------------

/// The control row's two menus, both in the sloped serif with a chevron:
/// `Filter: All` inks x 97 to 244 with its chevron at 272 to 290, and
/// `Sort: Location` inks 351 to 569 with its chevron at 597 to 615. Both sit
/// on the same line, ink rows 264 to 289.
pub const ANNOT_FILTER_X: usize = 97;
pub const ANNOT_SORT_X: usize = 351;
pub const ANNOT_MENU_INK_TOP: usize = 264;
pub const ANNOT_MENU_CHEVRON_W: usize = 19;
pub const ANNOT_MENU_CHEVRON_H: usize = 11;

/// The grey pill under the control that was last used, which is how stock
/// marks it (IMG_2492 has it under `Sort: Location`).
///
/// A capsule at LEVEL 216: x 329 to 641, rows 246 to 309, so 313 by 64 with a
/// radius of half its height. The frame's own top row is inset 22 px where a
/// true capsule would be inset 26; the two pixels are the cost of taking the
/// radius as half the height rather than measuring the curve.
pub const ANNOT_PILL_X: usize = 329;
pub const ANNOT_PILL_W: usize = 313;
pub const ANNOT_PILL_Y: usize = 246;
pub const ANNOT_PILL_H: usize = 64;
pub const ANNOT_PILL_FILL: u8 = 216;

/// The ellipsis at the right of the control row: three dots of 6 px on a 10 px
/// pitch, ink x 1139 to 1164, rows 275 to 280.
pub const ANNOT_MORE_FROM_RIGHT: usize = 112;

/// The chapter band: a LEVEL 238 fill, x 113 to 1160, 60 rows tall, with its
/// caps from x 140 and a cap top 19 rows down.
pub const ANNOT_BAND_X: usize = 113;
pub const ANNOT_BAND_FROM_RIGHT: usize = 104;
pub const ANNOT_BAND_H: usize = 60;
pub const ANNOT_BAND_FILL: u8 = 238;
pub const ANNOT_BAND_TEXT_INSET: usize = 27;
pub const ANNOT_BAND_CAP_FROM_TOP: usize = 19;
pub const ANNOT_BAND_CAP_H: usize = 21;

/// One annotation, laid out from the band's foot. `fb-115829` carries exactly
/// one, so the row's INTERNAL geometry is measured and the pitch between two
/// of them is not: see `docs/reader/round-6-sheets.md`.
///
/// The kind glyph is 46 by 46 of ink at x 145, 38 rows under the band; the
/// date's caps start at x 217 on a cap top 12 rows below the glyph's own top;
/// the passage sits on a LEVEL 198 wash x 143 to 1101, 40 rows tall, closed by
/// one pure black row; and the note's own words follow 47 rows under it.
pub const ANNOT_GLYPH_X: usize = 145;
pub const ANNOT_GLYPH: usize = 46;
pub const ANNOT_GLYPH_FROM_BAND: usize = 38;
pub const ANNOT_DATE_X: usize = 217;
pub const ANNOT_DATE_CAP_FROM_GLYPH: usize = 12;
pub const ANNOT_WASH_X: usize = 143;
pub const ANNOT_WASH_FROM_RIGHT: usize = 163;
pub const ANNOT_WASH_H: usize = 40;
pub const ANNOT_WASH_FILL: u8 = 198;
pub const ANNOT_WASH_FROM_GLYPH: usize = 73;
pub const ANNOT_NOTE_X: usize = 144;
pub const ANNOT_NOTE_FROM_WASH: usize = 47;
/// How tall one annotation is, foot to foot. GUESSED: the frame has one.
pub const ANNOT_ROW_H: usize = 258;

// --- the Search sheet, from fb-115140 and fb-115552 ------------------------

/// The back arrow at the left of the title row: ink x 62 to 97, rows 65 to 96.
/// This sheet has a back arrow where the other two have an X, which is stock's
/// own difference and IMG_2497's.
pub const SEARCH_BACK_X: usize = 62;
pub const SEARCH_BACK_INK: usize = 36;

/// The field: a three pixel bordered box, x 61 to 1202 and rows 137 to 222.
pub const SEARCH_FIELD_X: usize = 61;
pub const SEARCH_FIELD_FROM_RIGHT: usize = 61;
pub const SEARCH_FIELD_Y: usize = 137;
pub const SEARCH_FIELD_H: usize = 86;
pub const SEARCH_FIELD_BORDER: usize = 3;
/// Inside it: the magnifier at x 98 to 134, the text from x 163, a one pixel
/// divider at x 901, the scope's own words from 918 and its chevron at 1134.
pub const SEARCH_MAGNIFIER_X: usize = 98;
pub const SEARCH_MAGNIFIER: usize = 37;
pub const SEARCH_TEXT_X: usize = 163;
pub const SEARCH_DIVIDER_FROM_RIGHT: usize = 363;
pub const SEARCH_SCOPE_X: usize = 918;
pub const SEARCH_SCOPE_CHEVRON_FROM_RIGHT: usize = 130;

/// The book chooser under the field: ink rows 267 to 299, x 86 with its
/// chevron at 351.
pub const SEARCH_BOOK_X: usize = 86;
pub const SEARCH_BOOK_INK_TOP: usize = 267;

/// The `RECENT SEARCHES` band: the Advanced sheet's own idiom at this sheet's
/// coordinates - a level 217 fill with one pure black row along its top, y
/// 365, 47 tall, caps 13 rows down from x 98.
pub const SEARCH_BAND_Y: usize = 365;
pub const SEARCH_BAND_H: usize = 47;
pub const SEARCH_BAND_TEXT_INSET: usize = 37;
pub const SEARCH_BAND_CAP_FROM_TOP: usize = 13;

/// One remembered search: its words ink rows 437 to 462 from x 103, with a
/// pure black rule under the row at y 491. So the row is 126 tall from the
/// band's foot, and `Clear History` follows it, right aligned, ink rows 546 to
/// 578 ending at x 1161.
pub const SEARCH_RECENT_X: usize = 103;
pub const SEARCH_RECENT_H: usize = 79;
pub const SEARCH_CLEAR_FROM_RIGHT: usize = 103;
pub const SEARCH_CLEAR_FROM_RULE: usize = 55;

/// How many searches are remembered. Stock's own count is not in any frame:
/// `fb-115552` carries one, because one had been made.
pub const SEARCH_HISTORY: usize = 10;

/// One row of the results list.
///
/// DESIGNED AND NOT MEASURED. Stock's own results were never captured:
/// `fb-115140` is the sheet mid-search and the set has nothing after it. So a
/// result is the Annotations tab's own row idiom - the chapter's name on a
/// band, then the matching passage - and the height is the wash's own 40 rows
/// plus the air the annotations row carries round it.
pub const SEARCH_RESULT_H: usize = 100;

// --- the dictionary panel, from fb-114806 ----------------------------------

/// The panel: x 31 to 1232 and rows 1002 to 1648, with a one pixel pure black
/// border on all four sides. It sits UNDER the selected word rather than over
/// the page, and the page keeps its header and its progress bar.
pub const DICT_X: usize = 31;
pub const DICT_FROM_RIGHT: usize = 31;
pub const DICT_Y: usize = 1002;
pub const DICT_H: usize = 647;

/// The chooser row, closed by a LEVEL 128 rule at y 1103: `English` inks x 81
/// to 196 with a chevron at 239 to 262, cap top 1044.
pub const DICT_CHOOSER_RULE_Y: usize = 1103;
pub const DICT_CHOOSER_RULE_LEVEL: u8 = 128;
pub const DICT_CHOOSER_X: usize = 81;
pub const DICT_CHOOSER_CAP_TOP: usize = 1044;
pub const DICT_CHOOSER_CHEVRON_X: usize = 239;

/// Where the chevron goes from round 54 on, and why it MOVED.
///
/// Stock's chevron sits 43 px after its value because that value is one short
/// language name, `English`. Ours is a DICTIONARY'S OWN NAME out of a `.ifo` a
/// stranger wrote - `Bench pocket dictionary`, `FreeDict English - German` -
/// and at 239 the glyph was drawn straight over the middle of it, which the
/// round's own preview shot showed. So the value keeps stock's left edge and
/// the chevron goes to the right of the row, clear of the scrollbar's column,
/// with the name taking the room between. It is the same control in the same
/// row; what changed is that a long name now fits beside it rather than under
/// it.
/// It is the panel's own scrollbar column plus the chevron's own 40 px, so it
/// MOVES WITH THE TRACK rather than being a number that happens to clear it
/// today. `DICT_SCROLL_FROM_RIGHT` is declared a few lines down and is the
/// same 78 this used to be written as.
pub const DICT_CHOOSER_CHEVRON_FROM_RIGHT: usize = DICT_SCROLL_FROM_RIGHT + 40;

/// The body, on a 47 px line pitch: the headword's own line at x 105 with its
/// cap top at 1141, a numbered sense indented to 124, and an example indented
/// to 176.
pub const DICT_BODY_TOP: usize = 1104;
pub const DICT_LINE_H: usize = 47;
pub const DICT_HEAD_X: usize = 105;
pub const DICT_SENSE_X: usize = 124;
pub const DICT_EXAMPLE_X: usize = 176;
pub const DICT_FIRST_CAP_TOP: usize = 1141;

/// The panel's own scrollbar, the list's idiom at 13 px across: x 1180 to
/// 1192, and it runs the height of the SENSES rather than of the body.
///
/// `fb-114806` has it from y 1141, which is the first line's own cap top, to
/// 1539, which is a line's height above the rule that closes the body. So it
/// is the lines and not the box: a track that ran the whole body would touch
/// the rule under it and the two would read as one mark.
pub const DICT_SCROLL_FROM_RIGHT: usize = 78;
pub const DICT_SCROLL_TOP: usize = 1141;
pub const DICT_SCROLL_BOTTOM: usize = 1540;

/// STOCK'S FOOT ROW IS NOT DRAWN, and this is where it would have been.
///
/// `fb-114806` closes the body with a pure black rule at y 1558 and puts three
/// controls under it: a `W` at x 61, a globe at 172 and an expand mark at
/// 1162. They are a Wikipedia lookup, a web search and a full screen view.
/// This device has no browser and no network dictionary, so all three would be
/// controls that cannot work, which is exactly what the house rule against
/// greying things out exists to avoid drawing. The rule is kept as the panel's
/// own foot and the 90 px under it go to the senses.
pub const DICT_FOOT_RULE_Y: usize = 1558;

// ---------------------------------------------------------------------------
// the note card (reader round 12)
//
// NO FRAME IN THE STOCK SET CARRIES ONE. Stock shows a footnote in a popup and
// the survey never caught one, so every number below is composed rather than
// measured, out of the two frames that are nearest to it:
//
//   * the DICTIONARY PANEL (`fb-114806`) for the box, because it is the only
//     thing stock draws against the foot of a page over a page that keeps its
//     own header and progress bar. The same x 31, the same 31 px of air under
//     it, the same one pixel pure black border on all four sides, the same
//     74 px from the border to the body's own left edge, and the same foot:
//     a pure black rule with 91 px of room under it for one control.
//   * the DETAILS SHEET (`fb-113900`) for the type, because that is the frame
//     where stock sets a paragraph of a book's own prose in a sheet: the
//     serif at 34 px on a 45 px pitch, wrapped in `libra2-reader/src/details.rs`.
//
// `docs/reader/round-12-links.md` lists all of it as designed, and the brief
// says a capture from the bench replaces it the day somebody takes one.

/// The card's own edges, which are the dictionary panel's.
pub const NOTECARD_X: usize = DICT_X;
pub const NOTECARD_FROM_RIGHT: usize = DICT_FROM_RIGHT;

/// How far the card's foot is off the foot of the surface: `fb-114806` puts
/// the dictionary panel's bottom edge on row 1648 of 1680.
pub const NOTECARD_FROM_BOTTOM: usize = 1680 - (DICT_Y + DICT_H);

/// From the card's own left edge to where its words start, which is the
/// dictionary panel's headword inset (x 105 against a panel at x 31).
pub const NOTECARD_TEXT_INSET: usize = DICT_HEAD_X - DICT_X;

/// The body's line pitch and the air above and below it: the details sheet's
/// own 45, and half a line of air, which is what keeps the first line off the
/// border.
pub const NOTECARD_LINE_H: usize = 45;
pub const NOTECARD_PAD: usize = 24;

/// The room under the rule that closes the body, for the one control the card
/// has. The dictionary panel's own: its foot rule is at 1558 and its box ends
/// at 1648.
pub const NOTECARD_FOOT_H: usize = (DICT_Y + DICT_H) - DICT_FOOT_RULE_Y;

/// How much of the page a card may take: a third, which is the brief's own
/// number and the reason the body pages rather than growing.
pub const NOTECARD_MAX_SHARE: usize = 3;

// ---------------------------------------------------------------------------
// the selection, the popup and the wash (reader round 7)
//
// From `fb-114806` (a word selected), `fb-114905` and `fb-115458` (a highlight
// made, one word and three lines), `fb-115015` (the Search submenu) and
// `fb-115401` (a highlight that has a note, tapped).

/// The two levels a made highlight's wash is dithered from, measured off
/// `fb-114905` and `fb-115458`: 182 and 219, one light pixel in every three.
///
/// The rule and the multiply that puts them behind black glyphs are
/// `libra2-reader/src/marks.rs`; what is here is the pair of levels, because they are
/// a measurement of stock and belong in the table with the rest of them.
pub const WASH_DARK: u8 = 182;
pub const WASH_LIGHT: u8 = 219;

/// One selection handle: two rings and the stalk that joins them to the text.
///
/// `fb-114806`: the start handle's outer ring is 40 px across with a 3 px pen,
/// rows 748 to 787 on a selection whose own rect starts at row 812, so the
/// stalk between them is 24 px. The inner ring is 24 px across with a 2 px
/// pen. The end handle is the same thing under the rect's other corner.
pub const HANDLE_RING: usize = 40;
pub const HANDLE_RING_PEN: usize = 3;
pub const HANDLE_INNER: usize = 24;
pub const HANDLE_INNER_PEN: usize = 2;
pub const HANDLE_STALK: usize = 24;

/// The popup: a three pixel bordered box with a notch under it.
///
/// `fb-114806` has the box at x 601 to 847 and rows 445 to 724, with its two
/// dividers at 540 and 629; `fb-115015`'s four row box runs 356 to 724 with
/// three dividers at 451, 540 and 629. So the rows are 89 px apart, measured
/// UP from the bottom border, the first and last carry 4 px more, and the
/// box's own height is `rows * 89 + 13` in both frames.
pub const POPUP_BORDER: usize = 3;
pub const POPUP_ROW_H: usize = 89;
pub const POPUP_END_PAD: usize = 4;

/// The label's ink starts 41 px inside the box in all three frames, and the
/// box is never narrower than the 247 px `fb-114806` draws for three short
/// words.
pub const POPUP_TEXT_X: usize = 41;
pub const POPUP_MIN_W: usize = 247;

/// The divider between two rows: one pixel, inset 11 px from each side.
pub const POPUP_RULE_INSET: usize = 11;

/// The cap height of a row's label, which is the sloped serif: `Add Note` runs
/// rows 575 to 600. Its cap top is 34 px down its own row in the two rows
/// whose first letter is flat sided, and 32 in the one that starts with an S,
/// which is the face's own overshoot rather than a second measurement.
pub const POPUP_CAP_H: usize = 26;
pub const POPUP_CAP_FROM_ROW: usize = 34;

/// The `>` on the Search row: ink 13 by 24, its right edge 32 px inside the
/// box (`fb-114806`, x 801 to 813 against a box edge at 845).
pub const POPUP_CHEVRON_W: usize = 13;
pub const POPUP_CHEVRON_H: usize = 24;
pub const POPUP_CHEVRON_FROM_RIGHT: usize = 32;

/// The notch under the box: an outline triangle 26 px across and 9 deep,
/// hanging off the box's own foot. `fb-114806` has its point on row 733 over a
/// selection whose first rectangle starts at 812.
pub const POPUP_NOTCH_W: usize = 26;
pub const POPUP_NOTCH_H: usize = 9;

/// The air between the box's foot and the top of that rectangle, which is 87
/// px in the frame and is what clears the handle's own ring: the ring stands
/// 64 px above the same row and the notch's point stops 15 px short of it.
pub const POPUP_GAP: usize = 87;

/// How far the notch stays inside the box's own edges, so a popup pushed
/// against the side of the screen still points at something under itself.
/// OURS: no frame in the set shows one pushed that far.
pub const POPUP_NOTCH_INSET: usize = 24;

/// The box width of each of the four menus, in the order `select::Popup` has
/// them.
///
/// A WIDTH PER MENU rather than one measured from the labels, for the reason
/// `TAB_INK` is a table: nothing in this crate can measure a string in a face
/// the software renderer bakes at compile time.
///
/// **STOCK'S FOUR ARE 247, 337, 358 AND 351**, off `fb-114806`, `fb-114940`,
/// `fb-115458` and `fb-115015`. Three of ours are wider, and it is the face
/// rather than the geometry: Noto Serif Italic sets `Remove Highlight` in 300
/// px and `Delete Annotation` in 303 where stock's narrower sloped serif sets
/// them in 255 and 274 at the same cap height, so stock's own box CLIPS our
/// own label. The numbers below are our own ink plus the 41 px pad the frames
/// measure on each side, the two three pixel borders, and twelve px of slack,
/// which is round 6's ruling about the tab padding applied again: a box a
/// pixel wide of its label is better than one that clips it.
///
/// THE SLACK IS NOT A ROUNDING. What the compositor measures when it decides
/// to elide is the string's ADVANCE and what can be measured off a render is
/// its INK, and the difference is the side bearing of the last glyph: a box
/// built to the ink exactly still drew `Delete Annotati...` on the glass.
///
/// The first of them is 159 px of `Highlight` plus that 88, which comes to
/// stock's own 247 to the pixel and needs no slack because it is stock's own
/// number; the other three come to 51, 45 and 45 px more than stock's.
pub const POPUP_W: [usize; 4] = [247, 400, 403, 396];

// --- the delete confirmation, from fb-115924 -------------------------------

/// The box: x 190 to 1073 and rows 626 to 1054, a three pixel black border,
/// on the page itself with NO backdrop behind it. Every full screen sheet in
/// the set dims the page; this one does not, because it is about the thing
/// under it and the reader has to see that it is still there.
pub const ASK_W: usize = 884;
pub const ASK_H: usize = 429;
pub const ASK_BORDER: usize = 3;

/// The content column: the heading, both lines and the first button all start
/// 58 px inside the box, and the buttons end 58 px above its foot.
pub const ASK_PAD: usize = 58;

/// The heading's cap top, 91 px under the box's own top, at the head size.
pub const ASK_HEAD_CAP_TOP: usize = 91;

/// The two body lines: the first line's ink 184 px down, on a 42 px pitch, in
/// the sans.
pub const ASK_LINE_TOP: usize = 184;
pub const ASK_LINE_PITCH: usize = 42;

/// The two buttons: 80 px tall on a level 217 fill, 291 px down the box.
/// Stock's are 210 and 212 px wide with an 8 px gap; one number cannot be both,
/// so both of ours are 211 and the cost is a pixel on an edge.
pub const ASK_BUTTON_Y: usize = 291;
pub const ASK_BUTTON_H: usize = 80;
pub const ASK_BUTTON_W: usize = 211;
pub const ASK_BUTTON_GAP: usize = 9;
pub const ASK_BUTTON_FILL: u8 = 217;

/// The X in the corner: 30 px of ink, 29 px in from the right edge and 28 px
/// down from the top.
pub const ASK_CLOSE_INK: usize = 30;
pub const ASK_CLOSE_FROM_RIGHT: usize = 29;
pub const ASK_CLOSE_TOP: usize = 28;

/// The stem under the box and the notch at the foot of it: two three pixel
/// rules 358 px apart running 34 px down, closed by a bar with an 11 px notch
/// cut into its middle. Measured x 233 to 590 and rows 1055 to 1097.
pub const ASK_STEM_W: usize = 358;
pub const ASK_STEM_H: usize = 34;
pub const ASK_NOTCH_W: usize = 22;
pub const ASK_NOTCH_H: usize = 9;

/// How far into the annotation's own top row the notch's point reaches.
pub const ASK_POINT_INTO: usize = 5;

// --- the note editor, from fb-115301 ---------------------------------------
//
// The 25 px dialog again, with the keyboard below it on plain white and the
// dialog's own foot pulled up to meet it, which is what the Search sheet
// already does.

/// The content column, which is WIDER than the sheets': the rule under the
/// heading and the text box both run x 66 to 1197, so 40 px inside the
/// dialog's frame where the three sheets sit 46 px inside it.
pub const NOTE_COLUMN_INSET: usize = 40;

/// `Add note`: cap top 226, cap height 42, which is the head size.
pub const NOTE_HEAD_CAP_TOP: usize = 226;
pub const NOTE_HEAD_CAP_H: usize = 42;

/// The rule under it, one pixel at y 302.
pub const NOTE_RULE_Y: usize = 302;

/// The passage the note is about, quoted under the rule: ink from x 92, cap
/// top 334, cap 26, in the serif.
pub const NOTE_QUOTE_X: usize = 92;
pub const NOTE_QUOTE_CAP_TOP: usize = 334;

/// The box the note is typed into: a two pixel border from y 393 to the foot
/// of the dialog less its own margin.
pub const NOTE_BOX_Y: usize = 393;
pub const NOTE_BOX_BORDER: usize = 2;
pub const NOTE_BOX_BOTTOM_PAD: usize = 52;

/// The caret and the first line inside it: ink from x 92, 27 px down.
pub const NOTE_TEXT_INSET: usize = 26;
pub const NOTE_LINE_H: usize = 47;

// --- the bookmark's dog-ear, from fb-121206 re-decoded at stride 1696 ------
//
// The landscape dump whose shipped PNG is noise (`docs/reader-survey/photos.md`
// 4.0). Every number here is off the re-decode, with the corner as the origin
// and x measured LEFT from it: the same fold has to sit in the corner of a
// portrait page and of a landscape one.

/// The fold's own triangle: 115 px along the top edge from the corner, and
/// 78 px down the right edge.
pub const DOGEAR_W: usize = 115;
pub const DOGEAR_DROP: usize = 78;

/// The crease, a two pixel line from the top of the fold down to its point.
pub const DOGEAR_CREASE_X: usize = 79;
pub const DOGEAR_CREASE_Y: usize = 101;
pub const DOGEAR_PEN: usize = 2;

/// The sliver under the fold, which is the flap's own shadow: from the right
/// edge at the fold's foot, to the crease's foot, to a point 58 px in and
/// 109 px down.
pub const DOGEAR_TIP_X: usize = 58;
pub const DOGEAR_TIP_Y: usize = 109;

/// The corner a tap toggles the bookmark in.
///
/// OURS: no frame shows stock's target. 160 px square is the fold's own
/// footprint rounded up to something a thumb can hit, and it is the same size
/// as the top bar's own back target is tall.
pub const DOGEAR_TAP: usize = 160;

// --- the scrub preview, from fb-120048 and screen_010 ----------------------

/// The card is the WHOLE PAGE at three fifths, and that is a measurement:
/// 758 by 1008 against the panel's 1264 by 1680, and the chapter opening
/// inside it has its numeral, its double rule and its first line at the same
/// fractions of the card that the page has them at.
pub const CARD_NUM: usize = 3;
pub const CARD_DEN: usize = 5;
pub const CARD_BORDER: usize = 2;

/// The chevron tabs either side: a two pixel bordered box 122 px wide that
/// bleeds off the edge of the screen, 614 px tall, with an 18 by 34 chevron
/// centred in it. Measured x 0 to 121 and rows 442 to 1055, on the card's own
/// centre line.
pub const CARD_TAB_W: usize = 122;
pub const CARD_TAB_H: usize = 614;
pub const CARD_CHEVRON_W: usize = 18;
pub const CARD_CHEVRON_H: usize = 34;
pub const CARD_CHEVRON_CX: usize = 57;

// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Reading settings, reader round 8, off fb-120604 (page 1 of 2), fb-120625
// (page 2 of 2) and fb-120817 (the Footer menu open).
//
// THE SHEET IS THE ADVANCED SHEET'S OWN DIALOG. Its frame, its backdrop, its
// title row, its X and its grey band are the same components at the same rows
// [`DIALOG_INSET`], [`ADV_CLOSE_MID`], [`SHEET_TITLE_CAP_TOP`] and
// [`ADV_BAND_H`] already carry, measured again on these two frames and equal
// to the pixel. What is new below is the row idiom: a 102 px row with a label
// on the left, a value or a box on the right, and a hairline under it.

/// The heading, `Reading settings`, at the Advanced sheet's own row and size.
pub const SET_HEAD_CAP_TOP: usize = ADV_HEAD_CAP_TOP;

/// `Page 1 of 2`, italic, at the right of the heading row: ink x 996 to 1137,
/// cap top 219, cap 21 px.
pub const SET_PAGE_CAP_TOP: usize = 219;
pub const SET_PAGE_RIGHT: usize = 1137;

/// The rows' own column: x 100 to 1155, which is where every hairline in both
/// frames runs and where both grey bands end.
pub const SET_ROW_X: usize = 100;
pub const SET_ROW_RIGHT: usize = 1155;

/// A label's ink, 27 px inside the row's own left edge (x 127 in both frames).
pub const SET_LABEL_INSET: usize = 27;

/// A row's label cap top, measured down from the row's own top: 357 in a row
/// that starts at 319, and the same 38 in every other row on both pages.
pub const SET_CAP_FROM_TOP: usize = 38;
pub const SET_CAP_H: usize = 24;

/// The chooser value, right aligned, and its chevron.
///
/// `Pages left in chapter` ends at x 1085 and the chevron inks 1090 to 1129 on
/// a row whose right edge is 1155, so the value is 70 in and the chevron 26.
pub const SET_VALUE_RIGHT_INSET: usize = 70;
pub const SET_CHEVRON_RIGHT_INSET: usize = 26;
pub const SET_CHEVRON_W: usize = 40;
pub const SET_CHEVRON_H: usize = 13;
pub const SET_CHEVRON_FROM_CAP: usize = 6;

/// The checkbox: 38 px square, a 3 px pen, its top 8 px above the label's cap
/// and its right edge 97 px inside the row's, with `On` 3 px beyond it.
pub const SET_CHECK: usize = 38;
pub const SET_CHECK_PEN: usize = 3;
pub const SET_CHECK_RIGHT_INSET: usize = 97;
pub const SET_CHECK_ABOVE_CAP: usize = 8;
/// And the gap between the box's right edge and the word beside it, which is
/// 25 px: the box ends at 1058 and `On` inks from 1086.
pub const SET_ON_GAP: usize = 25;

// --- WHERE THE FOUR BANDS SIT NOW (round 6, 17 September 2026) --------------
//
// THE ARRANGEMENT DEPARTS FROM THE TWO STOCK FRAMES AND DEVIATIONS 546 CARRIES
// THE OPERATOR'S REASON. Stock puts BUTTON CONTROLS at the foot of page one,
// and a board with no page key at all therefore has a hole in the middle of
// its first page. The band is at the foot of page TWO now, on every board, so
// the space it leaves when it is absent is at the foot of the last page of
// rows, which is where empty paper belongs.
//
//   page one    READING PROGRESS: Header, Footer, Show book progress bar and
//               its note, then PAGE APPEARANCE: Refresh, Orientation, Adobe,
//               Dark Mode.
//   page two    ONSCREEN CONTROLS: the four drawings, Pinch, Brightness and
//               Page forward and back by, then BUTTON CONTROLS: the drawing
//               of the device, its two words and Default / Inverted.
//
// EVERY NUMBER BELOW IS STILL THE FRAMES'. What moved is where a BAND starts;
// what a band holds is measured from its own top and those measurements are
// `fb-120604`'s and `fb-120625`'s to the pixel. The offsets are written down
// as constants and `the_bands_keep_their_own_measured_insides` holds the new
// absolutes to them, so a band can be moved again without any of this being
// re-measured.

/// Page 1's first three rows and the two hairlines under the first two.
///
/// The third has none: `fb-120604` runs the note straight on under `Show book
/// progress bar` with no rule between them. Unmoved by round 6: this band is
/// where it always was.
pub const SET_P1_ROW_TOP: [usize; 3] = [319, 420, 522];
pub const SET_P1_ROW_H: [usize; 3] = [101, 102, 102];
/// The two hairlines, at the rows they close.
pub const SET_P1_RULE_Y: [usize; 2] = [419, 521];

/// The four PAGE APPEARANCE rows, measured DOWN FROM THEIR BAND'S OWN TOP.
///
/// They are `fb-120625`'s four upper rows: 319, 420, 522 and 624 under a band
/// at 272, which is 47, 148, 250 and 352 from it. The first three are ruled at
/// 419, 521 and 623, which is 147, 249 and 351 from it; the fourth is not,
/// because in the frame it is closed by the next band's own black top row and
/// here it is the last row of the page.
pub const SET_BAND_ROW_OFF: [usize; 4] = [47, 148, 250, 352];
pub const SET_BAND_ROW_H: [usize; 4] = [101, 102, 102, 101];
pub const SET_BAND_RULE_OFF: [usize; 3] = [147, 249, 351];

/// And where those four land on page one, under its second band.
pub const SET_P1_LOWER_TOP: [usize; 4] = [
    SET_P1_BAND_Y[1] + SET_BAND_ROW_OFF[0],
    SET_P1_BAND_Y[1] + SET_BAND_ROW_OFF[1],
    SET_P1_BAND_Y[1] + SET_BAND_ROW_OFF[2],
    SET_P1_BAND_Y[1] + SET_BAND_ROW_OFF[3],
];
pub const SET_P1_LOWER_H: [usize; 4] = SET_BAND_ROW_H;
pub const SET_P1_LOWER_RULE_Y: [usize; 3] = [
    SET_P1_BAND_Y[1] + SET_BAND_RULE_OFF[0],
    SET_P1_BAND_Y[1] + SET_BAND_RULE_OFF[1],
    SET_P1_BAND_Y[1] + SET_BAND_RULE_OFF[2],
];

/// The ONSCREEN CONTROLS band's insides, measured down from its own top.
///
/// `fb-120625` draws that band at 725 with its note's cap at 804, the four
/// drawings at 917, the rule that closes them at 1132 and three 100 px rows at
/// 1133, 1233 and 1333, the first two of them ruled at 1232 and 1332. Those
/// are the seven numbers below, each minus 725.
pub const SET_ONSCREEN_NOTE_OFF: usize = 79;
pub const SET_ONSCREEN_CELLS_OFF: usize = 192;
pub const SET_ONSCREEN_CELLS_RULE_OFF: usize = 407;
pub const SET_ONSCREEN_ROW_OFF: [usize; 3] = [408, 508, 608];
pub const SET_ONSCREEN_RULE_OFF: [usize; 2] = [507, 607];
/// And the whole of it, which is what the BUTTON CONTROLS band has to clear.
pub const SET_ONSCREEN_H: usize = SET_ONSCREEN_ROW_OFF[2] + SET_P2_LOWER_H;

/// The three lower rows of page two, under the four drawings. They are 100 px
/// where the four on page one are 102, which is stock's own and is kept rather
/// than tidied.
pub const SET_P2_LOWER_TOP: [usize; 3] = [
    SET_P2_BAND_Y[0] + SET_ONSCREEN_ROW_OFF[0],
    SET_P2_BAND_Y[0] + SET_ONSCREEN_ROW_OFF[1],
    SET_P2_BAND_Y[0] + SET_ONSCREEN_ROW_OFF[2],
];
pub const SET_P2_LOWER_H: usize = 100;
/// The two hairlines under the first two of them; the third has none, because
/// the BUTTON CONTROLS band's own black top row closes it exactly as the
/// ONSCREEN band closed page 2's fourth row in the frame.
pub const SET_P2_LOWER_RULE_Y: [usize; 2] = [
    SET_P2_BAND_Y[0] + SET_ONSCREEN_RULE_OFF[0],
    SET_P2_BAND_Y[0] + SET_ONSCREEN_RULE_OFF[1],
];

// --- the dictionary pages (round 54) ----------------------------------------
//
// NOTHING IN THE SURVEY DRAWS THIS PAGE. Stock's own Language and dictionaries
// page is not in `docs/reader-survey/photos.md`, so the page below is this
// sheet's own idiom repeated rather than a measurement: the same column, the
// same band at the same row, the same 101 px row on the same pitch, the same
// hairline under all but the last.
//
// What is measured is where it has to STOP. The sheet's scroll track runs to
// 1603 (`SET_SCROLL_BOTTOM`) and the dialog's own paper to 1655, so 1533 is a
// floor with a whole row of clearance under the last hairline and nothing
// laid over the track's foot.

/// The first page that carries dictionaries, 0 based.
///
/// It is `settings::DICT_PAGE`'s own number, and it is HERE as well because
/// `settings.rs` reads this file and this file reads nothing: a geometry that
/// asked the settings module which page it was on would be a cycle.
/// `settings::the_dictionary_pages_hold_what_the_geometry_says` holds the two
/// spellings together.
pub const SET_DICT_PAGE: usize = 2;

/// The first dictionary row's top, which is every band's own first row: 319,
/// 47 under a band at 272.
pub const SET_P3_ROW_TOP: usize = SET_P1_ROW_TOP[0];
/// The pitch, and the row's own height under it: 101, which is page 1's first
/// row and page 2's last upper row.
pub const SET_P3_PITCH: usize = 101;
pub const SET_P3_ROW_H: usize = 101;
/// Where the rows run out of paper.
pub const SET_P3_FLOOR: usize = 1533;
/// How many rows one dictionary page holds, which is what the floor allows.
///
/// `libra2-ui/src/listgeom.rs`'s own rule, said again in this sheet's units: the rows on
/// a page are what the area holds at the pitch, and nothing else decides it.
pub const SET_P3_ROWS: usize = (SET_P3_FLOOR - SET_P3_ROW_TOP) / SET_P3_PITCH;
/// The band over them, at page 1's and page 2's own band row.
pub const SET_P3_BAND_Y: usize = SET_P2_BAND_Y[0];
/// The note on an empty dictionary page, at the FIRST ROW'S own cap.
///
/// Page 1's note sits at 656 because it hangs under the row it is about; this
/// one is about the whole page and there is nothing above it, so it takes the
/// place the first dictionary would have had.
pub const SET_P3_NOTE_CAP_TOP: usize = SET_P3_ROW_TOP + SET_CAP_FROM_TOP;

/// The two grey bands on each page, at their own tops. The band is the
/// Advanced sheet's: a level 217 fill 47 rows tall with one pure black row
/// along its top and its caps 13 rows down.
///
/// PAGE ONE'S TWO ARE THE FRAMES' OWN, 272 and 753, and round 6 left both
/// exactly where they were: READING PROGRESS is still first and the second
/// band still starts at 753. What changed is which band that is - PAGE
/// APPEARANCE rather than BUTTON CONTROLS.
///
/// PAGE TWO'S FIRST IS THE FRAME'S 272 AND ITS SECOND IS ARITHMETIC. The
/// ONSCREEN CONTROLS band moved up from 725 to the page's own first band row,
/// and the BUTTON CONTROLS band begins where its last row ends, exactly as
/// the ONSCREEN band began where page 2's fourth row ended in `fb-120625`.
pub const SET_P1_BAND_Y: [usize; 2] = [272, 753];
pub const SET_P2_BAND_Y: [usize; 2] = [272, 272 + SET_ONSCREEN_H];
pub const SET_BAND_H: usize = ADV_BAND_H;
pub const SET_BAND_CAP_FROM_TOP: usize = 13;
pub const SET_BAND_CAP_H: usize = 21;
pub const SET_BAND_TEXT_INSET: usize = ADV_BAND_TEXT_INSET;

/// The note under `Show book progress bar`: two lines on a 40 px pitch, the
/// first cap at 656.
pub const SET_NOTE_CAP_TOP: usize = 656;
/// And the two lines above the four drawings, the frame's own 79 px under the
/// ONSCREEN CONTROLS band, which the frame draws at 804 with the band at 725.
pub const SET_ZONES_NOTE_CAP_TOP: usize = SET_P2_BAND_Y[0] + SET_ONSCREEN_NOTE_OFF;

// --- the BUTTON CONTROLS band, at the foot of page two ----------------------
//
// THE BAND IS THE ONLY THING ROUND 6 TIGHTENED, and the arithmetic is written
// down rather than the answers. `fb-120604` draws it at 753 with 79 px of
// paper under the band before the drawing, the 317 by 358 drawing, then 69 px
// before the 984 by 90 control: 47 + 79 + 358 + 69 + 90 = 643 px from the
// band's top to the bottom of the control.
//
// Page two leaves it 1533 - 980 = 553, where 1533 is `SET_P3_FLOOR`, the row
// the sheet's own scroll track and the dialog's paper allow. 553 - 47 - 358 -
// 90 = 58 px of paper for the two gaps that had 148, so the two are scaled in
// the proportion the frame drew them in: 79 and 69 of 148 become 31 and 27 of
// 58. The drawing keeps its size, the control keeps its size and the band
// keeps its 47 px header; what gives is the air around them, which is what
// the operator's decision allows and DEVIATIONS 546 records.

/// How far under its band's top the drawing of the device sits.
pub const SET_DEVICE_FROM_BAND: usize = SET_BAND_H + 31;
/// And how far under the drawing's bottom the two-cell control sits.
pub const SET_SEG_FROM_DEVICE: usize = 27;

/// The drawing of the device in the BUTTON CONTROLS band.
///
/// An outline with rounded corners at a 6 px pen, a 2 px screen rectangle
/// inside it, two side buttons, three long rules and a short one.
pub const SET_DEVICE_X: usize = 360;
pub const SET_DEVICE_Y: usize = SET_P2_BAND_Y[1] + SET_DEVICE_FROM_BAND;
pub const SET_DEVICE_W: usize = 317;
pub const SET_DEVICE_H: usize = 358;
pub const SET_DEVICE_PEN: usize = 6;
pub const SET_DEVICE_RADIUS: usize = 18;
/// The screen inside it: x 380 to 620, 16 rows under the drawing's own top
/// (895 with the drawing at 879 in `fb-120604`), a 2 px pen.
pub const SET_SCREEN_X: usize = 380;
pub const SET_SCREEN_Y: usize = SET_DEVICE_Y + 16;
pub const SET_SCREEN_W: usize = 241;
pub const SET_SCREEN_H: usize = 325;
pub const SET_SCREEN_PEN: usize = 2;
/// The two side buttons: x 659 to 665, 107 and 207 rows under the drawing's
/// own top (986 and 1086 with the drawing at 879).
pub const SET_KEY_X: usize = 659;
pub const SET_KEY_W: usize = 7;
pub const SET_KEY_Y: [usize; 2] = [SET_DEVICE_Y + 107, SET_DEVICE_Y + 207];
pub const SET_KEY_H: usize = 44;
/// The four rules on the drawn page: three of 192 px and one of 64, at x 404
/// on a 27 px pitch from y 1015.
pub const SET_PAGE_RULE_X: usize = 404;
pub const SET_PAGE_RULE_Y: usize = SET_DEVICE_Y + 136;
pub const SET_PAGE_RULE_PITCH: usize = 27;
pub const SET_PAGE_RULE_W: usize = 192;
pub const SET_PAGE_RULE_SHORT: usize = 64;
pub const SET_PAGE_RULE_PEN: usize = 2;
/// `PREVIOUS` and `NEXT`, x 756, cap 21, their caps 113 and 224 rows under the
/// drawing's own top (992 and 1103 with the drawing at 879).
pub const SET_KEY_LABEL_X: usize = 756;
pub const SET_KEY_LABEL_CAP: [usize; 2] = [SET_DEVICE_Y + 113, SET_DEVICE_Y + 224];
/// `CENTRE: HOME`, the reMarkable 1's third label, 271 rows under the
/// drawing's own top.
///
/// NO FRAME DRAWS IT. The Kobo's photographs have two keys down the side and
/// this board has three along the bottom edge, so this offset is this sheet's
/// own idiom rather than a measurement, and it is the same 271 it has had
/// since that board gained the row. It is a CONSTANT rather than a literal in
/// `libra2-reader/ui/reader.slint` because round 6 moved the band and the
/// three words beside the drawing were the only part of it held to nothing;
/// `the_three_labels_beside_the_device_are_at_the_geometrys_own_rows` is what
/// holds the scene to it now.
pub const SET_HOME_LABEL_CAP: usize = SET_DEVICE_Y + 271;

/// The two-cell `Default` / `Inverted` control: x 136 to 1119, rows 1306 to
/// 1395, a 5 px pen, the left cell filled black and 497 px wide against the
/// right's 487.
///
/// **The two cells are different widths and the difference is kept**, which is
/// round 5's ruling about the Advanced sheet's two panes applied again: the
/// fill ends at 632 in a box running 136 to 1119, and halving it would move
/// the divider off the column the frame draws it in.
pub const SET_SEG_X: usize = 136;
pub const SET_SEG_Y: usize = SET_DEVICE_Y + SET_DEVICE_H + SET_SEG_FROM_DEVICE;
pub const SET_SEG_W: usize = 984;
pub const SET_SEG_H: usize = 90;
pub const SET_SEG_PEN: usize = 5;
pub const SET_SEG_SPLIT: usize = 497;

/// The four tap-zone drawings: a 150 by 200 pad on a 264 px pitch from x 157,
/// rows 917 to 1116.
///
/// The pad is level 217 under the three that are not chosen and PURE BLACK
/// under the one that is, which is what makes the first drawing's border read
/// as heavy: the black ring is the pad's own 9 px plus the device rectangle's
/// 2 px pen, which is the 11 px of continuous ink the frame measures.
pub const SET_CELL_X: usize = 157;
pub const SET_CELL_Y: usize = SET_P2_BAND_Y[0] + SET_ONSCREEN_CELLS_OFF;
pub const SET_CELL_W: usize = 150;
pub const SET_CELL_H: usize = 200;
pub const SET_CELL_PITCH: usize = 264;
pub const SET_CELL_PAD: usize = 9;
pub const SET_CELL_PEN: usize = 2;
pub const SET_CELL_FILL: u8 = 217;
/// The dividers inside a drawing, at level 128, and where they sit in the
/// interior: the two vertical ones at 50 and 99 of 128, and the horizontal one
/// at 136 of 178.
pub const SET_CELL_RULE: u8 = 128;
pub const SET_CELL_DIV_1: usize = 50;
pub const SET_CELL_DIV_2: usize = 99;
pub const SET_CELL_DIV_Y: usize = 136;
/// The rule after the drawings, which is the row's own bottom.
pub const SET_CELLS_RULE_Y: usize = SET_P2_BAND_Y[0] + SET_ONSCREEN_CELLS_RULE_OFF;

/// The Reading settings sheet's own scroll indicator, measured off
/// `fb-120604`: a two pixel track at x 1196 running rows 290 to 1603, with a
/// hollow rounded thumb 13 px across over the half of it the page showing
/// stands for.
///
/// **STOCK DRAWS NO CHEVRONS HERE**, which is the difference from the reading
/// sheets and it is measured: `fb-114721` has one at each end of its column
/// and this frame has nothing at either end of this track. Stock's own sheet
/// SCROLLS, and this reader has no scrolling surface anywhere in it. So the
/// indicator is drawn as stock draws it and the TRACK's own column is what
/// takes the press: above the thumb is the page before and below it the page
/// after. That is ours, and `docs/reader/round-8-settings.md` lists it.
pub const SET_SCROLL_CX: usize = 1197;
pub const SET_SCROLL_TOP: usize = 290;
pub const SET_SCROLL_BOTTOM: usize = 1603;
pub const SET_SCROLL_TRACK_W: usize = 2;
pub const SET_SCROLL_THUMB_W: usize = 13;

/// The chooser menu, off `fb-120817`: x 716 to 1226, rows 435 to 817, a 3 px
/// border, four rows of 91 px with a 6 px pad above them and a 7 px pad below.
///
/// Its box is `rows * 91 + 13` of interior, which gives that frame's own 377
/// for four and puts its three separators on 535, 626 and 717 exactly. It is
/// the popup's own arithmetic (`rows * 89 + 13`) with the menu's own pitch,
/// and it was reached the same way: from the separators rather than from the
/// box.
pub const SET_MENU_W: usize = 511;
pub const SET_MENU_ROW_H: usize = 91;
pub const SET_MENU_PAD: usize = 6;
pub const SET_MENU_SLACK: usize = 13;
pub const SET_MENU_BORDER: usize = 3;
/// The box's right edge, 11 px inside the dialog's own interior, and its top,
/// 15 px under the top of the row it belongs to. BOTH ARE ONE FRAME'S: only
/// the Footer row's menu was photographed, so what is measured is where THAT
/// menu sits and the offsets are how it is expressed.
pub const SET_MENU_RIGHT_INSET: usize = 11;
pub const SET_MENU_FROM_ROW: usize = 15;
/// A separator, inset 12 px from the interior at each end.
pub const SET_MENU_RULE_INSET: usize = 12;
/// The tick on the row that is chosen, and where a label starts.
pub const SET_MENU_TICK_INSET: usize = 46;
pub const SET_MENU_TICK_W: usize = 24;
pub const SET_MENU_TICK_H: usize = 19;
pub const SET_MENU_LABEL_INSET: usize = 102;
/// A menu row's own cap top, measured DOWN FROM THE ROW rather than off the
/// frame directly, and it is 38 where the frame's first inked row is 36 below
/// the row's top. The two pixels are the face: stock's `Pages left in book`
/// inks from the cap of its `P` at 480, and Noto Serif Italic's ascenders
/// reach about two pixels above its own cap, so a cap at 480 would put our
/// band at 478. What is compared against the frame is the BAND, so what is
/// placed is the band.
pub const SET_MENU_CAP_FROM_ROW: usize = 38;

// ---------------------------------------------------------------------------
// The overflow menu, IMG_2513, and the details sheet, fb-113900 and IMG_2515.

/// The overflow menu is the ROTATE MENU'S OWN BOX, hung off the ellipsis.
///
/// IMG_2513 is a photograph and not a dump, so every number in it carries
/// about ten panel pixels of doubt. Calibrated against the bar behind it - the
/// five icon centres and the panel's own edges - its box lands at about 884 to
/// 1254 by 160 to 447: a three-row drop panel 370 wide and 287 tall, starting
/// four pixels under the bar's hairline. The rotate menu, MEASURED off
/// `fb-120911`, is 396 by 290 at exactly that top with its separators at +99
/// and +190. One photograph cannot tell 370 from 396, the two are the same
/// component, and drawing one of them twice is what keeps them the same
/// component. `docs/reader/round-8-settings.md` lists it as a guess.
pub const MORE_MENU_W: usize = ROTATE_MENU_W;
pub const MORE_MENU_H: usize = ROTATE_MENU_H;
/// A label's ink inside the box, which is what the photograph does settle:
/// `View Details` starts about 46 px in.
pub const MORE_LABEL_INSET: usize = 46;

/// The details sheet's cover thumbnail: a hairline box at x 81, rows 140 to
/// 516, with the artwork centred inside it.
///
/// **It carries a hairline border where the sleep plate does not** (photos.md
/// 3.2 measured the sleep cover running straight into paper); the library's
/// own thumbnails have one and this sheet is the library's.
pub const DET_COVER_X: usize = 81;
pub const DET_COVER_Y: usize = 140;
pub const DET_COVER_W: usize = 285;
pub const DET_COVER_H: usize = 377;

/// The title, the author and the two controls beside the cover.
pub const DET_TEXT_X: usize = 393;
pub const DET_TITLE_CAP_TOP: usize = 150;
pub const DET_TITLE_CAP_H: usize = 38;
pub const DET_AUTHOR_CAP_TOP: usize = 213;
pub const DET_AUTHOR_CAP_H: usize = 26;
/// `Read now`, italic on a level 217 fill: x 393 to 640, rows 271 to 350.
pub const DET_READ_X: usize = 393;
pub const DET_READ_Y: usize = 271;
pub const DET_READ_W: usize = 248;
pub const DET_READ_H: usize = 80;
/// The round ellipsis button beside it: 56 px across at x 657, rows 283 to
/// 338.
pub const DET_MORE_X: usize = 657;
pub const DET_MORE_Y: usize = 283;
pub const DET_MORE_D: usize = 56;

/// The two tabs, lower than the reading sheets' because the cover block is
/// above them: caps at 807, the six pixel underline at 855 and the rule at
/// 861.
pub const DET_TAB_CAP_TOP: usize = 807;
pub const DET_TAB_UNDERLINE_Y: usize = 855;
pub const DET_TAB_RULE_Y: usize = 861;
/// Their measured ink: `Synopsis` 127 px and `Details` 96, with 31 px of paper
/// between the two boxes.
pub const DET_TAB_INK: [usize; 2] = [127, 96];
pub const DET_TAB_GAP: usize = 31;

/// The body: lines on a 45 px pitch from a first cap at 895, in the sheet's
/// own content column.
pub const DET_BODY_CAP_TOP: usize = 895;
pub const DET_LINE_H: usize = 45;

/// `Page 1 of 2` and its chevron at the foot: cap top 1570, the chevron's ink
/// ending at 1174.
pub const DET_PAGE_CAP_TOP: usize = 1570;
pub const DET_PAGE_CHEVRON_RIGHT: usize = 1174;
pub const DET_PAGE_CHEVRON: usize = 20;

// ---------------------------------------------------------------------------
// Reading Stats, IMG_2540.
//
// **DESIGNED AND NOT MEASURED**, and the reason is what the source is: IMG_2540
// is a photograph of Nickel's own More screen, with a status bar, a tab row and
// a bottom navigation this reader does not have and will not draw. What is
// taken from it is the ARRANGEMENT - a per-book block with two progress bars, a
// three-up row of a large numeral over a small caption, an ALL ITEMS band, and
// a donut with two more cells beside it - and every number below is this
// reader's own idiom at this reader's own measured rows: the sheet shell of
// `fb-114721`, the grey band of `fb-120449`, and the 45 px line pitch of
// `fb-113900`. `docs/reader/round-8-settings.md` says so at length.

/// The per-book block: the details sheet's own cover box at half its width,
/// with the title, the author and the two bars beside it.
pub const STAT_COVER_X: usize = 100;
pub const STAT_COVER_Y: usize = 150;
pub const STAT_COVER_W: usize = 190;
pub const STAT_COVER_H: usize = 251;
pub const STAT_TEXT_X: usize = 330;
pub const STAT_TITLE_CAP_TOP: usize = 160;
pub const STAT_AUTHOR_CAP_TOP: usize = 216;
/// The two progress captions and the bars under them.
pub const STAT_BOOK_CAP_TOP: usize = 272;
pub const STAT_CHAPTER_CAP_TOP: usize = 348;
pub const STAT_BAR_W: usize = 260;
pub const STAT_BAR_H: usize = 10;
pub const STAT_BAR_FROM_CAP: usize = 34;
pub const STAT_BAR_TRACK: u8 = 217;
/// The hairline under the block.
pub const STAT_RULE_Y: usize = 470;

/// The three-up stat row: three cells across the content column with a
/// vertical hairline between them.
pub const STAT_CELL_Y: usize = 500;
pub const STAT_CELL_H: usize = 210;
pub const STAT_NUM_CAP_TOP: usize = 520;
pub const STAT_NUM_CAP_H: usize = 46;
pub const STAT_CAPTION_CAP_TOP: usize = 600;
pub const STAT_CELL_TEXT_INSET: usize = 24;

/// The ALL ITEMS band, at the settings page's own band idiom.
pub const STAT_BAND_Y: usize = 760;

/// The donut and the two cells beside it.
pub const STAT_DONUT_X: usize = 120;
pub const STAT_DONUT_Y: usize = 860;
pub const STAT_DONUT_D: usize = 240;
pub const STAT_DONUT_PEN: usize = 40;
pub const STAT_DONUT_TRACK: u8 = 217;
pub const STAT_DONUT_TEXT_X: usize = 400;
pub const STAT_ALL_CELL_Y: usize = 860;
pub const STAT_ALL_CELL_H: usize = 240;


/// A rectangle in surface coordinates: left, top, width, height.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl Rect {
    pub fn right(&self) -> usize {
        self.x + self.w
    }
    pub fn bottom(&self) -> usize {
        self.y + self.h
    }
    pub fn contains(&self, x: usize, y: usize) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// The whole table, resolved against one surface.
///
/// Portrait is 1264 by 1680 and landscape is 1680 by 1264, and everything
/// below is written so that the same construction serves both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Geom {
    pub w: usize,
    pub h: usize,
}

impl Geom {
    pub fn new(w: usize, h: usize) -> Geom {
        Geom { w, h }
    }

    /// True for the surface that is wider than it is tall, which is the only
    /// thing about landscape any of this arithmetic needs to know.
    pub fn landscape(&self) -> bool {
        self.w > self.h
    }

    // --- the body ----------------------------------------------------------

    /// The engine's page box at the shipping settings: both bands on, the
    /// Kobo choice, which is stock's own box and the one every frame in this
    /// file was measured on.
    ///
    /// The same rectangle whether the bars are shown or hidden, which is the
    /// whole design of round 4: the chrome is an overlay and the body never
    /// moves under it.
    pub fn body(&self) -> Rect {
        self.body_in(Bands::default(), Vertical::Kobo)
    }

    /// The page box for the bands in force and the vertical choice (round 56).
    ///
    /// `y` is where the first ASCENDER lands and `bottom()` is the box's own
    /// foot, which is the convention [`MARGIN_TOP`] and [`MARGIN_BOTTOM`]
    /// already carry; the engine is handed [`Geom::box_head`] instead, because
    /// a line box is taller than the ink in it (see [`FIRST_LINE_LEAD`]).
    pub fn body_in(&self, bands: Bands, vertical: Vertical) -> Rect {
        let head = self.box_head(bands, vertical);
        let foot = self.box_foot(bands, vertical);
        Rect {
            x: MARGIN_LEFT,
            y: head + FIRST_LINE_LEAD,
            w: self.w.saturating_sub(MARGIN_LEFT + MARGIN_RIGHT),
            h: foot.saturating_sub(head + FIRST_LINE_LEAD),
        }
    }

    /// The box's own head: the row the ENGINE is told its page begins on.
    ///
    /// | header | choice | head | first ink |
    /// | --- | --- | --- | --- |
    /// | on | Kobo | 221 | 256, stock's own |
    /// | on | Compact | 117 | 152 |
    /// | off | either | 48 | 83 |
    ///
    /// With the header on, Kobo is stock's measured 221 and Compact stops
    /// [`BAND_CLEARANCE`] under the header's caps, which end at 68.
    ///
    /// With the header OFF there are no caps to clear, so the box takes the
    /// band's place and keeps the clearance the band itself kept from the edge
    /// of the panel. Compact cannot go further than that, which is why both
    /// choices answer the same: the clearance is the floor, not a preference.
    pub fn box_head(&self, bands: Bands, vertical: Vertical) -> usize {
        if !bands.header {
            return BAND_CLEARANCE;
        }
        match vertical {
            Vertical::Kobo => ENGINE_MARGIN_TOP,
            Vertical::Compact => HEADER_CAP_TOP + HEADER_CAP_H + BAND_CLEARANCE,
        }
    }

    /// The box's own foot, and the mirror of [`Geom::box_head`].
    ///
    /// | footer | choice | foot, on this panel |
    /// | --- | --- | --- |
    /// | on | Kobo | 1465, stock's own |
    /// | on | Compact | 1562 |
    /// | off | either | 1632 |
    ///
    /// The footer's caps begin 70 up from the foot, so Compact stops
    /// [`BAND_CLEARANCE`] above them; with the footer off the box runs to the
    /// same clearance from the edge the header keeps at the top. The book
    /// progress bar's own track is 17 up from the foot and is 31 rows clear of
    /// even that, so a reader with the footer off and the bar on still has
    /// both.
    pub fn box_foot(&self, bands: Bands, vertical: Vertical) -> usize {
        if !bands.footer {
            return self.h.saturating_sub(BAND_CLEARANCE);
        }
        match vertical {
            Vertical::Kobo => self.h.saturating_sub(MARGIN_BOTTOM),
            Vertical::Compact => {
                self.h.saturating_sub(FOOTER_CAP_FROM_BOTTOM + BAND_CLEARANCE)
            }
        }
    }

    /// How many lines of `pitch` the box holds, which is the arithmetic round
    /// 10 did by hand and the number the round note quotes.
    ///
    /// It is the LINE BOX that has to fit and not the ink in it, which is why
    /// this divides the whole box: the engine breaks the page when the next
    /// line box would cross the foot.
    pub fn lines_in(&self, bands: Bands, vertical: Vertical, pitch: usize) -> usize {
        if pitch == 0 {
            return 0;
        }
        let head = self.box_head(bands, vertical);
        self.box_foot(bands, vertical).saturating_sub(head) / pitch
    }

    /// The hairline that closes the text block with the bars up, and the lid
    /// of the chrome's own bottom pocket.
    ///
    /// NOT the body box's foot any more (round 56): see
    /// [`TEXT_RULE_FROM_BOTTOM`].
    pub fn text_rule_y(&self) -> usize {
        self.h - TEXT_RULE_FROM_BOTTOM
    }

    /// The paper the top bar paints over the page while it is up: everything
    /// down to and including its own hairline.
    ///
    /// The bar is OPAQUE, which `fb-120401` shows for the Aa band under it -
    /// the body text in that frame is cut in half at row 721 - and which the
    /// page needs from round 56 on: with the header off the box's first ink is
    /// at 83, under the clock.
    pub fn bar_pocket(&self) -> Rect {
        Rect { x: 0, y: 0, w: self.w, h: BAR_RULE_Y + 1 }
    }

    /// The paper the footer paints over the page while the bars are up:
    /// everything from the text hairline down.
    pub fn foot_pocket(&self) -> Rect {
        let y = self.text_rule_y();
        Rect { x: 0, y, w: self.w, h: self.h.saturating_sub(y) }
    }

    /// A FULL PAGE IMAGE'S OWN BOX (round 43).
    ///
    /// Not [`Geom::body`]. The engine paginates a book once against one page
    /// box, so a full page plate is fitted into the TEXT box and comes out
    /// small: on `fb-120134`, stock's capture of the cover of the same book,
    /// the cover fills rows 221 to 1465 and ours filled rows 223 to 1268, 84
    /// per cent of it. The box cannot be made to vary by page without
    /// repaginating the whole book, so a page that is one image and no text is
    /// drawn by the reader itself, into this.
    ///
    /// Left and right are the text margins, which is where the header's own
    /// words and the footer's start and where every page's ink already begins.
    /// The top is [`ENGINE_MARGIN_TOP`], 221, which is stock's own top row for
    /// the plate and is already the row the engine is told the page starts on.
    /// The foot is [`IMAGE_BOX_FROM_BOTTOM`] up from the bottom edge, which is
    /// a measurement off that capture and nothing else.
    ///
    /// IT DOES NOT FOLLOW THE BANDS OR THE VERTICAL CHOICE (round 56), and
    /// that is deliberate: this box is a measurement of what stock draws a
    /// full page plate into, and the two constants agreeing at 1465 is
    /// evidence rather than arithmetic. A plate is one picture on one page and
    /// gains nothing from a line's worth of extra room; the text box is where
    /// the choice belongs.
    pub fn image_box(&self) -> Rect {
        let y = ENGINE_MARGIN_TOP;
        Rect {
            x: MARGIN_LEFT,
            y,
            w: self.w.saturating_sub(MARGIN_LEFT + MARGIN_RIGHT),
            h: self.h.saturating_sub(IMAGE_BOX_FROM_BOTTOM).saturating_sub(y),
        }
    }

    // --- the status strip and the top bar ----------------------------------

    pub fn grabber(&self) -> Rect {
        Rect {
            x: self.w / 2 - GRABBER_LEFT_OF_CENTRE,
            y: GRABBER_Y,
            w: GRABBER_W,
            h: 1,
        }
    }

    /// The battery gauge's INK, centred on its measured centre. See
    /// [`BATTERY_INK_W`] for why this is the ink and not the glyph's box.
    pub fn battery(&self) -> Rect {
        let cx = self.w - BATTERY_FROM_RIGHT;
        Rect {
            x: cx - BATTERY_INK_W / 2,
            y: STATUS_TOP,
            w: BATTERY_INK_W,
            h: BATTERY_INK_H,
        }
    }

    /// The ink centre of one bar icon.
    pub fn icon_cx(&self, which: Icon) -> usize {
        self.w - which.from_right()
    }

    /// The disc an icon wears while its panel is open.
    pub fn icon_disc(&self, which: Icon) -> Rect {
        let cx = self.icon_cx(which);
        Rect {
            x: cx - OPEN_DISC / 2,
            y: BAR_MID - OPEN_DISC / 2,
            w: OPEN_DISC,
            h: OPEN_DISC,
        }
    }

    // --- the slider --------------------------------------------------------

    pub fn slider_mid_y(&self) -> usize {
        self.h - SLIDER_MID_FROM_BOTTOM
    }

    /// The track's own extent: the one-pixel rule the thumb runs along.
    pub fn track(&self) -> Rect {
        Rect {
            x: TRACK_LEFT,
            y: self.slider_mid_y(),
            w: self.w - TRACK_FROM_RIGHT - TRACK_LEFT,
            h: 1,
        }
    }

    /// The first and last positions the thumb's centre can take.
    pub fn thumb_travel(&self) -> (usize, usize) {
        let t = self.track();
        // From the track's own inked columns, so the right-hand inset is
        // measured off `right() - 1` rather than off the exclusive edge.
        (t.x + THUMB_INSET_LEFT, t.right() - 1 - THUMB_INSET_RIGHT)
    }

    /// The thumb's centre for one page of a book.
    ///
    /// `page` counts from one and `pages` is the whole book, so the first page
    /// puts the thumb at the left end of its travel and the last at the right.
    /// A one-page book has nowhere to travel and parks at the start, which is
    /// the only answer that is not a division by zero.
    pub fn thumb_cx(&self, page: usize, pages: usize) -> usize {
        let (lo, hi) = self.thumb_travel();
        if pages <= 1 || page <= 1 {
            return lo;
        }
        let page = page.min(pages);
        lo + ((hi - lo) * (page - 1) + (pages - 1) / 2) / (pages - 1)
    }

    /// The page a finger at `x` is asking for, which is `thumb_cx` backwards.
    ///
    /// Clamped to the book at both ends rather than refused: a drag that
    /// leaves the track at either end means the first or the last page, and
    /// that is what a thumb held against the stop should say.
    pub fn page_at(&self, x: usize, pages: usize) -> usize {
        if pages == 0 {
            return 0;
        }
        let (lo, hi) = self.thumb_travel();
        if pages == 1 || hi <= lo {
            return 1;
        }
        let x = x.clamp(lo, hi);
        1 + ((x - lo) * (pages - 1) + (hi - lo) / 2) / (hi - lo)
    }

    /// The thumb's two circles, outer first.
    pub fn thumb(&self, page: usize, pages: usize) -> (Rect, Rect) {
        let cx = self.thumb_cx(page, pages);
        let cy = self.slider_mid_y();
        let outer = Rect {
            x: cx - THUMB_OUTER / 2,
            y: cy - THUMB_OUTER / 2,
            w: THUMB_OUTER,
            h: THUMB_OUTER,
        };
        let inner = Rect {
            x: cx - THUMB_INNER / 2,
            y: cy - THUMB_INNER / 2,
            w: THUMB_INNER,
            h: THUMB_INNER,
        };
        (outer, inner)
    }

    /// The five-pixel fill that runs from the track's left end to the thumb.
    ///
    /// It stops at the thumb's OUTER circle rather than at its centre, which
    /// is what `fb-114501` shows: the fill's last column is 336 and the
    /// circle's left edge is 335.
    pub fn slider_fill(&self, page: usize, pages: usize) -> Rect {
        let t = self.track();
        let (outer, _) = self.thumb(page, pages);
        let end = outer.x + THUMB_STROKE;
        Rect {
            x: t.x,
            y: self.slider_mid_y() - PROGRESS_FILL_H / 2,
            w: end.saturating_sub(t.x),
            h: PROGRESS_FILL_H,
        }
    }

    // --- the bands ---------------------------------------------------------

    pub fn footer_cap_top(&self) -> usize {
        self.h - FOOTER_CAP_FROM_BOTTOM
    }

    /// The book progress bar's one-pixel track.
    pub fn progress_track(&self) -> Rect {
        Rect { x: 0, y: self.h - PROGRESS_TRACK_FROM_BOTTOM, w: self.w, h: 1 }
    }

    /// Its five-pixel fill, for an integer percentage of the book.
    ///
    /// The width is the LIBRARY's integer percentage of the surface and not
    /// the page fraction, which is measured rather than chosen: `fb-114418` is
    /// page 109 of 501 and its fill inks columns 0 to 265, which is 266 px of
    /// 1264 and matches the `21% Read` on the library tile. The page fraction,
    /// 21.8 %, would have been 275 px.
    ///
    /// ROUNDED UP, and that is measured too: 21 % of 1264 is 265.4, and stock
    /// inks 266. So the column the percentage lands in is inked rather than
    /// truncated away, which also keeps 1 % of any surface visible and leaves
    /// 0 % at nothing.
    pub fn progress_fill(&self, percent: u32) -> Rect {
        let p = percent.min(100) as usize;
        Rect {
            x: 0,
            y: self.h - PROGRESS_TRACK_FROM_BOTTOM - PROGRESS_FILL_H / 2,
            w: (self.w * p + 99) / 100,
            h: PROGRESS_FILL_H,
        }
    }

    // --- the footer's bottom row ------------------------------------------

    pub fn list_glyph(&self) -> Rect {
        Rect {
            x: LIST_GLYPH_X,
            y: self.h - LIST_GLYPH_TOP_FROM_BOTTOM,
            w: LIST_GLYPH_W,
            h: LIST_GLYPH_H,
        }
    }

    /// One of the two right-hand foot glyphs, as its ink box.
    pub fn foot_glyph(&self, from_right: usize) -> Rect {
        let cx = self.w - from_right;
        let cy = self.h - FOOT_GLYPH_CENTRE_FROM_BOTTOM;
        Rect {
            x: cx - FOOT_GLYPH_INK / 2,
            y: cy - FOOT_GLYPH_INK / 2,
            w: FOOT_GLYPH_INK,
            h: FOOT_GLYPH_INK,
        }
    }

    // --- the panels --------------------------------------------------------

    /// Where a panel of this width sits when it hangs off `icon`.
    ///
    /// Centred on the icon and then pushed back inside the screen inset, which
    /// is the rule both frames agree on. See [`PANEL_SCREEN_INSET`].
    pub fn panel(&self, icon: Icon, pw: usize, ph: usize) -> Rect {
        let cx = self.icon_cx(icon);
        let half = pw / 2;
        let lo = PANEL_SCREEN_INSET;
        let hi = self.w.saturating_sub(PANEL_SCREEN_INSET + pw);
        let x = cx.saturating_sub(half).clamp(lo, hi.max(lo));
        Rect { x, y: BAR_RULE_Y + PANEL_TOP_UNDER_RULE, w: pw, h: ph }
    }

    pub fn rotate_menu(&self) -> Rect {
        self.panel(Icon::Rotate, ROTATE_MENU_W, ROTATE_MENU_H)
    }

    pub fn light_panel(&self) -> Rect {
        self.panel(Icon::Light, LIGHT_PANEL_W, LIGHT_PANEL_H)
    }

    /// One row of the rotate menu, inside its border.
    pub fn rotate_row(&self, i: usize) -> Rect {
        let box_ = self.rotate_menu();
        let top = box_.y + PANEL_BORDER;
        let bottom = box_.bottom() - PANEL_BORDER;
        let (a, b) = match i {
            0 => (top, box_.y + ROTATE_SEP_1),
            1 => (box_.y + ROTATE_SEP_1 + 1, box_.y + ROTATE_SEP_2),
            _ => (box_.y + ROTATE_SEP_2 + 1, bottom),
        };
        Rect { x: box_.x + PANEL_BORDER, y: a, w: box_.w - 2 * PANEL_BORDER, h: b - a }
    }

    // --- the Aa panel (reader round 5) -------------------------------------

    /// The band itself: full width, from under the bar's hairline down to its
    /// own, with the closing hairline as its last row.
    pub fn aa_panel(&self) -> Rect {
        Rect { x: 0, y: BAR_RULE_Y + 1, w: self.w, h: AA_RULE_Y - BAR_RULE_Y }
    }

    /// The dropdown box, which is also where the font list hangs from.
    pub fn aa_dropdown(&self) -> Rect {
        Rect { x: AA_BOX_X, y: AA_BOX_Y, w: AA_BOX_W, h: AA_BOX_H }
    }

    /// The chevron's ink at the dropdown's right end.
    pub fn aa_chevron(&self) -> Rect {
        let box_ = self.aa_dropdown();
        Rect {
            x: box_.right() - AA_CHEVRON_FROM_BOX_RIGHT,
            y: AA_CHEVRON_Y,
            w: AA_CHEVRON_W,
            h: AA_CHEVRON_H,
        }
    }

    /// The target over the word `Advanced`, which is a button and not a label
    /// (`docs/reader-survey/photos.md`, IMG_2503).
    ///
    /// The ink is 162 px wide on a 24 px cap, which is nowhere near a finger,
    /// so the target is the ink grown to the row's own 88 px height and 20 px
    /// of air at each end. It stops short of the surface's right edge by the
    /// panel's own screen inset.
    pub fn aa_advanced(&self) -> Rect {
        let mid = AA_BOX_Y + AA_BOX_H / 2;
        Rect {
            x: AA_ADVANCED_X - 20,
            y: mid - 44,
            w: AA_ADVANCED_INK_W + 40,
            h: 88,
        }
    }

    /// The track under one of the three sliders, as its one-pixel rule.
    pub fn aa_track(&self, row: usize) -> Rect {
        Rect {
            x: AA_TRACK_LEFT,
            y: AA_SLIDER_MID[row.min(2)],
            w: self.w - AA_TRACK_FROM_RIGHT - AA_TRACK_LEFT,
            h: 1,
        }
    }

    /// Where a slider's thumb centre can go, which is the track's own ends.
    /// See [`AA_TRACK_LEFT`] for why, and for what it costs if it is wrong.
    pub fn aa_travel(&self, row: usize) -> (usize, usize) {
        let t = self.aa_track(row);
        (t.x, t.right() - 1)
    }

    /// The thumb's centre for one step of a slider of `steps` steps.
    pub fn aa_thumb_cx(&self, row: usize, step: u32, steps: u32) -> usize {
        let (lo, hi) = self.aa_travel(row);
        if steps <= 1 {
            return lo;
        }
        let step = step.min(steps - 1) as usize;
        let last = (steps - 1) as usize;
        lo + ((hi - lo) * step + last / 2) / last
    }

    /// The step a finger at `x` is asking for, which is `aa_thumb_cx`
    /// backwards and is clamped to the slider at both ends.
    pub fn aa_step_at(&self, row: usize, x: usize, steps: u32) -> u32 {
        if steps <= 1 {
            return 0;
        }
        let (lo, hi) = self.aa_travel(row);
        if hi <= lo {
            return 0;
        }
        let x = x.clamp(lo, hi);
        let last = (steps - 1) as usize;
        (((x - lo) * last + (hi - lo) / 2) / (hi - lo)) as u32
    }

    /// The thumb's two circles, outer first, at the page slider's own sizes.
    pub fn aa_thumb(&self, row: usize, step: u32, steps: u32) -> (Rect, Rect) {
        let cx = self.aa_thumb_cx(row, step, steps);
        let cy = AA_SLIDER_MID[row.min(2)];
        let outer = Rect {
            x: cx - THUMB_OUTER / 2,
            y: cy - THUMB_OUTER / 2,
            w: THUMB_OUTER,
            h: THUMB_OUTER,
        };
        let inner = Rect {
            x: cx - THUMB_INNER / 2,
            y: cy - THUMB_INNER / 2,
            w: THUMB_INNER,
            h: THUMB_INNER,
        };
        (outer, inner)
    }

    /// The five-pixel fill from the track's left end to the thumb, which stops
    /// at the thumb's outer circle exactly as the page slider's does.
    pub fn aa_fill(&self, row: usize, step: u32, steps: u32) -> Rect {
        let t = self.aa_track(row);
        let (outer, _) = self.aa_thumb(row, step, steps);
        let end = outer.x + THUMB_STROKE;
        Rect {
            x: t.x,
            y: t.y - AA_FILL_H / 2,
            w: end.saturating_sub(t.x),
            h: AA_FILL_H,
        }
    }

    /// The drag band, which is the track and not the one-pixel rule: a control
    /// you have to hit to the pixel is not a control (round 4, section 8).
    ///
    /// It stops at the track's own ends so that it cannot overlap the minus
    /// and the plus, whose targets reach 466 and 1129 on this panel.
    pub fn aa_band(&self, row: usize) -> Rect {
        let t = self.aa_track(row);
        Rect { x: t.x, y: t.y - 34, w: t.w, h: 68 }
    }

    /// The minus's ink: a 23 by 2 rule two rows above the track.
    pub fn aa_minus(&self, row: usize) -> Rect {
        let mid = AA_SLIDER_MID[row.min(2)];
        Rect { x: AA_MINUS_CX - AA_PM_W / 2, y: mid - 2, w: AA_PM_W, h: AA_PM_PEN }
    }

    /// The plus's ink box: the same rule with a bar down it.
    pub fn aa_plus(&self, row: usize) -> Rect {
        let mid = AA_SLIDER_MID[row.min(2)];
        Rect {
            x: self.w - AA_PLUS_FROM_RIGHT - AA_PM_W / 2,
            y: mid - 12,
            w: AA_PM_W,
            h: AA_PM_W,
        }
    }

    /// A finger's target over the minus or the plus, centred on the glyph.
    pub fn aa_step_target(&self, row: usize, plus: bool) -> Rect {
        let mid = AA_SLIDER_MID[row.min(2)];
        let cx = if plus { self.w - AA_PLUS_FROM_RIGHT } else { AA_MINUS_CX };
        Rect { x: cx - 46, y: mid - 44, w: 92, h: 88 }
    }

    /// The `Margins:` label's own press target, which opens the Margins sheet
    /// (round 56).
    ///
    /// 280 px wide and not the label's ink: a label is a small target and the
    /// ink of `Margins:` is about 150 px. It stops 9 px short of the minus
    /// button's own target at 374, which is what keeps the two apart;
    /// `nothing_on_the_aa_panel_lands_on_a_neighbour` is the test.
    pub fn aa_label_target(&self, row: usize) -> Rect {
        let cap = AA_LABEL_CAP_TOP[row.min(AA_LABEL_CAP_TOP.len() - 1)];
        Rect { x: AA_LABEL_X - 3, y: cap.saturating_sub(44), w: 280, h: 88 }
    }

    /// One of the three justification cells.
    pub fn aa_cell(&self, i: usize) -> Rect {
        let left = AA_CELLS_LEFT;
        let right = self.w - AA_CELLS_FROM_RIGHT;
        let span = right - left;
        let cell = (span - 2 * AA_CELL_GAP) / 3;
        Rect {
            x: left + i.min(2) * (cell + AA_CELL_GAP),
            y: AA_CELLS_TOP,
            w: cell,
            h: AA_CELLS_H,
        }
    }

    // --- the font list ------------------------------------------------------

    /// The list panel for `rows` rows, with a chevron row under them when
    /// `more` says the list does not end there.
    pub fn font_list(&self, rows: usize, more: bool) -> Rect {
        let box_ = self.aa_dropdown();
        let body = (rows + usize::from(more)) * FONT_LIST_ROW_H;
        Rect {
            x: box_.x,
            y: box_.y,
            w: box_.w,
            h: FONT_LIST_TOP_PAD + body + 2 * AA_BOX_BORDER,
        }
    }

    /// One row of it, inside the border.
    pub fn font_list_row(&self, i: usize, rows: usize, more: bool) -> Rect {
        let panel = self.font_list(rows, more);
        Rect {
            x: panel.x + AA_BOX_BORDER,
            y: panel.y + FONT_LIST_TOP_PAD + i * FONT_LIST_ROW_H,
            w: panel.w - 2 * AA_BOX_BORDER,
            h: FONT_LIST_ROW_H,
        }
    }

    /// How many rows of the list fit on this surface, which is the twelve the
    /// photograph shows unless the panel would run off the foot.
    pub fn font_list_capacity(&self) -> usize {
        let top = AA_BOX_Y + FONT_LIST_TOP_PAD + AA_BOX_BORDER;
        let room = self.h.saturating_sub(top + PANEL_SCREEN_INSET) / FONT_LIST_ROW_H;
        FONT_LIST_ROWS.min(room)
    }

    /// THE SAME LIST, hung off the Advanced sheet's own face box (reader round
    /// 10c). The sheet draws the panel's Font Face row at its own coordinates,
    /// so the list is `adv_dropdown` grown downwards on the photograph's own
    /// 92 px pitch and its 17 px pad, exactly as `font_list` is `aa_dropdown`
    /// grown downwards. Every other number is the panel's, because it is the
    /// same list and a second set of numbers would be a second thing to keep
    /// right.
    pub fn adv_font_list(&self, rows: usize, more: bool) -> Rect {
        let box_ = self.adv_dropdown();
        let body = (rows + usize::from(more)) * FONT_LIST_ROW_H;
        Rect {
            x: box_.x,
            y: box_.y,
            w: box_.w,
            h: FONT_LIST_TOP_PAD + body + 2 * AA_BOX_BORDER,
        }
    }

    /// One row of it, inside the border.
    pub fn adv_font_list_row(&self, i: usize, rows: usize, more: bool) -> Rect {
        let panel = self.adv_font_list(rows, more);
        Rect {
            x: panel.x + AA_BOX_BORDER,
            y: panel.y + FONT_LIST_TOP_PAD + i * FONT_LIST_ROW_H,
            w: panel.w - 2 * AA_BOX_BORDER,
            h: FONT_LIST_ROW_H,
        }
    }

    /// How many rows of it fit, which is the twelve the photograph shows
    /// unless the DIALOG would run out first. The panel's own capacity is
    /// measured to the surface's foot and this one to the sheet's interior,
    /// because the sheet's list is clipped to the sheet: in landscape the two
    /// are different numbers.
    pub fn adv_font_list_capacity(&self) -> usize {
        let top = ADV_BOX_Y + FONT_LIST_TOP_PAD + AA_BOX_BORDER;
        // The interior stops one row short of the dialog's own bottom, which
        // is the one-pixel frame.
        let floor = self.dialog().bottom().saturating_sub(1);
        FONT_LIST_ROWS.min(floor.saturating_sub(top) / FONT_LIST_ROW_H)
    }

    // --- the Advanced sheet -------------------------------------------------

    /// The dialog's own box, inset 25 px on all four sides.
    pub fn dialog(&self) -> Rect {
        Rect {
            x: DIALOG_INSET,
            y: DIALOG_INSET,
            w: self.w - 2 * DIALOG_INSET,
            h: self.h - 2 * DIALOG_INSET,
        }
    }

    /// The content column inside it: the left edge inclusive and the right
    /// EXCLUSIVE, 74 px in from the dialog's own interior on both sides. The
    /// interior is inside the one-pixel frame, so it runs x 26 to 1237 on this
    /// panel and the column runs 100 to 1163.
    pub fn adv_column(&self) -> (usize, usize) {
        let d = self.dialog();
        (d.x + 1 + ADV_COLUMN_INSET, d.right() - 1 - ADV_COLUMN_INSET)
    }

    /// The X, as a finger's target on its own ink centre.
    pub fn adv_close(&self) -> Rect {
        let cx = self.w - ADV_CLOSE_FROM_RIGHT;
        Rect { x: cx - 50, y: ADV_CLOSE_MID - 50, w: 100, h: 100 }
    }

    /// The `TYPEGENIUS` band.
    pub fn adv_band(&self) -> Rect {
        let (l, r) = self.adv_column();
        Rect { x: l, y: ADV_BAND_Y, w: r - l, h: ADV_BAND_H }
    }

    /// The dropdown, whose right edge is the content column's.
    pub fn adv_dropdown(&self) -> Rect {
        let (_, r) = self.adv_column();
        Rect { x: ADV_BOX_X, y: ADV_BOX_Y, w: r - ADV_BOX_X, h: ADV_BOX_H }
    }

    pub fn adv_track(&self, row: usize) -> Rect {
        Rect {
            x: ADV_TRACK_LEFT,
            y: ADV_SLIDER_MID[row.min(1)],
            w: self.w - ADV_TRACK_FROM_RIGHT - ADV_TRACK_LEFT,
            h: 1,
        }
    }

    pub fn adv_travel(&self, row: usize) -> (usize, usize) {
        let t = self.adv_track(row);
        (t.x, t.right() - 1)
    }

    pub fn adv_thumb_cx(&self, row: usize, step: u32, steps: u32) -> usize {
        let (lo, hi) = self.adv_travel(row);
        if steps <= 1 {
            return lo;
        }
        let last = (steps - 1) as usize;
        lo + ((hi - lo) * step.min(steps - 1) as usize + last / 2) / last
    }

    pub fn adv_step_at(&self, row: usize, x: usize, steps: u32) -> u32 {
        if steps <= 1 {
            return 0;
        }
        let (lo, hi) = self.adv_travel(row);
        if hi <= lo {
            return 0;
        }
        let x = x.clamp(lo, hi);
        let last = (steps - 1) as usize;
        (((x - lo) * last + (hi - lo) / 2) / (hi - lo)) as u32
    }

    /// The thumb's two circles on an Advanced slider, and the fill under it,
    /// both at the Aa panel's own sizes.
    pub fn adv_thumb(&self, row: usize, step: u32, steps: u32) -> (Rect, Rect) {
        let cx = self.adv_thumb_cx(row, step, steps);
        let cy = ADV_SLIDER_MID[row.min(1)];
        (
            Rect { x: cx - THUMB_OUTER / 2, y: cy - THUMB_OUTER / 2, w: THUMB_OUTER, h: THUMB_OUTER },
            Rect { x: cx - THUMB_INNER / 2, y: cy - THUMB_INNER / 2, w: THUMB_INNER, h: THUMB_INNER },
        )
    }

    pub fn adv_fill(&self, row: usize, step: u32, steps: u32) -> Rect {
        let t = self.adv_track(row);
        let (outer, _) = self.adv_thumb(row, step, steps);
        let end = outer.x + THUMB_STROKE;
        Rect { x: t.x, y: t.y - AA_FILL_H / 2, w: end.saturating_sub(t.x), h: AA_FILL_H }
    }

    pub fn adv_band_drag(&self, row: usize) -> Rect {
        let t = self.adv_track(row);
        Rect { x: t.x, y: t.y - 34, w: t.w, h: 68 }
    }

    pub fn adv_step_target(&self, row: usize, plus: bool) -> Rect {
        let mid = ADV_SLIDER_MID[row.min(1)];
        let cx = if plus { self.w - ADV_PLUS_FROM_RIGHT } else { ADV_MINUS_CX };
        Rect { x: cx - 46, y: mid - 44, w: 92, h: 88 }
    }

    /// The two preview panes' shared box, and then one of them.
    pub fn adv_panes(&self) -> Rect {
        let (l, r) = self.adv_column();
        Rect {
            x: l, y: ADV_PANES_Y, w: r - l,
            h: ADV_PANES_H.min(self.adv_button(0).y.saturating_sub(70 + ADV_PANES_Y)),
        }
    }

    /// The 2 px divider between the two panes.
    pub fn adv_divider(&self) -> Rect {
        let box_ = self.adv_panes();
        Rect {
            x: box_.x + (box_.w - ADV_PANE_BORDER) / 2,
            y: box_.y,
            w: ADV_PANE_BORDER,
            h: box_.h,
        }
    }

    /// One pane's INTERIOR, which is where the crop of a rendered page goes:
    /// inside the box's border, under the caption band.
    pub fn adv_pane(&self, i: usize) -> Rect {
        let box_ = self.adv_panes();
        let b = ADV_PANE_BORDER;
        let divider = self.adv_divider();
        let (x, w) = if i == 0 {
            (box_.x + b, divider.x - box_.x - b)
        } else {
            (divider.right(), box_.right() - b - divider.right())
        };
        Rect {
            x,
            y: box_.y + b + ADV_CAPTION_H,
            w,
            h: box_.h - 2 * b - ADV_CAPTION_H,
        }
    }

    // --- the sheets (reader round 6) ---------------------------------------

    /// The content column of a sheet: the left edge inclusive and the right
    /// EXCLUSIVE, 46 px inside the dialog's interior on both sides. On this
    /// panel that is x 72 to 1192, which is the rule under the tabs.
    pub fn sheet_column(&self) -> (usize, usize) {
        let d = self.dialog();
        (d.x + 1 + SHEET_COLUMN_INSET, d.right() - 1 - SHEET_COLUMN_INSET)
    }

    /// The X at the top right of a sheet, as a finger's target. The Advanced
    /// sheet's own, because it is the same control at the same place.
    pub fn sheet_close(&self) -> Rect {
        self.adv_close()
    }

    /// The back arrow the Search sheet has where the other two have an X.
    pub fn sheet_back(&self) -> Rect {
        let cx = SEARCH_BACK_X + SEARCH_BACK_INK / 2;
        Rect { x: cx - 50, y: ADV_CLOSE_MID - 50, w: 100, h: 100 }
    }

    /// The rule under the tab row, full width of the content column.
    pub fn tab_rule(&self) -> Rect {
        let (l, r) = self.sheet_column();
        Rect { x: l, y: TAB_RULE_Y, w: r - l, h: 1 }
    }

    /// One tab's box: its own label's ink plus [`TAB_PAD`] at each end, laid
    /// out from the content column's left edge with [`TAB_GAP`] of paper
    /// between them.
    pub fn tab(&self, which: usize) -> Rect {
        let (l, _) = self.sheet_column();
        let mut x = l;
        for w in TAB_INK.iter().take(which.min(TAB_INK.len())) {
            x += w + 2 * TAB_PAD + TAB_GAP;
        }
        let w = TAB_INK.get(which).copied().unwrap_or(0) + 2 * TAB_PAD;
        Rect { x, y: TAB_CAP_TOP - 20, w, h: TAB_RULE_Y - (TAB_CAP_TOP - 20) }
    }

    /// The underline the selected tab wears: six pure black rows across its
    /// own box, sitting on the rule.
    pub fn tab_underline(&self, which: usize) -> Rect {
        let t = self.tab(which);
        Rect { x: t.x, y: TAB_UNDERLINE_Y, w: t.w, h: TAB_UNDERLINE_H }
    }

    /// One row of a paged list, from the rule above it to the rule below.
    pub fn list_row(&self, i: usize) -> Rect {
        let (l, r) = self.sheet_column();
        Rect { x: l, y: TAB_RULE_Y + 1 + i * LIST_ROW_H, w: r - l, h: LIST_ROW_H }
    }

    /// The hairline that closes one row: level 170, x 93 to 1117.
    pub fn list_rule(&self, i: usize) -> Rect {
        let row = self.list_row(i);
        Rect {
            x: LIST_RULE_LEFT,
            y: row.bottom() - 1,
            w: self.w - LIST_RULE_FROM_RIGHT - LIST_RULE_LEFT,
            h: 1,
        }
    }

    /// How many rows of a list fit on this surface. Sixteen on the measured
    /// panel; fewer if the surface is ever shorter than the frames'.
    pub fn list_capacity(&self) -> usize {
        let room = self.h.saturating_sub(TAB_RULE_Y + 1 + 140) / LIST_ROW_H;
        LIST_ROWS.min(room.max(1))
    }

    /// The scrollbar's two pixel track.
    pub fn scroll_track(&self) -> Rect {
        Rect {
            x: self.w - SCROLL_FROM_RIGHT - SCROLL_TRACK_W / 2,
            y: SCROLL_TOP,
            w: SCROLL_TRACK_W,
            h: SCROLL_BOTTOM.min(self.h.saturating_sub(1680 - SCROLL_BOTTOM)).saturating_sub(SCROLL_TOP),
        }
    }

    /// Its thumb, for one page of `pages`. A one page list has a thumb that
    /// fills the track, which is what stock draws and is the only answer that
    /// is not a division by zero.
    pub fn scroll_thumb(&self, page: usize, pages: usize) -> Rect {
        let track = self.scroll_track();
        let pages = pages.max(1);
        let page = page.min(pages - 1);
        let h = track.h / pages;
        Rect {
            x: self.w - SCROLL_FROM_RIGHT - SCROLL_THUMB_W / 2 - 1,
            y: track.y + page * h,
            w: SCROLL_THUMB_W,
            h,
        }
    }

    /// One of the two paging chevrons, as its ink box. `up` is the one at the
    /// top of the scrollbar column.
    pub fn chevron(&self, up: bool) -> Rect {
        Rect {
            x: self.w - SCROLL_FROM_RIGHT - CHEVRON_W / 2 - 1,
            y: if up {
                CHEVRON_UP_Y
            } else {
                CHEVRON_DOWN_Y.min(self.h.saturating_sub(1680 - CHEVRON_DOWN_Y))
            },
            w: CHEVRON_W,
            h: CHEVRON_H,
        }
    }

    /// A finger's target over one of them, grown to a thumb from the ink.
    pub fn chevron_target(&self, up: bool) -> Rect {
        let ink = self.chevron(up);
        Rect { x: ink.x - 37, y: ink.y - 37, w: 100, h: 88 }
    }

    // --- the Annotations tab ------------------------------------------------

    /// The grey pill under whichever of the two menus was last used.
    pub fn annot_pill(&self, sort: bool) -> Rect {
        let x = if sort {
            ANNOT_PILL_X
        } else {
            // The Filter menu's own pill, on its own ink: the frame only ever
            // shows the Sort one, so the left edge is the Filter ink's own
            // less the 22 px the Sort pill carries before its words.
            ANNOT_FILTER_X - (ANNOT_SORT_X - ANNOT_PILL_X)
        };
        let w = if sort { ANNOT_PILL_W } else { ANNOT_PILL_W - 40 };
        Rect { x, y: ANNOT_PILL_Y, w, h: ANNOT_PILL_H }
    }

    /// A finger's target over one of the two menus.
    pub fn annot_menu(&self, sort: bool) -> Rect {
        self.annot_pill(sort)
    }

    /// The ellipsis at the right of the control row.
    pub fn annot_more(&self) -> Rect {
        let cx = self.w - ANNOT_MORE_FROM_RIGHT;
        Rect { x: cx - 46, y: ANNOT_PILL_Y, w: 92, h: ANNOT_PILL_H }
    }

    /// A chapter band in the annotations list, `i` bands and rows down from
    /// the control row.
    pub fn annot_band(&self, y: usize) -> Rect {
        Rect {
            x: ANNOT_BAND_X,
            y,
            w: self.w - ANNOT_BAND_FROM_RIGHT - ANNOT_BAND_X,
            h: ANNOT_BAND_H,
        }
    }

    /// The wash the quoted passage sits on, and the rule that closes it.
    pub fn annot_wash(&self, y: usize) -> Rect {
        Rect {
            x: ANNOT_WASH_X,
            y,
            w: self.w - ANNOT_WASH_FROM_RIGHT - ANNOT_WASH_X,
            h: ANNOT_WASH_H,
        }
    }

    /// Where the annotations list starts: under the control row.
    pub fn annot_list_top(&self) -> usize {
        ANNOT_PILL_Y + ANNOT_PILL_H + 52
    }

    /// How many annotations fit on one page of the sheet.
    pub fn annot_capacity(&self) -> usize {
        let room = self.h.saturating_sub(self.annot_list_top() + DIALOG_INSET + 60);
        (room / (ANNOT_ROW_H + ANNOT_BAND_H)).max(1)
    }

    // --- the Search sheet ---------------------------------------------------

    /// The bordered field, with the scope chooser inside its right end.
    pub fn search_field(&self) -> Rect {
        Rect {
            x: SEARCH_FIELD_X,
            y: SEARCH_FIELD_Y,
            w: self.w - SEARCH_FIELD_FROM_RIGHT - SEARCH_FIELD_X,
            h: SEARCH_FIELD_H,
        }
    }

    /// The one pixel divider inside it, between the words and the scope.
    pub fn search_divider(&self) -> Rect {
        Rect {
            x: self.w - SEARCH_DIVIDER_FROM_RIGHT,
            y: SEARCH_FIELD_Y + SEARCH_FIELD_BORDER,
            w: 1,
            h: SEARCH_FIELD_H - 2 * SEARCH_FIELD_BORDER,
        }
    }

    /// The `RECENT SEARCHES` band, with its own rule along the top row.
    pub fn search_band(&self) -> Rect {
        let (l, r) = self.sheet_column();
        Rect { x: l, y: SEARCH_BAND_Y, w: r - l, h: SEARCH_BAND_H }
    }

    /// One remembered search, `i` rows down from the band, and the rule that
    /// closes it.
    pub fn search_recent(&self, i: usize) -> Rect {
        let (l, r) = self.sheet_column();
        Rect {
            x: l,
            y: SEARCH_BAND_Y + SEARCH_BAND_H + i * SEARCH_RECENT_H,
            w: r - l,
            h: SEARCH_RECENT_H,
        }
    }

    /// `Clear History`, right aligned under the last remembered search.
    pub fn search_clear(&self, rows: usize) -> Rect {
        let last = self.search_recent(rows.saturating_sub(1));
        let (_, r) = self.sheet_column();
        Rect { x: r - 400, y: last.bottom() + SEARCH_CLEAR_FROM_RULE - 32, w: 400, h: 70 }
    }

    /// Where a result row sits, `i` down from under the book chooser. The
    /// results list is the Annotations tab's own idiom at this sheet's own
    /// top, because stock's own results were never captured: see
    /// `docs/reader/round-6-sheets.md`.
    pub fn search_result(&self, i: usize) -> Rect {
        let (l, r) = self.sheet_column();
        Rect {
            x: l,
            y: SEARCH_BAND_Y + i * SEARCH_RESULT_H,
            w: r - l,
            h: SEARCH_RESULT_H,
        }
    }

    /// How many results fit on one page.
    pub fn search_capacity(&self) -> usize {
        let room = self.h.saturating_sub(SEARCH_BAND_Y + DIALOG_INSET + 60);
        (room / SEARCH_RESULT_H).max(1)
    }

    /// Where `Searching. Please wait...` goes: centred in the room under the
    /// book chooser, which is where `fb-115140` has it (ink rows 963 to 995 in
    /// a space running 300 to 1653, whose centre is 976).
    pub fn search_waiting_y(&self) -> usize {
        let d = self.dialog();
        (SEARCH_BAND_Y - 65 + d.bottom()) / 2
    }

    // --- the dictionary panel ------------------------------------------------

    /// The panel itself, anchored to the FOOT of the surface as `fb-114806`
    /// has it: the frame's own y 1002 is 678 up from the bottom edge.
    pub fn dict_panel(&self) -> Rect {
        Rect {
            x: DICT_X,
            y: self.h.saturating_sub(1680 - DICT_Y),
            w: self.w - DICT_FROM_RIGHT - DICT_X,
            h: DICT_H,
        }
    }

    /// The rule that closes the chooser row, at level 128.
    pub fn dict_chooser_rule(&self) -> Rect {
        let p = self.dict_panel();
        Rect { x: p.x, y: p.y + (DICT_CHOOSER_RULE_Y - DICT_Y), w: p.w, h: 1 }
    }

    /// The chooser itself, as a finger's target.
    ///
    /// THE WHOLE ROW from round 54, and not the 400 px it was: with several
    /// dictionaries on the shelf a press on it goes to the next one's answer,
    /// so the target is the row a reader would press rather than the ink of a
    /// name that may be shorter or longer than the last one.
    pub fn dict_chooser(&self) -> Rect {
        let p = self.dict_panel();
        Rect { x: p.x, y: p.y + 1, w: p.w, h: DICT_CHOOSER_RULE_Y - DICT_Y - 1 }
    }

    /// The body: every line of the senses goes in here, on a 47 px pitch.
    pub fn dict_body(&self) -> Rect {
        let p = self.dict_panel();
        let top = p.y + (DICT_BODY_TOP - DICT_Y);
        Rect { x: p.x, y: top, w: p.w, h: p.y + (DICT_FOOT_RULE_Y - DICT_Y) - top }
    }

    /// How many lines of the senses one page of the panel holds.
    pub fn dict_lines(&self) -> usize {
        (self.dict_body().h / DICT_LINE_H).max(1)
    }

    /// The panel's own scrollbar track, which is the senses' own height.
    pub fn dict_track(&self) -> Rect {
        let p = self.dict_panel();
        Rect {
            x: self.w - DICT_SCROLL_FROM_RIGHT - SCROLL_TRACK_W / 2,
            y: p.y + (DICT_SCROLL_TOP - DICT_Y),
            w: SCROLL_TRACK_W,
            h: DICT_SCROLL_BOTTOM - DICT_SCROLL_TOP,
        }
    }

    /// Its thumb, at the list's own 13 px.
    pub fn dict_scroll(&self, page: usize, pages: usize) -> Rect {
        let track = self.dict_track();
        let pages = pages.max(1);
        let page = page.min(pages - 1);
        let h = track.h / pages;
        Rect {
            x: self.w - DICT_SCROLL_FROM_RIGHT - SCROLL_THUMB_W / 2 - 1,
            y: track.y + page * h,
            w: SCROLL_THUMB_W,
            h,
        }
    }

    // --- the note card (reader round 12) -----------------------------------

    /// The card, for a body of `shown` lines.
    ///
    /// IT GROWS WITH ITS CONTENT UP TO A THIRD OF THE PAGE, which is what "up
    /// to" in the brief means: a one line note in a 560 px box would be a box
    /// with a hole in it. Past that the body pages and the card stops.
    pub fn notecard(&self, shown: usize) -> Rect {
        let lines = shown.clamp(1, self.notecard_lines());
        let h = 2 * NOTECARD_PAD + lines * NOTECARD_LINE_H + 1 + NOTECARD_FOOT_H;
        let h = h.min(self.h.saturating_sub(NOTECARD_FROM_BOTTOM));
        Rect {
            x: NOTECARD_X,
            y: self.h.saturating_sub(NOTECARD_FROM_BOTTOM + h),
            w: self.w.saturating_sub(NOTECARD_X + NOTECARD_FROM_RIGHT),
            h,
        }
    }

    /// How many lines of the note one card holds.
    ///
    /// The tallest card the third allows, less its own air, its rule and its
    /// foot. At least one: a surface too short for a line still draws a card
    /// with a line in it rather than an empty box.
    pub fn notecard_lines(&self) -> usize {
        let tall = self.h / NOTECARD_MAX_SHARE;
        let room = tall.saturating_sub(2 * NOTECARD_PAD + 1 + NOTECARD_FOOT_H);
        (room / NOTECARD_LINE_H).max(1)
    }

    /// The column the words are wrapped into: the card less its two insets.
    ///
    /// It does not depend on how many lines are showing, because the wrap
    /// cannot: the lines are what the wrap produces.
    pub fn notecard_column(&self) -> Rect {
        let card = self.notecard(1);
        Rect {
            x: card.x + NOTECARD_TEXT_INSET,
            y: card.y,
            w: card.w.saturating_sub(2 * NOTECARD_TEXT_INSET),
            h: card.h,
        }
    }

    /// Where the body's lines go, on the pitch above.
    pub fn notecard_body(&self, shown: usize) -> Rect {
        let card = self.notecard(shown);
        Rect {
            x: card.x + NOTECARD_TEXT_INSET,
            y: card.y + NOTECARD_PAD,
            w: card.w.saturating_sub(2 * NOTECARD_TEXT_INSET),
            h: card.h.saturating_sub(2 * NOTECARD_PAD + 1 + NOTECARD_FOOT_H),
        }
    }

    /// The rule that closes the body, one pixel of pure black across the card.
    pub fn notecard_rule(&self, shown: usize) -> Rect {
        let card = self.notecard(shown);
        Rect {
            x: card.x,
            y: card.bottom().saturating_sub(NOTECARD_FOOT_H + 1),
            w: card.w,
            h: 1,
        }
    }

    /// The one control under it, whole: the row is the target, so a finger
    /// anywhere in the card's foot finds it.
    pub fn notecard_foot(&self, shown: usize) -> Rect {
        let card = self.notecard(shown);
        Rect {
            x: card.x,
            y: card.bottom().saturating_sub(NOTECARD_FOOT_H),
            w: card.w,
            h: NOTECARD_FOOT_H,
        }
    }

    /// The scrollbar's track, drawn only when the note is longer than a card.
    ///
    /// The list's own 13 px idiom at the dictionary panel's own distance from
    /// the right edge, running the height of the LINES rather than of the box,
    /// which is the rule `DICT_SCROLL_TOP` records.
    pub fn notecard_track(&self, shown: usize) -> Rect {
        let body = self.notecard_body(shown);
        Rect {
            x: self.w.saturating_sub(DICT_SCROLL_FROM_RIGHT + SCROLL_TRACK_W / 2),
            y: body.y,
            w: SCROLL_TRACK_W,
            h: body.h,
        }
    }

    /// Its thumb, one card page of the track.
    pub fn notecard_scroll(&self, shown: usize, page: usize, pages: usize) -> Rect {
        let track = self.notecard_track(shown);
        let pages = pages.max(1);
        let page = page.min(pages - 1);
        let h = track.h / pages;
        Rect {
            x: self.w.saturating_sub(DICT_SCROLL_FROM_RIGHT + SCROLL_THUMB_W / 2 + 1),
            y: track.y + page * h,
            w: SCROLL_THUMB_W,
            h,
        }
    }

    // --- the selection and its popup (reader round 7) ----------------------

    /// One selection handle's ring, given the rectangle it hangs off and
    /// which end it is.
    ///
    /// The start handle stands above the rect's top left corner and the end
    /// handle below its bottom right, each on a 24 px stalk, which is what
    /// `fb-114806` draws either side of `allure`. The ring's centre sits on
    /// the rect's own edge column, so the two rings mark where the selection
    /// starts and stops rather than where its box is.
    pub fn handle_ring(&self, rect: Rect, start: bool) -> Rect {
        let cx = if start { rect.x } else { rect.right().saturating_sub(1) };
        let y = if start {
            rect.y.saturating_sub(HANDLE_STALK + HANDLE_RING)
        } else {
            rect.bottom() + HANDLE_STALK
        };
        Rect { x: cx.saturating_sub(HANDLE_RING / 2), y, w: HANDLE_RING, h: HANDLE_RING }
    }

    /// The one pixel stalk between that ring and the text.
    pub fn handle_stalk(&self, rect: Rect, start: bool) -> Rect {
        let ring = self.handle_ring(rect, start);
        let cx = ring.x + HANDLE_RING / 2;
        let y = if start { ring.bottom() } else { rect.bottom() };
        Rect { x: cx, y, w: 1, h: HANDLE_STALK }
    }

    /// The whole target a finger drags a handle by, which is bigger than the
    /// ring and is OURS: 40 px of ring is 3.4 mm and a finger is wider than
    /// its own tip. The box is the ring grown by half its own width on every
    /// side, so the two never overlap on a one-word selection.
    pub fn handle_target(&self, rect: Rect, start: bool) -> Rect {
        let ring = self.handle_ring(rect, start);
        let grow = HANDLE_RING / 2;
        Rect {
            x: ring.x.saturating_sub(grow),
            y: ring.y.saturating_sub(grow),
            w: ring.w + grow * 2,
            h: ring.h + grow * 2,
        }
    }

    /// The popup's own box, for a menu of `rows` rows and `width` px wide,
    /// pointing at `anchor` and standing above `rect` (or below it when there
    /// is no room above).
    ///
    /// The box is centred on the anchor and then pushed inside the same ten
    /// pixel screen inset the drop panels use, which is round 4's rule for
    /// every floating thing in this view.
    pub fn popup_box(&self, rows: usize, width: usize, anchor: usize, rect: Rect) -> Rect {
        let h = rows * POPUP_ROW_H + POPUP_END_PAD * 2 + POPUP_BORDER * 2 - 1;
        let w = width.max(POPUP_MIN_W);
        let half = w / 2;
        let x = anchor
            .saturating_sub(half)
            .clamp(PANEL_SCREEN_INSET, self.w.saturating_sub(PANEL_SCREEN_INSET + w));
        let above = rect.y >= POPUP_GAP + h;
        let y = if above {
            rect.y - POPUP_GAP - h
        } else {
            // The same gap measured the other way, with the notch above the
            // box rather than below it. OURS: every frame in the set has room
            // above, and a selection on the first line of a page has none.
            rect.bottom() + POPUP_GAP
        };
        Rect { x, y, w, h }
    }

    /// Whether that box stands above the selection or under it.
    pub fn popup_above(&self, rows: usize, rect: Rect) -> bool {
        let h = rows * POPUP_ROW_H + POPUP_END_PAD * 2 + POPUP_BORDER * 2 - 1;
        rect.y >= POPUP_GAP + h
    }

    /// Where the notch's point goes, along the box's own edge.
    pub fn popup_notch_x(&self, box_: Rect, anchor: usize) -> usize {
        anchor.clamp(
            box_.x + POPUP_NOTCH_INSET,
            box_.right().saturating_sub(POPUP_NOTCH_INSET),
        )
    }

    /// One row of the popup, inside the box. Row 0 is the top one.
    pub fn popup_row(&self, box_: Rect, i: usize) -> Rect {
        Rect {
            x: box_.x + POPUP_BORDER,
            y: box_.y + POPUP_BORDER + POPUP_END_PAD + i * POPUP_ROW_H,
            w: box_.w.saturating_sub(POPUP_BORDER * 2),
            h: POPUP_ROW_H,
        }
    }

    /// The one pixel divider under row `i`, of which there are rows - 1.
    pub fn popup_rule(&self, box_: Rect, i: usize) -> Rect {
        let row = self.popup_row(box_, i);
        Rect {
            x: box_.x + POPUP_RULE_INSET,
            // The row's own last row, so that the two dividers land on 540 and
            // 629 exactly as `fb-114806` draws them.
            y: row.bottom().saturating_sub(1),
            w: box_.w.saturating_sub(POPUP_RULE_INSET * 2),
            h: 1,
        }
    }

    // --- the delete confirmation -------------------------------------------

    /// The dialog's box: centred on the screen, standing above the row it is
    /// asking about with its stem reaching down into it.
    ///
    /// It goes UNDER that row when there is no room above, which no frame
    /// shows and which a highlight on the first line of a page needs.
    pub fn ask_box(&self, rect: Rect) -> Rect {
        let x = self.w.saturating_sub(ASK_W) / 2;
        let drop = ASK_STEM_H + ASK_NOTCH_H;
        // The point lands five rows inside the row it is about, which is what
        // `fb-115924` draws: 1097 over a line that starts at 1092.
        let point = rect.y + ASK_POINT_INTO;
        let above = point + 1 >= drop + ASK_H;
        let y = if above {
            point + 1 - drop - ASK_H
        } else {
            rect.bottom().saturating_sub(ASK_POINT_INTO) + drop
        };
        Rect { x, y, w: ASK_W, h: ASK_H }
    }

    /// The same dialog with nothing under it to point at (round 30).
    ///
    /// One question in this reader is not about a mark on the page: "another
    /// device is further on in this book" is about the book, so there is
    /// nowhere on the glass for a stem to reach down into and the box stands
    /// on its own, centred both ways.
    ///
    /// EVERY OTHER NUMBER IS THE SAME ONE. The width, the height, the head,
    /// the body and both buttons are `ask_box`'s, because it is the same
    /// dialog: a reader who has met the delete confirmation has met this.
    pub fn plain_ask_box(&self) -> Rect {
        Rect {
            x: self.w.saturating_sub(ASK_W) / 2,
            y: self.h.saturating_sub(ASK_H) / 2,
            w: ASK_W,
            h: ASK_H,
        }
    }

    pub fn ask_above(&self, rect: Rect) -> bool {
        rect.y + ASK_POINT_INTO + 1 >= ASK_STEM_H + ASK_NOTCH_H + ASK_H
    }

    /// The stem under it, centred on the anchor and kept inside the box.
    pub fn ask_stem(&self, box_: Rect, anchor: usize) -> Rect {
        let half = ASK_STEM_W / 2;
        let cx = anchor.clamp(box_.x + half, box_.right().saturating_sub(half));
        Rect { x: cx - half, y: box_.bottom(), w: ASK_STEM_W, h: ASK_STEM_H }
    }

    /// `Cancel` (0) and `Continue` (1), on their level 217 fills.
    pub fn ask_button(&self, box_: Rect, i: usize) -> Rect {
        Rect {
            x: box_.x + ASK_PAD + i * (ASK_BUTTON_W + ASK_BUTTON_GAP),
            y: box_.y + ASK_BUTTON_Y,
            w: ASK_BUTTON_W,
            h: ASK_BUTTON_H,
        }
    }

    // --- the note editor ---------------------------------------------------

    /// The note sheet's content column, which is the dialog's own interior
    /// inset 40 px rather than the three sheets' 46.
    pub fn note_column(&self) -> (usize, usize) {
        let left = DIALOG_INSET + 1 + NOTE_COLUMN_INSET;
        (left, self.w.saturating_sub(left))
    }

    /// The box a note is typed into. Its foot is the dialog's own, which the
    /// keyboard pulls up when the board is on the glass.
    pub fn note_box(&self, keyboard_top: usize) -> Rect {
        let (x, right) = self.note_column();
        let foot = if keyboard_top > 0 && keyboard_top < self.h {
            keyboard_top
        } else {
            self.h - DIALOG_INSET
        };
        Rect {
            x,
            y: NOTE_BOX_Y,
            w: right.saturating_sub(x),
            h: foot.saturating_sub(NOTE_BOX_Y + NOTE_BOX_BOTTOM_PAD),
        }
    }

    // --- the bookmark's corner ---------------------------------------------

    /// The tap that toggles the dog-ear.
    pub fn dogear_target(&self) -> Rect {
        Rect { x: self.w.saturating_sub(DOGEAR_TAP), y: 0, w: DOGEAR_TAP, h: DOGEAR_TAP }
    }

    // --- the scrub preview -------------------------------------------------

    /// The card: the whole surface at three fifths, centred across the screen
    /// and in the pocket between the top bar's hairline and the text block's.
    ///
    /// `fb-120048` has it at rows 245 to 1252, and this rule puts it at 247:
    /// the two and a half pixels are the difference between the pocket's own
    /// middle and where stock chose to sit, and no second frame says which it
    /// is. The card's own size is exact.
    pub fn card(&self) -> Rect {
        let w = self.w * CARD_NUM / CARD_DEN;
        let h = self.h * CARD_NUM / CARD_DEN;
        let mid = (BAR_RULE_Y + self.text_rule_y()) / 2;
        Rect { x: (self.w - w) / 2, y: mid.saturating_sub(h / 2), w, h }
    }

    /// The tab at one side of it: `left` is the one that steps back a page.
    /// It bleeds off the edge of the screen, so what is here is the part of it
    /// that is on the glass.
    pub fn card_tab(&self, left: bool) -> Rect {
        let card = self.card();
        let mid = card.y + card.h / 2;
        Rect {
            x: if left { 0 } else { self.w.saturating_sub(CARD_TAB_W) },
            y: mid.saturating_sub(CARD_TAB_H / 2),
            w: CARD_TAB_W,
            h: CARD_TAB_H,
        }
    }

    /// One of the Margins sheet's two cells: `Kobo` (0) and `Compact` (1).
    ///
    /// The Advanced sheet's own content column, halved with the Aa panel's own
    /// 2 px gap between them, so the choice is drawn in the idiom the reader
    /// has already met on the Justification row.
    pub fn vert_cell(&self, i: usize) -> Rect {
        let (left, right) = self.adv_column();
        let span = right.saturating_sub(left);
        let cell = span.saturating_sub(AA_CELL_GAP) / 2;
        Rect {
            x: left + i.min(1) * (cell + AA_CELL_GAP),
            y: VERT_CELLS_TOP,
            w: cell,
            h: VERT_CELLS_H,
        }
    }

    /// `Revert` (0) and `Apply` (1).
    pub fn adv_button(&self, i: usize) -> Rect {
        let right = self.w - ADV_BUTTON_FROM_RIGHT;
        let (x, w) = if i == 0 {
            (right - ADV_APPLY_W - ADV_BUTTON_GAP - ADV_REVERT_W, ADV_REVERT_W)
        } else {
            (right - ADV_APPLY_W, ADV_APPLY_W)
        };
        Rect {
            x,
            y: ADV_BUTTON_Y.min(self.h.saturating_sub(1680 - ADV_BUTTON_Y)),
            w, h: ADV_BUTTON_H,
        }
    }

    // --- Reading settings (reader round 8) ---------------------------------

    /// One row of a Reading settings page, by its place in
    /// `settings::Row::page_with_keys(page, keys)`.
    ///
    /// The two rows that are not rows come back as their own control's box:
    /// page 2's first is the band of four drawings and its last is the
    /// two-cell button control, both of which take a press over their own ink
    /// rather than across the column.
    ///
    /// ROUND 6 MOVED WHICH PAGE THOSE TWO ARE ON and moved nothing else: page
    /// one is three ruled rows, its note and then four more ruled rows, and
    /// page two is the drawings, three ruled rows and the control.
    pub fn set_row(&self, page: usize, i: usize) -> Rect {
        let w = self.w.saturating_sub(1264 - SET_ROW_RIGHT + SET_ROW_X);
        if page >= SET_DICT_PAGE {
            let h = SET_P3_ROW_H.min(self.h.saturating_sub(SET_P3_ROW_TOP + 50) / SET_P3_ROWS).max(64);
            return Rect { x: SET_ROW_X, y: SET_P3_ROW_TOP + i * h, w, h };
        }
        if page == 0 {
            if i < SET_P1_ROW_TOP.len() {
                return Rect { x: SET_ROW_X, y: SET_P1_ROW_TOP[i], w, h: SET_P1_ROW_H[i] };
            }
            let k = (i - SET_P1_ROW_TOP.len()).min(SET_P1_LOWER_TOP.len() - 1);
            return Rect { x: SET_ROW_X, y: SET_P1_LOWER_TOP[k], w, h: SET_P1_LOWER_H[k] };
        }
        if i == 0 {
            return self.set_cells_band();
        }
        if i > SET_P2_LOWER_TOP.len() {
            return self.set_segment();
        }
        let k = i - 1;
        let h = SET_P2_LOWER_H.min(self.h.saturating_sub(SET_P2_LOWER_TOP[0] + 50) / SET_P2_LOWER_TOP.len()).max(64);
        let y = SET_P2_LOWER_TOP[0] + k * h;
        Rect { x: SET_ROW_X, y, w, h }
    }

    /// The hairline that closes a row, or `None` for the rows that have none:
    /// page 1's third, which the note runs on under, and the last row above a
    /// band or above the foot of a page, which the band or the paper closes.
    pub fn set_row_rule(&self, page: usize, i: usize) -> Option<Rect> {
        if page >= SET_DICT_PAGE {
            // Every dictionary row is ruled, INCLUDING THE LAST, which is the
            // one place this page differs from the two before it: their last
            // row is closed by a band or by the foot of the page, and a list
            // of dictionaries has neither under it.
            let row = self.set_row(page, i);
            return Some(Rect {
                x: SET_ROW_X,
                y: row.bottom().saturating_sub(1),
                w: self.w.saturating_sub(1264 - SET_ROW_RIGHT + SET_ROW_X),
                h: 1,
            });
        }
        let y = if page == 0 {
            // The first two rows, then the note, then the three ruled rows of
            // the PAGE APPEARANCE band; its fourth is the last row of the page
            // and stock rules no such row.
            SET_P1_RULE_Y.get(i).copied().or_else(|| {
                i.checked_sub(SET_P1_ROW_TOP.len())
                    .and_then(|k| SET_P1_LOWER_RULE_Y.get(k).copied())
            })
        } else if i == 0 {
            // The rule that closes the four drawings.
            Some(SET_CELLS_RULE_Y)
        } else {
            // The first two of the three rows under them. The third is closed
            // by the BUTTON CONTROLS band's own black top row, exactly as page
            // 2's fourth row was closed by the ONSCREEN band's in the frame,
            // and the control below that band is not a ruled row at all.
            i.checked_sub(1)
                .filter(|k| *k < SET_P2_LOWER_RULE_Y.len())
                .map(|_| self.set_row(page, i).bottom() - 1)
        };
        let y = y?;
        Some(Rect { x: SET_ROW_X, y, w: self.w.saturating_sub(1264 - SET_ROW_RIGHT + SET_ROW_X), h: 1 })
    }

    /// Where a row's own label sits, and the cap top every value beside it
    /// shares.
    pub fn set_label_cap_top(&self, page: usize, i: usize) -> usize {
        self.set_row(page, i).y + SET_CAP_FROM_TOP
    }

    /// The chevron on a chooser row, as its ink box.
    pub fn set_chevron(&self, page: usize, i: usize) -> Rect {
        let row = self.set_row(page, i);
        Rect {
            x: row.right() - SET_CHEVRON_RIGHT_INSET - SET_CHEVRON_W,
            y: self.set_label_cap_top(page, i) + SET_CHEVRON_FROM_CAP,
            w: SET_CHEVRON_W,
            h: SET_CHEVRON_H,
        }
    }

    /// The checkbox on a check row.
    pub fn set_check(&self, page: usize, i: usize) -> Rect {
        let row = self.set_row(page, i);
        Rect {
            x: row.right() - SET_CHECK_RIGHT_INSET - SET_CHECK,
            y: self.set_label_cap_top(page, i) - SET_CHECK_ABOVE_CAP,
            w: SET_CHECK,
            h: SET_CHECK,
        }
    }

    /// The two-cell `Default` / `Inverted` control, and one of its two cells.
    pub fn set_segment(&self) -> Rect {
        Rect { x: SET_SEG_X, y: SET_SEG_Y.min(self.h.saturating_sub(SET_SEG_H + 60)), w: self.w.saturating_sub(1264 - SET_SEG_W), h: SET_SEG_H }
    }

    pub fn set_segment_cell(&self, i: usize) -> Rect {
        let box_ = self.set_segment();
        if i == 0 {
            Rect { w: box_.w * SET_SEG_SPLIT / SET_SEG_W, ..box_ }
        } else {
            Rect { x: box_.x + box_.w * SET_SEG_SPLIT / SET_SEG_W, w: box_.w - box_.w * SET_SEG_SPLIT / SET_SEG_W, ..box_ }
        }
    }

    /// The band the four drawings sit in, from the first pad's left edge to
    /// the last one's right.
    pub fn set_cells_band(&self) -> Rect {
        let last = self.set_cell(3);
        Rect { x: self.set_cell(0).x, y: SET_CELL_Y, w: last.right() - self.set_cell(0).x, h: SET_CELL_H }
    }

    /// One of the four drawings: its pad, which is the whole of its target.
    pub fn set_cell(&self, i: usize) -> Rect {
        Rect {
            x: SET_CELL_X + self.w.saturating_sub(1264) / 8 + i * (SET_CELL_PITCH + self.w.saturating_sub(1264) / 4),
            y: SET_CELL_Y,
            w: SET_CELL_W,
            h: SET_CELL_H,
        }
    }

    /// The device rectangle inside one drawing, and the paper inside that.
    pub fn set_cell_device(&self, i: usize) -> Rect {
        let pad = self.set_cell(i);
        Rect {
            x: pad.x + SET_CELL_PAD,
            y: pad.y + SET_CELL_PAD,
            w: pad.w - 2 * SET_CELL_PAD,
            h: pad.h - 2 * SET_CELL_PAD,
        }
    }

    pub fn set_cell_interior(&self, i: usize) -> Rect {
        let d = self.set_cell_device(i);
        Rect {
            x: d.x + SET_CELL_PEN,
            y: d.y + SET_CELL_PEN,
            w: d.w - 2 * SET_CELL_PEN,
            h: d.h - 2 * SET_CELL_PEN,
        }
    }

    /// One of the two grey bands on a page.
    pub fn set_band(&self, page: usize, i: usize) -> Rect {
        let y = if page >= SET_DICT_PAGE {
            // ONE BAND on a dictionary page, and the second is placed anyway
            // rather than left undefined: the scene draws it only when it has
            // words, and a rectangle with no row would be a number nothing
            // could check.
            SET_P3_BAND_Y
        } else if page == 0 {
            SET_P1_BAND_Y[i.min(1)]
        } else {
            SET_P2_BAND_Y[i.min(1)]
        };
        Rect { x: SET_ROW_X, y, w: self.w.saturating_sub(1264 - SET_ROW_RIGHT + SET_ROW_X), h: SET_BAND_H }
    }

    /// The scroll indicator's track, and the thumb over the page showing.
    pub fn set_scroll_track(&self) -> Rect {
        Rect {
            x: self.w.saturating_sub(1264 - SET_SCROLL_CX) - SET_SCROLL_TRACK_W / 2,
            y: SET_SCROLL_TOP,
            w: SET_SCROLL_TRACK_W,
            h: self.h.saturating_sub(1680 - SET_SCROLL_BOTTOM + SET_SCROLL_TOP - 1),
        }
    }

    pub fn set_scroll_thumb(&self, page: usize, pages: usize) -> Rect {
        let track = self.set_scroll_track();
        let pages = pages.max(1);
        let h = track.h / pages;
        Rect {
            x: self.w.saturating_sub(1264 - SET_SCROLL_CX) - SET_SCROLL_THUMB_W / 2 - 1,
            y: track.y + page.min(pages - 1) * h,
            w: SET_SCROLL_THUMB_W,
            h,
        }
    }

    /// The column the track takes a press in: above the thumb is the page
    /// before and below it the page after.
    pub fn set_scroll_target(&self, page: usize, pages: usize, back: bool) -> Rect {
        let track = self.set_scroll_track();
        let thumb = self.set_scroll_thumb(page, pages);
        let (y, h) = if back {
            (track.y, thumb.y.saturating_sub(track.y))
        } else {
            (thumb.bottom(), track.bottom().saturating_sub(thumb.bottom()))
        };
        Rect { x: self.w.saturating_sub(1264 - SET_SCROLL_CX) - 50, y, w: 100, h }
    }

    /// The chooser menu one row drops, sized to how many values it offers.
    ///
    /// `fb-120817`'s own arithmetic: `rows * 91 + 13` of interior inside a 3 px
    /// border, its right edge 11 px inside the dialog's interior and its top 15
    /// px under the row's own.
    pub fn set_menu(&self, page: usize, i: usize, rows: usize) -> Rect {
        let d = self.dialog();
        let h = 2 * SET_MENU_BORDER + rows * SET_MENU_ROW_H + SET_MENU_SLACK;
        let x = d.right().saturating_sub(1 + SET_MENU_RIGHT_INSET + SET_MENU_W);
        let y = self.set_row(page, i).y + SET_MENU_FROM_ROW;
        // A menu long enough to run off the foot of the dialog is lifted back
        // inside it rather than clipped: the Refresh row offers eleven values
        // and no frame in the set has a menu that long.
        let limit = d.bottom().saturating_sub(1 + h);
        Rect { x, y: y.min(limit.max(d.y + 1)), w: SET_MENU_W, h }
    }

    /// One row of that menu, inside its border.
    pub fn set_menu_row(&self, box_: Rect, i: usize) -> Rect {
        let top = box_.y + SET_MENU_BORDER + SET_MENU_PAD + i * SET_MENU_ROW_H;
        Rect {
            x: box_.x + SET_MENU_BORDER,
            y: top,
            w: box_.w - 2 * SET_MENU_BORDER,
            h: SET_MENU_ROW_H,
        }
    }

    /// The hairline under a row of it, for every row but the last.
    pub fn set_menu_rule(&self, box_: Rect, i: usize) -> Rect {
        let row = self.set_menu_row(box_, i);
        Rect {
            x: box_.x + SET_MENU_BORDER + SET_MENU_RULE_INSET,
            y: row.bottom(),
            w: box_.w - 2 * (SET_MENU_BORDER + SET_MENU_RULE_INSET),
            h: 1,
        }
    }

    // --- the overflow menu and the two sheets it opens (round 8) -----------

    /// The overflow menu, which is the rotate menu's box hung off the ellipsis.
    pub fn more_menu(&self) -> Rect {
        self.panel(Icon::More, MORE_MENU_W, MORE_MENU_H)
    }

    /// One of its three rows, at the rotate menu's own separators.
    pub fn more_row(&self, i: usize) -> Rect {
        let box_ = self.more_menu();
        let top = box_.y + PANEL_BORDER;
        let bottom = box_.bottom() - PANEL_BORDER;
        let (a, b) = match i {
            0 => (top, box_.y + ROTATE_SEP_1),
            1 => (box_.y + ROTATE_SEP_1 + 1, box_.y + ROTATE_SEP_2),
            _ => (box_.y + ROTATE_SEP_2 + 1, bottom),
        };
        Rect { x: box_.x + PANEL_BORDER, y: a, w: box_.w - 2 * PANEL_BORDER, h: b - a }
    }

    /// The details sheet's cover box.
    pub fn det_cover(&self) -> Rect {
        Rect { x: DET_COVER_X, y: DET_COVER_Y, w: DET_COVER_W, h: DET_COVER_H }
    }

    /// `Read now` and the round ellipsis beside it.
    pub fn det_read(&self) -> Rect {
        Rect { x: DET_READ_X, y: DET_READ_Y, w: DET_READ_W, h: DET_READ_H }
    }

    pub fn det_more(&self) -> Rect {
        Rect { x: DET_MORE_X, y: DET_MORE_Y, w: DET_MORE_D, h: DET_MORE_D }
    }

    /// One of the details sheet's two tabs, at its own row.
    pub fn det_tab(&self, which: usize) -> Rect {
        let (l, _) = self.sheet_column();
        let mut x = l;
        for w in DET_TAB_INK.iter().take(which.min(DET_TAB_INK.len())) {
            x += w + 2 * TAB_PAD + DET_TAB_GAP;
        }
        let w = DET_TAB_INK.get(which).copied().unwrap_or(0) + 2 * TAB_PAD;
        let top = DET_TAB_CAP_TOP - 20;
        Rect { x, y: top, w, h: DET_TAB_RULE_Y - top }
    }

    pub fn det_tab_underline(&self, which: usize) -> Rect {
        let t = self.det_tab(which);
        Rect { x: t.x, y: DET_TAB_UNDERLINE_Y, w: t.w, h: TAB_UNDERLINE_H }
    }

    pub fn det_rule(&self) -> Rect {
        let (l, r) = self.sheet_column();
        Rect { x: l, y: DET_TAB_RULE_Y, w: r - l, h: 1 }
    }

    /// The chevron at the foot of the details sheet, as a finger's target.
    pub fn det_page_chevron(&self) -> Rect {
        let cx = DET_PAGE_CHEVRON_RIGHT - DET_PAGE_CHEVRON / 2;
        let cy = DET_PAGE_CAP_TOP + 10;
        Rect { x: cx - 50, y: cy - 50, w: 100, h: 100 }
    }

    /// One of the three cells of the statistics sheet's stat row.
    pub fn stat_cell(&self, i: usize) -> Rect {
        let (l, r) = self.sheet_column();
        let each = (r - l) / 3;
        Rect { x: l + i * each, y: STAT_CELL_Y, w: each, h: STAT_CELL_H }
    }

    /// And one of the two beside the donut.
    pub fn stat_all_cell(&self, i: usize) -> Rect {
        let (_, r) = self.sheet_column();
        let left = STAT_DONUT_TEXT_X + 260;
        let each = (r.saturating_sub(left)) / 2;
        Rect { x: left + i * each, y: STAT_ALL_CELL_Y, w: each, h: STAT_ALL_CELL_H }
    }

    /// The statistics sheet's own grey band.
    pub fn stat_band(&self) -> Rect {
        let (l, r) = self.sheet_column();
        Rect { x: l, y: STAT_BAND_Y, w: r - l, h: SET_BAND_H }
    }
}

/// The five controls in the top bar's right-hand cluster.
///
/// An enum rather than five numbers, because every one of them is used twice:
/// once to place the glyph and once to point that glyph's panel at it. Two
/// copies of a slot centre is how a notch ends up beside the icon it belongs
/// to rather than under it, which is the fault the shell's own
/// `Theme.bar-slot-*` exists to prevent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Rotate,
    Light,
    Aa,
    Gear,
    More,
}

impl Icon {
    pub fn from_right(self) -> usize {
        match self {
            Icon::Rotate => ICON_ROTATE_FROM_RIGHT,
            Icon::Light => ICON_LIGHT_FROM_RIGHT,
            Icon::Aa => ICON_AA_FROM_RIGHT,
            Icon::Gear => ICON_GEAR_FROM_RIGHT,
            Icon::More => ICON_MORE_FROM_RIGHT,
        }
    }

    /// The name the window's `panel` property takes, which is also the name
    /// the hit test reports.
    pub fn as_str(self) -> &'static str {
        match self {
            Icon::Rotate => "rotate",
            Icon::Light => "light",
            Icon::Aa => "aa",
            Icon::Gear => "gear",
            Icon::More => "more",
        }
    }

    pub const ALL: [Icon; 5] = [Icon::Rotate, Icon::Light, Icon::Aa, Icon::Gear, Icon::More];
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The panel this reader is for, both ways up.
    const PORTRAIT: Geom = Geom { w: 1264, h: 1680 };

    /// Round 43: a page that is one image is drawn into a box of its own, and
    /// the box and the picture in it land where stock's do.
    ///
    /// # The measurement this is held to
    ///
    /// `tools/reader-compare.py` against
    /// `~/Downloads/kobostockui/reader2/png/fb-120134.png`, the cover of
    /// Regime Change on stock and in this reader, both 1264 by 1680:
    ///
    /// | measure | stock | ours, before this round |
    /// | --- | --- | --- |
    /// | header band, rows | 48..68 | 48..68 |
    /// | footer band, rows | 1610..1630 | 1610..1630 |
    /// | cover, columns | 218..1045 | 287..979 |
    /// | cover, rows | 221..1465 | 223..1268 |
    /// | aspect | 0.665 | 0.663 |
    ///
    /// Ours was 84 per cent of stock's, because the image was fitted into the
    /// TEXT page box. The box below is the round; the tolerance is the brief's
    /// own four pixels, and every edge is asserted rather than the width.
    #[test]
    fn a_full_page_image_lands_where_stocks_does() {
        let g = PORTRAIT;
        let box_ = g.image_box();
        assert_eq!(box_.x, 96, "the left text margin");
        assert_eq!(box_.right(), 1172, "the right text margin");
        assert_eq!(box_.y, 221, "stock's own top row, which is ENGINE_MARGIN_TOP");
        assert_eq!(box_.bottom(), 1465, "and stock's own last row");

        // THE PICTURE, at stock's own aspect. 828 by 1245 is what the capture
        // measures, which is 0.665.
        let drawn = fit_centred(box_, 828, 1245);
        let want = |name: &str, got: usize, stock: usize| {
            assert!(
                got.abs_diff(stock) <= 4,
                "{name}: {got} against stock's {stock}, which is more than four pixels"
            );
        };
        want("the left edge", drawn.x, 218);
        want("the right edge", drawn.right(), 1045);
        want("the top edge", drawn.y, 221);
        want("the bottom edge", drawn.bottom(), 1465);
        assert_eq!(drawn.h, box_.h, "the height binds, so the picture fills the box");

        // AND THE CHROME IS NOT TOUCHED, which is the other half of the rule:
        // the header band, the footer band and the two bars are where they
        // were, and the box does not reach any of them.
        assert!(
            box_.y > HEADER_CAP_TOP + HEADER_CAP_H,
            "the box starts below the header caps"
        );
        assert!(
            box_.bottom() < g.footer_cap_top(),
            "and ends above the footer caps"
        );

        // A WIDE PICTURE binds on the width instead and is centred down the
        // box, which is a map or a plate in landscape.
        let wide = fit_centred(box_, 2000, 1000);
        assert_eq!(wide.w, box_.w, "the width binds");
        assert_eq!(wide.x, box_.x);
        assert_eq!(wide.h, box_.w / 2, "and the aspect is kept");
        assert_eq!(wide.y, box_.y + (box_.h - wide.h) / 2, "centred down the box");

        // A picture exactly the box's own shape fills it.
        let exact = fit_centred(box_, box_.w as u32, box_.h as u32);
        assert_eq!((exact.x, exact.y, exact.w, exact.h), (box_.x, box_.y, box_.w, box_.h));

        // And nothing at all draws nothing.
        assert_eq!(fit_centred(box_, 0, 10).w, 0);
        assert_eq!(fit_centred(box_, 10, 0).h, 0);

        // AND THE PAGE IS STILL THE PAGE UNDER A FINGER. The tap zones are a
        // function of the surface and nothing else, so a page drawn this way
        // turns exactly where every other page turns: the middle of the box is
        // the middle third, its left edge turns back and its right edge turns
        // on. A round that had moved a zone would fail here rather than under
        // somebody's thumb.
        let z = |x: usize, y: usize| {
            crate::zones::zone_at(crate::zones::Layout::Thirds, x, y, g.w, g.h)
        };
        assert_eq!(
            z(drawn.x + drawn.w / 2, drawn.y + drawn.h / 2),
            crate::zones::Zone::Nothing,
            "the middle of a full page plate is still the middle third, which raises the bars"
        );
        assert_eq!(z(drawn.x + 2, drawn.y + drawn.h / 2), crate::zones::Zone::Back);
        assert_eq!(z(drawn.right() - 2, drawn.y + drawn.h / 2), crate::zones::Zone::Forward);

        // LANDSCAPE gets the same rule against its own surface, which is what
        // every other box in this file does.
        let land = Geom { w: 1680, h: 1264 };
        let lb = land.image_box();
        assert_eq!(lb.x, 96);
        assert_eq!(lb.right(), 1588);
        assert_eq!(lb.y, 221);
        assert_eq!(lb.bottom(), 1049);
    }
    const LANDSCAPE: Geom = Geom { w: 1680, h: 1264 };

    /// THE ENGINE'S TOP MARGIN, and the eight lines it is there to fit.
    ///
    /// Reader round 10. Everything here is arithmetic over the two measured
    /// numbers - stock's first ascender at row 256 and its 140 px pitch - and
    /// the one measured offset, `FIRST_LINE_LEAD`. What it holds is that the
    /// engine's page is deep enough for the eight lines stock puts on it and
    /// that `MARGIN_TOP`'s own 256 is not.
    #[test]
    fn the_engines_page_is_eight_lines_deep_and_the_measured_box_was_seven() {
        const PITCH: usize = 140;
        assert_eq!(ENGINE_MARGIN_TOP, MARGIN_TOP - FIRST_LINE_LEAD);
        assert_eq!(ENGINE_MARGIN_TOP, 221);

        let h = PORTRAIT.h;

        // ROUND 10'S OWN ARITHMETIC, on round 10's own foot at 1344. It is
        // kept as it was because it is the argument for the top margin and
        // that argument has not changed: 221 fits the eight lines stock draws
        // and 256 fits seven.
        let round_10 = 1344 - ENGINE_MARGIN_TOP;
        assert_eq!(round_10, 1123);
        assert_eq!(round_10 / PITCH, 8, "the engine's page held {} lines", round_10 / PITCH);
        let was = 1344 - MARGIN_TOP;
        assert_eq!(was, 1088);
        assert_eq!(was / PITCH, 7);

        // AND ROUND 56'S FOOT, which is 121 rows further down and does not
        // change that count: 1244 is eight lines with 124 to spare, and a
        // ninth needs 1260. So round 10's page is the same eight lines with
        // the same baselines, and what the space takes is the piece that is
        // shorter than a line - a chapter opener's third line under its
        // heading, which is what the bench saw missing.
        let page = h - ENGINE_MARGIN_TOP - MARGIN_BOTTOM;
        assert_eq!(page, 1244);
        assert_eq!(page / PITCH, 8);
        assert!(9 * PITCH > page, "a ninth line does not fit stock's box either");
        assert_eq!(PORTRAIT.lines_in(Bands::default(), Vertical::Kobo, PITCH), 8);

        // The first ink row is still the measured one: the ink is the lead
        // below the box, and the box is the lead above the ink.
        assert_eq!(ENGINE_MARGIN_TOP + FIRST_LINE_LEAD, MARGIN_TOP);
        assert_eq!(MARGIN_TOP, 256);

        // The foot is stock's own last row, and it is the row round 43
        // measured for a full page plate off a different frame.
        assert_eq!(h - MARGIN_BOTTOM, 1465);
        assert_eq!(MARGIN_BOTTOM, IMAGE_BOX_FROM_BOTTOM);
        // The hairline is NOT the foot any more, and it is where it always
        // was: 1344, which is now the lid of the chrome's own pocket.
        assert_eq!(TEXT_RULE_FROM_BOTTOM, 336);
        assert_eq!(PORTRAIT.text_rule_y(), 1344);

        // Landscape is the same four insets on a wider surface, so the same
        // arithmetic has to hold there or the reader lays a rotated page out
        // to a different number of lines for no reason it could state.
        let land = LANDSCAPE.h - ENGINE_MARGIN_TOP - MARGIN_BOTTOM;
        assert_eq!(land, 828);
        assert_eq!(land / PITCH, 5);
    }

    /// ROUND 56'S FOUR COMBINATIONS, row by row.
    ///
    /// The two bands can each be off, and the reader can ask for either
    /// vertical box, so the page box has to have an answer for all of them and
    /// every one of those answers is a row on this panel. The table is the
    /// round note's table.
    #[test]
    fn the_box_follows_the_bands_and_the_choice() {
        const PITCH: usize = 140;
        let g = PORTRAIT;
        let on = Bands::default();
        let no_footer = Bands { header: true, footer: false };
        let no_header = Bands { header: false, footer: true };
        let neither = Bands { header: false, footer: false };

        // | bands | choice | head | first ink | foot | lines |
        let table: [(&str, Bands, Vertical, usize, usize, usize, usize); 6] = [
            ("both bands, Kobo", on, Vertical::Kobo, 221, 256, 1465, 8),
            ("both bands, Compact", on, Vertical::Compact, 117, 152, 1562, 10),
            ("footer off, Kobo", no_footer, Vertical::Kobo, 221, 256, 1632, 10),
            ("footer off, Compact", no_footer, Vertical::Compact, 117, 152, 1632, 10),
            ("header off, Kobo", no_header, Vertical::Kobo, 48, 83, 1465, 10),
            ("neither band, Compact", neither, Vertical::Compact, 48, 83, 1632, 11),
        ];
        for (what, bands, vertical, head, ink, foot, lines) in table {
            assert_eq!(g.box_head(bands, vertical), head, "{what}: the head");
            assert_eq!(g.body_in(bands, vertical).y, ink, "{what}: the first ink row");
            assert_eq!(g.box_foot(bands, vertical), foot, "{what}: the foot");
            assert_eq!(g.body_in(bands, vertical).bottom(), foot, "{what}: the box's foot");
            assert_eq!(g.lines_in(bands, vertical, PITCH), lines, "{what}: the lines");
            // The sides never move: this is a TOP AND BOTTOM choice, and the
            // Margins slider is what moves the other two.
            assert_eq!(g.body_in(bands, vertical).x, MARGIN_LEFT, "{what}");
            assert_eq!(g.body_in(bands, vertical).right(), 1172, "{what}");
        }

        // The default IS stock's box, which is the one thing that must not
        // move: `body()` takes no argument and answers for the shipping
        // settings.
        let stock = g.body();
        assert_eq!((stock.x, stock.y, stock.right(), stock.bottom()), (96, 256, 1172, 1465));
        assert_eq!(stock, g.body_in(on, Vertical::Kobo));

        // NO BOX REACHES A BAND THAT DRAWS. This is the safety the round is
        // about: the space is stock's clearance, and taking it must not put a
        // line of the book on the header's words or the footer's.
        for (what, bands, vertical, ..) in table {
            let box_ = g.body_in(bands, vertical);
            if bands.header {
                assert!(
                    box_.y > HEADER_CAP_TOP + HEADER_CAP_H,
                    "{what}: the first ink is on the header's caps"
                );
            }
            if bands.footer {
                assert!(
                    box_.bottom() < g.footer_cap_top(),
                    "{what}: the box's foot is on the footer's caps"
                );
            }
            // And the book progress bar is under every one of them, whether
            // the footer draws or not.
            assert!(box_.bottom() < g.progress_track().y, "{what}: the box reaches the bar");
            // Nothing is drawn off the top of the panel either.
            assert!(g.box_head(bands, vertical) >= BAND_CLEARANCE, "{what}");
        }

        // A band that is off is the floor for both choices, because the
        // clearance is the floor: Compact cannot ask for more than the whole
        // of the band's space.
        assert_eq!(
            g.box_foot(no_footer, Vertical::Kobo),
            g.box_foot(no_footer, Vertical::Compact)
        );
        assert_eq!(
            g.box_head(no_header, Vertical::Kobo),
            g.box_head(no_header, Vertical::Compact)
        );

        // LANDSCAPE gets the same rule against its own surface.
        let land = LANDSCAPE;
        assert_eq!(land.box_head(on, Vertical::Compact), 117);
        assert_eq!(land.box_foot(on, Vertical::Kobo), 1049);
        assert_eq!(land.box_foot(no_footer, Vertical::Kobo), 1216);
        assert_eq!(land.box_foot(on, Vertical::Compact), 1146);

        // The words the record and the sheet share, both ways round.
        for v in Vertical::ALL {
            assert_eq!(Vertical::parse(v.as_str()), Some(v));
            assert_eq!(Vertical::of_cell(v.cell()), v);
        }
        assert_eq!(Vertical::default(), Vertical::Kobo, "stock's box is the default");
        assert_eq!(Vertical::parse("wide"), None);
        assert_eq!(Vertical::Kobo.label(), "Standard");
        assert_eq!(Vertical::Compact.label(), "Compact");
    }

    /// EVERY NUMBER IN THE ROUND, against the frame it was measured on.
    ///
    /// One table and one loop, so a constant that moves has to move here too
    /// and the failure names the frame that disagrees with it.
    #[test]
    fn the_portrait_table_is_fb_114501_and_fb_114418() {
        let g = PORTRAIT;
        let table: [(&str, usize, usize); 34] = [
            // the status strip, fb-114501
            ("status ink top", STATUS_TOP, 20),
            ("status ink bottom", STATUS_BOTTOM, 45),
            ("clock ink x", CLOCK_X, 53),
            ("clock cap top", CLOCK_CAP_TOP, 23),
            ("grabber x", g.grabber().x, 621),
            ("grabber right", g.grabber().right(), 671),
            ("grabber y", g.grabber().y, 34),
            ("battery ink centre", g.w - BATTERY_FROM_RIGHT, 1198),
            // the top bar, fb-114501
            ("bar ink top", BAR_TOP, 84),
            ("bar ink bottom", BAR_BOTTOM, 131),
            ("back arrow centre", BACK_ARROW_CX, 52),
            ("back label x", BACK_LABEL_X, 108),
            ("rotate centre", g.icon_cx(Icon::Rotate), 841),
            ("brightness centre", g.icon_cx(Icon::Light), 932),
            ("Aa centre", g.icon_cx(Icon::Aa), 1017),
            ("gear centre", g.icon_cx(Icon::Gear), 1104),
            ("overflow centre", g.icon_cx(Icon::More), 1199),
            ("bar hairline", BAR_RULE_Y, 158),
            // the body, both states
            ("body left", g.body().x, 96),
            ("body right", g.body().right(), 1172),
            ("body top", g.body().y, 256),
            ("text hairline", g.text_rule_y(), 1344),
            // the bands, fb-114418
            ("header cap top", HEADER_CAP_TOP, 48),
            ("footer cap top", g.footer_cap_top(), 1610),
            ("progress track y", g.progress_track().y, 1663),
            ("progress fill top", g.progress_fill(21).y, 1661),
            ("progress fill at 21 %", g.progress_fill(21).w, 266),
            // the footer, fb-114501
            ("progress line cap top", g.h - PROGRESS_LINE_FROM_BOTTOM, 1410),
            ("slider centre line", g.slider_mid_y(), 1512),
            ("track left", g.track().x, 130),
            ("track right, exclusive", g.track().right(), 1134),
            ("foot row ink top", g.h - FOOT_ROW_TOP_FROM_BOTTOM, 1580),
            ("annotations centre", g.w - ANNOT_FROM_RIGHT, 1094),
            ("magnifier centre", g.w - MAGNIFIER_FROM_RIGHT, 1174),
        ];
        for (what, got, want) in table {
            assert_eq!(got, want, "{what}");
        }
    }

    /// THE SAME TABLE, TURNED, and it is the same table.
    ///
    /// `screen_008` is the landscape frame of this view. Every number in it is
    /// the portrait one re-anchored to a different edge, which is what makes
    /// one geometry serve both orientations.
    #[test]
    fn the_landscape_table_is_screen_008() {
        let g = LANDSCAPE;
        let table: [(&str, usize, usize); 16] = [
            ("status ink top", STATUS_TOP, 20),
            ("clock ink x", CLOCK_X, 53),
            ("grabber x", g.grabber().x, 829),
            ("grabber right", g.grabber().right(), 879),
            ("battery ink centre", g.w - BATTERY_FROM_RIGHT, 1614),
            ("back label x", BACK_LABEL_X, 108),
            ("rotate centre", g.icon_cx(Icon::Rotate), 1257),
            ("brightness centre", g.icon_cx(Icon::Light), 1348),
            ("Aa centre", g.icon_cx(Icon::Aa), 1433),
            ("gear centre", g.icon_cx(Icon::Gear), 1520),
            ("bar hairline", BAR_RULE_Y, 158),
            ("body top", g.body().y, 256),
            ("body right", g.body().right(), 1588),
            ("text hairline", g.text_rule_y(), 928),
            ("progress line cap top", g.h - PROGRESS_LINE_FROM_BOTTOM, 994),
            ("slider centre line", g.slider_mid_y(), 1096),
        ];
        for (what, got, want) in table {
            assert_eq!(got, want, "{what}");
        }
        // And the footer's own row, which screen_008 measures at 1164.
        assert_eq!(g.h - FOOT_ROW_TOP_FROM_BOTTOM, 1164);
        assert_eq!(g.track().right(), 1550, "the track ends 130 in from the right");
        assert_eq!(g.w - ANNOT_FROM_RIGHT, 1510);
        assert_eq!(g.w - MAGNIFIER_FROM_RIGHT, 1590);
    }

    /// The invariant the whole round rests on.
    #[test]
    fn bars_do_not_move_the_body() {
        // There is one body box and it does not take an argument saying
        // whether the bars are up, which is the strongest form this claim can
        // take: there is nothing to pass. What the test can still check is
        // that the box is the one the two frames measure, and that the chrome
        // draws entirely outside it.
        let g = PORTRAIT;
        let body = g.body();
        assert_eq!((body.x, body.y, body.right(), body.bottom()), (96, 256, 1172, 1465));

        // Above the body: the strip, the bar and its hairline, and the pocket
        // the bar paints in paper before it draws any of them.
        assert!(STATUS_BOTTOM < body.y);
        assert!(BAR_BOTTOM < body.y);
        assert!(BAR_RULE_Y < body.y);
        assert!(HEADER_CAP_TOP + HEADER_CAP_H < body.y);
        assert_eq!(g.bar_pocket().bottom(), BAR_RULE_Y + 1);
        assert!(g.bar_pocket().bottom() <= body.y, "the bar's pocket is above the page");

        // BELOW IT, THE CHROME OVERLAPS THE BOX, and round 56 is where that
        // became true: the box's foot is 1465 and the footer's own hairline is
        // at 1344, so the last 121 rows of the page are under the chrome while
        // the bars are up. They are covered rather than drawn over: the pocket
        // is painted in paper first, which is what the Aa band does to the page
        // in `fb-120401`. With the bars away nothing is painted and those rows
        // are the book's.
        assert_eq!(g.foot_pocket().y, 1344);
        assert_eq!(g.foot_pocket().bottom(), g.h);
        assert!(g.foot_pocket().y < body.bottom(), "the pocket's lid is inside the box");
        // And every row the footer draws on is inside the pocket, so nothing
        // of the chrome lands on paper the pocket did not cover.
        for (what, y) in [
            ("the hairline", g.text_rule_y()),
            ("the progress line", g.h - PROGRESS_LINE_FROM_BOTTOM),
            ("the slider", g.slider_mid_y() - THUMB_OUTER / 2),
            ("the foot row", g.h - FOOT_ROW_TOP_FROM_BOTTOM),
            ("the footer band", g.footer_cap_top()),
            ("the progress bar", g.progress_track().y),
        ] {
            assert!(y >= g.foot_pocket().y, "{what} is above the pocket");
        }
        // The two bands are still clear of the box in the state a reader
        // reads in, which is the bars away.
        assert!(g.footer_cap_top() > body.bottom());
        assert!(g.progress_track().y > body.bottom());

        // The engine is handed the same four margins in both orientations, and
        // they resolve to the two measured boxes.
        assert_eq!(LANDSCAPE.body().bottom(), 1049);
        assert_eq!(LANDSCAPE.body().h, 1264 - 256 - 215);
    }

    /// The thumb, against the three frames that carry one.
    #[test]
    fn the_thumb_lands_where_the_three_frames_put_it() {
        let g = PORTRAIT;
        assert_eq!(g.thumb_travel(), (152, 1110));
        // fb-120253 page 1, fb-120911 page 25, fb-114501 page 109. The frames
        // measure 151.5, 197.5 and 358.5, and a thumb is placed on a whole
        // pixel, so each has to land within one of its measurement.
        for (page, measured) in [(1usize, 152usize), (25, 198), (109, 359)] {
            let got = g.thumb_cx(page, 501);
            assert!(
                got.abs_diff(measured) <= 1,
                "page {page}: thumb at {got}, frame says {measured}"
            );
        }
        // The ends are the ends.
        assert_eq!(g.thumb_cx(501, 501), 1110);
        assert_eq!(g.thumb_cx(1, 501), 152);
        // A book of one page has nowhere to go.
        assert_eq!(g.thumb_cx(1, 1), 152);
        assert_eq!(g.thumb_cx(9, 1), 152);
    }

    /// A drag reads back the page it was drawn from, all the way along.
    #[test]
    fn a_finger_on_the_track_asks_for_the_page_the_thumb_is_drawn_at() {
        let g = PORTRAIT;
        for page in 1..=501 {
            let x = g.thumb_cx(page, 501);
            let back = g.page_at(x, 501);
            assert!(back.abs_diff(page) <= 1, "page {page} came back as {back} from x {x}");
        }
        // Off both ends of the travel, clamped to the book.
        assert_eq!(g.page_at(0, 501), 1);
        assert_eq!(g.page_at(5000, 501), 501);
        assert_eq!(g.page_at(600, 1), 1);
        assert_eq!(g.page_at(600, 0), 0);
    }

    /// The fill stops at the thumb, and the 21 % case is the measured one.
    #[test]
    fn the_two_fills_are_the_ones_the_frames_measure() {
        let g = PORTRAIT;
        // The slider's fill, fb-114501: the last inked column is 336 and the
        // thumb's outer circle starts at 335.
        let fill = g.slider_fill(109, 501);
        let (outer, inner) = g.thumb(109, 501);
        assert_eq!(fill.x, 130);
        assert_eq!(fill.right(), 337, "the frame inks columns 130 to 336");
        assert_eq!(fill.h, 5);
        assert_eq!(fill.y, 1510, "rows 1510 to 1514");
        assert_eq!(outer.w, 48);
        assert_eq!(inner.w, 30);
        assert_eq!(outer.y, 1488, "the outer circle's own rows, 1488 to 1535");
        assert_eq!(inner.y, 1497, "and the inner circle's, 1497 to 1526");

        // The book's own bar, fb-114418: 21 % is 265 px of 1264 and the frame
        // inks columns 0 to 265.
        assert_eq!(g.progress_fill(21).w, 266);
        assert_eq!(g.progress_fill(0).w, 0, "the cover page draws a track and no fill");
        assert_eq!(g.progress_fill(100).w, 1264);
        assert_eq!(g.progress_fill(255).w, 1264, "a percentage past 100 is still the panel");
        assert_eq!(g.progress_fill(1).w, 13, "one per cent is still one per cent");
        // Landscape's bar is the same rule against a wider surface.
        assert_eq!(LANDSCAPE.progress_fill(21).w, 353);
    }

    /// A panel hangs off its own icon, and is pushed back inside the screen.
    #[test]
    fn the_two_panels_are_where_the_two_frames_have_them() {
        let g = PORTRAIT;
        let rotate = g.rotate_menu();
        assert_eq!((rotate.x, rotate.y, rotate.w, rotate.h), (643, 162, 396, 290));
        assert_eq!(rotate.right(), 1039, "x 643 to 1038 inclusive");
        // Centred on its icon, within the pixel the halving costs.
        let cx = g.icon_cx(Icon::Rotate);
        assert!((rotate.x + rotate.w / 2).abs_diff(cx) <= 1);

        // The brightness panel would run off the right edge if it were
        // centred, so it is not: it ends ten pixels in.
        let light = g.light_panel();
        assert_eq!((light.x, light.y, light.w, light.h), (451, 162, 803, 852));
        assert_eq!(light.right(), 1254, "x 451 to 1253 inclusive");
        assert_eq!(light.right(), g.w - PANEL_SCREEN_INSET);
        assert!(light.x + light.w / 2 < g.icon_cx(Icon::Light), "pushed left off its icon");

        // The three rows and the two separators the frame measures.
        assert_eq!(g.rotate_row(0).y, 165);
        assert_eq!(g.rotate_row(0).bottom(), 261);
        assert_eq!(g.rotate_row(1).y, 262);
        assert_eq!(g.rotate_row(1).bottom(), 352);
        assert_eq!(g.rotate_row(2).y, 353);
        assert_eq!(g.rotate_row(2).bottom(), 449, "rows 353 to 448, then the border");
        for i in 0..3 {
            let row = g.rotate_row(i);
            assert_eq!(row.x, 646);
            assert_eq!(row.w, 390);
        }
    }

    /// Every control is inside the surface and no two of them overlap.
    #[test]
    fn nothing_in_the_chrome_leaves_the_panel_or_lands_on_a_neighbour() {
        for g in [PORTRAIT, LANDSCAPE] {
            let mut boxes: Vec<(&str, Rect)> = vec![
                ("list", g.list_glyph()),
                ("annotations", g.foot_glyph(ANNOT_FROM_RIGHT)),
                ("magnifier", g.foot_glyph(MAGNIFIER_FROM_RIGHT)),
                ("battery", g.battery()),
                ("grabber", g.grabber()),
            ];
            for icon in Icon::ALL {
                boxes.push((icon.as_str(), g.icon_disc(icon)));
            }
            for (name, r) in &boxes {
                assert!(r.right() <= g.w, "{name} runs off the right in {}x{}", g.w, g.h);
                assert!(r.bottom() <= g.h, "{name} runs off the bottom");
            }
            // The five discs are 80 wide on centres 91, 85, 87 and 95 apart,
            // so the two closest ones touch and none of them overlaps.
            let mut centres: Vec<usize> =
                Icon::ALL.iter().map(|i| g.icon_cx(*i)).collect();
            centres.sort_unstable();
            for pair in centres.windows(2) {
                assert!(
                    pair[1] - pair[0] >= OPEN_DISC,
                    "two open discs would overlap: {} and {}",
                    pair[0],
                    pair[1]
                );
            }
        }
    }

    /// EVERY NUMBER OF THE Aa PANEL, against `fb-120401`.
    ///
    /// One table and one loop, exactly as the portrait table above: a constant
    /// that moves has to move here too, and the failure names the frame.
    #[test]
    fn the_aa_panel_is_fb_120401() {
        let g = PORTRAIT;
        let table: [(&str, usize, usize); 31] = [
            ("panel top", g.aa_panel().y, 159),
            ("panel bottom rule", AA_RULE_Y, 720),
            ("panel bottom", g.aa_panel().bottom(), 721),
            ("panel width", g.aa_panel().w, 1264),
            ("label x", AA_LABEL_X, 88),
            ("Font Face cap top", AA_LABEL_CAP_TOP[0], 247),
            ("Font Size cap top", AA_LABEL_CAP_TOP[1], 337),
            ("Line Spacing cap top", AA_LABEL_CAP_TOP[2], 429),
            ("Margins cap top", AA_LABEL_CAP_TOP[3], 521),
            ("Justification cap top", AA_LABEL_CAP_TOP[4], 614),
            ("dropdown left", g.aa_dropdown().x, 271),
            ("dropdown right, exclusive", g.aa_dropdown().right(), 743),
            ("dropdown top", g.aa_dropdown().y, 219),
            ("dropdown bottom, exclusive", g.aa_dropdown().bottom(), 299),
            ("dropdown text x", AA_BOX_TEXT_X, 301),
            ("chevron ink left", g.aa_chevron().x, 691),
            ("chevron ink right, exclusive", g.aa_chevron().right(), 715),
            ("chevron ink top", g.aa_chevron().y, 253),
            ("Advanced ink x", AA_ADVANCED_X, 793),
            ("Advanced ink right", AA_ADVANCED_X + AA_ADVANCED_INK_W, 955),
            ("font size track y", g.aa_track(0).y, 352),
            ("line spacing track y", g.aa_track(1).y, 445),
            ("margins track y", g.aa_track(2).y, 537),
            ("track left", g.aa_track(0).x, 483),
            ("track right, inclusive", g.aa_track(0).right() - 1, 1112),
            ("chevron ink bottom, exclusive", g.aa_chevron().bottom(), 266),
            ("minus ink left", g.aa_minus(0).x, 409),
            ("minus ink right, exclusive", g.aa_minus(0).right(), 432),
            ("plus ink centre", g.w - AA_PLUS_FROM_RIGHT, 1175),
            ("cells top", AA_CELLS_TOP, 589),
            ("cells left", g.aa_cell(0).x, 392),
        ];
        for (what, got, want) in table {
            assert_eq!(got, want, "{what}");
        }
        // The three cells, within the two pixels stock's own 1 px and 2 px
        // gaps cost a single gap constant.
        for (i, (x0, x1)) in [(392usize, 662usize), (664, 931), (934, 1202)].iter().enumerate() {
            let c = g.aa_cell(i);
            assert!(c.x.abs_diff(*x0) <= 2, "cell {i} left: {} against {x0}", c.x);
            assert!((c.right() - 1).abs_diff(*x1) <= 2, "cell {i} right: {}", c.right() - 1);
            assert_eq!(c.y, 589);
            assert_eq!(c.h, 82);
        }
        // The frame's three thumbs, and this is the one place the panel's own
        // numbers meet reader round 5's step tables: `fb-120401` has them at
        // 739, 714 and 725, which is 40.7 %, 36.7 % and 38.5 % of the travel.
        for (row, measured, percent) in [(0usize, 739usize, 40.7f64), (1, 714, 36.7), (2, 725, 38.5)] {
            let (lo, hi) = g.aa_travel(row);
            let got = lo as f64 + (hi - lo) as f64 * percent / 100.0;
            assert!(
                (got - measured as f64).abs() <= 1.0,
                "row {row}: {percent} % of the travel is {got}, the frame says {measured}"
            );
        }
    }

    /// A drag on any of the three sliders reads back the step it was drawn at.
    #[test]
    fn an_aa_slider_reads_back_the_step_its_thumb_is_drawn_at() {
        let g = PORTRAIT;
        for (row, steps) in [(0usize, 24u32), (1, 21), (2, 9)] {
            for step in 0..steps {
                let x = g.aa_thumb_cx(row, step, steps);
                let back = g.aa_step_at(row, x, steps);
                assert_eq!(back, step, "row {row} step {step} came back as {back} from x {x}");
            }
            // Off both ends, clamped rather than refused.
            assert_eq!(g.aa_step_at(row, 0, steps), 0);
            assert_eq!(g.aa_step_at(row, 5000, steps), steps - 1);
            // And the ends are the track's ends.
            assert_eq!(g.aa_thumb_cx(row, 0, steps), 483);
            assert_eq!(g.aa_thumb_cx(row, steps - 1, steps), 1112);
        }
        // A slider of one step has nowhere to go.
        assert_eq!(g.aa_thumb_cx(0, 0, 1), 483);
        assert_eq!(g.aa_step_at(0, 900, 1), 0);
        // The fill stops at the thumb's outer circle, as the page slider's
        // does.
        let fill = g.aa_fill(0, 9, 24);
        let (outer, _) = g.aa_thumb(0, 9, 24);
        assert_eq!(fill.x, 483);
        assert_eq!(fill.h, 5);
        assert_eq!(fill.y, 350, "rows 350 to 354, which is the frame's own");
        assert_eq!(fill.right(), outer.x + 2);
    }

    /// The panel's targets are inside it and no two of them overlap.
    #[test]
    fn nothing_on_the_aa_panel_lands_on_a_neighbour() {
        for g in [PORTRAIT, LANDSCAPE] {
            let panel = g.aa_panel();
            let mut boxes: Vec<(String, Rect)> = vec![
                ("dropdown".to_string(), g.aa_dropdown()),
                ("advanced".to_string(), g.aa_advanced()),
            ];
            for row in 0..3 {
                boxes.push((format!("minus {row}"), g.aa_step_target(row, false)));
                boxes.push((format!("band {row}"), g.aa_band(row)));
                boxes.push((format!("plus {row}"), g.aa_step_target(row, true)));
            }
            for i in 0..3 {
                boxes.push((format!("cell {i}"), g.aa_cell(i)));
            }
            // Round 56: the Margins label takes a press of its own, and it has
            // to clear the minus button on its own row.
            boxes.push(("margins label".to_string(), g.aa_label_target(3)));
            for (name, r) in &boxes {
                assert!(r.right() <= g.w, "{name} runs off the right in {}x{}", g.w, g.h);
                assert!(r.y >= panel.y, "{name} is above the panel");
                assert!(r.bottom() <= panel.bottom(), "{name} runs past the panel's foot");
            }
            for (i, (an, a)) in boxes.iter().enumerate() {
                for (bn, b) in boxes.iter().skip(i + 1) {
                    let overlap = a.x < b.right()
                        && b.x < a.right()
                        && a.y < b.bottom()
                        && b.y < a.bottom();
                    assert!(!overlap, "{an} overlaps {bn} in {}x{}", g.w, g.h);
                }
            }
        }
    }

    /// The font list hangs off the dropdown and fits on the panel.
    #[test]
    fn the_font_list_hangs_off_the_dropdown() {
        let g = PORTRAIT;
        let list = g.font_list(12, true);
        assert_eq!((list.x, list.y, list.w), (271, 219, 472), "the dropdown's own box");
        // Twelve rows and a chevron row, on the photograph's own 92 px pitch.
        assert_eq!(list.h, 17 + 13 * 92 + 4);
        assert!(list.bottom() <= g.h - PANEL_SCREEN_INSET, "it has to fit on the panel");
        // The first hairline the photograph measures is at 328.
        assert_eq!(g.font_list_row(0, 12, true).bottom(), 328);
        assert_eq!(g.font_list_row(0, 12, true).y, 236);
        for i in 1..12 {
            let a = g.font_list_row(i - 1, 12, true);
            let b = g.font_list_row(i, 12, true);
            assert_eq!(b.y - a.y, 92);
            assert_eq!(b.x, 273);
            assert_eq!(b.w, 468);
        }
        // A short list is a short panel, with no chevron row.
        let two = g.font_list(2, false);
        assert_eq!(two.h, 17 + 2 * 92 + 4);
        assert_eq!(g.font_list_capacity(), 12);
        // A panel with less room under the bar holds fewer.
        assert!(Geom::new(1264, 700).font_list_capacity() < 12);
    }

    /// The same list on the Advanced sheet, off the sheet's own face box
    /// (reader round 10c).
    #[test]
    fn the_sheets_font_list_hangs_off_its_own_box() {
        let g = PORTRAIT;
        let drop = g.adv_dropdown();
        let list = g.adv_font_list(7, false);
        assert_eq!(
            (list.x, list.y, list.w),
            (drop.x, drop.y, drop.w),
            "the sheet's own box, grown downwards"
        );
        assert_eq!((list.x, list.y, list.w), (322, 413, 842), "x 322 to the column's own 1164");
        // The panel's own pad and pitch, because it is the same list.
        assert_eq!(list.h, 17 + 7 * 92 + 4);
        assert_eq!(g.adv_font_list_row(0, 7, false).y, list.y + FONT_LIST_TOP_PAD);
        for i in 1..7 {
            let a = g.adv_font_list_row(i - 1, 7, false);
            let b = g.adv_font_list_row(i, 7, false);
            assert_eq!(b.y - a.y, FONT_LIST_ROW_H);
            assert_eq!(b.x, drop.x + AA_BOX_BORDER);
            assert_eq!(b.w, drop.w - 2 * AA_BOX_BORDER);
        }
        // IT IS CLIPPED TO THE SHEET, so every row of a full list is inside
        // the dialog's interior.
        let full = g.adv_font_list_capacity();
        assert_eq!(full, 12);
        let last = g.adv_font_list_row(full - 1, full, false);
        assert!(last.bottom() < g.dialog().bottom(), "the last row is inside the dialog");
        // And in landscape the dialog runs out before the panel does, so the
        // sheet holds fewer rows than the panel behind it.
        let land = LANDSCAPE;
        assert!(land.adv_font_list_capacity() < land.font_list_capacity());
        assert!(
            land.adv_font_list_row(
                land.adv_font_list_capacity() - 1,
                land.adv_font_list_capacity(),
                false
            )
            .bottom()
                < land.dialog().bottom()
        );
    }

    /// EVERY NUMBER OF THE TABLE OF CONTENTS, against `fb-114721` and
    /// `fb-114619`.
    ///
    /// One table and one loop, exactly as the portrait table and the Aa
    /// panel's: a constant that moves has to move here too, and the failure
    /// names the frame.
    #[test]
    fn the_sheet_and_its_list_are_fb_114721() {
        let g = PORTRAIT;
        let table: [(&str, usize, usize); 22] = [
            ("dialog left", g.dialog().x, 25),
            ("dialog bottom, exclusive", g.dialog().bottom(), 1655),
            ("content column left", g.sheet_column().0, 72),
            ("content column right, exclusive", g.sheet_column().1, 1192),
            ("the X's ink centre", g.w - ADV_CLOSE_FROM_RIGHT, 1182),
            ("tab rule", g.tab_rule().y, 219),
            ("tab rule right, exclusive", g.tab_rule().right(), 1192),
            ("tab 1 left", g.tab(0).x, 72),
            ("tab 1 right, exclusive", g.tab(0).right(), 372),
            ("tab 2 left", g.tab(1).x, 394),
            ("tab underline top", g.tab_underline(0).y, 213),
            ("tab underline height", g.tab_underline(0).h, 6),
            ("row 0 top", g.list_row(0).y, 220),
            ("row 0 rule", g.list_rule(0).y, 301),
            ("row 15 rule", g.list_rule(15).y, 1531),
            ("row rule left", g.list_rule(0).x, 93),
            ("row rule right, inclusive", g.list_rule(0).right() - 1, 1117),
            ("scroll track top", g.scroll_track().y, 331),
            ("scroll track bottom, exclusive", g.scroll_track().bottom(), 1518),
            ("scroll track left", g.scroll_track().x, 1167),
            ("chevron up top", g.chevron(true).y, 264),
            ("chevron down top", g.chevron(false).y, 1572),
        ];
        for (what, got, want) in table {
            assert_eq!(got, want, "{what}");
        }
        // The second tab's own right edge, within the three pixels one
        // padding constant costs across the four measured tab edges: see
        // TAB_PAD, which says where each of the three comes from.
        assert!(
            g.tab(1).right().abs_diff(607) <= 3,
            "the frame ends the second tab at 606 and we end it at {}",
            g.tab(1).right() - 1
        );

        // Sixteen rows on an exact 82 px pitch, and the sixteenth is the last
        // that fits.
        assert_eq!(g.list_capacity(), 16);
        for i in 1..16 {
            assert_eq!(g.list_row(i).y - g.list_row(i - 1).y, 82);
        }
        assert!(g.list_row(15).bottom() <= g.dialog().bottom());
        // The scrollbar's thumb: page one is the top quarter of a four page
        // list, which is where `fb-114721` draws it (rows 331 to 625).
        let thumb = g.scroll_thumb(0, 4);
        assert_eq!(thumb.y, 331);
        assert!(thumb.bottom().abs_diff(627) <= 4, "the frame has it ending at 625");
        assert_eq!(thumb.w, 13);
        // And page two starts where page one ended, which `fb-114619` has at
        // 629.
        assert!(g.scroll_thumb(1, 4).y.abs_diff(629) <= 4);
        // A one page list fills the track rather than dividing by zero.
        assert_eq!(g.scroll_thumb(0, 1).h, g.scroll_track().h);
        assert_eq!(g.scroll_thumb(9, 1).y, 331);
    }

    #[test]
    fn advanced_preview_and_buttons_fit_supported_orientations() {
        for (w, h) in [(1264, 1680), (1680, 1264), (1404, 1872), (1872, 1404)] {
            let g = Geom::new(w, h);
            let panes = g.adv_panes();
            assert_eq!(g.adv_pane(0).w, g.adv_pane(1).w);
            for i in 0..2 {
                let pane = g.adv_pane(i);
                let button = g.adv_button(i);
                assert!(pane.h > 0 && pane.w > 0);
                assert!(pane.bottom() < panes.bottom());
                assert!(panes.bottom() + 70 <= button.y);
                assert!(button.bottom() < g.dialog().bottom());
            }
        }
    }

    #[test]
    fn reader_sheet_rail_fits_supported_orientations() {
        for (w, h) in [(1264, 1680), (1680, 1264), (1404, 1872), (1872, 1404)] {
            let g = Geom { w, h };
            let track = g.scroll_track();
            assert!(track.h > 0);
            assert!(g.chevron_target(true).bottom() <= track.y);
            assert!(track.bottom() <= g.chevron_target(false).y);
            assert!(g.chevron_target(false).bottom() < g.dialog().bottom());
            for page in 0..4 {
                let thumb = g.scroll_thumb(page, 4);
                assert!(thumb.y >= track.y && thumb.bottom() <= track.bottom());
            }
        }
    }

    /// The Annotations tab and the Search sheet, against `fb-115829`,
    /// `fb-115140` and `fb-115552`.
    #[test]
    fn the_annotations_and_search_sheets_are_their_frames() {
        let g = PORTRAIT;
        let table: [(&str, usize, usize); 16] = [
            ("the sort pill's left", g.annot_pill(true).x, 329),
            ("the sort pill's right, exclusive", g.annot_pill(true).right(), 642),
            ("the sort pill's top", g.annot_pill(true).y, 246),
            ("the sort pill's height", g.annot_pill(true).h, 64),
            ("the ellipsis ink centre", g.w - ANNOT_MORE_FROM_RIGHT, 1152),
            ("a chapter band's left", g.annot_band(362).x, 113),
            ("a chapter band's right, exclusive", g.annot_band(362).right(), 1160),
            ("a chapter band's height", ANNOT_BAND_H, 60),
            ("the passage wash's left", g.annot_wash(532).x, 143),
            ("the passage wash's right, exclusive", g.annot_wash(532).right(), 1101),
            ("the search field's left", g.search_field().x, 61),
            ("the search field's right, exclusive", g.search_field().right(), 1203),
            ("the search field's top", g.search_field().y, 137),
            ("the divider inside it", g.search_divider().x, 901),
            ("the RECENT SEARCHES band's top", g.search_band().y, 365),
            ("its rule under the first remembered search", g.search_recent(0).bottom(), 491),
        ];
        for (what, got, want) in table {
            assert_eq!(got, want, "{what}");
        }
        // `Searching. Please wait...` is centred in the room under the book
        // chooser, where `fb-115140` inks rows 963 to 995.
        assert!(g.search_waiting_y().abs_diff(979) <= 20, "{}", g.search_waiting_y());
        // The two sheets fit on the surface, both ways up.
        for g in [PORTRAIT, LANDSCAPE] {
            assert!(g.search_field().right() <= g.w);
            assert!(g.annot_band(362).right() <= g.w);
            assert!(g.annot_capacity() >= 1);
            assert!(g.search_capacity() >= 1);
        }
    }

    /// The dictionary panel, against `fb-114806`, and the one thing it does
    /// not draw.
    #[test]
    fn the_dictionary_panel_is_fb_114806() {
        let g = PORTRAIT;
        let p = g.dict_panel();
        assert_eq!((p.x, p.y, p.w, p.h), (31, 1002, 1202, 647));
        assert_eq!(p.right(), 1233, "x 31 to 1232 inclusive, which is the frame's own box");
        assert_eq!(g.dict_chooser_rule().y, 1103);
        assert_eq!(g.dict_body().y, 1104);
        assert_eq!(g.dict_body().bottom(), 1558, "stock's own foot rule closes the body");
        // The senses are on stock's own 47 px pitch, and nine of them fit.
        assert_eq!(g.dict_lines(), (1558 - 1104) / 47);
        assert_eq!(g.dict_lines(), 9);
        // Anchored to the FOOT, so a landscape surface keeps the same panel
        // against the bottom edge rather than off it.
        let l = LANDSCAPE.dict_panel();
        assert_eq!(l.y, 1264 - (1680 - 1002));
        assert_eq!(l.bottom(), l.y + 647);
        assert!(l.bottom() <= 1264);
        // The scrollbar is the list's own 13 px, and it runs the SENSES'
        // height rather than the body's: `fb-114806` has it 1141 to 1539.
        assert_eq!(g.dict_scroll(0, 3).w, 13);
        assert_eq!(g.dict_track().y, 1141);
        assert_eq!(g.dict_track().bottom(), 1540);
        assert_eq!(g.dict_scroll(0, 3).y, 1141);
        assert_eq!(g.dict_scroll(2, 3).bottom(), 1540, "three pages tile the track");
    }

    /// The Advanced sheet, against `fb-120449`.
    #[test]
    fn the_advanced_sheet_is_fb_120449() {
        let g = PORTRAIT;
        let d = g.dialog();
        let table: [(&str, usize, usize); 24] = [
            ("dialog left", d.x, 25),
            ("dialog top", d.y, 25),
            ("dialog right, exclusive", d.right(), 1239),
            ("dialog bottom, exclusive", d.bottom(), 1655),
            ("content column left", g.adv_column().0, 100),
            ("content column right, exclusive", g.adv_column().1, 1164),
            ("close ink centre", g.w - ADV_CLOSE_FROM_RIGHT, 1182),
            ("band top", g.adv_band().y, 272),
            ("band bottom, exclusive", g.adv_band().bottom(), 319),
            ("band text x", g.adv_band().x + ADV_BAND_TEXT_INSET, 125),
            ("dropdown left", g.adv_dropdown().x, 322),
            ("dropdown right, exclusive", g.adv_dropdown().right(), 1164),
            ("dropdown top", g.adv_dropdown().y, 413),
            ("font size track y", g.adv_track(0).y, 544),
            ("weight track y", g.adv_track(1).y, 635),
            ("track left", g.adv_track(0).x, 421),
            ("track right, inclusive", g.adv_track(0).right() - 1, 1064),
            ("plus ink centre", g.w - ADV_PLUS_FROM_RIGHT, 1127),
            ("panes top", g.adv_panes().y, 696),
            ("panes bottom, exclusive", g.adv_panes().bottom(), 1454),
            ("panes right, exclusive", g.adv_panes().right(), 1164),
            ("centred divider left", g.adv_divider().x, 631),
            ("Revert left", g.adv_button(0).x, 864),
            ("Apply right, exclusive", g.adv_button(1).right(), 1187),
        ];
        for (what, got, want) in table {
            assert_eq!(got, want, "{what}");
        }
        // Equal interiors on either side of the centred 2 px divider.
        let left = g.adv_pane(0);
        let right = g.adv_pane(1);
        assert_eq!(left.x, 102);
        assert_eq!(left.right(), 631, "the divider starts where the left pane ends");
        assert_eq!(right.x, 633);
        assert_eq!(right.right(), 1162);
        assert_eq!(left.y, 744, "under the caption band, whose fill ends at 743");
        assert_eq!(left.h, 708);
        assert_eq!((left.w, right.w), (529, 529));
        // A drag on either slider reads back its own step.
        for (row, steps) in [(0usize, 24u32), (1, 9)] {
            for step in 0..steps {
                let x = g.adv_thumb_cx(row, step, steps);
                assert_eq!(g.adv_step_at(row, x, steps), step, "row {row} step {step}");
            }
        }
    }

    /// Reader round 8: Reading settings page 1, against `fb-120604`.
    #[test]
    fn settings_columns_and_scroll_track_follow_the_surface() {
        for (w, h) in [(1264, 1680), (1404, 1872), (1872, 1404)] {
            let g = Geom::new(w, h);
            let row = g.set_row(0, 0);
            assert_eq!(row.right(), w - 109);
            assert_eq!(g.set_band(0, 0).right(), row.right());
            assert!(g.set_check(0, 2).right() < row.right());
            let track = g.set_scroll_track();
            assert_eq!(track.bottom(), h - 76);
            assert!(track.x > row.right() && track.right() < w - 25);
            let segment = g.set_segment();
            assert_eq!(g.set_segment_cell(0).right(), g.set_segment_cell(1).x);
            assert_eq!(g.set_segment_cell(1).right(), segment.right());
            assert!(g.set_cell(3).right() < row.right());
            assert!(segment.bottom() <= h - 50);
            assert!(g.set_row(0, 6).bottom() <= h - 50);
            assert!(g.set_row(1, 3).bottom() <= h - 50);
            assert!(g.set_row(2, SET_P3_ROWS - 1).bottom() <= h - 50);
        }
    }

    #[test]
    fn the_settings_pages_are_the_rows_the_two_frames_draw() {
        let g = Geom::new(1264, 1680);

        // The sheet is the Advanced sheet's dialog, to the pixel.
        let d = g.dialog();
        assert_eq!((d.x, d.y, d.right(), d.bottom()), (25, 25, 1239, 1655));

        // Page 1: three rows, two hairlines, and then four more under the
        // second band. ROUND 6: the fourth row used to be the two-cell button
        // control; it is the Refresh chooser now and the control is on page
        // two, at the foot of it. DEVIATIONS 546.
        assert_eq!(g.set_row(0, 0), Rect { x: 100, y: 319, w: 1055, h: 101 });
        assert_eq!(g.set_row(0, 1), Rect { x: 100, y: 420, w: 1055, h: 102 });
        assert_eq!(g.set_row(0, 2), Rect { x: 100, y: 522, w: 1055, h: 102 });
        assert_eq!(g.set_row_rule(0, 0).unwrap().y, 419);
        assert_eq!(g.set_row_rule(0, 1).unwrap().y, 521);
        assert_eq!(g.set_row_rule(0, 2), None, "the note runs on under the third");
        // The labels' own cap tops, which the frame has at 357, 459 and 561.
        assert_eq!(g.set_label_cap_top(0, 0), 357);
        assert_eq!(g.set_label_cap_top(0, 1), 458);
        assert_eq!(g.set_label_cap_top(0, 2), 560);
        // The chevron on the two chooser rows: ink 1090 to 1129, 13 tall.
        let chevron = g.set_chevron(0, 0);
        assert_eq!((chevron.x, chevron.right(), chevron.h), (1089, 1129, 13));
        // The checkbox on the third: 38 px square ending 97 px inside the row.
        let check = g.set_check(0, 2);
        assert_eq!((check.x, check.y, check.w, check.h), (1020, 552, 38, 38));

        // The PAGE APPEARANCE band's four rows, at the frame's own offsets
        // under it: 47, 148, 250 and 352 from a band top, which is what
        // fb-120625 draws at 319, 420, 522 and 624 under a band at 272.
        assert_eq!(g.set_band(0, 1).y, 753);
        for (i, top, h) in [(3usize, 800usize, 101usize), (4, 901, 102),
                            (5, 1003, 102), (6, 1105, 101)] {
            assert_eq!(g.set_row(0, i), Rect { x: 100, y: top, w: 1055, h },
                "the appearance band's row {i}");
        }
        assert_eq!(g.set_row(0, 3).y, g.set_band(0, 1).bottom(),
            "the first row of a band starts where the band ends");
        assert_eq!(g.set_row_rule(0, 3).unwrap().y, 900);
        assert_eq!(g.set_row_rule(0, 4).unwrap().y, 1002);
        assert_eq!(g.set_row_rule(0, 5).unwrap().y, 1104);
        assert_eq!(g.set_row_rule(0, 6), None, "the last row of a page has none");
        assert!(g.set_row(0, 6).bottom() < SET_P3_FLOOR);

        // The two grey bands, which are the Advanced sheet's own band.
        assert_eq!(g.set_band(0, 0), Rect { x: 100, y: 272, w: 1055, h: 47 });
    }

    /// ROUND 6: the bands kept their insides when they moved.
    ///
    /// Every offset this file now places a band's contents at is the two
    /// frames' own measurement of that band, and this is where the two are
    /// held together: the numbers on the right are `fb-120604`'s and
    /// `fb-120625`'s absolutes, and the left is what the constants produce.
    #[test]
    fn the_bands_keep_their_own_measured_insides() {
        // PAGE APPEARANCE, measured in the frame under a band at 272.
        for (i, framed) in [(0usize, 319usize), (1, 420), (2, 522), (3, 624)] {
            assert_eq!(272 + SET_BAND_ROW_OFF[i], framed, "appearance row {i}");
        }
        for (i, framed) in [(0usize, 419usize), (1, 521), (2, 623)] {
            assert_eq!(272 + SET_BAND_RULE_OFF[i], framed, "appearance rule {i}");
        }
        // ONSCREEN CONTROLS, measured in the frame under a band at 725.
        assert_eq!(725 + SET_ONSCREEN_NOTE_OFF, 804, "the note above the drawings");
        assert_eq!(725 + SET_ONSCREEN_CELLS_OFF, 917, "the four drawings");
        assert_eq!(725 + SET_ONSCREEN_CELLS_RULE_OFF, 1132, "the rule under them");
        for (i, framed) in [(0usize, 1133usize), (1, 1233), (2, 1333)] {
            assert_eq!(725 + SET_ONSCREEN_ROW_OFF[i], framed, "onscreen row {i}");
        }
        for (i, framed) in [(0usize, 1232usize), (1, 1332)] {
            assert_eq!(725 + SET_ONSCREEN_RULE_OFF[i], framed, "onscreen rule {i}");
        }
        // BUTTON CONTROLS. The drawing and the control keep their SIZES and
        // the band keeps its header; the two gaps are what tightened, from 79
        // and 69 to 31 and 27, in the proportion the frame drew them in.
        assert_eq!(SET_DEVICE_W, 317);
        assert_eq!(SET_DEVICE_H, 358);
        assert_eq!(SET_SEG_W, 984);
        assert_eq!(SET_SEG_H, 90);
        assert_eq!(SET_DEVICE_FROM_BAND - SET_BAND_H, 31, "the paper under the band");
        assert_eq!(SET_SEG_FROM_DEVICE, 27, "the paper under the drawing");
        assert_eq!(31 + 27, 58, "what 553 px of page leaves the two gaps");
        // And the whole band lands on the floor exactly, which is what makes
        // the two numbers above the page's arithmetic rather than a choice.
        let g = Geom::new(1264, 1680);
        assert_eq!(g.set_band(1, 1).y, 980);
        assert_eq!(g.set_segment().bottom(), SET_P3_FLOOR);
        assert_eq!(SET_P3_FLOOR - g.set_band(1, 1).y, 553);
        // The drawing's own insides moved with it and nothing else.
        assert_eq!(SET_DEVICE_Y, 1058);
        assert_eq!(SET_SCREEN_Y - SET_DEVICE_Y, 895 - 879);
        assert_eq!(SET_KEY_Y[0] - SET_DEVICE_Y, 986 - 879);
        assert_eq!(SET_KEY_Y[1] - SET_DEVICE_Y, 1086 - 879);
        assert_eq!(SET_PAGE_RULE_Y - SET_DEVICE_Y, 1015 - 879);
        assert_eq!(SET_KEY_LABEL_CAP[0] - SET_DEVICE_Y, 992 - 879);
        assert_eq!(SET_KEY_LABEL_CAP[1] - SET_DEVICE_Y, 1103 - 879);
        // And the reMarkable 1's third label, which no frame draws: the
        // offset it has always had, moved with the band and not re-chosen.
        assert_eq!(SET_HOME_LABEL_CAP - SET_DEVICE_Y, 271);
    }

    /// And page 2: the ONSCREEN CONTROLS band at the top of it and the BUTTON
    /// CONTROLS band at the foot, which is round 6's arrangement.
    ///
    /// Every measurement inside each band is still `fb-120625`'s and
    /// `fb-120604`'s; what moved is where each band starts.
    #[test]
    fn the_second_settings_page_carries_the_drawings_and_the_buttons_under_them() {
        let g = Geom::new(1264, 1680);

        // The ONSCREEN CONTROLS band is the page's first, at the first band
        // row every page uses.
        assert_eq!(g.set_band(1, 0), Rect { x: 100, y: 272, w: 1055, h: 47 });
        assert_eq!(SET_ZONES_NOTE_CAP_TOP, 351, "the note 79 px under its band");

        // The four drawings: 150 by 200 on a 264 px pitch from x 157, 192 px
        // under their band as the frame draws them.
        for (i, x) in [(0usize, 157usize), (1, 421), (2, 685), (3, 949)] {
            let cell = g.set_cell(i);
            assert_eq!((cell.x, cell.y, cell.w, cell.h), (x, 464, 150, 200));
        }
        // The device rectangle inside one: 132 by 182 at a 9 px inset, which is
        // what the frame measures at x 430 to 561 in the second drawing.
        let device = g.set_cell_device(1);
        assert_eq!((device.x, device.right(), device.w, device.h), (430, 562, 132, 182));
        assert_eq!(device.y, 473);
        // And the paper inside that, 128 across, which is where the dividers
        // at 50 and 99 are measured from.
        assert_eq!(g.set_cell_interior(1).w, 128);
        assert_eq!(g.set_cell_interior(1).x, 432);
        // The whole band, and its own rule.
        let band = g.set_cells_band();
        assert_eq!((band.x, band.right(), band.y, band.h), (157, 1099, 464, 200));
        assert_eq!(g.set_row(1, 0), band, "the first row IS the four drawings");
        assert_eq!(g.set_row_rule(1, 0).unwrap().y, 679);

        // The three rows under them at their own 100 px pitch.
        for (i, top) in [(1usize, 680usize), (2, 780), (3, 880)] {
            assert_eq!(g.set_row(1, i).y, top);
            assert_eq!(g.set_row(1, i).h, 100);
        }
        assert_eq!(g.set_row_rule(1, 1).unwrap().y, 779);
        assert_eq!(g.set_row_rule(1, 2).unwrap().y, 879);
        assert_eq!(g.set_row_rule(1, 3), None,
            "the BUTTON CONTROLS band's own black row closes the third");

        // And the BUTTON CONTROLS band where that row ends, with the two-cell
        // control as the page's last row.
        assert_eq!(g.set_band(1, 1).y, g.set_row(1, 3).bottom());
        assert_eq!(g.set_band(1, 1).y, 980);
        let seg = g.set_segment();
        assert_eq!((seg.x, seg.y, seg.w, seg.h), (136, 1443, 984, 90));
        assert_eq!(g.set_row(1, 4), seg, "the last row IS the control");
        assert_eq!(g.set_segment_cell(0).w, 497);
        assert_eq!(g.set_segment_cell(1).w, 487, "stock's own two, not two halves");
        assert_eq!(g.set_segment_cell(1).x, 633);
        assert_eq!(g.set_segment_cell(1).right(), seg.right());
        assert_eq!(g.set_row_rule(1, 4), None, "a control is not a ruled row");
        // It clears the floor the dictionary pages stop at, which is what the
        // whole band had to fit above.
        assert!(seg.bottom() <= SET_P3_FLOOR, "{} against {SET_P3_FLOOR}", seg.bottom());
        assert!(seg.bottom() < SET_SCROLL_BOTTOM);

        // The three rows' own caps, 38 px into their rows as on every page.
        assert_eq!(g.set_label_cap_top(1, 1), 718);
        assert_eq!(g.set_label_cap_top(1, 3), 918);
    }

    /// ROUND 54: the Dictionaries page, which is this sheet's own idiom
    /// repeated rather than a measurement, and which has to STOP.
    #[test]
    fn a_dictionary_page_is_the_sheets_own_row_and_it_clears_the_track() {
        let g = Geom::new(1264, 1680);
        // Its band is page 1's and page 2's band, at their own row.
        let band = g.set_band(SET_DICT_PAGE, 0);
        assert_eq!(band.y, 272);
        assert_eq!((band.x, band.right()), (100, 1155), "the sheet's own column");
        assert_eq!(band.h, SET_BAND_H);

        // Its first row is page 2's first row, and every row after it is one
        // pitch on with a hairline along its foot.
        let first = g.set_row(SET_DICT_PAGE, 0);
        assert_eq!((first.x, first.y, first.h), (100, 319, 101));
        assert!(first.y >= band.bottom(), "the first row clears the band");
        let mut last_bottom = first.bottom();
        for i in 1..SET_P3_ROWS {
            let row = g.set_row(SET_DICT_PAGE, i);
            assert_eq!(row.y, last_bottom, "row {i} does not follow the one above it");
            assert_eq!(row.h, SET_P3_ROW_H);
            let rule = g.set_row_rule(SET_DICT_PAGE, i - 1).expect("every row is ruled");
            assert_eq!(rule.y, row.y - 1, "the rule closes row {}", i - 1);
            // And the switch is inside the row it belongs to.
            let check = g.set_check(SET_DICT_PAGE, i);
            assert!(check.right() <= row.right());
            assert!(check.y >= row.y && check.bottom() <= row.bottom());
            last_bottom = row.bottom();
        }

        // The page STOPS clear of the scroll track and well inside the
        // dialog, which is the only measured thing on it.
        let last = g.set_row(SET_DICT_PAGE, SET_P3_ROWS - 1);
        assert!(last.bottom() <= SET_P3_FLOOR, "{} against {SET_P3_FLOOR}", last.bottom());
        assert!(last.bottom() < SET_SCROLL_BOTTOM, "a row over the track's foot");
        assert!(last.bottom() < g.dialog().bottom());
        // And one more row would not fit, which is what makes the count the
        // page's own rather than a number somebody liked.
        assert!(last.bottom() + SET_P3_PITCH > SET_P3_FLOOR);

        // The second and every later dictionary page is the same page.
        assert_eq!(g.set_row(SET_DICT_PAGE + 3, 2), g.set_row(SET_DICT_PAGE, 2));
        assert_eq!(g.set_band(SET_DICT_PAGE + 3, 0), band);
    }

    /// The chooser menu, against `fb-120817`: the box, its four rows and its
    /// three separators, all of them exact.
    #[test]
    fn the_chooser_menu_is_the_footer_menu_fb_120817_draws() {
        let g = Geom::new(1264, 1680);
        // The Footer row is page 1's second, and its menu offers four values.
        let box_ = g.set_menu(0, 1, 4);
        assert_eq!((box_.x, box_.right(), box_.w), (716, 1227, 511));
        assert_eq!((box_.y, box_.h), (435, 383));
        assert_eq!(box_.bottom(), 818);
        // Its three separators land on the frame's own rows.
        for (i, y) in [(0usize, 535usize), (1, 626), (2, 717)] {
            assert_eq!(g.set_menu_rule(box_, i).y, y, "separator {i}");
        }
        // A separator is inset 12 px from the interior at each end.
        let rule = g.set_menu_rule(box_, 0);
        assert_eq!((rule.x, rule.right()), (731, 1212));
        // The four rows, and the first one's own cap top at 480.
        assert_eq!(g.set_menu_row(box_, 0).y, 444);
        // 482 and not 480: see SET_MENU_CAP_FROM_ROW. What lands on the
        // frame's own 480 is the first inked row of the italic.
        assert_eq!(g.set_menu_row(box_, 0).y + SET_MENU_CAP_FROM_ROW, 482);
        // The last row ends at 808 and the interior at 814, which is the
        // seven pixels of pad the frame's own separators imply.
        assert_eq!(g.set_menu_row(box_, 3).bottom(), 808);
        assert_eq!(box_.bottom() - 3 - g.set_menu_row(box_, 3).bottom(), 7);

        // The Refresh row offers eleven, which is the longest menu on either
        // page, and it still fits inside the dialog. It is page one's fourth
        // row since round 6, under the PAGE APPEARANCE band.
        let long = g.set_menu(0, 3, 11);
        assert_eq!(long.h, 2 * 3 + 11 * 91 + 13);
        assert!(long.bottom() < g.dialog().bottom(), "{} {}", long.bottom(), g.dialog().bottom());
        assert!(long.y >= g.dialog().y);
    }

    /// The overflow menu is the rotate menu's own box, and the details sheet
    /// is the sheet shell with a cover block over its tabs.
    #[test]
    fn the_overflow_menu_and_the_details_sheet_sit_where_they_are_measured() {
        let g = Geom::new(1264, 1680);

        // The same component as the rotate menu, at the ellipsis instead.
        let more = g.more_menu();
        assert_eq!((more.w, more.h), (396, 290));
        assert_eq!(more.y, 162, "four pixels under the bar's hairline");
        assert_eq!(more.right(), 1254, "pushed inside the ten pixel screen inset");
        assert_eq!(g.more_row(0).y, more.y + 3);
        assert_eq!(g.more_row(2).bottom(), more.bottom() - 3);
        // Three rows and no two of them overlap.
        for i in 0..2 {
            assert!(g.more_row(i).bottom() <= g.more_row(i + 1).y);
        }

        // The details sheet, against fb-113900.
        assert_eq!(g.det_cover(), Rect { x: 81, y: 140, w: 285, h: 377 });
        assert_eq!(g.det_read(), Rect { x: 393, y: 271, w: 248, h: 80 });
        assert_eq!(g.det_more().w, 56);
        // The rule under the tabs runs the sheet's own content column.
        let rule = g.det_rule();
        // right() is exclusive, so the ink runs 72 to 1191 as the frame has
        // it and the rectangle ends at 1192.
        assert_eq!((rule.x, rule.right(), rule.y), (72, 1192, 861));
        // The selected tab's underline starts at the column's left edge.
        assert_eq!(g.det_tab_underline(0).x, 72);
        assert_eq!(g.det_tab_underline(0).y, 855);
        // And the second tab is clear of the first.
        assert!(g.det_tab(1).x > g.det_tab(0).right());
        assert_eq!(g.det_tab(1).x, 72 + 127 + 28 + 31);
    }

    /// The statistics sheet is designed at this reader's own measured idioms,
    /// and what is asserted is that it stays inside the sheet it is drawn in.
    #[test]
    fn the_statistics_sheet_fits_inside_its_own_dialog() {
        let g = Geom::new(1264, 1680);
        let (l, r) = g.sheet_column();
        let d = g.dialog();
        // The three-up row: three equal cells across the column, in order.
        let cells: Vec<Rect> = (0..3).map(|i| g.stat_cell(i)).collect();
        assert_eq!(cells[0].x, l);
        for i in 0..2 {
            assert_eq!(cells[i].right(), cells[i + 1].x, "cell {i} and the next do not meet");
        }
        assert!(cells[2].right() <= r);
        // The band and the two cells beside the donut.
        assert_eq!(g.stat_band().x, l);
        assert_eq!(g.stat_band().right(), r);
        assert!(g.stat_all_cell(1).right() <= r);
        assert!(g.stat_all_cell(0).x > STAT_DONUT_X + STAT_DONUT_D);
        // And the whole of it is inside the dialog.
        assert!(g.stat_all_cell(0).bottom() < d.bottom());
        assert!(STAT_COVER_Y > d.y);
    }

    /// The note card, reader round 12, against the two frames it is composed
    /// from.
    #[test]
    fn the_note_card_stands_on_the_dictionary_panel_and_the_details_sheet() {
        let g = Geom::new(1264, 1680);
        // Its edges are the dictionary panel's, which is the only box stock
        // draws against the foot of a page.
        let one = g.notecard(1);
        assert_eq!(one.x, DICT_X);
        assert_eq!(one.right(), 1264 - DICT_FROM_RIGHT);
        assert_eq!(one.bottom(), DICT_Y + DICT_H, "the same air under it as fb-114806");

        // IT GROWS WITH ITS CONTENT AND STOPS AT A THIRD OF THE PAGE.
        let two = g.notecard(2);
        assert_eq!(two.h, one.h + NOTECARD_LINE_H);
        assert_eq!(two.bottom(), one.bottom(), "it grows upwards, off the foot");
        let full = g.notecard(g.notecard_lines());
        assert!(full.h <= 1680 / NOTECARD_MAX_SHARE, "{}", full.h);
        assert_eq!(g.notecard(999), full, "more lines than fit is still one card");
        assert_eq!(g.notecard(0), one, "a card with nothing in it still has a line");

        // Nine lines on this panel, which is what a third holds at the details
        // sheet's own pitch.
        assert_eq!(g.notecard_lines(), 9);

        // The body sits inside the card, the rule closes it, and the foot is
        // the room under the rule.
        let body = g.notecard_body(9);
        let rule = g.notecard_rule(9);
        let foot = g.notecard_foot(9);
        assert!(body.y > full.y);
        assert!(body.bottom() <= rule.y);
        assert_eq!(rule.h, 1);
        assert_eq!(rule.bottom(), foot.y);
        assert_eq!(foot.bottom(), full.bottom());
        assert_eq!(body.h / NOTECARD_LINE_H, 9);
        // The words start where the dictionary panel's headword does.
        assert_eq!(body.x, DICT_HEAD_X);
        assert_eq!(g.notecard_column().w, full.w - 2 * NOTECARD_TEXT_INSET);

        // The scrollbar is the list's own idiom, inside the body's rows.
        let track = g.notecard_track(9);
        assert_eq!(track.w, SCROLL_TRACK_W);
        assert_eq!(track.y, body.y);
        let first = g.notecard_scroll(9, 0, 3);
        let last = g.notecard_scroll(9, 2, 3);
        assert_eq!(first.y, track.y);
        assert!(last.y > first.y);
        assert!(last.bottom() <= track.bottom());
        assert_eq!(g.notecard_scroll(9, 9, 3).y, last.y, "a page past the end is the last");
    }

    /// And in landscape, where the panel is 1680 by 1264 and everything
    /// anchored to an edge follows that edge (round 4's rule).
    #[test]
    fn the_note_card_follows_the_edges_it_is_anchored_to() {
        let g = Geom::new(1680, 1264);
        let card = g.notecard(g.notecard_lines());
        assert_eq!(card.x, DICT_X);
        assert_eq!(card.right(), 1680 - DICT_FROM_RIGHT);
        assert_eq!(card.bottom(), 1264 - NOTECARD_FROM_BOTTOM);
        assert!(card.h <= 1264 / NOTECARD_MAX_SHARE);
        // A shorter surface holds fewer lines and still holds one.
        assert!(g.notecard_lines() < Geom::new(1264, 1680).notecard_lines());
        assert!(g.notecard_lines() >= 1);
        assert_eq!(Geom::new(200, 200).notecard_lines(), 1);
    }
}
