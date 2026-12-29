//! The books Home draws, and the launcher window they are published into.
//!
//! # Why this crate has a module of this name at all
//!
//! `libra2_ui::recents` is the whole of it except the parts below, and those
//! are here because they are typed against THIS crate's generated Slint
//! module: `ui/app.slint` is compiled by this crate's build script, so
//! `MainWindow` and `HomeBook` exist here and nowhere else. The glob
//! re-export is what keeps `crate::recents::` naming the same things it named
//! when the launcher and the Stats app were one crate - which is
//! `libra2-launcher/src/weather.rs`'s arrangement and its reason.
//!
//! Four things stayed: [`Plates`], the launcher's decoded-image cache for the
//! plates Home draws; [`publish_books`] and [`publish_carousel`], which put
//! the three Home layouts on the glass; [`takes_the_swipe`], which reads the
//! window to answer whether a finger moves the carousel; and
//! [`publish_stats_card`], which puts whichever card the reader chose into
//! whichever slot they put it in.

use std::path::PathBuf;

pub use libra2_ui::recents::*;

use crate::face;

/// The plates Home's row draws, decoded once each (round 38 item 3).
///
/// Before this round every publish of Home's row read four 86,784 byte PGMs
/// off p1, parsed each into a [`face::Grey`] and widened each into a 260,352
/// byte `slint::Image` - on the way back from every app, on every change to
/// the reading records, and on the pass after a book was dropped in over the
/// share. None of those four pictures had changed.
///
/// This is a handle on the launcher's ONE decoded-image cache
/// (`libra2-launcher/src/imgcache.rs`), plus the directory Home's plates are in. It is a
/// handle and not a cache of its own because My Library's covers come out of
/// the same store under the same bound: one bound over every picture the
/// launcher is holding is a number that can be stated, and two would be two
/// numbers that add up to something nobody wrote down.
#[derive(Clone)]
pub struct Plates {
    /// Where `<stem>.thumb.pgm` lives: the reader's cache on p1 since round
    /// 37. Empty for [`Plates::none`].
    dir: PathBuf,
    artwork: Option<PathBuf>,
    cover_dither: bool,
    cache: std::rc::Rc<std::cell::RefCell<crate::imgcache::Cache<slint::Image>>>,
}

impl Plates {
    /// The launcher's own: plates read out of `dir`, held in `cache`, which is
    /// the same store My Library's covers come out of.
    pub fn in_dir(
        dir: impl Into<PathBuf>,
        cache: std::rc::Rc<std::cell::RefCell<crate::imgcache::Cache<slint::Image>>>,
    ) -> Plates {
        Plates { dir: dir.into(), artwork: None, cover_dither: false, cache }
    }

    pub fn with_artwork(mut self, dir: PathBuf) -> Self { self.artwork=Some(dir); self }

    pub fn with_cover_dither(mut self) -> Self { self.cover_dither = true; self }

    pub fn sized_image(&self, book: &Recent, width: f32, height: f32, contain: bool) -> Option<slint::Image> {
        if !self.cover_dither { return self.image(book); }
        let path = self.artwork.as_ref().and_then(|d| crate::artwork::path(d,&book.path))
            .filter(|p|p.is_file()).unwrap_or_else(|| if book.new {
                crate::index::plate_path(&crate::index::dir(std::path::Path::new(crate::sysfs::BOOKS_MOUNT)), &book.path)
            } else { thumb_path(&self.dir,&book.stem) });
        crate::cover_render::image(&path, width, height, contain, &mut self.cache.borrow_mut())
    }

    /// The small Home statistics card has no inset around its image.
    pub fn stats_image(&self, book: &Recent) -> Option<slint::Image> {
        let original = self.image(book);
        let size = original.as_ref().map(|i| { let s=i.size(); (s.width,s.height) });
        let w = crate::home::plate_w(crate::home::CARD_GLYPH, size);
        self.sized_image(book, w+2.0, crate::home::CARD_GLYPH+2.0, false).or(original)
    }

    /// A harness's: no directory at all, so a row draws whatever picture its
    /// own record was handed and nothing is read off a disk.
    ///
    /// It is what `libra2-preview/src/main.rs` passes. The shots it takes are of a
    /// row composed from records it built in memory, and a preview that went
    /// looking for a device's cache directory would be showing whatever
    /// happened to be on the machine it ran on.
    pub fn none() -> Plates {
        Plates {
            dir: PathBuf::new(),
            artwork: None, cover_dither: false,
            cache: std::rc::Rc::new(std::cell::RefCell::new(crate::imgcache::Cache::new())),
        }
    }

