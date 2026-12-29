//! Reader typography: publisher styles by default, explicit user choices above them.
//!
//! # The policy, which is the point of the round
//!
//! Nickel matching is not a rendering requirement. A control the reader has
//! never touched is `None`, and a
//! `None` control does not override the book: embedded styles and embedded
//! fonts are on, and what the book asks for is what the book gets. A control
//! the reader HAS touched holds a value, that value is written through the
//! shim's own setter, and it is remembered for this book. So a book that
//! specifies its own margins keeps them until the Margins slider moves, which
//! is independent of any other reading system's defaults.
//!
//! An untouched face uses the installed family only as a fallback. It must
//! not inject a body/paragraph font override. A named face explicitly chosen
//! by the user still overrides prose; Publisher Default removes that override.
//!
//! # What `None` means at the engine, control by control
//!
//! Four of the seven have no "unset" at the engine at all, and pretending
//! otherwise would be this file lying about what the device does. So each one
//! says which it is:
//!
//! | Control | `None` at the engine |
//! | --- | --- |
//! | Font Face | `cre_set_font_face` supplies an installed fallback with its override flag OFF. Only an explicitly chosen named face enables the body/paragraph rule. |
//! | Font Size | `cre_set_font_size` IS called, at [`SIZE_BASE_STEP`]. crengine's font size is the ROOT size and every book's own CSS size is a percentage of it, so there is no publisher font size to leave alone. |
//! | Line Spacing | `cre_set_line_spacing` IS called, at [`SPACING_BASE_STEP`]. It multiplies line heights, including explicit publisher values. The untouched setting is therefore 100%, not a fallback leading of 169%. |
//! | Margins | `cre_set_margins` IS called, with round 4's own measured page box. It is the PAGE box and not a CSS margin: the chrome's pockets are laid out on it, so it can never go unset. A book's own CSS margins apply inside it. |
//! | Vertical | `cre_set_margins` again, and it is the top and the bottom of the same call (round 56). `Kobo` is stock's own box and is what an untouched control gets; `Compact` pulls the box up to the two bands. There is no publisher's value to leave alone, for the Margins row's reason. |
//! | Justification | `cre_set_justify` is called with the shim's third value, which appends no `text-align` rule at all, so the format's stylesheet and the book's own CSS decide. That is stock's `Off`. Either of the other two values overrides the book. |
//! | Weight | `cre_set_font_weight` is NOT called, so the engine's own base weight of 400 stands. |
//! | Sharpness | `cre_set_font_gamma` is NOT called, so the engine's own gamma of 1.00 stands. Weight and sharpness are ONE control: see [`Weight`]. |
//!
//! # Persistence, and which record wins
//!
//! Two records, and the precedence is one sentence: **a per-book value wins; a
//! per-book `None` falls through to the device record; a device `None` is the
//! base above.** The per-book record is a sidecar beside the position file
//! (`libra2-ui/src/store.rs`), the device record is five keys in `reader.conf`
//! (`libra2-ui/src/conf.rs`), and a control the reader moves is written to BOTH -
//! so a reader who likes one size gets it in the next book they open, and a
//! book that needed something else keeps its own.
//!
//! # Why this file imports one neighbour
//!
//! `libra2-ui/src/zones.rs`'s reason, with round 56's one exception:
//! `geom::Vertical` is the vertical box a book is set in, and the file that
//! measures the box is the file that should spell its two values. `geom.rs` is
//! already in the pure set, so `libra2-reader/tests/reader-pure.rs` still walks every
//! mapping below with no `reader` feature, no engine and no panel.

use crate::geom::Vertical;

// ---------------------------------------------------------------------------
// Font Size

/// How many steps the Font Size slider has.
pub const SIZE_STEPS: u32 = 24;

/// The smallest size, in pixels of the panel, and the step between two.
///
/// 38 px at 300 dpi is 3.2 mm, about 9.1 pt; the top of the range, step 23, is
/// 107 px, about 25.7 pt. Both ends are chosen and neither is measured: one
/// frame carries one thumb position and cannot give a range.
pub const SIZE_MIN_PX: u32 = 38;
pub const SIZE_STEP_PX: u32 = 3;

/// The step a book gets when nobody has chosen one, and it is MEASURED.
///
/// `fb-120401` is stock's own Aa panel over stock's own page, and the two
/// halves of that frame agree:
///
/// - the body's capital `T` in `They` runs rows 821 to 866 and the `P` in
///   `Pennsylvania` rows 961 to 1006, so stock's cap height is 46 px. At Noto's
///   cap of 0.714 em that is a face of 64.4 px, and step 9 is 65 px, whose cap
///   comes out at 46.4.
/// - the Font Size thumb's centre is at x 739 on a track running 483 to 1112,
///   which is 40.7 % of the travel. Step 9 of 23 is 39.1 %, one third of one
///   step away.
///
/// So the size a book opens at is stock's own size to within half a pixel of
/// cap height, and it retires round 3's 24 px (which was 2.0 mm, about 5.8 pt,
/// and which round 4's guess list names as the number a photograph would
/// settle).
pub const SIZE_BASE_STEP: u32 = 9;

/// The face size, in pixels, for one step of the Font Size slider.
pub fn size_px(step: u32) -> u32 {
    SIZE_MIN_PX + SIZE_STEP_PX * step.min(SIZE_STEPS - 1)
}

