//! What the reader put on their home screen, kept where a flash cannot reach.
//!
//! Home is stock's Home with two cards of the reader's choosing at the foot of
//! it, the weather and the reading stats. Those choices are DURABLE STATE, not
//! cache, and this project has already paid for getting that distinction
//! wrong once. KOReader's whole library - collections, history, statistics,
//! every setting anyone had ever changed - lived under /var/lib/libra2 on p1
//! and was destroyed by every `fastboot flash rootfs`, silently, because
//! docs/apps.md declares everything on p1 cache-class. 2fc1be6 moved it to
//! the card. A home screen someone arranged is the same class of thing.
//!
//! So the file lives on p3, under our own machinery directory beside the
//! KOReader library, and the mount is CHECKED before it is trusted. With p3
//! unmounted, /mnt/onboard is an ordinary empty directory on p1, so writing
//! "to the card" would put the file on the very partition the move exists to
//! escape and would look like it had worked. koreader-launch.sh checks field
//! 2 of /proc/mounts for exactly this reason; so does this.
//!
//! The fallback when p3 is absent is to run on defaults and WRITE NOTHING.
//! Not a copy on p1: a file there would look durable, would be silently
//! destroyed by the next flash, and would shadow the real one when the card
//! came back.

use std::path::{Path, PathBuf};

/// Our directory on the FAT partition. layout.conf's LOG_SUBDIR, which is
/// where libra2-appsync's drop point and KOReader's library already live.
pub const MACHINERY: &str = "libra2-linux";
/// The launcher's own corner of it.
pub const SUBDIR: &str = "launcher";
pub const FILE: &str = "home.conf";

/// One of the two cards under Home's hairline (round 21).
///
/// Home used to be four bordered cells: a reader app, a terminal app, the
/// weather and a widget. Stock's Home is a row of recent books, the My Books
/// stack, and then a hairline with two cards under it, and the ruling of
/// 4 September 2026 is that ours is stock's with our own two cards in that
/// slot: "the only difference from Stock Home is the the bottom row will host
/// widgets (Weather, Stats) but we retain the the style of Stock Home".
///
/// So the four choices became two, and they are still choices: the file names
/// which card is on the left and which is on the right, and swapping them is
/// one edit on a computer. The apps that used to be cells are in My Apps,
/// which is what that screen is for, and the battery is in the status bar,
/// where it has been all along.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Card {
    Weather,
    Stats,
}

impl Card {
    pub const ALL: [Card; 2] = [Card::Weather, Card::Stats];

    pub fn as_str(self) -> &'static str {
        match self {
            Card::Weather => "weather",
            Card::Stats => "stats",
        }
    }

    /// Parse a `card-left=` or `card-right=` value. An unrecognised one is
    /// REPORTED and then treated as the default, rather than quietly becoming
    /// it: a typo in a hand-edited file on the card should be findable in the
    /// log.
    pub fn parse(v: &str, key: &str, default: Card) -> Self {
        let v = v.trim();
        match Card::ALL.iter().copied().find(|c| c.as_str() == v) {
            Some(c) => c,
            None => {
                say!(
                    "libra2-launcher2: home.conf: {key}=\"{v}\" is not one of weather, \
                     stats - using {}",
                    default.as_str()
                );
                default
            }
        }
    }
}

/// Which figures the Reading stats card shows (round 47).
///
/// Ruled on 6 September 2026, on the three proposals for that card: "1, 2, and
/// 3, user selects in Settings". So the card has three forms and the reader
/// picks between them, exactly as they pick a Home layout and an app tile
/// style: one word in home.conf, one name on the page.
///
/// | this | the glyph | the figure |
/// |---|---|---|
/// | `Week` | seven days as bars | today's minutes |
/// | `Book` | the book's progress, as a ring | what is left of it |
/// | `Year` | a stack of books | the books finished this year |
///
/// THE DEFAULT IS THE BOOK (round 62), ruled with the drawing of it: the ring
/// is the card the reader is meant to meet, and what a reader on a reader
/// wants first is the book in their hands. It was the week from round 47,
/// which was the ruling's own order then and the form closest to the sentence
/// this card had said since round 22. The chooser still holds all three, and a
/// device that has already been told which form to draw keeps it - the default
/// is what a file with no `stats-card=` line in it means.
///
/// What each one composes is `crate::stats`; this owns the word, the name and
/// the tick.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StatsCard {
    Week,
    Book,
    Year,
}

impl StatsCard {
    /// The three, in the order the chooser lists them, which is the order the
    /// ruling numbers them.
    pub const ALL: [StatsCard; 3] = [StatsCard::Week, StatsCard::Book, StatsCard::Year];

    /// The word in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            StatsCard::Week => "week",
            StatsCard::Book => "book",
            StatsCard::Year => "year",
        }
    }

    /// The name on the page. `Layout::title`'s rule: the names and the file's
    /// words are owned by one module, so a tick cannot end up on a row that
    /// means something else.
    pub fn title(self) -> &'static str {
        match self {
            StatsCard::Week => "This week",
            StatsCard::Book => "This book",
            StatsCard::Year => "This year",
        }
    }

    pub fn of_title(t: &str) -> Option<Self> {
        StatsCard::ALL.iter().copied().find(|c| c.title() == t)
    }

    pub fn titles() -> [&'static str; 3] {
        [StatsCard::Week.title(), StatsCard::Book.title(), StatsCard::Year.title()]
    }

    pub fn index(self) -> i32 {
        StatsCard::ALL.iter().position(|c| *c == self).unwrap_or(0) as i32
    }

    /// Parse a `stats-card=` value. Reported and then treated as the default,
    /// which is every other chooser's rule here: a typo in a hand-edited file
    /// on the card should be findable in the log rather than silently not
    /// taking.
    pub fn parse(v: &str) -> Self {
        let v = v.trim();
        match StatsCard::ALL.iter().copied().find(|c| c.as_str() == v) {
            Some(c) => c,
            None => {
                say!(
                    "libra2-launcher2: home.conf: stats-card=\"{v}\" is not one of week, \
                     book, year - using book"
                );
                StatsCard::Book
            }
        }
    }
}

/// How a My Apps tile is inked (round 35).
///
/// Four treatments of the tile were mocked from a capture of build 425 and the
/// ruling of 5 September 2026 is that all four are the reader's to pick
/// between, with the ink plate at the set's own line weight as the default.
/// Only the plate's fill and the glyph's pen change - the plate, the name, the
/// blurb and the 224px glyph box are round 24's and do not move - so this is
/// one word in the file rather than four numbers.
///
/// | this | the plate | the glyph |
/// |---|---|---|
/// | `Ink` | ink, hairline frame | paper, the set's own pen |
/// | `InkBold` | ink, hairline frame | paper, three times it |
/// | `Bold` | paper, hairline frame | ink, five times it |
/// | `Line` | paper, hairline frame | ink, the set's own pen |
///
/// AN ENUM HERE RATHER THAN A STRING, unlike `library_view`. That one is a
/// string because `library::View` lives in a module this file must not depend
/// on; this one is defined here, beside `Card`, so there is nothing to depend
/// on and the launcher gets the four cases checked at compile time.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TileStyle {
    Ink,
    InkBold,
    Bold,
    Line,
}

impl TileStyle {
    /// The four, in the order the chooser lists them, which is also the order
    /// the mock sheet numbers them.
    pub const ALL: [TileStyle; 4] =
        [TileStyle::Ink, TileStyle::InkBold, TileStyle::Bold, TileStyle::Line];