    /// This book's plate, decoded at most once.
    ///
    /// The FILE first and the record's own picture second. On the device the
    /// file is the only answer: `list` is asked for no covers at all now, so
    /// `Recent::thumb` is `None` and the plate comes off p1 through the cache.
    /// The fallback is the harness's, and it is also what a caller that has
    /// already been handed a picture gets.
    pub fn image(&self, book: &Recent) -> Option<slint::Image> {
        if let Some(path)=self.artwork.as_ref().and_then(|dir|crate::artwork::path(dir,&book.path)) {
            if let Some(key)=crate::imgcache::Key::of(&path) {
                if let Some(image)=self.cache.borrow_mut().get_or_insert(key,||thumb_at(&path).map(|g|face::image(&g))) {
                    return Some(image);
                }
            }
        }
        if !self.dir.as_os_str().is_empty() {
            let path = if book.new {
                crate::index::plate_path(&crate::index::dir(std::path::Path::new(crate::sysfs::BOOKS_MOUNT)), &book.path)
            } else {
                thumb_path(&self.dir, &book.stem)
            };
            if let Some(key) = crate::imgcache::Key::of(&path) {
                let got = self
                    .cache
                    .borrow_mut()
                    .get_or_insert(key, || thumb_at(&path).map(|g| face::image(&g)));
                if got.is_some() {
                    return got;
                }
            }
        }
        book.thumb.as_ref().map(face::image)
    }
}

/// Put the row, the stack and the count on the glass.
///
/// EVERY WORD IS COMPOSED IN RUST, which is the rule the weather card is built
/// on: the .slint decides nothing about which state the device is in, so
/// `14% Read`, `Finished`, `29 BOOKS` and the empty-state sentence are all
/// made here and handed over finished.
///
/// The stack is the same books as the row, front first, and it is the same
/// list rather than a second one: "the most recently added or read" is what
/// the records answer, and a device with one book has a stack of one.
pub fn publish_books(
    ui: &crate::MainWindow,
    books: &[Recent],
    count: usize,
    plates: &Plates,
) {
    // THE PICTURES ARE FETCHED ONCE FOR BOTH MODELS (round 38). The stack fans
    // the first three of the row's own four, so a decode per model would be a
    // second decode of three plates on every publish - and before this round
    // the row and the stack really did widen the same pictures twice.
    let covers: Vec<Option<slint::Image>> =
        books.iter().take(SHOWN).map(|b| plates.image(b)).collect();
    let model = |take: usize, stack: bool| -> Vec<crate::HomeBook> {
        let rows: Vec<crate::HomeBook> = books
            .iter()
            .take(take)
            .enumerate()
            .map(|(i, b)| {
                let cover = covers.get(i).and_then(|c| c.clone());
                // ROUND 39B: THE ROW'S PLATE HUGS ITS JACKET TOO. The rule is
                // `home::plate_w`, the carousel's own and now the grid's, and
                // it is asked here for the carousel's reason: the picture is
                // Rust's and the .slint has a box with no idea what is in it.
                // The height is stock's 339 and the SLOT does not move, so the
                // four columns are still where screen_012 has them.
                let size = cover.as_ref().map(|i| {
                    let s = i.size();
                    (s.width, s.height)
                });
                let cover_w = crate::home::plate_w(crate::home::COVER_H, size);
                let (w, h) = if stack { [(264.0,350.0),(239.0,317.0),(210.0,279.0)][i] }
                    else { (cover_w, crate::home::COVER_H) };
                let cover = plates.sized_image(b, w, h, stack).or(cover);
                crate::HomeBook {
                    title: b.title.clone().into(),
                    percent: b.read_line().into(),
                    has_cover: cover.is_some(),
                    cover: cover.unwrap_or_default(),
                    cover_w,
                }
            })
            .collect();
        rows
    };
    // A NEW MODEL ONLY WHEN THE ROW HAS A DIFFERENT NUMBER OF BOOKS IN IT
    // (round 9c-5 item 4, borrowing round 26b's rule). See `hand_over`.
    if let Some(fresh) = hand_over(ui.get_recents(), model(SHOWN, false)) {
        ui.set_recents(fresh);
    }
    if let Some(fresh) = hand_over(ui.get_home_stack(), model(STACK, true)) {
        ui.set_home_stack(fresh);
    }
    // AND THE TWO STRINGS ONLY WHEN THEY MOVED, for `hand_over`'s reason:
    // Slint marks a property dirty on every set, equal or not, and this
    // function runs on every plate that lands.
    let line = books_line(count);
    if ui.get_books_count() != line.as_str() {
        ui.set_books_count(line.into());
    }
    if ui.get_home_empty_line() != EMPTY_LINE {
        ui.set_home_empty_line(EMPTY_LINE.into());
    }
}