// ---------------------------------------------------------------------------
// Line Spacing

pub const SPACING_STEPS: u32 = 21;

/// Legacy grid origin. Steps 1 through 20 retain their persisted meaning.
/// Step zero is now exactly neutral, rather than rounding CSS leading down
/// to 99%. Nothing migrates or resets a saved spacing choice.
pub const SPACING_MIN_PERCENT: u32 = 99;
pub const SPACING_STEP_PERCENT: u32 = 10;

/// Preserve authored line heights until the reader asks for extra spacing.
/// LVDocView::setDefaultInterlineSpace is a document-wide multiplier, NOT
/// a fallback for missing CSS. The old Nickel-derived 169% default inflated
/// even line-height:1.1 chapter headings, splitting otherwise fitting openers.
pub const SPACING_BASE_STEP: u32 = 0;

pub fn spacing_percent(step: u32) -> u32 {
    if step == 0 {
        100
    } else {
        SPACING_MIN_PERCENT + SPACING_STEP_PERCENT * step.min(SPACING_STEPS - 1)
    }
}

// ---------------------------------------------------------------------------
// Margins

pub const MARGIN_STEPS: u32 = 9;

/// The step that IS round 4's measured page box, and the one a book gets when
/// nobody has chosen one.
///
/// The slider adds or takes 24 px a side per step from the box `fb-114501` and
/// `fb-114418` measure, so step 3 is 96 px on the left and 92 on the right,
/// exactly as those two frames have it, and the range runs 24 to 216 on the
/// left. That the middle of the range should be the measured box is a choice;
/// that step 3 is the middle is arithmetic; and the frame agrees with both,
/// because stock's Margins thumb sits at x 725 of the 483 to 1112 track, which
/// is 38.5 % of the travel where 3 of 8 is 37.5 %.
pub const MARGIN_BASE_STEP: u32 = 3;
pub const MARGIN_STEP_PX: i32 = 24;

/// How much this step adds to each side margin, which is negative below the
/// base step.
pub fn margin_extra(step: u32) -> i32 {
    (step.min(MARGIN_STEPS - 1) as i32 - MARGIN_BASE_STEP as i32) * MARGIN_STEP_PX
}

// ---------------------------------------------------------------------------
// Justification

/// The three cells of the segmented control, in the order `fb-120401` draws
/// them: `Off`, ragged right, flush both.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Justify {
    /// The publisher's. The reader appends no `text-align` of its own, so the
    /// format's own stylesheet and the book's CSS decide.
    ///
    /// It is stock's own word and stock's own default: `docs/reader-survey/photos.md`
    /// 4.3 reads it off `screen_007`, where `Off` is selected and the page is
    /// nonetheless fully justified, because the publisher justifies.
    Off,
    Left,
    Full,
}

impl Justify {
    pub const ALL: [Justify; 3] = [Justify::Off, Justify::Left, Justify::Full];

    pub fn as_str(self) -> &'static str {
        match self {
            Justify::Off => "off",
            Justify::Left => "left",
            Justify::Full => "full",
        }
    }

    pub fn parse(v: &str) -> Option<Justify> {
        match v.trim() {
            "off" => Some(Justify::Off),
            "left" => Some(Justify::Left),
            "full" => Some(Justify::Full),
            _ => None,
        }
    }

    /// What the shim's `cre_set_justify` is told: `None` is its third value,
    /// which appends no `text-align` rule at all and leaves the publisher's
    /// alignment standing.
    ///
    /// THE SETTER IS ALWAYS CALLED, which is reader round 6's change and is
    /// the difference between a control and a one-way switch: round 5 simply
    /// skipped the call for `Off`, so a reader who chose Left and then chose
    /// Off kept Left for the rest of the book. The shim takes a negative value
    /// for "put the book's own back" and this is what hands it over.
    pub fn setter(self) -> Option<bool> {
        match self {
            Justify::Off => None,
            Justify::Left => Some(false),
            Justify::Full => Some(true),
        }
    }
}

// ---------------------------------------------------------------------------
// Weight, which is Advanced's one slider and the engine's two values

pub const WEIGHT_STEPS: u32 = 9;

/// The step that is the engine's own: base weight 400 and gamma 1.00.
pub const WEIGHT_BASE_STEP: u32 = 4;

/// The gamma each step asks for, in hundredths.
///
/// EVERY ONE OF THESE IS AN ENTRY IN CRENGINE'S OWN TABLE, which has 48 levels
/// running 0.30 to 4.00 with index 15 at 1.00 (`lvgammatbl.c`). `SetGamma`
/// snaps to the nearest, so a value between two levels is not refused, it is
/// rounded - and a table of exact entries is what makes the mapping in this
/// file the mapping the engine performs.
///
/// UNDER 1.00 IS DARKER. The correction is applied to the glyph's coverage
/// bitmap, so a gamma below one raises the low coverages and the page reads
/// heavier. That is why the table runs downwards as the weight runs up: one
/// control, one direction, "the weight and sharpness of the currently selected
/// font face" in Kobo's own sentence on `fb-120449`.
pub const WEIGHT_GAMMA: [u32; WEIGHT_STEPS as usize] =
    [130, 120, 115, 110, 100, 90, 85, 80, 70];

