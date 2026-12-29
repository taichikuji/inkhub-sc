//! The words in the bands, and the three settings that choose them.
//!
//! Stock's Reading settings page 1 (`fb-120604`) has three rows: a **Header**,
//! a **Footer** and **Show book progress bar**. The first two each choose from
//! four values, and the footer's menu is photographed (`fb-120817`): *Pages
//! left in book*, *Percent of book read*, *Time remaining in book*, *Off*. The
//! header's menu is not, and the row shows *Pages left in chapter*, so the
//! same four with the chapter as their subject.
//!
//! # What this round draws and what it does not
//!
//! [`Value::Pages`] and [`Value::Off`] are measured: `fb-114418` is the frame
//! for both bands at the shipping defaults, and `fb-120134` is the cover page,
//! where the footer keeps the title and drops the fraction.
//!
//! [`Value::Percent`] is COMPOSED FROM THE MENU'S OWN WORDING and is not in
//! any frame in the set. It reads `SUBJECT · N%`, which is the same shape the
//! measured value has with the fraction replaced. That is said here rather
//! than presented as a measurement.
//!
//! [`Value::TimeRemaining`] drew NOTHING from round 4 to round 7, and the
//! reason was written down here rather than hidden: there was no
//! reading-speed record on this device to divide a page count by, and
//! inventing minutes from a page count is the sort of plausible number this
//! project refuses to put on the glass.
//!
//! **Reader round 8 makes the record.** `libra2-ui/src/speed.rs` counts pages and
//! the seconds between them, per book and per device, and the band divides one
//! into the other. The refusal is kept where it still applies: a book and a
//! device that have between them read too little to divide by leave the band
//! EMPTY, exactly as round 4 left it, rather than putting up an estimate made
//! of one page turn.
//!
//! # Why this file imports one neighbour
//!
//! `libra2-ui/src/zones.rs`'s reason, with the exception round 8 makes:
//! `speed::Speed` is what `Time remaining` divides, and a second copy of the
//! arithmetic in this file would be a second thing to keep right. `speed.rs`
//! is already in the pure set, so every sentence below is still checked by the
//! crate's ordinary `cargo test`.

use crate::speed::Speed;

/// What one band is set to. Nickel's four values, in Nickel's order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Value {
    /// Pages left: `CHAPTER 10 · 2 OF 7` in the header, `REGIME CHANGE · 109
    /// OF 501` in the footer. Stock's shipping setting for both.
    Pages,
    Percent,
    TimeRemaining,
    Off,
}

impl Value {
    pub fn as_str(self) -> &'static str {
        match self {
            Value::Pages => "pages",
            Value::Percent => "percent",
            Value::TimeRemaining => "time",
            Value::Off => "off",
        }
    }

    /// Parse a `reader.conf` value. An unknown word is REPORTED and read as
    /// the default rather than quietly becoming it, which is `prefs.rs`'s own
    /// rule for a file a reader can edit by hand.
    pub fn parse(v: &str, key: &str, default: Value) -> Value {
        match v.trim() {
            "pages" => Value::Pages,
            "percent" => Value::Percent,
            "time" => Value::TimeRemaining,
            "off" => Value::Off,
            other => {
                say!(
                    "libra2-reader: reader.conf: {key}={other:?} is not one of pages, \
                     percent, time, off - using {}",
                    default.as_str()
                );
                default
            }
        }
    }

    /// Does this value ever put anything on the glass?
    ///
    /// `Off` never does. `TimeRemaining` does when the reading-speed record
    /// has enough in it to divide by and does not when it has not, which is
    /// [`time_left`]'s answer rather than this one.
    pub fn draws(self) -> bool {
        !matches!(self, Value::Off)
    }
}

/// What a band knows about where the reader is.
///
/// One struct for both bands, because both are the same sentence about a
/// different subject: a name, a position and a length.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Where {
    /// The book's title, as the book gives it.
    pub title: String,
    /// The chapter's own name, or empty on a page that is in no chapter.
    pub chapter: String,
    /// The page in the book, counting from one, and the book's length.
    pub page: usize,
    pub pages: usize,
    /// The page in the chapter and the chapter's length. Zero for both means
    /// the engine could not say, which is what the cover page is.
    pub chapter_page: usize,
    pub chapter_pages: usize,
    /// Is this the book's cover?
    pub cover: bool,
}