/// Hand the row its books, and hand it a NEW MODEL only when it has to have
/// one.
///
/// ROUND 26b'S RULE, ASKED OF HOME (round 9c-5 item 4). Slint compares models
/// by identity, so `set_recents(ModelRc::new(VecModel::from(..)))` resets the
/// repeater wholesale however few rows differ, and the renderer hands back the
/// whole page as damage. `libra2-files/src/view.rs` measured that on the bench for the
/// Files app - `(0, 0, 1680, 1264)` for a pass in which nothing had moved - and
/// `libra2-launcher/src/board.rs` measured the same thing for the keyboard.
///
/// Home did it on every publish, and until this round it did not matter much:
/// the row was republished when a reader came back from an app, which is a pass
/// that is repainting the whole panel anyway. It matters now. The plates a book
/// is owed arrive one at a time behind whatever is on the glass (`libra2-launcher/src/thumbs.rs`),
/// and six books filling in must be six small rectangles rather than six
/// whole-panel drives of four hundred milliseconds each.
///
/// A row COUNT that changed is a different row rather than the same one with a
/// new picture in it, and that does take a new model. `None` means the model the
/// window is already holding was written into and the caller has nothing to set.
fn hand_over(
    showing: slint::ModelRc<crate::HomeBook>,
    fresh: Vec<crate::HomeBook>,
) -> Option<slint::ModelRc<crate::HomeBook>> {
    use slint::Model;
    if showing.row_count() != fresh.len() {
        return Some(slint::ModelRc::new(slint::VecModel::from(fresh)));
    }
    for (i, row) in fresh.into_iter().enumerate() {
        if showing.row_data(i).as_ref() != Some(&row) {
            showing.set_row_data(i, row);
        }
    }
    None
}

// --- the Read carousel (round 39) -------------------------------------------

/// Does a horizontal swipe or a page key move the carousel right now?
///
/// `library::pages_by_swipe`'s question asked across the page instead of down
/// it, and with the same guard: the carousel layout, on Home, with nothing
/// open over it. A card, the long-press menu or a launch notice has taken the
/// page's own gestures while it is up, and a swipe under an open menu that
/// moved the row behind it would be a book turn nobody asked for.
///
/// It is deliberately NOT part of `pages_by_swipe`: that function answers "is
/// there another PAGE" for nine paged lists, and this is one screen with a row
/// of books across it. It is HERE rather than in libra2-launcher/src/lib.rs so that `hittest`
/// runs the launcher's own guard over a real press rather than a copy of it.
pub fn takes_the_swipe(ui: &crate::MainWindow) -> bool {
    ui.get_screen() == "home"
        && ui.get_home_carousel()
        && !ui.get_menu_open()
        && ui.get_open_card().is_empty()
        && ui.get_launch_notice().is_empty()
}

/// One of a carousel's slots: the book, whether there is one, and the
/// plate the cover in it wants.
///
/// The width is a picture's, so it is worked out HERE, beside the decode that
/// knows what the picture is, rather than in the .slint. `slint::Image` carries
/// the size of the thing it was made from - `face::image` builds it out of a
/// greymap read off the PGM's own header - so this asks the picture rather than
/// reading the file twice.
struct CarouselSlot {
    book: crate::HomeBook,
    has: bool,
    w: f32,
}