    /// The word in the file, which is also the word the .slint draws from.
    pub fn as_str(self) -> &'static str {
        match self {
            TileStyle::Ink => "ink",
            TileStyle::InkBold => "ink-bold",
            TileStyle::Bold => "bold",
            TileStyle::Line => "line",
        }
    }

    /// The name on the page. Written here rather than in the .slint because
    /// this is the one place that knows the file's word for the same thing,
    /// and a chooser whose names and keys were listed in two files is how a
    /// tick comes to sit on the wrong row.
    pub fn title(self) -> &'static str {
        match self {
            TileStyle::Ink => "Ink plate",
            TileStyle::InkBold => "Ink plate, bold glyph",
            TileStyle::Bold => "Bold glyph",
            TileStyle::Line => "Line glyph",
        }
    }

    /// A name off the chooser, back to the style it belongs to. The page hands
    /// its own word back, so this cannot fail on anything the page drew; it
    /// answers None rather than guessing, and the caller says so out loud.
    pub fn of_title(t: &str) -> Option<Self> {
        TileStyle::ALL.iter().copied().find(|s| s.title() == t)
    }

    /// The four names, in the order the chooser lists them. A CONSTANT LIST:
    /// what moves when a reader picks is the tick, not the options, so this is
    /// published once and `index` is what changes.
    pub fn titles() -> [&'static str; 4] {
        [
            TileStyle::Ink.title(),
            TileStyle::InkBold.title(),
            TileStyle::Bold.title(),
            TileStyle::Line.title(),
        ]
    }

    /// Which row of that list carries the tick. One definition, because the
    /// launcher and both harnesses publish it and a tick computed in three
    /// places is a tick that ends up on the wrong row in one of them.
    pub fn index(self) -> i32 {
        TileStyle::ALL.iter().position(|s| *s == self).unwrap_or(0) as i32
    }

    /// Parse an `app-tiles=` value. Reported and then treated as the default,
    /// which is `Card::parse`'s rule and for the same reason: a typo in a
    /// hand-edited file on the card should be findable in the log.
    pub fn parse(v: &str) -> Self {
        let v = v.trim();
        match TileStyle::ALL.iter().copied().find(|s| s.as_str() == v) {
            Some(s) => s,
            None => {
                say!(
                    "libra2-launcher2: home.conf: app-tiles=\"{v}\" is not one of ink, \
                     ink-bold, bold, line - using ink"
                );
                TileStyle::Ink
            }
        }
    }
}

/// Which of the three Home layouts is drawn (rounds 39 and 39d).
///
/// Ruled on 6 September 2026: the stock Home stays and becomes one of the
/// layouts a reader chooses in Settings; the second is a Read carousel, a hero
/// plate with the two neighbours half behind it; and the third, ruled the same
/// day, is that carousel "with 5 covers as well" - two neighbours on each side
/// of the hero. So this is one word in the file, exactly as `app-tiles` is,
/// and the geometry of all three lives in `libra2-launcher/src/home.rs` and `ui/theme.slint`
/// where the rest of Home's numbers are.
///
/// Home layout names are shared across devices. The persisted `kobo` key
/// remains compatible with existing preferences; its display name is Standard.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    /// Stock's Home: the row of recent books, the My Books stack, two cards.
    Stock,
    /// The Read carousel: one hero plate with its two neighbours behind it.
    Carousel,
    /// The same carousel with five covers: two neighbours on each side.
    Wide,
}

impl Layout {
    /// The three, in the order the chooser lists them. The stock layout is
    /// first because it is the default, which is what the app tile styles do
    /// too, and the wide carousel is last because it is the newest.
    pub const ALL: [Layout; 3] = [Layout::Stock, Layout::Carousel, Layout::Wide];

    /// The word in the file.
    pub fn as_str(self) -> &'static str {
        match self {
            Layout::Stock => "kobo",
            Layout::Carousel => "carousel",
            Layout::Wide => "wide-carousel",
        }
    }

    /// The name on the page. `TileStyle::title`'s rule: the names and the
    /// file's words are owned by one module, so a tick cannot end up on a row
    /// that means something else.
    pub fn title(self) -> &'static str {
        match self {
            Layout::Stock => "Standard",
            Layout::Carousel => "Carousel",
            Layout::Wide => "Wide carousel",
        }
    }

    /// Whether this layout is one of the carousels, which is the one question
    /// the swipe, the page keys and the long-press menu all ask of it.
    pub fn is_carousel(self) -> bool {
        matches!(self, Layout::Carousel | Layout::Wide)
    }

    pub fn of_title(t: &str) -> Option<Self> {
        Layout::ALL.iter().copied().find(|l| l.title() == t)
    }

    pub fn titles() -> [&'static str; 3] {
        [Layout::Stock.title(), Layout::Carousel.title(), Layout::Wide.title()]
    }

    pub fn index(self) -> i32 {
        Layout::ALL.iter().position(|l| *l == self).unwrap_or(0) as i32
    }

    /// Parse a `home-layout=` value. Reported and then treated as the default,
    /// which is `Card::parse`'s rule and `TileStyle::parse`'s: a typo in a
    /// hand-edited file on the card should be findable in the log rather than
    /// silently not taking.
    pub fn parse(v: &str) -> Self {
        let v = v.trim();
        match Layout::ALL.iter().copied().find(|l| l.as_str() == v) {
            Some(l) => l,
            None => {
                say!(
                    "libra2-launcher2: home.conf: home-layout=\"{v}\" is not one of kobo, \
                     carousel, wide-carousel - using kobo"
                );
                Layout::Stock
            }
        }
    }
}

/// Home's two cards, as the reader left them, and everything else the launcher
/// keeps where a flash cannot reach it.
///
/// ROUND 21 TOOK THE TWO APP SLOTS OUT. `reader=` and `terminal=` named an
/// app's directory for the two cells that launched one, and there are no such
/// cells: the reader every book opens in is the system reader and is not a
/// tile at all, and the Terminal is in My Apps with KOReader. A file that
/// still carries the two old keys is not an error - unknown keys have always
/// been ignored here - and the next save writes the file without them.
///
/// The weather card's PLACE is here, and it is here rather than beside the
/// forecast for the reason this whole file exists. A reading is cache: it is
/// hours old within hours and a flash losing it costs one refresh. The place
/// someone typed and picked out of a list is not, so it lives on the card with
/// the rest of their arrangement and survives a rebuild. See libra2-ui/src/weather.rs,
/// which owns everything else about the weather and keeps the reading on p1.
///
/// The three weather keys are read by TWO programs, which is why they are
/// plain KEY=value like the rest: /usr/sbin/libra2-weather reads this same
/// file with busybox sed to find out where to ask about.
#[derive(Clone, Debug, PartialEq)]
pub struct HomePrefs {
    /// The card on the left of the hairline and the card on the right.
    pub cards: [Card; 2],
    /// The place the weather is for, or None until one is chosen.
    pub place: Option<crate::weather::Place>,
    pub units: crate::weather::Units,
    /// The time zone, as the tz project spells it: `Europe/London`. Empty is
    /// UTC, which is what a device ships on and what a device that has never
    /// been told otherwise stays on.
    ///
    /// Here rather than beside the clock for the reason the weather's place is
    /// here: it is a thing the reader chose, so it belongs on the card where a
    /// flash cannot reach it.
    pub zone: String,
    /// Is the clock drawn 0 to 23? Stock ships this on (IMG_2544) and so do
    /// we, which is also what a reader here would write by hand.
    pub twenty_four: bool,
    /// `Show book covers full screen`, the row on the Energy saving page, in
    /// stock's own words (round 17c B3).
    ///
    /// It chooses between the two sleep and powered-off compositions
    /// `libra2-ui/src/face.rs` builds: off is the framed page in Justin's photograph of
    /// his own unit, on is the full plate `docs/reader-survey/photos.md`
    /// section 3 measured. OFF IS THE SHIPPING DEFAULT because it is stock's:
    /// the switch was unticked on his unit, which is why the photograph shows
    /// the framed page while the screenshots show the other state.
    ///
    /// Here rather than in a file of its own, unlike the auto-rotate switch:
    /// no init script reads it. The launcher composes both faces itself.
    pub covers_full_screen: bool,
    /// Launcher appearance, persisted on the card.
    pub dark_mode: bool,
    /// Show the known charge beside the launcher battery icon. Ships off.
    pub show_battery_percentage: bool,
    pub sleep_without_text: bool,
    pub sleep_my_images: bool,
    /// My Library's view: the list or the covers (round 23).
    ///
    /// Stock offers both from the overflow and remembers which you chose, so
    /// this remembers it too, and it is on the card rather than in memory
    /// because a reader who prefers covers prefers them tomorrow as well. It
    /// is a STRING here rather than the enum `libra2-launcher/src/library.rs` defines, because
    /// this module is read by two programs and must not depend on a module the
    /// other one does not have.
    pub library_view: String,
    /// How the My Apps tiles are inked (round 35).
    ///
    /// On the card beside the library's view and for the same reason: it is
    /// something the reader chose about how a screen looks, so it survives a
    /// flash and it is still true tomorrow. THE DEFAULT IS THE INK PLATE,
    /// which is the ruling's own, so a device nobody has been near draws the
    /// first of the four mocks.
    pub app_tiles: TileStyle,
    /// Which Home the reader chose (round 39).
    ///
    /// On the card beside the app tiles and the library's view, and for the
    /// same reason: it is something the reader chose about how a screen looks.
    /// THE DEFAULT IS THE STOCK LAYOUT, which is the ruling's own - the second
    /// layout is an option and not a replacement.
    pub home_layout: Layout,
    /// Which figures the Reading stats card shows (round 47).
    ///
    /// On the card beside the Home layout and for the same reason: it is
    /// something the reader chose about a screen. THE DEFAULT IS THIS BOOK
    /// since round 62; it was this week from round 47.
    pub stats_card: StatsCard,
    /// Natural light (round 53): the warmth schedule, four keys.
    pub natural: crate::natural::Schedule,
    /// The PIN lock (round 53): the switch, a salt and a hash, never the PIN.
    pub lock: crate::lock::Lock,
    /// The first run has been through, or skipped (round 53, item 4).
    pub setup_done: bool,
    /// Get books takes EPUB 3 only, or any format this device opens (7 September 2026).
    pub epub3_only: bool,
}