impl Where {
    /// The integer percentage of the book, which is the number the progress
    /// bar and `face.conf` share.
    ///
    /// Truncated rather than rounded, and that is measured: page 109 of 501 is
    /// 21.76 % and both `fb-114418`'s bar and the library tile in `screen_001`
    /// say 21.
    pub fn percent(&self) -> u32 {
        if self.pages == 0 || self.cover {
            return 0;
        }
        ((self.page.min(self.pages) * 100) / self.pages) as u32
    }
}

/// The header band's text, or empty for a band that draws nothing.
///
/// `COVER · 1 OF 2` on the cover page (`fb-120134`) comes out of this without
/// a special case: the cover's own "chapter" is the word stock uses, and the
/// engine's chapter position for it is 1 of 2.
pub fn header(v: Value, w: &Where, speed: &Speed) -> String {
    if !v.draws() {
        return String::new();
    }
    let subject = if w.chapter.is_empty() { w.title.as_str() } else { w.chapter.as_str() };
    match v {
        Value::Pages if w.chapter_pages > 0 => {
            caps(&format!("{subject} · {} of {}", w.chapter_page, w.chapter_pages))
        }
        // A book whose chapters the engine cannot count still has a book, and
        // stock's own settings page says so in words: "some books cannot
        // display chapter progress and book progress is used instead"
        // (IMG_2506). So the header falls back to the book's fraction rather
        // than emptying.
        Value::Pages => caps(&format!("{subject} · {} of {}", w.page, w.pages)),
        Value::Percent => caps(&format!("{subject} · {}%", w.percent())),
        // THE HEADER IS ABOUT THE CHAPTER, so its estimate is the chapter's:
        // stock's own menu row reads `Time remaining in chapter` for this band
        // and `Time remaining in book` for the one below (fb-120817 has the
        // second word for word). A book the engine cannot chapter falls back
        // to the book's own count, exactly as `Pages` does above.
        Value::TimeRemaining => {
            let left = if w.chapter_pages > 0 {
                w.chapter_pages.saturating_sub(w.chapter_page)
            } else {
                w.pages.saturating_sub(w.page)
            };
            match time_left(speed, left) {
                Some(words) => caps(&format!("{subject} · {words}")),
                None => String::new(),
            }
        }
        Value::Off => String::new(),
    }
}

/// How long is left, in the words the two bands use, or nothing at all.
///
/// `None` is round 4's refusal kept: a record with too little in it to divide
/// by leaves the band empty rather than putting up a number nobody measured.
/// `libra2-ui/src/speed.rs` owns both the bound and the wording.
pub fn time_left(speed: &Speed, pages_left: usize) -> Option<String> {
    speed.minutes_for(pages_left as u64).map(crate::speed::remaining)
}

/// The footer band's text, or empty for a band that draws nothing.
///
/// THE COVER PAGE KEEPS THE TITLE AND DROPS THE FRACTION, which is measured:
/// `fb-120134`'s footer is `REGIME CHANGE` and nothing else, where the same
/// band on page 109 is `REGIME CHANGE · 109 OF 501`.
pub fn footer(v: Value, w: &Where, speed: &Speed) -> String {
    if !v.draws() {
        return String::new();
    }
    if w.cover {
        return caps(&w.title);
    }
    match v {
        Value::Pages => caps(&format!("{} · {} of {}", w.title, w.page, w.pages)),
        Value::Percent => caps(&format!("{} · {}%", w.title, w.percent())),
        Value::TimeRemaining => match time_left(speed, w.pages.saturating_sub(w.page)) {
            Some(words) => caps(&format!("{} · {words}", w.title)),
            None => String::new(),
        },
        Value::Off => String::new(),
    }
}

/// A publisher reference replaces only the book page-count footer. Preserve
/// its exact label, including Roman numerals, and never invent an "of N" total.
/// Chapter counts, percentages, time estimates and the slider stay screen-based.
pub fn publisher_footer(v: Value, w: &Where, speed: &Speed, label: Option<&str>) -> String {
    if v == Value::Pages && !w.cover {
        if let Some(label) = label.filter(|s| !s.trim().is_empty()) {
            return format!("{} · Publisher page {}", caps(&w.title), label);
        }
    }
    footer(v, w, speed)
}