/// Put BOTH carousels' plates on the glass: the three-cover one's (round 39)
/// and the wide one's five (round 39d).
///
/// The same rule the row keeps: every word is composed here and the .slint
/// places what it is handed. The pictures come through the same [`Plates`]
/// cache the row's do, so a book that has been the hero once is not decoded
/// again when a swipe brings it back.
///
/// AND EVERY PLATE'S WIDTH AND LEFT EDGE GO WITH IT, because the frame hugs the
/// cover: `home::plate_w` turns the picture's own size into the width, and
/// `home::hero_x`, `home::near_x_before`, `home::near_x_after` and
/// `home::wide_outer_x_before` and `_after` turn those widths into the two
/// rows. It is published rather than worked out in the .slint for the reason
/// the hero's index is: the .slint has plates and no idea what is in them.
///
/// # Why both, on every publish
///
/// The reason the stock row and the carousel are both published on every
/// refresh: the two are one screen with one set of records behind them, the
/// scene draws one of them, and an arrangement that were only published while
/// it was on the glass would be a blank Home for one frame after the chooser
/// closed. What it costs is the two books at the ends of the wide row, looked
/// up in the plate cache while the three-cover layout is the one drawn - a
/// stat and a hash lookup each after the first, per round 38's cache.
///
/// # And the same book at two heights
///
/// The five wide slots' middle three are [`trio`]'s own three books, drawn at
/// this layout's own heights, so THE SLOT CARRIES NO WIDTH INSIDE THE BOOK:
/// `HomeBook::cover_w` is the stock row's field, where a plate has exactly one
/// width, and it is left at nothing here. A carousel's width is published
/// beside its slot because it is a property of the layout as much as of the
/// picture.
pub fn publish_carousel(
    ui: &crate::MainWindow,
    books: &[Recent],
    index: usize,
    plates: &Plates,
) {
    let one = |slot: Option<usize>, height: f32| -> CarouselSlot {
        match slot.and_then(|i| books.get(i)) {
            Some(b) => {
                let cover = plates.image(b);
                let size = cover.as_ref().map(|i| {
                    let s = i.size();
                    (s.width, s.height)
                });
                let w = crate::home::plate_w(height, size);
                let cover = plates.sized_image(b,w,height,false).or(cover);
                CarouselSlot {
                    book: crate::HomeBook {
                        title: b.title.clone().into(),
                        percent: b.read_line().into(),
                        has_cover: cover.is_some(),
                        cover: cover.unwrap_or_default(),
                        // NOT SET, per this function's own header: one book
                        // stands in two carousels at two heights, so the width
                        // is published beside the slot and this field stays
                        // the stock row's.
                        ..Default::default()
                    },
                    has: true,
                    w,
                }
            }
            // A SLOT WITH NO BOOK IN IT still carries a width, because the
            // empty state draws the hero's frame with the sentence beside it
            // and that frame is a plate with no artwork.
            None => CarouselSlot {
                book: crate::HomeBook::default(),
                has: false,
                w: crate::home::plate_w(height, None),
            },
        }
    };

    // --- the three-cover carousel (round 39) --------------------------------
    let (before, at, after) = trio(books.len(), index);
    let hero = one(at, crate::home::HERO_H);
    let before = one(before, crate::home::NEAR_H);
    let after = one(after, crate::home::NEAR_H);
    let hero_x = crate::home::hero_x(hero.w);

    ui.set_carousel_before(before.book);
    ui.set_carousel_has_before(before.has);
    ui.set_carousel_before_w(before.w);
    ui.set_carousel_before_x(crate::home::near_x_before(hero.w, before.w));
    ui.set_carousel_after(after.book);
    ui.set_carousel_has_after(after.has);
    ui.set_carousel_after_w(after.w);
    ui.set_carousel_after_x(crate::home::near_x_after(hero.w, after.w));
    ui.set_carousel_hero(hero.book);
    ui.set_carousel_has_hero(hero.has);
    ui.set_carousel_hero_w(hero.w);
    ui.set_carousel_hero_x(hero_x);
    // --- and the wide carousel's five (round 39d) ---------------------------
    //
    // The same three books in the middle, at this layout's own three heights,
    // with a fourth and a fifth at the ends. The two inner neighbours are
    // placed by `near_x_before` and `near_x_after` unchanged - straddling the
    // hero's edge by half of themselves is the same arithmetic at any height -
    // and the two outer ones straddle the inner plates' outer edges by the
    // same rule one plate further out.
    let five = quintet(books.len(), index);
    let wide_hero = one(five[2], crate::home::WIDE_HERO_H);
    let wide_before = one(five[1], crate::home::WIDE_INNER_H);
    let wide_after = one(five[3], crate::home::WIDE_INNER_H);
    let wide_outer_before = one(five[0], crate::home::WIDE_OUTER_H);
    let wide_outer_after = one(five[4], crate::home::WIDE_OUTER_H);
    let before_x = crate::home::near_x_before(wide_hero.w, wide_before.w);
    let after_x = crate::home::near_x_after(wide_hero.w, wide_after.w);

    ui.set_carousel_outer_before(wide_outer_before.book);
    ui.set_carousel_has_outer_before(wide_outer_before.has);
    ui.set_carousel_wide_outer_before_w(wide_outer_before.w);
    ui.set_carousel_wide_outer_before_x(crate::home::wide_outer_x_before(
        wide_hero.w,
        wide_before.w,
        wide_outer_before.w,
    ));
    ui.set_carousel_outer_after(wide_outer_after.book);
    ui.set_carousel_has_outer_after(wide_outer_after.has);
    ui.set_carousel_wide_outer_after_w(wide_outer_after.w);
    ui.set_carousel_wide_outer_after_x(crate::home::wide_outer_x_after(
        wide_hero.w,
        wide_after.w,
        wide_outer_after.w,
    ));
    // Wide covers have different pixel dimensions. Reusing the trio's
    // images here would rescale and destroy their final-size dither pattern.
    ui.set_carousel_wide_before(wide_before.book);
    ui.set_carousel_wide_after(wide_after.book);
    ui.set_carousel_wide_hero(wide_hero.book);
    ui.set_carousel_wide_before_w(wide_before.w);
    ui.set_carousel_wide_before_x(before_x);
    ui.set_carousel_wide_after_w(wide_after.w);
    ui.set_carousel_wide_after_x(after_x);
    ui.set_carousel_wide_hero_w(wide_hero.w);
    ui.set_carousel_wide_hero_x(crate::home::hero_x(wide_hero.w));

    // WHICH BOOK THE HERO IS, so a press on it names the same book the row's
    // own press would. It is published rather than counted in the .slint
    // because the .slint has plates and no idea which records they came out
    // of, and it is one number for both carousels because the two have one
    // hero between them.
    ui.set_carousel_index(at.unwrap_or(0) as i32);
    ui.set_home_empty_line(EMPTY_LINE.into());
}