impl Default for HomePrefs {
    fn default() -> Self {
        HomePrefs {
            cards: [Card::Weather, Card::Stats],
            place: None,
            units: crate::weather::Units::Metric,
            zone: String::new(),
            twenty_four: true,
            covers_full_screen: false,
            dark_mode: false,
            show_battery_percentage: false,
            sleep_without_text: false,
            sleep_my_images: false,
            library_view: "list".to_string(),
            app_tiles: TileStyle::Ink,
            home_layout: Layout::Stock,
            stats_card: StatsCard::Book,
            natural: crate::natural::Schedule::default(),
            lock: crate::lock::Lock::default(),
            setup_done: false,
            epub3_only: false,
        }
    }
}

impl HomePrefs {
    /// Parse `home.conf`. Same KEY=value shape as app.conf, and the same rule:
    /// unknown keys are ignored, so a file written by a later launcher still
    /// opens here.
    pub fn parse(text: &str) -> Self {
        let mut p = HomePrefs::default();
        // Collected first and assembled afterwards, because a place is three
        // keys and only all three together mean anything. A file carrying a
        // name and no coordinates is not half a location; it is no location,
        // and the cell must say "Set your location" rather than fetch the
        // weather for the middle of the Atlantic.
        let mut name = String::new();
        let mut lat: Option<f64> = None;
        let mut lon: Option<f64> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            match k.trim() {
                "card-left" => p.cards[0] = Card::parse(v, "card-left", Card::Weather),
                "card-right" => p.cards[1] = Card::parse(v, "card-right", Card::Stats),
                "weather-place" => name = v.trim().to_string(),
                "weather-lat" => lat = coord(v, "weather-lat", -90.0, 90.0),
                "weather-lon" => lon = coord(v, "weather-lon", -180.0, 180.0),
                "weather-units" => p.units = crate::weather::Units::parse(v),
                "time-zone" => p.zone = v.trim().to_string(),
                "time-24" => p.twenty_four = switch(v, "time-24", true),
                "dark-mode" => p.dark_mode = switch(v, "dark-mode", false),
                "covers-full-screen" => {
                    p.covers_full_screen = switch(v, "covers-full-screen", false)
                }
                "sleep-screen" => p.sleep_my_images = v == "images",
                "sleep-without-text" => p.sleep_without_text = switch(v, "sleep-without-text", false),
                "show-battery-percentage" => p.show_battery_percentage = switch(v, "show-battery-percentage", false),
                "library-view" => p.library_view = v.trim().to_string(),
                "app-tiles" => p.app_tiles = TileStyle::parse(v),
                "home-layout" => p.home_layout = Layout::parse(v),
                "stats-card" => p.stats_card = StatsCard::parse(v),
                "setup-done" => p.setup_done = switch(v, "setup-done", false),
                "books-epub3-only" => p.epub3_only = switch(v, "books-epub3-only", false),
                k if p.natural.apply_key(k, v) => {}
                k if p.lock.apply_key(k, v) => {}
                _ => {}
            }
        }
        match (name.is_empty(), lat, lon) {
            (false, Some(lat), Some(lon)) => {
                p.place = Some(crate::weather::Place { name, lat, lon })
            }
            // Nothing set at all is the shipping case and says nothing.
            (true, None, None) => {}
            // Anything else is a file somebody edited badly, and it is said
            // out loud rather than half honoured.
            _ => say!(
                "libra2-launcher2: home.conf: a weather location needs all three of \
                 weather-place, weather-lat and weather-lon - ignoring the ones that \
                 are there"
            ),
        }
        p
    }

    /// The file as it goes back to the card. Commented, because this is a
    /// file on a FAT partition that any computer can open, and someone will.
    pub fn render(&self) -> String {
        let (place, lat, lon) = match &self.place {
            Some(p) => (
                p.name.clone(),
                crate::weather::fmt_coord(p.lat),
                crate::weather::fmt_coord(p.lon),
            ),
            None => (String::new(), String::new(), String::new()),
        };
        format!(
            "# libra2-linux home screen, written by the launcher.\n\
             # Safe to edit here: this file is read at every launcher start.\n\
             #\n\
             # card-left and card-right are the two cards under the hairline\n\
             # at the foot of Home. Each is weather or stats.\n\
             #\n\
             # The weather cell asks about weather-lat and weather-lon, in\n\
             # decimal degrees, and calls the answer weather-place. All three\n\
             # or none: two of them is no location at all. weather-units is\n\
             # metric or imperial.\n\
             #\n\
             # time-zone is a name out of the tz database, spelled the way that\n\
             # project spells it: Europe/London, America/New_York. Empty is\n\
             # UTC. time-24 is on or off.\n\
             #\n\
             # covers-full-screen is the sleep and powered-off face: off draws\n\
             # the last book's cover in a frame with the battery under the\n\
             # word, on draws it as a full plate with a card over it. Stock\n\
             # calls the row Show book covers full screen and ships it off.\n\
             #\n\
             # library-view is My Library's Books tab: list or cover. Stock\n\
             # remembers which of the two you last chose and so does this.\n\
             #\n\
             # app-tiles is how a My Apps tile is inked: ink, ink-bold, bold\n\
             # or line. The first two draw an ink plate with a paper glyph on\n\
             # it, the last two a paper plate with an ink one, and the two\n\
             # bold words draw the glyph at a heavier pen.\n\
             #\n\
             # home-layout is which Home is drawn: kobo is the row of recent\n\
             # books over the My Books stack, carousel is one large cover with\n\
             # the two books either side of it half behind it, and\n\
             # wide-carousel is that with two books on each side.\n\
             #\n\
             # stats-card is which figures the Reading stats card shows: week\n\
             # is today's reading over the last seven days, book is what is\n\
             # left of the book you are in, and year is the books you have\n\
             # finished this year.\n\
             card-left={}\n\
             card-right={}\n\
             weather-place={place}\n\
             weather-lat={lat}\n\
             weather-lon={lon}\n\
             weather-units={}\n\
             time-zone={}\n\
             time-24={}\n\
             dark-mode={}\n\
             covers-full-screen={}\n\
             show-battery-percentage={}\n\
             sleep-screen={}\n\
             sleep-without-text={}\n\
             library-view={}\n\
             app-tiles={}\n\
             home-layout={}\n\
             stats-card={}\n\
             setup-done={}\n\
             books-epub3-only={}\n\
             {}\
             {}",
            self.cards[0].as_str(),
            self.cards[1].as_str(),
            self.units.as_str(),
            self.zone,
            if self.twenty_four { "on" } else { "off" },
            if self.dark_mode { "on" } else { "off" },
            if self.covers_full_screen { "on" } else { "off" },
            if self.show_battery_percentage { "on" } else { "off" },
            if self.sleep_my_images { "images" } else { "cover" },
            if self.sleep_without_text { "on" } else { "off" },
            self.library_view,
            self.app_tiles.as_str(),
            self.home_layout.as_str(),
            self.stats_card.as_str(),
            if self.setup_done { "on" } else { "off" },
            if self.epub3_only { "on" } else { "off" },
            self.natural.render(),
            self.lock.render()
        )
    }
}