/// The progress line in the footer with the bars shown.
///
/// `PAGE 109 OF 501` at the shipping setting (`fb-114501`), and the footer
/// setting's own sentence when it is set to something else, which is what
/// `screen_007` shows: the Aa panel is over the page and the line under it
/// reads `REGIME CHANGE · 25 OF 501`.
pub fn progress_line(v: Value, w: &Where, speed: &Speed) -> String {
    match v {
        Value::Pages if !w.cover => caps(&format!("page {} of {}", w.page, w.pages)),
        // The cover has no page number to name, so the line is the title, the
        // same way the band under it is.
        Value::Pages => caps(&format!("page {} of {}", w.page.max(1), w.pages.max(1))),
        Value::Percent => caps(&format!("{} · {}%", w.title, w.percent())),
        // THE LINE OVER THE SLIDER ALWAYS SAYS SOMETHING, which is measured:
        // `fb-114501` has `PAGE 109 OF 501` there and `screen_007` has the
        // footer's own sentence, and no frame in the set has it empty. So a
        // Time remaining with no record behind it falls back to the fraction
        // rather than leaving a bare slider with nothing over it.
        Value::TimeRemaining => match time_left(speed, w.pages.saturating_sub(w.page)) {
            Some(words) => caps(&format!("{} · {words}", w.title)),
            None => caps(&format!("page {} of {}", w.page.max(1), w.pages.max(1))),
        },
        Value::Off => caps(&format!("page {} of {}", w.page.max(1), w.pages.max(1))),
    }
}

/// The chapter's name for the footer's bottom row, as `fb-114501` draws it:
/// `Chapter 10`, upright, in the semibold sans.
///
/// A page in no chapter says `Cover`, which is what `fb-120253` shows on page
/// 2 of the book.
pub fn chapter_row(w: &Where) -> String {
    if w.chapter.is_empty() {
        "Cover".to_string()
    } else {
        w.chapter.clone()
    }
}

/// The label on the top bar's Back control.
///
/// `LIBRA2_OPEN_FROM` is the launcher's word for where the book was opened
/// from (`docs/apps.md`). `library` is My Library, and anything else - `home`,
/// an empty variable, a word from a later launcher - is Home, because Home is
/// where the launcher lands when it cannot say better.
pub fn origin_label(from: &str) -> &'static str {
    if from.trim() == "library" {
        "Back to My Books"
    } else {
        "Back to Home"
    }
}

/// Is the slider's `|<` end drawn in the light grey?
///
/// THE ONE PLACE STOCK GREYS A CONTROL, and it is a fact rather than a
/// preference: `fb-120253` is page 1 of 501 and `fb-120231` is page 2, and the
/// `|<` glyph is light grey in both while every other control on the glass is
/// full ink. The house rule ("nothing is greyed out") was read off a set that
/// happened to contain no disabled control (`docs/reader-survey/photos.md`
/// 4.3), and this is the fact the rule now has to be argued against. Drawn as
/// stock draws it.
///
/// Two pages and not one, which is what both frames say: the glyph is still
/// grey on page 2. So the rule is "there is no page before this one worth
/// going back to", and page 1 and page 2 are both that.
pub fn start_end_is_grey(page: usize) -> bool {
    page <= 2
}

/// The other end. Never grey in any frame in the set, including `fb-120134`,
/// where the book is two pages long and the reader is on the first of them.
pub fn end_end_is_grey(_page: usize, _pages: usize) -> bool {
    false
}

/// `Back to page 109`, the affordance a jump leaves on the left of the
/// progress line (IMG_2498, `screen_010`).
pub fn back_to_page(page: usize) -> String {
    format!("Back to page {page}")
}