/// Put the two cards in the two slots the reader chose.
///
/// HERE RATHER THAN IN main.rs for `weather::publish`'s reason: the preview
/// harness pulls this module in by path and calls this function, so the two
/// cards in every Home shot are placed by the code the device runs. A harness
/// that assigned the slots itself would be showing a screen nobody ships.
///
/// The weather's own two strings are read back off the window rather than
/// passed in, because `weather::publish` has already composed them there and
/// the alternative is threading the whole weather state through a function
/// about reading records. Everything else is composed above this line.
pub fn publish_cards(
    ui: &crate::MainWindow,
    cards: [crate::prefs::Card; 2],
    stats: &Stats,
) {
    publish_stats_card(ui, cards, &crate::stats::Card::plain(stats), None);
}

/// The same, given the Stats card already composed (round 47).
///
/// THE THREE FORMS ARE `libra2-launcher/src/stats.rs`'s and the plain sentence above is one of
/// them, so there is one publisher and not two: [`publish_cards`] is this
/// function with the card this device drew before round 47.
///
/// `plate` is the current book's own picture, or none. It is a parameter and
/// not a lookup because whether there IS a picture is a question about the
/// image cache on p1, which `libra2-launcher/src/stats.rs` neither has nor should have: the
/// composer says "the book glyph" and the caller upgrades that to the plate
/// when it is holding one.
pub fn publish_stats_card(
    ui: &crate::MainWindow,
    cards: [crate::prefs::Card; 2],
    stats: &crate::stats::Card,
    plate: Option<slint::Image>,
) {
    // ROUND 42 GAVE THE WEATHER CARD A SECOND FORM, so five strings come back
    // off the window rather than two: a sky glyph, a temperature and a
    // condition for a card with a reading behind it, and the headline for the
    // two states that have none. The day's range was a sixth from round 42b
    // until round 48 moved it into the caps line, which is `sub` here. The
    // Stats card has no glyph, which is what says "draw the plain form" - see
    // ui/screens.slint's HomeCard.
    let weather = Slot {
        headline: ui.get_weather_headline().to_string(),
        sub: ui.get_weather_sub().to_string(),
        glyph: ui.get_weather_card_glyph(),
        temperature: ui.get_weather_card_temperature().to_string(),
        condition: ui.get_weather_card_condition().to_string(),
        name: "weather".to_string(),
        bars: Vec::new(),
        plate: None,
        // AND THE DAY AS A LINE (round 62), off the window for the same
        // reason as the five above: src/weather.rs has already composed it
        // there, and threading the whole weather state through a function
        // about reading records to fetch four more strings would be worse.
        at: ui.get_weather_card_at(),
        mark: ui.get_weather_card_mark().to_string(),
        low: ui.get_weather_card_low().to_string(),
        high: ui.get_weather_card_high().to_string(),
        under: String::new(),
    };
    let of = |card: crate::prefs::Card| -> Slot {
        match card {
            crate::prefs::Card::Weather => weather.clone(),
            crate::prefs::Card::Stats => Slot {
                headline: stats.headline.clone(),
                sub: if stats.caps.is_empty() { STATS_SUB.to_string() } else { stats.caps.clone() },
                // THE PLATE, WHERE THERE IS ONE. The composer asks for the
                // book glyph and this is the only place that knows whether a
                // jacket was ever cached for that book.
                glyph: match (stats.glyph, plate.is_some()) {
                    (crate::stats::GLYPH_BOOK, true) => crate::stats::GLYPH_PLATE,
                    (g, _) => g,
                },
                temperature: stats.figure.clone(),
                condition: stats.line.clone(),
                name: "stats".to_string(),
                bars: stats.bars.to_vec(),
                plate: plate.clone(),
                // The ring, and the two things drawn with it. There is no day
                // on this card, so it has no end labels.
                at: stats.ring,
                mark: stats.mark.clone(),
                low: String::new(),
                high: String::new(),
                under: stats.under.clone(),
            },
        }
    };
    let left = of(cards[0]);
    // The two composed values first, because everything under them hands its
    // own string to the window and a moved field cannot be read afterwards.
    ui.set_card_left_bars(left.model());
    ui.set_card_left_plate_w(left.plate_w());
    ui.set_card_left_headline(left.headline.into());
    ui.set_card_left_sub(left.sub.into());
    ui.set_card_left_name(left.name.into());
    ui.set_card_left_glyph(left.glyph);
    ui.set_card_left_temperature(left.temperature.into());
    ui.set_card_left_condition(left.condition.into());
    ui.set_card_left_at(left.at);
    ui.set_card_left_mark(left.mark.into());
    ui.set_card_left_low(left.low.into());
    ui.set_card_left_high(left.high.into());
    ui.set_card_left_under(left.under.into());
    ui.set_card_left_plate(left.plate.unwrap_or_default());
    let right = of(cards[1]);
    // The two composed values first, because everything under them hands its
    // own string to the window and a moved field cannot be read afterwards.
    ui.set_card_right_bars(right.model());
    ui.set_card_right_plate_w(right.plate_w());
    ui.set_card_right_headline(right.headline.into());
    ui.set_card_right_sub(right.sub.into());
    ui.set_card_right_name(right.name.into());
    ui.set_card_right_glyph(right.glyph);
    ui.set_card_right_temperature(right.temperature.into());
    ui.set_card_right_condition(right.condition.into());
    ui.set_card_right_at(right.at);
    ui.set_card_right_mark(right.mark.into());
    ui.set_card_right_low(right.low.into());
    ui.set_card_right_high(right.high.into());
    ui.set_card_right_under(right.under.into());
    ui.set_card_right_plate(right.plate.unwrap_or_default());
}