/// The base weight each step asks for: 300 to 500 in 25s, with 400 in the
/// middle.
pub fn weight_of(step: u32) -> u32 {
    300 + 25 * step.min(WEIGHT_STEPS - 1)
}

pub fn gamma_of(step: u32) -> u32 {
    WEIGHT_GAMMA[step.min(WEIGHT_STEPS - 1) as usize]
}

// ---------------------------------------------------------------------------
// the record

/// Which face a book is set in.
///
/// `Publisher` is the first row of the font list and the value the dropdown
/// shows when nothing has been chosen. It is not "no face": see the table at
/// the head of this file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Face {
    Publisher,
    Named(String),
}

impl Face {
    /// The words the dropdown and the list row carry.
    pub fn label(&self) -> &str {
        match self {
            Face::Publisher => PUBLISHER_DEFAULT,
            Face::Named(name) => name,
        }
    }

    pub fn parse(v: &str) -> Option<Face> {
        let v = v.trim();
        match v {
            "" => None,
            "publisher" => Some(Face::Publisher),
            other => Some(Face::Named(other.to_string())),
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Face::Publisher => "publisher",
            Face::Named(name) => name,
        }
    }

    /// The face a row of the font list names.
    ///
    /// `Publisher Default` is the first row and it is a FACE rather than an
    /// absence: see the table at the head of this file. Both lists that draw
    /// those rows - the Aa panel's and the Advanced sheet's - come through
    /// here, so a pick means the same thing in both places.
    pub fn of_row(label: &str) -> Face {
        if label == PUBLISHER_DEFAULT {
            Face::Publisher
        } else {
            Face::Named(label.to_string())
        }
    }
}

/// The first row of the font list, and the words the dropdown shows for it.
/// Stock's own (IMG_2504, `fb-120401`).
pub const PUBLISHER_DEFAULT: &str = "Publisher Default";

/// One reader's typography, with an `Option` per control.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Typography {
    pub face: Option<Face>,
    pub size: Option<u32>,
    pub spacing: Option<u32>,
    pub margins: Option<u32>,
    pub justify: Option<Justify>,
    pub weight: Option<u32>,
    /// The top and bottom box, round 56. `None` is stock's own.
    pub vertical: Option<Vertical>,
}

/// Which control a change is about, so one route can set, clear and persist
/// any of them without six copies of the same three lines.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Control {
    Face,
    Size,
    Spacing,
    Margins,
    Justify,
    Weight,
    /// The Margins sheet's own top and bottom choice (round 56). It is a
    /// control of this record like the other six: written to both files, kept
    /// per book, and cleared by the long press.
    Vertical,
}

impl Control {
    pub const ALL: [Control; 7] = [
        Control::Face,
        Control::Size,
        Control::Spacing,
        Control::Margins,
        Control::Justify,
        Control::Weight,
        Control::Vertical,
    ];

    /// The key this control takes in both records.
    pub fn key(self) -> &'static str {
        match self {
            Control::Face => "font-face",
            Control::Size => "font-size",
            Control::Spacing => "line-spacing",
            Control::Margins => "margins",
            Control::Justify => "justification",
            Control::Weight => "weight",
            Control::Vertical => "vertical",
        }
    }

    /// The label the panel draws beside it, stock's own words off `fb-120401`
    /// and `fb-120449`.
    pub fn label(self) -> &'static str {
        match self {
            Control::Face => "Font Face:",
            Control::Size => "Font Size:",
            Control::Spacing => "Line Spacing:",
            Control::Margins => "Margins:",
            Control::Justify => "Justification:",
            Control::Weight => "Weight:",
            Control::Vertical => "Top and bottom:",
        }
    }

    /// How many steps this control's slider has, or `None` for the two that
    /// are not sliders.
    pub fn steps(self) -> Option<u32> {
        match self {
            Control::Size => Some(SIZE_STEPS),
            Control::Spacing => Some(SPACING_STEPS),
            Control::Margins => Some(MARGIN_STEPS),
            Control::Weight => Some(WEIGHT_STEPS),
            Control::Face | Control::Justify | Control::Vertical => None,
        }
    }

    /// The step this control falls back to when neither record names one.
    pub fn base_step(self) -> u32 {
        match self {
            Control::Size => SIZE_BASE_STEP,
            Control::Spacing => SPACING_BASE_STEP,
            Control::Margins => MARGIN_BASE_STEP,
            Control::Weight => WEIGHT_BASE_STEP,
            Control::Face | Control::Justify | Control::Vertical => 0,
        }
    }
}

impl Typography {
    /// Is this control untouched?
    pub fn untouched(&self, which: Control) -> bool {
        match which {
            Control::Face => self.face.is_none(),
            Control::Size => self.size.is_none(),
            Control::Spacing => self.spacing.is_none(),
            Control::Margins => self.margins.is_none(),
            Control::Justify => self.justify.is_none(),
            Control::Weight => self.weight.is_none(),
            Control::Vertical => self.vertical.is_none(),
        }
    }

    /// A slider's step, or `None` when this control has never been touched.
    pub fn step(&self, which: Control) -> Option<u32> {
        match which {
            Control::Size => self.size,
            Control::Spacing => self.spacing,
            Control::Margins => self.margins,
            Control::Weight => self.weight,
            Control::Face | Control::Justify | Control::Vertical => None,
        }
    }