/// Stock's caps, which are the real thing and not a font trick.
///
/// The bands are set in letterspaced capitals and the SOURCE is mixed case, so
/// the text is uppercased here rather than in the .slint: Slint has no
/// text-transform, and a band that relied on the reader typing a title in
/// capitals would draw a lowercase title on a device where the book decides.
fn caps(s: &str) -> String {
    s.to_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame every band value below is checked against.
    fn page_109() -> Where {
        Where {
            title: "Regime Change".to_string(),
            chapter: "Chapter 10".to_string(),
            page: 109,
            pages: 501,
            chapter_page: 2,
            chapter_pages: 7,
            cover: false,
        }
    }

    #[test]
    fn publisher_labels_are_not_ordinals_or_screen_page_units() {
        let w = page_109();
        let speed = Speed::default();
        for label in ["iii", "123", "A-3"] {
            assert_eq!(publisher_footer(Value::Pages, &w, &speed, Some(label)),
                format!("REGIME CHANGE · Publisher page {label}"));
        }
        for mode in [Value::Percent, Value::TimeRemaining, Value::Off] {
            assert_eq!(publisher_footer(mode, &w, &speed, Some("iii")), footer(mode, &w, &speed));
        }
        assert_eq!(publisher_footer(Value::Pages, &w, &speed, None), footer(Value::Pages, &w, &speed));
        assert_eq!(publisher_footer(Value::Pages, &w, &speed, Some("  ")), footer(Value::Pages, &w, &speed));
        assert_eq!(progress_line(Value::Pages, &w, &speed), "PAGE 109 OF 501");
        assert_eq!(header(Value::Pages, &w, &speed), "CHAPTER 10 · 2 OF 7");
        let mut cover = w.clone();
        cover.cover = true;
        assert_eq!(publisher_footer(Value::Pages, &cover, &speed, Some("iii")), "REGIME CHANGE");
    }

    fn cover() -> Where {
        Where {
            title: "Regime Change".to_string(),
            chapter: "Cover".to_string(),
            page: 1,
            pages: 2,
            chapter_page: 1,
            chapter_pages: 2,
            cover: true,
        }
    }

    #[test]
    fn the_two_bands_are_the_sentences_fb_114418_carries() {
        let w = page_109();
        let none = Speed::default();
        assert_eq!(header(Value::Pages, &w, &none), "CHAPTER 10 · 2 OF 7");
        assert_eq!(footer(Value::Pages, &w, &none), "REGIME CHANGE · 109 OF 501");
        assert_eq!(progress_line(Value::Pages, &w, &none), "PAGE 109 OF 501");
    }

    #[test]
    fn the_cover_page_is_fb_120134() {
        let w = cover();
        let none = Speed::default();
        // The header names the cover and its fraction.
        assert_eq!(header(Value::Pages, &w, &none), "COVER · 1 OF 2");
        // The footer keeps the title and drops the fraction.
        assert_eq!(footer(Value::Pages, &w, &none), "REGIME CHANGE");
        // And the bar's fill is nothing at all.
        assert_eq!(w.percent(), 0);
    }

    #[test]
    fn off_draws_nothing_and_neither_does_a_record_too_short_to_divide() {
        let w = page_109();
        let none = Speed::default();
        // Off is silent whatever the record says.
        assert_eq!(header(Value::Off, &w, &none), "");
        assert_eq!(footer(Value::Off, &w, &none), "");
        assert!(!Value::Off.draws());
        // And Time remaining is silent while there is nothing to divide by,
        // which is round 4's refusal kept exactly where it still applies.
        assert_eq!(header(Value::TimeRemaining, &w, &none), "");
        assert_eq!(footer(Value::TimeRemaining, &w, &none), "");
        assert_eq!(time_left(&none, 392), None);
        for v in [Value::Pages, Value::Percent, Value::TimeRemaining] {
            assert!(v.draws());
        }
    }

    /// Reader round 8: the fourth value of both bands, made real.
    #[test]
    fn time_remaining_is_the_record_divided_into_what_is_left() {
        let w = page_109();
        // A minute a page.
        let speed = Speed { pages: 100, seconds: 6000, sessions: 8, finished: false };
        // The header is about the CHAPTER: 7 pages, on the second, so five
        // left and five minutes.
        assert_eq!(header(Value::TimeRemaining, &w, &speed), "CHAPTER 10 · 5 MINS LEFT");
        // The footer is about the BOOK: 501 pages, on 109, so 392 left, which
        // is six and a half hours.
        assert_eq!(
            footer(Value::TimeRemaining, &w, &speed),
            "REGIME CHANGE · 6 HRS 32 MINS LEFT"
        );
        // And the line over the slider says the same thing.
        assert_eq!(
            progress_line(Value::TimeRemaining, &w, &speed),
            "REGIME CHANGE · 6 HRS 32 MINS LEFT"
        );
        // A book whose chapters the engine cannot count falls back to the
        // book's own count for the header too, exactly as Pages does.
        let mut w = page_109();
        w.chapter_pages = 0;
        w.chapter_page = 0;
        assert_eq!(header(Value::TimeRemaining, &w, &speed), "CHAPTER 10 · 6 HRS 32 MINS LEFT");
        // The last page of a book has nothing left, and says so rather than
        // dividing by nothing.
        let mut w = page_109();
        w.page = 501;
        assert_eq!(footer(Value::TimeRemaining, &w, &speed), "REGIME CHANGE · LESS THAN A MINUTE LEFT");
        // With no record at all the line over the slider is the fraction
        // again, because no frame in the set has that line empty.
        assert_eq!(
            progress_line(Value::TimeRemaining, &page_109(), &Speed::default()),
            "PAGE 109 OF 501"
        );
    }

    #[test]
    fn percent_is_the_menus_own_wording_and_the_tiles_own_number() {
        let w = page_109();
        let none = Speed::default();
        // 109 of 501 is 21.76 %, and both the bar and the library tile say 21.
        assert_eq!(w.percent(), 21);
        assert_eq!(header(Value::Percent, &w, &none), "CHAPTER 10 · 21%");
        assert_eq!(footer(Value::Percent, &w, &none), "REGIME CHANGE · 21%");
        assert_eq!(progress_line(Value::Percent, &w, &none), "REGIME CHANGE · 21%");

        // The ends of a book, and a book with no length at all.
        let mut w = page_109();
        w.page = 1;
        assert_eq!(w.percent(), 0);
        w.page = 501;
        assert_eq!(w.percent(), 100);
        w.page = 600;
        assert_eq!(w.percent(), 100, "a page past the end is still the end");
        w.pages = 0;
        assert_eq!(w.percent(), 0, "and a book of no pages divides by nothing");
    }

    #[test]
    fn a_book_the_engine_cannot_chapter_falls_back_to_the_book() {
        let mut w = page_109();
        w.chapter_pages = 0;
        w.chapter_page = 0;
        let none = Speed::default();
        assert_eq!(header(Value::Pages, &w, &none), "CHAPTER 10 · 109 OF 501");
        // And with no chapter name either, the subject is the book.
        w.chapter = String::new();
        assert_eq!(header(Value::Pages, &w, &none), "REGIME CHANGE · 109 OF 501");
        assert_eq!(chapter_row(&w), "Cover");
    }

    #[test]
    fn the_bar_says_where_the_book_was_opened_from() {
        assert_eq!(origin_label("library"), "Back to My Books");
        assert_eq!(origin_label(" library \n"), "Back to My Books");
        assert_eq!(origin_label("home"), "Back to Home");
        // Anything this reader does not know is Home, because that is where
        // the launcher lands when it cannot say better.
        assert_eq!(origin_label(""), "Back to Home");
        assert_eq!(origin_label("apps"), "Back to Home");
        assert_eq!(origin_label("collections"), "Back to Home");
    }

    #[test]
    fn the_start_end_greys_on_the_first_two_pages_and_nowhere_else() {
        // fb-120253 is page 1 and fb-120231 is page 2: both grey.
        assert!(start_end_is_grey(1));
        assert!(start_end_is_grey(2));
        // fb-114501 is page 109: ink.
        assert!(!start_end_is_grey(3));
        assert!(!start_end_is_grey(109));
        // Nothing greys the other end in any frame in the set.
        assert!(!end_end_is_grey(1, 2));
        assert!(!end_end_is_grey(501, 501));
    }

    #[test]
    fn a_jump_says_which_page_it_came_from() {
        assert_eq!(back_to_page(1), "Back to page 1");
        assert_eq!(back_to_page(83), "Back to page 83");
    }

    #[test]
    fn a_word_the_file_does_not_know_is_reported_and_defaulted() {
        assert_eq!(Value::parse("pages", "header", Value::Off), Value::Pages);
        assert_eq!(Value::parse(" percent ", "footer", Value::Off), Value::Percent);
        assert_eq!(Value::parse("off", "header", Value::Pages), Value::Off);
        assert_eq!(Value::parse("time", "footer", Value::Pages), Value::TimeRemaining);
        assert_eq!(Value::parse("chapters", "header", Value::Pages), Value::Pages);
        // And the word survives a round trip through the file.
        for v in [Value::Pages, Value::Percent, Value::TimeRemaining, Value::Off] {
            assert_eq!(Value::parse(v.as_str(), "header", Value::Off), v);
        }
    }
}