/// One of the two cards, whichever slot the reader put it in.
///
/// A struct rather than a tuple of nine, because nine positional fields at two
/// call sites is how a headline ends up in a sub-line.
#[derive(Clone, Debug, Default, PartialEq)]
struct Slot {
    headline: String,
    sub: String,
    /// The sky glyph, the Stats card's own mark, or 0 for a card drawn in the
    /// plain headline form.
    glyph: i32,
    temperature: String,
    condition: String,
    name: String,
    /// The week glyph's seven heights (round 47), and empty on every card that
    /// does not draw them.
    bars: Vec<f32>,
    /// The current book's plate, on the Stats card in its book form.
    plate: Option<slint::Image>,
    /// THE CARD'S OWN DRAWING (round 62). `at` is the fraction it stands at -
    /// where the reading sits between the day's two ends, or how far through
    /// the book - and `mark` the caps word that belongs to it: `NOW` under the
    /// marker, `READ` under the percentage. `low` and `high` are the day
    /// line's end labels and `under` the second line beside the ring, so each
    /// is empty on the card that is not drawing that form.
    at: f32,
    mark: String,
    low: String,
    high: String,
    under: String,
}

impl Slot {
    /// The seven heights, as the scene's own model.
    fn model(&self) -> slint::ModelRc<f32> {
        slint::ModelRc::new(slint::VecModel::from(self.bars.clone()))
    }