    /// Put a slider's step in, which is what a touched control does.
    pub fn set_step(&mut self, which: Control, step: u32) {
        let step = match which.steps() {
            Some(n) => step.min(n - 1),
            None => return,
        };
        match which {
            Control::Size => self.size = Some(step),
            Control::Spacing => self.spacing = Some(step),
            Control::Margins => self.margins = Some(step),
            Control::Weight => self.weight = Some(step),
            Control::Face | Control::Justify | Control::Vertical => {}
        }
    }

    /// Put one control back to untouched, which is what `Revert` and the long
    /// press on the `Aa` icon do.
    pub fn clear(&mut self, which: Control) {
        match which {
            Control::Face => self.face = None,
            Control::Size => self.size = None,
            Control::Spacing => self.spacing = None,
            Control::Margins => self.margins = None,
            Control::Justify => self.justify = None,
            Control::Weight => self.weight = None,
            Control::Vertical => self.vertical = None,
        }
    }

    /// Put all six back, which is the long press.
    pub fn clear_all(&mut self) {
        *self = Typography::default();
    }

    /// Has anything been touched at all?
    pub fn touched_any(&self) -> bool {
        Control::ALL.iter().any(|c| !self.untouched(*c))
    }

    /// Take this record's own value where it has one, and the other's
    /// otherwise. This is the precedence rule, and it is written once.
    pub fn over(&self, under: &Typography) -> Typography {
        Typography {
            face: self.face.clone().or_else(|| under.face.clone()),
            size: self.size.or(under.size),
            spacing: self.spacing.or(under.spacing),
            margins: self.margins.or(under.margins),
            justify: self.justify.or(under.justify),
            weight: self.weight.or(under.weight),
            vertical: self.vertical.or(under.vertical),
        }
    }

    /// Every key that is set, in the flat `KEY=value` idiom the launcher's
    /// preferences use. A control that is untouched writes no line at all,
    /// because an absent key IS untouched.
    pub fn render(&self) -> String {
        let mut out = String::new();
        if let Some(face) = &self.face {
            out.push_str(&format!("{}={}\n", Control::Face.key(), face.as_str()));
        }
        for (which, step) in [
            (Control::Size, self.size),
            (Control::Spacing, self.spacing),
            (Control::Margins, self.margins),
            (Control::Weight, self.weight),
        ] {
            if let Some(step) = step {
                out.push_str(&format!("{}={step}\n", which.key()));
            }
        }
        if let Some(j) = self.justify {
            out.push_str(&format!("{}={}\n", Control::Justify.key(), j.as_str()));
        }
        if let Some(v) = self.vertical {
            out.push_str(&format!("{}={}\n", Control::Vertical.key(), v.as_str()));
        }
        out
    }

    /// Read one key back, from either record.
    ///
    /// A value this build does not understand is REPORTED and then left
    /// untouched rather than quietly becoming a number, which is `prefs.rs`'s
    /// rule and `conf.rs`'s.
    pub fn take(&mut self, key: &str, value: &str, where_: &str) {
        let step = |v: &str| -> Option<u32> { v.trim().parse::<u32>().ok() };
        let complain = |what: &str| {
            say!("libra2-reader: {where_}: {key}={value:?} is not {what} - ignoring it");
        };
        match key {
            k if k == Control::Face.key() => self.face = Face::parse(value),
            k if k == Control::Size.key() => match step(value) {
                Some(s) if s < SIZE_STEPS => self.size = Some(s),
                _ => complain(&format!("a font size step, 0 to {}", SIZE_STEPS - 1)),
            },
            k if k == Control::Spacing.key() => match step(value) {
                Some(s) if s < SPACING_STEPS => self.spacing = Some(s),
                _ => complain(&format!("a line spacing step, 0 to {}", SPACING_STEPS - 1)),
            },
            k if k == Control::Margins.key() => match step(value) {
                Some(s) if s < MARGIN_STEPS => self.margins = Some(s),
                _ => complain(&format!("a margins step, 0 to {}", MARGIN_STEPS - 1)),
            },
            k if k == Control::Weight.key() => match step(value) {
                Some(s) if s < WEIGHT_STEPS => self.weight = Some(s),
                _ => complain(&format!("a weight step, 0 to {}", WEIGHT_STEPS - 1)),
            },
            k if k == Control::Justify.key() => match Justify::parse(value) {
                Some(j) => self.justify = Some(j),
                None => complain("one of off, left, full"),
            },
            k if k == Control::Vertical.key() => match Vertical::parse(value) {
                Some(v) => self.vertical = Some(v),
                None => complain("one of kobo, compact"),
            },
            _ => {}
        }
    }

    /// Everything the engine is told, with this record over `device` over the
    /// base.
    ///
    /// `fallback` is the family `libra2-reader/src/fonts.rs` picked out of the font
    /// directory, which is the face `Publisher Default` means.
    pub fn resolve(&self, device: &Typography, fallback: &str) -> Applied {
        let t = self.over(device);
        let face = match &t.face {
            Some(Face::Named(name)) => name.clone(),
            Some(Face::Publisher) | None => fallback.to_string(),
        };
        // Merely supplying a fallback is not permission to replace the book's fonts.
        let face_chosen = matches!(t.face, Some(Face::Named(_)));
        let size_step = t.size.unwrap_or(SIZE_BASE_STEP);
        let spacing_step = t.spacing.unwrap_or(SPACING_BASE_STEP);
        let margin_step = t.margins.unwrap_or(MARGIN_BASE_STEP);
        Applied {
            face,
            face_chosen,
            font_px: size_px(size_step),
            spacing_percent: spacing_percent(spacing_step),
            margin_extra: margin_extra(margin_step),
            vertical: t.vertical.unwrap_or_default(),
            justify: t.justify.unwrap_or(Justify::Off).setter(),
            weight: t.weight.map(|s| (weight_of(s), gamma_of(s))),
        }
    }