/// An on/off key out of the file, reported rather than quietly defaulted.
///
/// The same shape the auto-rotate switch has, and for the same reason: a word
/// somebody typed by hand into a file on the card is worth a line in the log
/// when it is neither of the two words, because otherwise the setting simply
/// does not take and nothing says so.
fn switch(v: &str, key: &str, default: bool) -> bool {
    match v.trim() {
        "on" => true,
        "off" => false,
        other => {
            say!(
                "libra2-launcher2: home.conf: {key}={other:?} is neither on nor off - \
                 using {}",
                if default { "on" } else { "off" }
            );
            default
        }
    }
}

/// One coordinate out of the file, refused loudly rather than clamped.
///
/// A latitude of 951 is a typo, and a typo that became 90 would put the
/// weather cell somewhere the reader never chose and never asked about. The
/// whole location is then dropped by the caller, which is the state that says
/// "Set your location" on the glass.
fn coord(v: &str, key: &str, lo: f64, hi: f64) -> Option<f64> {
    let t = v.trim();
    // render() writes blank coordinates when no place has been selected.
    // Partial locations still receive the combined validation warning.
    if t.is_empty() { return None; }
    match t.parse::<f64>() {
        Ok(n) if n.is_finite() && (lo..=hi).contains(&n) => Some(n),
        _ => {
            say!(
                "libra2-launcher2: home.conf: {key}={t:?} is not a number between {lo} \
                 and {hi} - the weather location is being ignored"
            );
            None
        }
    }
}

/// Where home.conf lives, given the FAT mount point.
pub fn dir(onboard: &Path) -> PathBuf {
    onboard.join(MACHINERY).join(SUBDIR)
}

/// The preferences file, and whether it is anywhere durable.
///
/// `Some(dir)` is p3, mounted and checked. `None` is the honest fallback: the
/// launcher runs on defaults and saves nothing at all.
pub struct Store {
    dir: Option<PathBuf>,
    /// The mount point to ask about again before every write, or None for a
    /// store whose durable directory the session explicitly owns.
    mount: Option<PathBuf>,
    /// Where to read the mount table when that question is asked again.
    mounts: PathBuf,
}

/// The mount table, and the one place its path is written down.
pub const MOUNTS: &str = "/proc/mounts";

impl Store {
    /// Open the store against a mount point, trusting the mount table and not
    /// the existence of the directory.
    ///
    /// THE TABLE'S PATH rather than its text, since round 13. It used to be
    /// the text, read once by the caller, for the reason `sysfs::is_mounted`
    /// takes text: it is what lets this be tested against a synthetic card
    /// instead of against whatever the build machine happens to have mounted.
    /// That was right while the answer could only change at boot. It cannot be
    /// right now: the card can go to a computer while this launcher runs
    /// (docs/apps.md section 15), so the question has to be asked again before
    /// every write, and a store holding a snapshot of the answer would be
    /// holding the wrong one. The path keeps the test's grip - a test hands it
    /// a file of its own and can move the card under the store - and gives both
    /// checks one source.
    pub fn open(onboard: &Path, proc_mounts: &Path) -> Self {
        let owned = crate::platform::storage::SharedStorage::from_env().preferences;
        Self::open_with_directory(onboard, proc_mounts, owned.as_deref())
    }

    // A session may own durable storage without a removable Kobo card.
    // Invalid overrides fail closed instead of writing relative to the process.
    fn open_with_directory(onboard: &Path, proc_mounts: &Path, owned: Option<&Path>) -> Self {
        if let Some(path) = owned {
            if path.is_absolute() {
                return Store { dir: Some(path.into()), mount: None, mounts: proc_mounts.into() };
            }
            say!("libra2-ui: preferences directory must be absolute; saving disabled");
            return Store { dir: None, mount: None, mounts: proc_mounts.into() };
        }
        let target = onboard.to_string_lossy().to_string();
        let table = std::fs::read_to_string(proc_mounts).unwrap_or_default();
        if crate::sysfs::is_mounted(&table, &target) {
            Store {
                dir: Some(dir(onboard)),
                mount: Some(onboard.to_path_buf()),
                mounts: proc_mounts.to_path_buf(),
            }
        } else {
            say!(
                "libra2-launcher2: home: {target} is not mounted, so home screen \
                 choices cannot be saved. Running on defaults; nothing is being \
                 written to the system partition, because a file there would look \
                 durable and would not survive the next flash."
            );
            Store { dir: None, mount: None, mounts: proc_mounts.to_path_buf() }
        }
    }

    /// A store pointed straight at a directory, with no mount check. For the
    /// tests, which own the directory they hand it.
    #[cfg(test)]
    pub fn at(dir: PathBuf) -> Self {
        Store { dir: Some(dir), mount: None, mounts: PathBuf::from(MOUNTS) }
    }

    /// The mount, asked again, immediately before a write.
    ///
    /// `open` checks it once and that WAS the whole of it until round 13. The
    /// card can now leave while this launcher runs: `libra2-usb share` unmounts
    /// p3 and hands it to a computer (docs/apps.md section 15), and for as long
    /// as it is over there `/mnt/onboard` is an ordinary directory on p1 again.
    /// A save taken inside that window would put the reader's home screen on
    /// the very partition this file exists to escape, would look like it had
    /// worked, and would be shadowed by the real file the moment the card came
    /// back. That is the same silent lie `open` refuses, one moment later, and
    /// the answer to it is the same: write nothing and say so.
    ///
    /// It is a read of /proc/mounts per save, and saves happen when a reader
    /// changes something rather than on a timer, so it costs nothing anybody
    /// can measure.
    fn writable(&self) -> bool {
        let Some(mount) = self.mount.as_ref() else { return true };
        let table = std::fs::read_to_string(&self.mounts).unwrap_or_default();
        if crate::sysfs::is_mounted(&table, &mount.to_string_lossy()) {
            return true;
        }
        say!(
            "libra2-launcher2: home: {} is not mounted just now, so nothing is being \
             saved. The card is very likely on a computer; the choice stands for as long \
             as this launcher runs and is written the next time one is made with the card \
             back here.",
            mount.display()
        );
        false
    }

    /// True when a save would actually last.
    pub fn durable(&self) -> bool {
        self.dir.is_some()
    }

    pub fn path(&self) -> Option<PathBuf> {
        self.dir.as_ref().map(|d| d.join(FILE))
    }

    /// Read the file, or the defaults. A missing file is not an error: it is
    /// a device nobody has arranged yet.
    pub fn load(&self) -> HomePrefs {
        let Some(path) = self.path() else { return HomePrefs::default() };
        match std::fs::read_to_string(&path) {
            Ok(text) => HomePrefs::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => HomePrefs::default(),
            Err(e) => {
                say!(
                    "libra2-launcher2: home: cannot read {}: {e}. Using defaults, and \
                     NOT overwriting it - a file we could not read may still be the \
                     reader's.",
                    path.display()
                );
                HomePrefs::default()
            }
        }
    }