    /// How wide the plate is drawn, at the card's glyph height.
    ///
    /// [`crate::home::plate_w`] is the rule every plate on this device hugs
    /// its jacket by, asked here for the glyph's own box rather than the row's
    /// so that a narrow jacket leaves paper beside it instead of being
    /// stretched into a square.
    fn plate_w(&self) -> f32 {
        let size = self.plate.as_ref().map(|i| {
            let s = i.size();
            (s.width, s.height)
        });
        crate::home::plate_w(crate::home::CARD_GLYPH, size)
    }
}

/// Fill a sparse Home with unopened books, using the same card walk and
/// metadata index as the library. Suggestions are never reading records.
pub fn fill_newest(
    books: &mut Vec<Recent>,
    on_card: &[crate::files::BookFile],
    index: &crate::index::Index,
    data: &std::path::Path,
) {
    if books.len() >= 3 {
        return;
    }
    let mut candidates: Vec<_> = on_card.iter().collect();
    candidates.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| a.path.cmp(&b.path)));
    for file in candidates {
        if books.len() >= CAROUSEL_SHOWN {
            break;
        }
        if books.iter().any(|b| b.path == file.path) {
            continue;
        }
        let stem = libra2_ui::store::digest_of(&file.path);
        if read_path(data, &stem).exists() || data.join(format!("{stem}.home-hidden")).exists() {
            continue;
        }
        let metadata = index.get(&file.path).filter(|r| r.describes(file));
        books.push(Recent {
            new: true,
            stem,
            path: file.path.clone(),
            title: metadata.map(|r| r.shown_title()).unwrap_or_else(||
                file.path.file_stem().unwrap_or_default().to_string_lossy().into_owned()),
            author: metadata.map(|r| r.author.clone()).unwrap_or_default(),
            percent: 0,
            finished: false,
            at: file.mtime,
            thumb: None,
        });
    }
}

#[cfg(test)] mod fresh_card_tests {
    use super::*;
    #[test] fn newest_fill_is_ordered_deduplicated_and_not_reading_history() {
        let data=std::env::temp_dir().join(format!("round52-home-{}",std::process::id()));
        std::fs::create_dir_all(&data).unwrap();
        let files:Vec<_>=(0..10).map(|n|crate::files::BookFile{path:data.join(format!("{n}.epub")),size:1,mtime:n}).collect();
        let mut books=Vec::new();
        fill_newest(&mut books,&files,&crate::index::Index::default(),&data);
        assert_eq!(books.len(),CAROUSEL_SHOWN);
        assert_eq!(books[0].path,files[9].path);
        assert!(books.iter().all(|b|b.new && b.read_line()=="New"));
        assert_eq!(std::fs::read_dir(&data).unwrap().count(),0,"suggestions create no records");
        let mut recent=books.remove(0);recent.new=false;recent.percent=25;
        let mut mixed=vec![recent.clone()];
        fill_newest(&mut mixed,&files,&crate::index::Index::default(),&data);
        assert_eq!(mixed[0],recent);assert_eq!(mixed[0].read_line(),"25% Read");
        assert_eq!(mixed.iter().filter(|b|b.path==recent.path).count(),1);
        forget(&data, &data, &mixed[1].stem).unwrap();
        let hidden=mixed[1].path.clone();
        let mut again=vec![recent];fill_newest(&mut again,&files,&crate::index::Index::default(),&data);
        assert!(!again.iter().any(|b|b.path==hidden));
        let mut established=again[..3].to_vec();let before=established.clone();
        fill_newest(&mut established,&files,&crate::index::Index::default(),&data);
        assert_eq!(established,before);
        std::fs::remove_dir_all(data).unwrap();
    }
}