    /// The step each slider draws its thumb at, with the same precedence.
    pub fn shown_step(&self, device: &Typography, which: Control) -> u32 {
        self.step(which).or(device.step(which)).unwrap_or(which.base_step())
    }

    /// The face the dropdown shows and the list ticks, with the same
    /// precedence.
    ///
    /// The fallback family is not a user-selected override.
    pub fn shown_face(&self, device: &Typography, _fallback: &str) -> Face {
        self.face
            .clone()
            .or_else(|| device.face.clone())
            .unwrap_or(Face::Publisher)
    }

    /// The cell the segmented control shows selected, with the same
    /// precedence.
    pub fn shown_justify(&self, device: &Typography) -> Justify {
        self.justify.or(device.justify).unwrap_or(Justify::Off)
    }

    /// The cell the Margins sheet shows selected, with the same precedence
    /// (round 56). An untouched control is stock's own box.
    pub fn shown_vertical(&self, device: &Typography) -> Vertical {
        self.vertical.or(device.vertical).unwrap_or_default()
    }
}

/// What the engine is actually told, once the two records and the base have
/// been folded together.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Applied {
    /// A family name, always: the chosen one, or the fallback that
    /// `Publisher Default` means.
    pub face: String,
    /// Whether that name is the BODY FACE, which is what the shim's own
    /// override flag takes: true appends `body, p { font-family: "<face>"
    /// !important }` and so beats a book's own rule on its paragraphs, false
    /// is only what the book falls back to where it names none.
    ///
    /// False for untouched controls and Publisher Default, true only for a
    /// named family the user explicitly selected.
    pub face_chosen: bool,
    pub font_px: u32,
    pub spacing_percent: u32,
    /// Added to each side of round 4's measured page box, and negative below
    /// the base step.
    pub margin_extra: i32,
    /// Which vertical box the top and the bottom come from (round 56). The
    /// two bands decide the rest of it: see `libra2-ui/src/geom.rs`'s
    /// `Geom::box_head` and `Geom::box_foot`.
    pub vertical: Vertical,
    /// `None` means `cre_set_justify` is not called at all.
    pub justify: Option<bool>,
    /// `(base weight, gamma in hundredths)`, or `None` for neither setter.
    pub weight: Option<(u32, u32)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_untouched_record_overrides_nothing() {
        let t = Typography::default();
        for c in Control::ALL {
            assert!(t.untouched(c), "{c:?}");
        }
        assert!(!t.touched_any());
        assert_eq!(t.render(), "", "an untouched record writes no line at all");

        // And what the engine is told is the base, which is a face, a size, a
        // spacing and a page box, and NEITHER of the two settings the engine
        // has an unset for.
        let a = t.resolve(&Typography::default(), "Noto Serif");
        assert_eq!(a.face, "Noto Serif");
        assert_eq!(a.font_px, 65);
        assert_eq!(a.spacing_percent, 100);
        assert_eq!(a.margin_extra, 0);
        assert_eq!(a.vertical, Vertical::Kobo, "round 56: stock's own box, top and bottom");
        assert_eq!(a.justify, None, "no text-align rule of ours: the publisher's");
        assert_eq!(a.weight, None, "the engine's own 400 and 1.00");
        assert!(!a.face_chosen, "an untouched face must not inject a publisher override");
    }

    #[test]
    fn saved_spacing_and_face_choices_survive_the_publisher_default_change() {
        let empty = Typography::default();
        assert_eq!(empty.resolve(&empty, "Gelasio").spacing_percent, 100);
        for step in 1..SPACING_STEPS {
            let mut device = Typography::default();
            device.take("line-spacing", &step.to_string(), "test");
            device.take("font-face", "Literata", "test");
            let applied = empty.resolve(&device, "Gelasio");
            assert_eq!(applied.spacing_percent, 99 + step * 10);
            assert!(applied.face_chosen);
            assert_eq!(applied.face, "Literata");
            assert_eq!(empty.shown_face(&device, "Gelasio"), Face::Named("Literata".into()));
            let mut book = Typography::default();
            book.take("font-face", "publisher", "test");
            assert!(!book.resolve(&device, "Gelasio").face_chosen);
            book.set_step(Control::Spacing, 0);
            assert_eq!(book.resolve(&device, "Gelasio").spacing_percent, 100);
        }
    }

    #[test]
    fn a_touched_control_writes_its_value_and_is_remembered() {
        let mut t = Typography::default();
        t.set_step(Control::Size, 14);
        assert!(!t.untouched(Control::Size));
        assert!(t.untouched(Control::Spacing), "and only that one");
        assert_eq!(t.render(), "font-size=14\n");

        // Read back out of its own rendering, which is the round trip the two
        // files rest on.
        let mut back = Typography::default();
        for line in t.render().lines() {
            let (k, v) = line.split_once('=').unwrap();
            back.take(k, v, "a test");
        }
        assert_eq!(back, t);

        let a = t.resolve(&Typography::default(), "Noto Serif");
        assert_eq!(a.font_px, size_px(14));
        assert_eq!(a.font_px, 80);
    }

    #[test]
    fn revert_clears_one_and_the_long_press_clears_all() {
        let mut t = Typography::default();
        t.face = Some(Face::Named("Noto Sans".to_string()));
        t.set_step(Control::Size, 20);
        t.set_step(Control::Weight, 7);
        t.justify = Some(Justify::Left);
        assert!(t.touched_any());

        // Revert, which is the Advanced dialog's own three.
        for c in [Control::Face, Control::Size, Control::Weight] {
            t.clear(c);
        }
        assert!(t.untouched(Control::Face));
        assert!(t.untouched(Control::Size));
        assert!(t.untouched(Control::Weight));
        assert_eq!(t.justify, Some(Justify::Left), "and it leaves the panel's own alone");

        t.clear_all();
        assert_eq!(t, Typography::default());
        assert!(!t.touched_any());
    }

    /// THE ADVANCED SHEET'S DRAFT, which is what round 10c's list picks into:
    /// a face chosen there changes nothing until Apply, Revert discards it,
    /// and Apply is a copy of the draft over the book and the device.
    #[test]
    fn the_sheets_draft_face_is_nothing_until_apply() {
        // `Publisher Default` is the first row and it is a face rather than an
        // absence, which is the one thing both lists have to agree about.
        assert_eq!(Face::of_row(PUBLISHER_DEFAULT), Face::Publisher);
        assert_eq!(Face::of_row("Zilla Slab"), Face::Named("Zilla Slab".to_string()));

        let device = Typography::default();
        let mut book = Typography::default();
        book.face = Some(Face::Named("Literata".to_string()));

        // The sheet opens on a copy of the book's record, and the list picks
        // into THAT.
        let mut draft = book.clone();
        draft.face = Some(Face::of_row("Zilla Slab"));
        // The face the device reads in, which is what an untouched control
        // shows since round 44.
        const SHIPPED: &str = "Gelasio";
        assert_eq!(
            draft.shown_face(&device, SHIPPED).label(),
            "Zilla Slab",
            "the sheet's own box and its tick follow the draft"
        );
        assert_eq!(
            book.shown_face(&device, SHIPPED).label(),
            "Literata",
            "and the book is untouched until Apply"
        );

        // Revert falls through to the device choice, or Publisher Default.
        let mut reverted = draft.clone();
        reverted.clear(Control::Face);
        assert_eq!(reverted.shown_face(&device, SHIPPED), Face::Publisher);
        assert_eq!(
            book.shown_face(&device, SHIPPED).label(),
            "Literata",
            "and still not the book's"
        );

        // APPLY is the draft becoming both records, which is the sheet's own
        // arm in libra2-reader/src/app.rs written out here as the record it leaves.
        book = draft.clone();
        let mut device_after = device.clone();
        device_after.face = draft.face.clone();
        assert_eq!(book.shown_face(&device_after, SHIPPED).label(), "Zilla Slab");
        assert_eq!(
            Typography::default().shown_face(&device_after, SHIPPED).label(),
            "Zilla Slab",
            "and the next book opens on it, which is the device half of the precedence"
        );
    }

    /// THE PRECEDENCE, in one test: a book's own wins, a book's `None` falls
    /// through to the device, and a device `None` is the base.
    #[test]
    fn a_book_wins_then_the_device_then_the_base() {
        let mut device = Typography::default();
        device.set_step(Control::Size, 3);
        device.set_step(Control::Spacing, 11);

        let mut book = Typography::default();
        book.set_step(Control::Size, 18);

        let a = book.resolve(&device, "Noto Serif");
        assert_eq!(a.font_px, size_px(18), "the book's own size wins");
        assert_eq!(a.spacing_percent, spacing_percent(11), "the device's spacing falls through");
        assert_eq!(a.margin_extra, 0, "and nothing names the margins, so the base stands");

        // The thumb is drawn at the same three.
        assert_eq!(book.shown_step(&device, Control::Size), 18);
        assert_eq!(book.shown_step(&device, Control::Spacing), 11);
        assert_eq!(book.shown_step(&device, Control::Margins), MARGIN_BASE_STEP);

        // A SECOND BOOK STARTS FROM THE DEVICE RECORD, which is the other half
        // of the acceptance.
        let fresh = Typography::default();
        let b = fresh.resolve(&device, "Noto Serif");
        assert_eq!(b.font_px, size_px(3));
        assert_eq!(b.spacing_percent, spacing_percent(11));
    }

    /// Every mapping, end to end, at both ends and in the middle.
    #[test]
    fn the_slider_mappings_are_the_ones_the_item_records() {
        assert_eq!(size_px(0), 38);
        assert_eq!(size_px(SIZE_BASE_STEP), 65);
        assert_eq!(size_px(SIZE_STEPS - 1), 107);
        // Monotone, and never a repeat: a step that changed nothing would be a
        // slider position a reader cannot tell from its neighbour.
        for s in 1..SIZE_STEPS {
            assert!(size_px(s) > size_px(s - 1));
        }

        assert_eq!(spacing_percent(0), 100);
        // The default must not multiply the publisher's line heights.
        assert_eq!(spacing_percent(SPACING_BASE_STEP), 100);
        assert_eq!(spacing_percent(SPACING_STEPS - 1), 299);
        for s in 1..SPACING_STEPS {
            assert!(spacing_percent(s) > spacing_percent(s - 1));
        }

        assert_eq!(margin_extra(0), -72);
        assert_eq!(margin_extra(MARGIN_BASE_STEP), 0);
        assert_eq!(margin_extra(MARGIN_STEPS - 1), 120);
        assert_eq!(96 + margin_extra(MARGIN_STEPS - 1), 216, "the widest side margin");
        // 96 - 72 is 24 px, which is the narrowest side margin this offers.
        assert_eq!(96 + margin_extra(0), 24);

        assert_eq!(weight_of(0), 300);
        assert_eq!(weight_of(WEIGHT_BASE_STEP), 400);
        assert_eq!(weight_of(WEIGHT_STEPS - 1), 500);
        assert_eq!(gamma_of(WEIGHT_BASE_STEP), 100, "the middle step is no correction");
        // Gamma runs DOWN as weight runs up, because under 1.00 is darker.
        for s in 1..WEIGHT_STEPS {
            assert!(gamma_of(s) < gamma_of(s - 1), "step {s}");
        }
        // And every one of the nine is a level crengine's own table carries.
        const TABLE: [u32; 48] = [
            30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 85, 90, 95, 98, 100, 102, 105, 110, 115,
            120, 125, 130, 135, 140, 145, 150, 160, 170, 180, 190, 200, 210, 220, 230, 240, 250,
            260, 270, 280, 290, 300, 310, 320, 340, 360, 380, 400,
        ];
        for s in 0..WEIGHT_STEPS {
            assert!(TABLE.contains(&gamma_of(s)), "gamma {} is not a level", gamma_of(s));
        }

        // A step past the end is clamped rather than panicking: these are read
        // out of a file somebody can edit.
        assert_eq!(size_px(9999), size_px(SIZE_STEPS - 1));
        assert_eq!(gamma_of(9999), gamma_of(WEIGHT_STEPS - 1));
    }

    /// The one control whose `None` really is "do not call the setter".
    /// ROUND 56: the vertical box is a control of this record like the six
    /// before it, so it is written to both files, kept per book, and cleared
    /// by the long press.
    #[test]
    fn the_vertical_box_is_kept_per_book_and_falls_through_to_the_device() {
        // Untouched is stock's own box, and writes no line at all.
        let untouched = Typography::default();
        assert!(untouched.untouched(Control::Vertical));
        assert_eq!(untouched.render(), "");
        assert_eq!(untouched.shown_vertical(&Typography::default()), Vertical::Kobo);

        // A book set to Compact keeps it, and the file round trips.
        let mut book = Typography::default();
        book.vertical = Some(Vertical::Compact);
        assert_eq!(book.render(), "vertical=compact\n");
        let mut back = Typography::default();
        back.take("vertical", "compact", "a test");
        assert_eq!(back, book);
        assert_eq!(book.resolve(&Typography::default(), "x").vertical, Vertical::Compact);

        // A device set to Compact reaches a book that says nothing, and a book
        // that says Kobo keeps Kobo over it. That is the precedence rule, on
        // this control like every other.
        let mut device = Typography::default();
        device.vertical = Some(Vertical::Compact);
        assert_eq!(untouched.shown_vertical(&device), Vertical::Compact);
        assert_eq!(untouched.resolve(&device, "x").vertical, Vertical::Compact);
        let mut kobo = Typography::default();
        kobo.vertical = Some(Vertical::Kobo);
        assert_eq!(kobo.shown_vertical(&device), Vertical::Kobo);
        assert_eq!(kobo.resolve(&device, "x").vertical, Vertical::Kobo);

        // A word this build does not know leaves the control untouched rather
        // than quietly becoming a box.
        let mut odd = Typography::default();
        odd.take("vertical", "tall", "a test");
        assert!(odd.untouched(Control::Vertical));

        // The long press clears it with the rest.
        let mut all = book.clone();
        all.set_step(Control::Size, 12);
        assert!(all.touched_any());
        all.clear_all();
        assert_eq!(all, Typography::default());

        // It has no slider, which is what makes it a pair of cells.
        assert_eq!(Control::Vertical.steps(), None);
        assert_eq!(Control::Vertical.key(), "vertical");
    }

    #[test]
    fn justification_off_is_the_publishers_and_writes_no_rule() {
        assert_eq!(Justify::Off.setter(), None);
        assert_eq!(Justify::Left.setter(), Some(false));
        assert_eq!(Justify::Full.setter(), Some(true));
        // Untouched and explicitly Off reach the engine the same way, and they
        // differ only in what a change to the DEVICE record does to them.
        let untouched = Typography::default();
        let mut chosen = Typography::default();
        chosen.justify = Some(Justify::Off);
        let mut device = Typography::default();
        device.justify = Some(Justify::Full);
        assert_eq!(untouched.resolve(&device, "x").justify, Some(true));
        assert_eq!(chosen.resolve(&device, "x").justify, None);
        // And the round trip.
        for j in Justify::ALL {
            assert_eq!(Justify::parse(j.as_str()), Some(j));
        }
        assert_eq!(Justify::parse("sideways"), None);
    }

    #[test]
    fn publisher_default_names_the_fallback_and_never_overrides() {
        let mut t = Typography::default();
        t.face = Some(Face::Publisher);
        let a = t.resolve(&Typography::default(), "Noto Serif");
        assert_eq!(a.face, "Noto Serif");
        assert!(
            !a.face_chosen,
            "Publisher Default is the ONE row that appends no rule, which is what makes it \
             the way back to the book's own faces"
        );
        assert_eq!(t.render(), "font-face=publisher\n");
        assert_eq!(Face::parse("publisher"), Some(Face::Publisher));
        assert_eq!(Face::parse(""), None, "an empty value is untouched");

        t.face = Some(Face::Named("Noto Sans".to_string()));
        let a = t.resolve(&Typography::default(), "Noto Serif");
        assert_eq!(a.face, "Noto Sans");
        assert!(a.face_chosen, "a face off the list is the body face and beats the book's own");
        assert_eq!(t.render(), "font-face=Noto Sans\n");
        assert_eq!(Face::parse("Noto Sans"), Some(Face::Named("Noto Sans".to_string())));

        // The words the panel draws.
        assert_eq!(Face::Publisher.label(), "Publisher Default");
        assert_eq!(Face::Named("Georgia".to_string()).label(), "Georgia");
    }

    #[test]
    fn publisher_fonts_are_default_and_named_user_faces_still_override() {
        const SHIPPED: &str = "Gelasio";
        let base = Typography::default();

        // Nothing chosen and explicit Publisher Default have the same policy.
        let untouched = Typography::default();
        let a = untouched.resolve(&base, SHIPPED);
        assert_eq!(a.face, SHIPPED);
        assert!(!a.face_chosen, "the shim must not append a body face rule for this");
        assert_eq!(untouched.shown_face(&base, SHIPPED).label(), PUBLISHER_DEFAULT);

        // THE FIRST ROW gives the book its own faces back everywhere, and it
        // is the only answer that appends no rule at all.
        let mut publisher = Typography::default();
        publisher.face = Some(Face::Publisher);
        let a = publisher.resolve(&base, SHIPPED);
        assert_eq!(a.face, SHIPPED, "still the fallback where the book names none");
        assert!(!a.face_chosen);
        assert_eq!(publisher.shown_face(&base, SHIPPED).label(), PUBLISHER_DEFAULT);
        assert_eq!(publisher.render(), "font-face=publisher\n", "and reader.conf says so");

        // A FAMILY OFF THE LIST is the body face too, with that family in the
        // rule: one policy for both, which is why the row that is not it can
        // be the one way back.
        let mut named = Typography::default();
        named.face = Some(Face::Named("Literata".to_string()));
        let a = named.resolve(&base, SHIPPED);
        assert_eq!(a.face, "Literata");
        assert!(a.face_chosen);
        assert_eq!(named.shown_face(&base, SHIPPED).label(), "Literata");

        // AND THE THREE ARE THE THREE ROWS OF THE LIST. Picking the first row
        // is `Publisher`, picking any other is that family, and there is no
        // fourth answer.
        assert_eq!(Face::of_row(PUBLISHER_DEFAULT), Face::Publisher);
        assert_eq!(Face::of_row(SHIPPED), Face::Named(SHIPPED.to_string()));
        assert_eq!(Face::parse("publisher"), Some(Face::Publisher));
        assert_eq!(Face::parse(SHIPPED), Some(Face::Named(SHIPPED.to_string())));
    }

    #[test]
    fn a_hand_edited_record_is_reported_and_the_control_stays_untouched() {
        let mut t = Typography::default();
        t.take("font-size", "99", "a test");
        assert!(t.untouched(Control::Size), "99 is past the end of the slider");
        t.take("font-size", "twelve", "a test");
        assert!(t.untouched(Control::Size));
        t.take("justification", "middle", "a test");
        assert!(t.untouched(Control::Justify));
        // A key from a later build is ignored whole.
        t.take("hyphenation", "off", "a test");
        assert_eq!(t, Typography::default());
        // And the last valid one still takes.
        t.take("margins", "8", "a test");
        assert_eq!(t.margins, Some(8));
    }

    /// Every control has a key, a label and a distinct one of each.
    ///
    /// SIX ON THE PANEL AND A SEVENTH BEHIND THE MARGINS LABEL (round 56). The
    /// Aa panel still draws six controls and no more, which is stock's own
    /// restraint and the reason the panel compares against `fb-120401` pixel
    /// for pixel; the vertical box is a control of this RECORD, kept and
    /// resolved the same way, drawn on a sheet of its own.
    #[test]
    fn the_seven_controls_are_seven_and_six_of_them_are_the_panel() {
        assert_eq!(Control::ALL.len(), 7);
        let mut keys: Vec<&str> = Control::ALL.iter().map(|c| c.key()).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), 7);
        let mut labels: Vec<&str> = Control::ALL.iter().map(|c| c.label()).collect();
        labels.sort_unstable();
        labels.dedup();
        assert_eq!(labels.len(), 7);
        // Four sliders and three that are not.
        assert_eq!(Control::ALL.iter().filter(|c| c.steps().is_some()).count(), 4);
        assert_eq!(Control::Face.steps(), None);
        assert_eq!(Control::Justify.steps(), None);
        assert_eq!(Control::Vertical.steps(), None);
    }
}