    /// The reader's Auto rotate switch, as a file of its own beside home.conf.
    ///
    /// A SEPARATE FILE and not a key in home.conf, for one reason: an init
    /// script has to read it before any launcher exists.
    /// `S48libra2-orientd` decides whether to start the orientation daemon at
    /// all from this file, and a shell reading one word out of a file with
    /// `cat` is a great deal harder to get wrong than a shell picking one
    /// KEY=value line out of home.conf with sed. It is the same shape the
    /// Bluetooth switch has (docs/apps.md section 9).
    ///
    /// ABSENT MEANS ON, which is the opposite of the Bluetooth switch and is
    /// not an oversight: stock ships its orientation row set to Auto rotate
    /// and ships Bluetooth off, and this file exists to match stock. The row
    /// is "Screen orientation" on Device information here, because it is the
    /// device's and not the reader app's (DEVIATIONS 341). A word
    /// that is neither is reported and read as off, and NOT rewritten - a file
    /// somebody hand-edited badly should stay where they can see it.
    pub fn auto_rotate(&self) -> bool {
        let Some(dir) = self.dir.as_ref() else {
            // No card, so nothing was ever saved and the default stands.
            return true;
        };
        let path = dir.join(crate::orient::SWITCH);
        match std::fs::read_to_string(&path) {
            Ok(text) => match text.trim() {
                "on" => true,
                "off" => false,
                other => {
                    say!(
                        "libra2-launcher2: auto rotate: {} says {other:?}, which is \
                         neither on nor off - treating it as off and leaving the file \
                         alone",
                        path.display()
                    );
                    false
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => {
                say!(
                    "libra2-launcher2: auto rotate: cannot read {}: {e}. Assuming on, \
                     which is what a fresh device does, and NOT overwriting it.",
                    path.display()
                );
                true
            }
        }
    }

    /// Write the switch. Returns false when nothing was written, which is a
    /// device with no card in it rather than a failure to record a choice.
    pub fn save_auto_rotate(&self, on: bool) -> bool {
        let Some(dir) = self.dir.as_ref() else { return false };
        if !self.writable() {
            return false;
        }
        if let Err(e) = std::fs::create_dir_all(dir) {
            say!("libra2-launcher2: auto rotate: cannot create {}: {e}", dir.display());
            return false;
        }
        let path = dir.join(crate::orient::SWITCH);
        // One word and a newline, because an init script reads it with cat and
        // a format with room for opinions is a format that will grow one.
        match std::fs::write(&path, if on { "on\n" } else { "off\n" }) {
            Ok(()) => true,
            Err(e) => {
                say!(
                    "libra2-launcher2: auto rotate: cannot write {}: {e}",
                    path.display()
                );
                false
            }
        }
    }

    /// Write the file. Loud on failure and never silent: a preference that
    /// did not save is a home screen that rearranges itself on the next boot.
    pub fn save(&self, prefs: &HomePrefs) {
        let Some(path) = self.path() else { return };
        if !self.writable() {
            return;
        }
        let Some(parent) = path.parent() else { return };
        if let Err(e) = std::fs::create_dir_all(parent) {
            say!("libra2-launcher2: home: cannot create {}: {e}", parent.display());
            return;
        }
        // Written directly rather than through a temporary file and a rename.
        // On vfat a rename over an existing name is not atomic anyway, and a
        // half-written home.conf costs a home screen back at its defaults,
        // which the next save repairs. The library got the careful treatment
        // because losing it is unrecoverable; this is not that.
        if let Err(e) = std::fs::write(&path, prefs.render()) {
            say!("libra2-launcher2: home: cannot write {}: {e}", path.display());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owned_preferences_persist_without_a_kobo_mount() {
        let scratch = Scratch::new("owned-preferences");
        let owned = scratch.0.join("preferences");
        let mounts = scratch.0.join("missing-mount-table");
        let store = Store::open_with_directory(Path::new("/mnt/onboard"), &mounts, Some(&owned));
        let wanted = HomePrefs { dark_mode: true, zone: "Europe/London".into(), ..Default::default() };
        assert!(store.durable());
        store.save(&wanted);
        assert_eq!(Store::open_with_directory(Path::new("/mnt/onboard"), &mounts, Some(&owned)).load(), wanted);
        assert!(store.save_auto_rotate(false));
        assert!(!store.auto_rotate());
    }

    #[test]
    fn relative_preferences_override_cannot_write() {
        let store = Store::open_with_directory(Path::new("/mnt/onboard"), Path::new("/proc/mounts"), Some(Path::new("preferences")));
        assert!(!store.durable());
        assert!(store.path().is_none());
        assert!(!store.save_auto_rotate(false));
    }

    #[test]
    fn dark_mode_survives_restart_and_old_configs_stay_light() {
        let scratch = Scratch::new("dark-mode");
        let store = Store::at(dir(&scratch.0));
        for on in [true, false] {
            let wanted = HomePrefs { dark_mode: on, ..Default::default() };
            store.save(&wanted);
            assert_eq!(store.load(), wanted);
        }
        assert!(!HomePrefs::parse("reader=reader\n").dark_mode);
        assert!(!HomePrefs::parse("dark-mode=invalid\n").dark_mode);
    }


    /// THE TWO SPELLINGS OF THE LAUNCHER'S DIRECTORY AGREE.
    ///
    /// Round 30 put the sync account beside `home.conf`, and the READER reads
    /// that file - so `libra2-ui/src/kosync.rs` had to name the path without reaching
    /// through this module, which carries the home screen, the weather place
    /// and a mount check and has no business being linked into a reader. Two
    /// spellings of one path is exactly the drift `libra2-ui/src/store.rs`'s own
    /// `the_two_halves_of_the_data_directory_agree` exists to catch, so this
    /// is that test from the other end.
    #[test]
    fn the_sync_account_is_in_the_launchers_own_directory() {
        assert_eq!(crate::kosync::MACHINERY, MACHINERY);
        assert_eq!(crate::kosync::LAUNCHER_SUBDIR, SUBDIR);
        // ROUND 55: and the word index's own third spelling, for the same
        // reason and from the same end. Its directory is a SIBLING of the
        // launcher's rather than inside it, because the launcher writes none
        // of those files: the reader does.
        assert_eq!(crate::words::MACHINERY, MACHINERY);
        assert_eq!(
            crate::words::dir(Path::new("/mnt/onboard")),
            Path::new("/mnt/onboard/libra2-linux/index")
        );
        let onboard = Path::new("/mnt/onboard");
        assert_eq!(crate::kosync::dir(onboard), dir(onboard));
        assert_eq!(
            crate::kosync::account_path(onboard),
            Path::new("/mnt/onboard/libra2-linux/launcher/sync.conf")
        );
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(tag: &str) -> Self {
            let mut p = std::env::temp_dir();
            p.push(format!("libra2-prefs-test-{}-{}", tag, std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).expect("scratch");
            Scratch(p)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A mount table of the test's own, so the card can be put in and taken out
    /// under a store that is already open.
    ///
    /// A FILE and not a string, because that is what the store reads: the same
    /// path answers `open`'s question and every later `writable`, which is the
    /// whole point of round 13's change.
    fn mount_table(scratch: &Scratch, lines: &str) -> PathBuf {
        let path = scratch.0.join("proc-mounts");
        std::fs::write(&path, lines).expect("mount table");
        path
    }

    #[test]
    fn a_device_nobody_has_arranged_yet_has_defaults_not_an_error() {
        let s = Scratch::new("fresh");
        let store = Store::at(dir(&s.0));
        assert_eq!(store.load(), HomePrefs::default());
        assert_eq!(
            HomePrefs::default().cards,
            [Card::Weather, Card::Stats],
            "the shipping arrangement, left to right"
        );
    }

    #[test]
    fn battery_percentage_ships_off_and_persists_without_changing_other_preferences() {
        assert!(!HomePrefs::default().show_battery_percentage);
        assert!(!HomePrefs::parse("show-battery-percentage=yes\n").show_battery_percentage);
        let scratch = Scratch::new("battery-percentage");
        let store = Store::at(dir(&scratch.0));
        let mut want = HomePrefs { show_battery_percentage: true, covers_full_screen: true, ..Default::default() };
        store.save(&want);
        assert_eq!(store.load(), want);
        want.show_battery_percentage = false;
        store.save(&want);
        assert_eq!(store.load(), want);
    }

    #[test]
    fn clean_sleep_options_agree_between_launcher_and_reader() {
        assert!(!HomePrefs::default().sleep_without_text);
        let scratch = Scratch::new("clean-sleep");
        let path = scratch.0.join("home.conf");
        for full_screen in [false, true] {
            for without_text in [false, true] {
                let prefs = HomePrefs { covers_full_screen: full_screen, sleep_without_text: without_text, ..Default::default() };
                std::fs::write(&path, prefs.render()).unwrap();
                assert_eq!(HomePrefs::parse(&prefs.render()), prefs);
                assert_eq!(crate::face::Options::read(&path), crate::face::Options { full_screen, without_text, my_images: false });
            }
        }
    }

    #[test]
    fn the_covers_switch_ships_off_and_survives_a_round_trip() {
        // Round 17c B3. Stock ships `Show book covers full screen` unticked -
        // which is why the photograph the framed face is measured from shows
        // the framed face - so this device ships it off too.
        assert!(!HomePrefs::default().covers_full_screen);
        let s = Scratch::new("covers");
        let store = Store::at(dir(&s.0));
        let want = HomePrefs { covers_full_screen: true, ..Default::default() };
        store.save(&want);
        assert_eq!(store.load(), want, "the switch forgot itself across a save");
        assert!(store.load().covers_full_screen);
        // The key is on the card in the file's own words, so a person reading
        // home.conf can see what it is.
        let text = std::fs::read_to_string(store.path().expect("a path")).expect("home.conf");
        assert!(text.contains("covers-full-screen=on\n"), "{text}");
        assert!(text.contains("Show book covers full screen"), "{text}");
        // A file with no such key is a device that has never opened the page.
        assert!(!HomePrefs::parse("reader=reader\n").covers_full_screen);
        // And a word that is neither is reported and read as off.
        assert!(!HomePrefs::parse("covers-full-screen=yes\n").covers_full_screen);
        store.save(&HomePrefs::default());
        let text = std::fs::read_to_string(store.path().expect("a path")).expect("home.conf");
        assert!(text.contains("covers-full-screen=off\n"), "{text}");
    }

    #[test]
    fn the_time_zone_and_the_clock_switch_survive_a_round_trip() {
        let s = Scratch::new("clock");
        let store = Store::at(dir(&s.0));
        let want = HomePrefs {
            zone: "Europe/London".into(),
            twenty_four: false,
            ..Default::default()
        };
        store.save(&want);
        assert_eq!(store.load(), want);
        // A file with neither key in it is a device that has never opened the
        // page, and the defaults are UTC and 24 hours.
        let p = HomePrefs::parse("reader=koreader\n");
        assert_eq!(p.zone, "");
        assert!(p.twenty_four);
        // A word that is neither on nor off is reported and read as the
        // default, and NOT rewritten: a file somebody hand-edited badly should
        // stay where they can see it.
        assert!(HomePrefs::parse("time-24=maybe\n").twenty_four);
    }

    #[test]
    fn what_was_written_is_what_comes_back() {
        let s = Scratch::new("roundtrip");
        let store = Store::at(dir(&s.0));
        let want = HomePrefs {
            cards: [Card::Stats, Card::Weather],
            ..Default::default()
        };
        store.save(&want);
        assert_eq!(store.load(), want);
    }

    /// The whole reason this file is on p3.
    ///
    /// A p1 flash replaces the system partition wholesale: /var/lib/libra2 and
    /// everything else on it is gone. The card is untouched. This wipes the
    /// p1 side and proves the choices are still there afterwards, which is the
    /// property that was NOT true of KOReader's library until 2fc1be6.
    #[test]
    fn home_choices_survive_a_p1_wipe() {
        let card = Scratch::new("card");
        let p1 = Scratch::new("p1");
        std::fs::create_dir_all(p1.0.join("var/lib/libra2")).expect("p1 state");

        let store = Store::at(dir(&card.0));
        let want = HomePrefs {
            cards: [Card::Stats, Card::Weather],
            ..Default::default()
        };
        store.save(&want);
        assert!(store.path().expect("a path").exists(), "it must be on the card");

        // fastboot flash rootfs, in one line.
        std::fs::remove_dir_all(&p1.0).expect("wipe p1");
        assert!(!p1.0.exists());

        // A fresh launcher on the rebuilt system reads the same store.
        let after = Store::at(dir(&card.0));
        assert_eq!(after.load(), want, "the flash took the home screen with it");
    }

    #[test]
    fn a_card_that_left_for_a_computer_stops_being_written_to() {
        // Round 13's window, and the reason the mount is asked again on every
        // write rather than once at startup. The store was opened while the
        // card was here; `libra2-usb share` then unmounted it and handed it to
        // a computer, so /mnt/onboard is an ordinary directory on p1 for as
        // long as it is over there.
        let s = Scratch::new("gone-to-a-computer");
        let onboard = s.0.join("mnt/onboard");
        std::fs::create_dir_all(&onboard).expect("mount point");
        let target = onboard.to_string_lossy().to_string();
        let mounts = mount_table(&s, &format!("/dev/mmcblk0p3 {target} vfat rw 0 0\n"));
        let store = Store::open(&onboard, &mounts);
        assert!(store.durable(), "it was mounted when the launcher started");

        // And now it is not: the card has gone to a computer and the mount
        // table says so. The directory is still there, which is exactly what
        // makes this dangerous - every write into it would succeed, on p1.
        std::fs::write(&mounts, "/dev/root / ext4 rw 0 0\n").expect("the card left");
        store.save(&HomePrefs { cards: [Card::Stats, Card::Weather], ..Default::default() });
        assert!(
            !onboard.join(MACHINERY).exists(),
            "a save while the card is on a computer would land on the system partition"
        );
        assert!(!store.save_auto_rotate(false), "and so would the rotation switch");
        assert!(!onboard.join(MACHINERY).exists());
    }

    #[test]
    fn an_unmounted_card_saves_nothing_anywhere() {
        // The silent lie this guards: /mnt/onboard with p3 absent is an
        // ordinary directory on p1, so a save would appear to work and would
        // be destroyed by the next flash. Nothing is written at all.
        let s = Scratch::new("unmounted");
        let onboard = s.0.join("mnt/onboard");
        std::fs::create_dir_all(&onboard).expect("a directory that is not a mount");
        let mounts = mount_table(&s, "/dev/root / ext4 rw 0 0\n");
        let store = Store::open(&onboard, &mounts);
        assert!(!store.durable());
        store.save(&HomePrefs { cards: [Card::Stats, Card::Weather], ..Default::default() });
        assert!(!onboard.join(MACHINERY).exists(), "nothing may be written to p1");
        assert_eq!(store.load(), HomePrefs::default());
    }

    #[test]
    fn a_mounted_card_is_trusted_and_a_directory_alone_is_not() {
        let s = Scratch::new("mountcheck");
        let onboard = s.0.join("mnt/onboard");
        std::fs::create_dir_all(&onboard).expect("mount point");
        let target = onboard.to_string_lossy().to_string();
        let mounts = mount_table(&s, &format!("/dev/mmcblk0p3 {target} vfat rw 0 0\n"));
        let store = Store::open(&onboard, &mounts);
        assert!(store.durable());
        store.save(&HomePrefs { cards: [Card::Stats, Card::Weather], ..Default::default() });
        assert_eq!(store.load().cards, [Card::Stats, Card::Weather]);
    }

    #[test]
    fn the_file_is_editable_by_hand_and_survives_being_edited_badly() {
        // It is a text file on a FAT partition; somebody will open it in
        // Notepad. Comments, blank lines and unknown keys must all be fine,
        // and a bad card value must not take the launcher with it.
        //
        // `reader=` and `widget=` are round 20's keys and are two of the
        // unknown ones now: a file written by the launcher before round 21
        // opens here and loses nothing that still exists.
        let p = HomePrefs::parse(
            "# mine\n\nreader = koreader \ncard-left =  stats \ncard-right=sundial\n\
             widget=storage\nfuture-key=x\n",
        );
        assert_eq!(p.cards, [Card::Stats, Card::Stats], "the bad one falls to its default");
    }

    #[test]
    fn what_it_writes_is_what_it_can_read() {
        // The rendered file has to parse back to itself, or a save quietly
        // changes the settings it was saving.
        for cards in [[Card::Weather, Card::Stats], [Card::Stats, Card::Weather]] {
            for u in [crate::weather::Units::Metric, crate::weather::Units::Imperial] {
                for place in [
                    None,
                    Some(crate::weather::Place {
                        name: "Waddesdon".into(),
                        lat: 51.8450,
                        lon: -0.9430,
                    }),
                ] {
                    let a = HomePrefs {
                        cards,
                        place,
                        units: u,
                        zone: "Europe/London".into(),
                        twenty_four: false,
                        covers_full_screen: true,
                        dark_mode: true,
                        show_battery_percentage: true,
                        sleep_without_text: true,
                        sleep_my_images: true,
                        library_view: "cover".into(),
                        app_tiles: TileStyle::Bold,
                        home_layout: Layout::Carousel,
                        stats_card: StatsCard::Year,
                        // ROUND 53: the schedule's four keys go through the same door.
                        natural: crate::natural::Schedule {
                            on: true,
                            bedtime: 23 * 60,
                            wake: 6 * 60 + 30,
                            day: 0.4,
                        },
                        lock: {
                            let mut l = crate::lock::Lock::default();
                            l.set("1234", "0123456789abcdef").unwrap();
                            l
                        },
                        setup_done: true,
                        epub3_only: true,
                    };
                    assert_eq!(HomePrefs::parse(&a.render()), a);
                }
            }
        }
    }

    /// The weather place is the second thing in this file that a flash must
    /// not take, and it is the one this round adds. Same wipe, same store.
    #[test]
    fn the_weather_location_survives_a_p1_wipe_too() {
        let card = Scratch::new("weather-card");
        let p1 = Scratch::new("weather-p1");
        // The forecast itself lives here, on the partition a flash replaces,
        // because a reading is cache. The PLACE must not.
        std::fs::create_dir_all(p1.0.join("var/lib/libra2/launcher")).expect("p1 state");
        std::fs::write(p1.0.join("var/lib/libra2/launcher/weather.json"), "{}")
            .expect("a cached reading");

        let store = Store::at(dir(&card.0));
        let want = HomePrefs {
            place: Some(crate::weather::Place {
                name: "Waddesdon".into(),
                lat: 51.8450,
                lon: -0.9430,
            }),
            units: crate::weather::Units::Imperial,
            ..Default::default()
        };
        store.save(&want);

        std::fs::remove_dir_all(&p1.0).expect("wipe p1");
        assert_eq!(Store::at(dir(&card.0)).load(), want);
    }

    /// Three keys or none. A hand-edited file with a name and no coordinates
    /// would otherwise be a location the fetcher could not use and the cell
    /// would claim to have.
    #[test]
    fn half_a_location_is_no_location() {
        let p = HomePrefs::parse("weather-place=Waddesdon\n");
        assert_eq!(p.place, None);
        let p = HomePrefs::parse("weather-lat=51.845\nweather-lon=-0.943\n");
        assert_eq!(p.place, None);
        let p = HomePrefs::parse(
            "weather-place=Waddesdon\nweather-lat=51.845\nweather-lon=-0.943\n",
        );
        assert_eq!(
            p.place,
            Some(crate::weather::Place {
                name: "Waddesdon".into(),
                lat: 51.845,
                lon: -0.943
            })
        );
    }

    /// A coordinate that is not one is refused rather than clamped: 951 is a
    /// typo, and a typo silently becoming 90 is a weather cell reporting the
    /// Arctic in the reader's own town's name.
    #[test]
    fn a_coordinate_that_is_not_one_takes_the_whole_location_with_it() {
        for bad in ["951", "north", "", "1e400", "nan"] {
            let text =
                format!("weather-place=Home\nweather-lat={bad}\nweather-lon=-0.943\n");
            assert_eq!(HomePrefs::parse(&text).place, None, "lat={bad:?}");
        }
        // And the legal extremes are still legal.
        let text = "weather-place=South Pole\nweather-lat=-90\nweather-lon=180\n";
        assert!(HomePrefs::parse(text).place.is_some());
    }

    /// Auto rotate is durable state, and the whole point of it being on the
    /// card is that a flash does not turn it back on for somebody who turned
    /// it off. Same wipe, same store, same argument as the two above.
    #[test]
    fn auto_rotate_survives_a_p1_wipe() {
        let card = Scratch::new("rotate-card");
        let p1 = Scratch::new("rotate-p1");
        std::fs::create_dir_all(p1.0.join("var/lib/libra2")).expect("p1 state");

        let store = Store::at(dir(&card.0));
        // A fresh device has never been asked, and the default is ON, because
        // that is what stock's own orientation row ships as.
        assert!(store.auto_rotate(), "a device nobody has asked auto rotates");

        assert!(store.save_auto_rotate(false));
        assert!(!store.auto_rotate());

        std::fs::remove_dir_all(&p1.0).expect("wipe p1");
        assert!(
            !Store::at(dir(&card.0)).auto_rotate(),
            "the flash turned auto rotate back on behind the reader"
        );

        assert!(store.save_auto_rotate(true));
        assert!(store.auto_rotate(), "and it can be turned back on");
    }

    /// It is a one-word file on a FAT partition; somebody will open it. A word
    /// that is neither on nor off is read as off and LEFT ALONE, so whoever
    /// typed it can still see what they typed.
    #[test]
    fn a_switch_that_says_something_else_is_off_and_is_not_rewritten() {
        let card = Scratch::new("rotate-junk");
        let d = dir(&card.0);
        std::fs::create_dir_all(&d).expect("dir");
        let path = d.join(crate::orient::SWITCH);
        std::fs::write(&path, "sometimes
").expect("write");
        let store = Store::at(d);
        assert!(!store.auto_rotate());
        assert_eq!(std::fs::read_to_string(&path).expect("read"), "sometimes\n");
    }

    /// The same rule the rest of this file lives by: with no card, nothing is
    /// written anywhere, because a file on p1 would look durable and would not
    /// be.
    #[test]
    fn an_unmounted_card_saves_no_switch_either() {
        let s = Scratch::new("rotate-unmounted");
        let onboard = s.0.join("mnt/onboard");
        std::fs::create_dir_all(&onboard).expect("a directory that is not a mount");
        let store = Store::open(&onboard, &mount_table(&s, "/dev/root / ext4 rw 0 0\n"));
        assert!(!store.durable());
        assert!(!store.save_auto_rotate(false), "it must report that it saved nothing");
        assert!(!onboard.join(MACHINERY).exists(), "nothing may be written to p1");
        // And it reads back as the default rather than as the value that was
        // not saved, which is the honest answer.
        assert!(store.auto_rotate());
    }

    /// The switch and home.conf are separate files in the same directory, and
    /// neither may disturb the other: the switch is read by a shell script at
    /// boot and home.conf is not.
    #[test]
    fn the_switch_and_home_conf_do_not_tread_on_each_other() {
        let card = Scratch::new("rotate-beside");
        let store = Store::at(dir(&card.0));
        let want = HomePrefs { cards: [Card::Stats, Card::Weather], ..Default::default() };
        store.save(&want);
        assert!(store.save_auto_rotate(false));
        assert_eq!(store.load(), want);
        assert!(!store.auto_rotate());
        store.save(&HomePrefs { covers_full_screen: true, ..want.clone() });
        assert!(!store.auto_rotate(), "saving home.conf must not reset the switch");
    }

    /// A file written before this round had no weather keys in it at all. It
    /// must still open, on the same rule that lets a file from a LATER
    /// launcher open: unknown keys are ignored and absent ones are defaults.
    #[test]
    fn a_file_from_before_the_weather_still_opens() {
        // Every key in it is one round 21 removed, so this is also the proof
        // that the file a device is carrying today opens on the new build with
        // nothing lost that still exists: the two cards are the shipping pair
        // and the weather is where it always was.
        let old = "reader=koreader\nterminal=terminal\nwidget=storage\n";
        let p = HomePrefs::parse(old);
        assert_eq!(p.cards, [Card::Weather, Card::Stats]);
        assert_eq!(p.place, None);
        assert_eq!(p.units, crate::weather::Units::Metric);
    }

    /// Round 35. The tile's style is a word in the file, and the four words
    /// are the four the chooser offers.
    #[test]
    fn the_app_tile_style_ships_as_the_ink_plate() {
        // The ruling's own default, and the state of a device nobody has
        // opened the row on: no key at all reads as `ink`.
        assert_eq!(HomePrefs::default().app_tiles, TileStyle::Ink);
        assert_eq!(HomePrefs::parse("card-left=stats\n").app_tiles, TileStyle::Ink);
        assert_eq!(TileStyle::ALL[0], TileStyle::Ink, "the default is the first option too");
    }

    #[test]
    fn every_app_tile_style_is_one_word_and_one_name() {
        // Four keys, four names, all distinct, and each name comes back to the
        // style it belongs to. The chooser hands its own word back, so this is
        // the round trip the page actually makes.
        let keys: Vec<&str> = TileStyle::ALL.iter().map(|s| s.as_str()).collect();
        assert_eq!(keys, ["ink", "ink-bold", "bold", "line"]);
        let names: Vec<&str> = TileStyle::ALL.iter().map(|s| s.title()).collect();
        assert_eq!(names, ["Ink plate", "Ink plate, bold glyph", "Bold glyph", "Line glyph"]);
        for s in TileStyle::ALL {
            assert_eq!(TileStyle::parse(s.as_str()), s, "{} did not parse back", s.as_str());
            assert_eq!(TileStyle::of_title(s.title()), Some(s), "{} lost its name", s.title());
        }
        // A name off no list at all is refused rather than guessed at.
        assert_eq!(TileStyle::of_title("Ink"), None);
        assert_eq!(TileStyle::of_title(""), None);
    }

    #[test]
    fn the_chooser_list_and_the_tick_agree_with_each_other() {
        // What the page draws and where the tick goes come out of one place,
        // so the row a reader sees ticked is the style the file carries.
        assert_eq!(TileStyle::titles().len(), TileStyle::ALL.len());
        for (i, s) in TileStyle::ALL.iter().enumerate() {
            assert_eq!(s.index(), i as i32);
            assert_eq!(TileStyle::titles()[i], s.title());
            assert_eq!(TileStyle::of_title(TileStyle::titles()[i]), Some(*s));
        }
    }

    #[test]
    fn a_style_the_file_has_no_word_for_is_the_default_and_is_said_out_loud() {
        // Same rule as a card that is neither weather nor stats: a typo in a
        // hand-edited file falls to the default and leaves a line in the log,
        // rather than the setting quietly not taking.
        assert_eq!(HomePrefs::parse("app-tiles=inkbold\n").app_tiles, TileStyle::Ink);
        assert_eq!(HomePrefs::parse("app-tiles=\n").app_tiles, TileStyle::Ink);
        // And the value is trimmed, because a person typing this by hand puts
        // spaces round the equals sign.
        assert_eq!(HomePrefs::parse("app-tiles = line \n").app_tiles, TileStyle::Line);
    }

    #[test]
    fn the_app_tile_style_survives_a_round_trip_and_is_readable_on_the_card() {
        let s = Scratch::new("tiles");
        let store = Store::at(dir(&s.0));
        for style in TileStyle::ALL {
            let want = HomePrefs { app_tiles: style, ..Default::default() };
            store.save(&want);
            assert_eq!(store.load(), want, "{} forgot itself across a save", style.as_str());
            let text =
                std::fs::read_to_string(store.path().expect("a path")).expect("home.conf");
            assert!(text.contains(&format!("app-tiles={}\n", style.as_str())), "{text}");
        }
        // The file says what the four words are, because it is a text file on
        // a FAT partition that any computer can open.
        let text = std::fs::read_to_string(store.path().expect("a path")).expect("home.conf");
        assert!(text.contains("ink, ink-bold, bold"), "{text}");
    }

    // --- round 39: the second Home layout ---------------------------------

    #[test]
    fn a_device_nobody_has_been_near_draws_the_stock_home() {
        // The ruling's own default: the carousel is an option and not a
        // replacement, so a file that has never mentioned it draws stock's.
        assert_eq!(HomePrefs::default().home_layout, Layout::Stock);
        assert_eq!(HomePrefs::parse("card-left=stats\n").home_layout, Layout::Stock);
        assert_eq!(Layout::ALL[0], Layout::Stock, "and the default is the first option too");
    }

    #[test]
    fn every_home_layout_is_one_word_and_one_name() {
        let keys: Vec<&str> = Layout::ALL.iter().map(|l| l.as_str()).collect();
        assert_eq!(keys, vec!["kobo", "carousel", "wide-carousel"]);
        // Display names are device-neutral; persisted keys remain compatible.
        let names: Vec<&str> = Layout::ALL.iter().map(|l| l.title()).collect();
        assert_eq!(names, vec!["Standard", "Carousel", "Wide carousel"]);
        // TWO OF THE THREE ARE CAROUSELS, which is the question the swipe, the
        // page keys and the long-press menu ask rather than which one it is.
        let rings: Vec<bool> = Layout::ALL.iter().map(|l| l.is_carousel()).collect();
        assert_eq!(rings, vec![false, true, true]);
        for l in Layout::ALL {
            assert_eq!(Layout::parse(l.as_str()), l, "{} did not parse back", l.as_str());
            assert_eq!(Layout::of_title(l.title()), Some(l), "{} lost its name", l.title());
        }
        assert_eq!(Layout::of_title("kobo"), None, "the file's word is not the page's name");
        assert_eq!(Layout::of_title(""), None);
    }

    #[test]
    fn the_layout_chooser_and_its_tick_agree_with_each_other() {
        assert_eq!(Layout::titles().len(), Layout::ALL.len());
        for (i, l) in Layout::ALL.iter().enumerate() {
            assert_eq!(l.index(), i as i32);
            assert_eq!(Layout::titles()[i], l.title());
            assert_eq!(Layout::of_title(Layout::titles()[i]), Some(*l));
        }
    }

    #[test]
    fn a_layout_the_file_has_no_word_for_is_the_default_and_is_said_out_loud() {
        assert_eq!(HomePrefs::parse("home-layout=stock\n").home_layout, Layout::Stock);
        assert_eq!(HomePrefs::parse("home-layout=\n").home_layout, Layout::Stock);
        assert_eq!(
            HomePrefs::parse("home-layout = carousel \n").home_layout,
            Layout::Carousel
        );
        // The third word (round 39d), and the near miss that is not it: a
        // hand-edited file that says `wide` is reported and read as the
        // default rather than guessed at.
        assert_eq!(
            HomePrefs::parse("home-layout=wide-carousel\n").home_layout,
            Layout::Wide
        );
        assert_eq!(HomePrefs::parse("home-layout=wide\n").home_layout, Layout::Stock);
    }

    #[test]
    fn the_home_layout_survives_a_round_trip_and_is_readable_on_the_card() {
        let s = Scratch::new("layout");
        let store = Store::at(dir(&s.0));
        for layout in Layout::ALL {
            let want = HomePrefs { home_layout: layout, ..Default::default() };
            store.save(&want);
            assert_eq!(store.load(), want, "{} forgot itself across a save", layout.as_str());
            let text =
                std::fs::read_to_string(store.path().expect("a path")).expect("home.conf");
            assert!(text.contains(&format!("home-layout={}\n", layout.as_str())), "{text}");
        }
        let text = std::fs::read_to_string(store.path().expect("a path")).expect("home.conf");
        assert!(text.contains("home-layout is which Home is drawn"), "{text}");
    }

    // --- round 47: which figures the Reading stats card shows ---------------

    /// ROUND 62 MOVED THE DEFAULT to the book, with the ring that draws it.
    #[test]
    fn the_stats_card_ships_on_this_book() {
        assert_eq!(HomePrefs::default().stats_card, StatsCard::Book);
        // And a file that has never carried the key is a device that has
        // never opened the row, which is the same default.
        assert_eq!(HomePrefs::parse("card-left=stats\n").stats_card, StatsCard::Book);
        // A device that HAS been told keeps what it was told, which is what
        // makes this a default rather than a setting.
        assert_eq!(HomePrefs::parse("stats-card=week\n").stats_card, StatsCard::Week);
        assert_eq!(HomePrefs::parse("stats-card=year\n").stats_card, StatsCard::Year);
    }

    #[test]
    fn every_stats_card_form_is_one_word_and_one_name() {
        let mut words = std::collections::BTreeSet::new();
        let mut names = std::collections::BTreeSet::new();
        for form in StatsCard::ALL {
            assert!(words.insert(form.as_str()), "{:?} shares a word", form);
            assert!(names.insert(form.title()), "{:?} shares a name", form);
            assert_eq!(StatsCard::parse(form.as_str()), form);
            assert_eq!(StatsCard::of_title(form.title()), Some(form));
            assert_eq!(StatsCard::ALL[form.index() as usize], form);
        }
        assert_eq!(StatsCard::titles().len(), StatsCard::ALL.len());
        // THE CHOOSER'S ORDER IS THE RULING'S and it did not move with the
        // default: the three are still listed week, book, year.
        assert_eq!(StatsCard::titles(), ["This week", "This book", "This year"]);
        // A word this build does not know is reported and read as the
        // default, which is every other chooser's rule in this file.
        assert_eq!(StatsCard::parse("fortnight"), StatsCard::Book);
        assert_eq!(StatsCard::parse(""), StatsCard::Book);
        assert_eq!(StatsCard::parse(" year "), StatsCard::Year);
    }

    #[test]
    fn the_stats_card_survives_a_round_trip_and_is_readable_on_the_card() {
        let s = Scratch::new("stats-card");
        let store = Store::at(dir(&s.0));
        for form in StatsCard::ALL {
            let want = HomePrefs { stats_card: form, ..Default::default() };
            store.save(&want);
            assert_eq!(store.load(), want, "{} forgot itself across a save", form.as_str());
            let text =
                std::fs::read_to_string(store.path().expect("a path")).expect("home.conf");
            assert!(text.contains(&format!("stats-card={}\n", form.as_str())), "{text}");
        }
        let text = std::fs::read_to_string(store.path().expect("a path")).expect("home.conf");
        assert!(text.contains("stats-card is which figures"), "{text}");
    }
}
