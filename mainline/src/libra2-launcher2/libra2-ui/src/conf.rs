//! `reader.conf`: the five things the reading view remembers.
//!
//! The launcher's own preferences idiom (`libra2-ui/src/prefs.rs`): a flat `KEY=value`
//! file with a comment header, unknown keys ignored so a file written by a
//! later build still opens here, and a value this build does not know
//! REPORTED and then defaulted rather than quietly becoming the default.
//!
//! # Where it lives
//!
//! `reader.conf` lives beside the durable reading records in `LIBRA2_DATA_DIR`
//! (`/mnt/onboard/libra2-linux/reader` on the card). It survives a p1 image
//! replacement. With no data directory, `store.rs` falls back to
//! `LIBRA2_STATE_DIR` and reports that the state is not durable. Reader round
//! 11 migrated the old p1 records; see `libra2-ui/src/store.rs`.
//!
//! THE ONE KEY THAT WANTS A HOME OUTSIDE THIS FILE is `rotate`. A rotation
//! lock is a device-wide thing on stock, so the choice is also written where
//! the shell's own switch lives, on the card. See [`AUTO_ROTATE_PATH`] and
//! `docs/reader/round-4-bars.md`.
//!
//! # Why this file imports nothing but its neighbours
//!
//! `libra2-ui/src/zones.rs`'s reason, with three exceptions: the two band
//! settings are `bands::Value`, the device's typography record is
//! `typography::Typography`, and how many searches are remembered is
//! `geom::SEARCH_HISTORY`, because the sheet that draws them and the file that
//! holds them must not disagree about ten. All three are already in the pure
//! set, so `libra2-reader/tests/reader-pure.rs` checks this file by the crate's ordinary
//! `cargo test` with no feature, no engine and no panel.
//!
//! # The sixth key that is not a key, reader round 5
//!
//! The device's typography record lives here too, as one line per control that
//! has been touched, in the same flat idiom. It is the record a book that has
//! never been opened starts from: a per-book value wins, a per-book `None`
//! falls through to this, and a `None` here is the reader's own base. See
//! `libra2-ui/src/typography.rs` for the whole precedence and what each `None`
//! means at the engine.

use crate::bands::Value;
use crate::settings::{Buttons, Refresh, TurnBy};
use crate::speed::{Roll, Speed};
use crate::typography::Typography;
use crate::zones::Layout;

/// The file's name, in the reader's own state directory.
pub const FILE: &str = "reader.conf";

/// Where the shell keeps the device's rotation switch: the launcher's own
/// preferences directory on the card, and the file `orient::SWITCH` names.
///
/// Written as a path rather than reached through `prefs.rs` because that
/// module pulls the weather and the whole sysfs surface in behind it, and this
/// reader needs one word in one file. The path is the same one
/// `prefs::dir(onboard).join(orient::SWITCH)` produces, and
/// `tests/89c-reader.sh` holds the two to each other.
pub const AUTO_ROTATE_PATH: &str = "/mnt/onboard/libra2-linux/launcher/auto-rotate";

/// The launcher's own home.conf, which the status strip's clock reads two keys
/// out of. Same directory, same reason.
pub const HOME_CONF_PATH: &str = "/mnt/onboard/libra2-linux/launcher/home.conf";

/// The mount the two paths above are on. Checked before either is written,
/// which is `prefs.rs`'s rule: with p3 unmounted, `/mnt/onboard` is an
/// ordinary empty directory on p1 and writing there would look as though it
/// had worked and would be destroyed by the next flash.
pub const ONBOARD: &str = "/mnt/onboard";

/// What the rotate menu is set to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rotate {
    /// Follow the device, which is the shell's own switch on.
    Auto,
    Portrait,
    Landscape,
}

impl Rotate {
    /// The three, in the order the rotate menu and the Reading orientation
    /// menu both draw them.
    pub const ALL: [Rotate; 3] = [Rotate::Auto, Rotate::Portrait, Rotate::Landscape];
    pub const MANUAL: [Rotate; 2] = [Rotate::Portrait, Rotate::Landscape];
    pub fn choices(has_gyro: bool) -> &'static [Rotate] {
        if has_gyro {
            &Self::ALL
        } else {
            &Self::MANUAL
        }
    }

    /// The words on the glass, which `libra2-ui/src/settings.rs` also holds for
    /// the settings page's own menu. The test at the foot of this file keeps
    /// the two lists the same list.
    pub fn label(self) -> &'static str {
        match self {
            Rotate::Auto => "Auto rotate",
            Rotate::Portrait => "Portrait",
            Rotate::Landscape => "Landscape",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Rotate::Auto => "auto",
            Rotate::Portrait => "portrait",
            Rotate::Landscape => "landscape",
        }
    }

    pub fn parse(v: &str) -> Rotate {
        match v.trim() {
            "auto" => Rotate::Auto,
            "portrait" => Rotate::Portrait,
            "landscape" => Rotate::Landscape,
            other => {
                say!(
                    "libra2-reader: reader.conf: rotate={other:?} is not one of auto, \
                     portrait, landscape - using auto"
                );
                Rotate::Auto
            }
        }
    }

    /// The word the shell's own switch takes for this choice.
    ///
    /// Auto rotate is the switch on; either lock is the switch off, which is
    /// what makes a lock chosen in a book a lock for the whole device, the way
    /// stock's is.
    pub fn switch_word(self) -> &'static str {
        match self {
            Rotate::Auto => "on\n",
            Rotate::Portrait | Rotate::Landscape => "off\n",
        }
    }
}

/// The whole file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Conf {
    /// The header band. Stock ships Pages left in chapter and so do we.
    pub header: Value,
    /// The footer band. Stock ships Pages left in book.
    pub footer: Value,
    /// Show book progress bar. Stock ships it on (`fb-120604`).
    pub progress: bool,
    /// Were the bars up when the reader last closed a book?
    ///
    /// The brief asks for this per book, with the position; the file it also
    /// asks for is flat, and a flat file cannot be per book. This is the flat
    /// one, so it is the LAST state rather than each book's own, and
    /// `docs/reader/round-4-bars.md` says which of the two the round took and
    /// what per-book would cost.
    pub bars: bool,
    pub rotate: Rotate,
    /// The device-wide typography, reader round 5. A control touched in any
    /// book is written here as well as in that book's own record, so a reader
    /// who likes one size gets it in the next book they open.
    pub typography: Typography,
    /// The searches this device remembers, most recent first (reader round 6).
    ///
    /// ONE KEY PER SEARCH, repeated, rather than one key with a separator in
    /// it. A reader can type any character into the search field, so any
    /// separator would be a character they could break the file with; a
    /// repeated key cannot be broken, because the only thing a value here
    /// cannot carry is a newline and neither can a search. `conf::pairs`
    /// keeps the order it read them in, so the list round trips most recent
    /// first without a number on each line.
    ///
    /// Device wide and not per book, which is what `fb-115552` implies and
    /// what a reader looking for the same word in two books wants.
    pub searches: Vec<String>,

    // --- reader round 8: Reading settings page 2 ---------------------------
    /// `Refresh the screen every:`, which is round 3's flash cadence made
    /// settable. Stock's own menu is 1 to 10 pages or Chapter.
    pub refresh: Refresh,
    /// Publisher page references in the page-count footer. The persisted key
    /// remains `adobe-pages` for compatibility; no Adobe pagination is used.
    /// Screen-page progress and reading-speed calculations stay unchanged.
    pub adobe_pages: bool,
    /// `Dark Mode:`. The page and the chrome inverted, drawn through the
    /// panel's eclipse waveforms. See `libra2-reader/src/dark.rs`.
    pub dark: bool,
    /// Which of the four onscreen-control arrangements the tap zones use.
    pub layout: Layout,
    /// `Pinch to adjust font size:`.
    pub pinch: bool,
    /// `Swipe left edge to adjust brightness:`.
    pub edge_brightness: bool,
    /// `Page forward and back by:`.
    pub turn_by: TurnBy,
    /// The BUTTON CONTROLS band on page 1: which side key turns which way.
    pub buttons: Buttons,

    // --- reader round 8: the reading-speed record --------------------------
    /// Every page and every second this device has read, over every book.
    ///
    /// It is what `Time remaining` falls back to in a book with no record of
    /// its own, and what the statistics sheet's ALL ITEMS band reads.
    /// `libra2-ui/src/speed.rs` owns the arithmetic and the bounds.
    pub speed: Speed,
    /// How many books have a record and how many were finished, which is the
    /// donut in IMG_2540.
    pub roll: Roll,

    // --- round 54: the dictionaries on the card ----------------------------
    /// The dictionary folders whose switch is OFF, by folder name.
    ///
    /// THE OFF LIST AND NOT THE ON LIST, and that is the whole of the
    /// behaviour: a folder a reader copies onto the card is not in this file,
    /// so it is on the moment it is found. A list of the ones that are on
    /// would mean a new dictionary arrived switched off, and a reader who had
    /// just copied 40 MB onto a card would have to find a settings page to
    /// turn it on before it did anything.
    ///
    /// ONE KEY PER FOLDER, repeated, which is [`SEARCH_KEY`]'s own reason: a
    /// folder name can carry any character a filesystem allows, so any
    /// separator would be a character that broke the file.
    pub dictionaries_off: Vec<String>,
}

/// The key one remembered search takes.
pub const SEARCH_KEY: &str = "recent-search";

/// The key one switched-off dictionary takes (round 54).
pub const DICT_OFF_KEY: &str = "dictionary-off";

impl Default for Conf {
    /// STOCK'S OWN SHIPPING SETTINGS, off `fb-120604`: Header "Pages left in
    /// chapter", Footer "Pages left in book", progress bar On. Bars start
    /// hidden, which is what a book opens to on stock, and the rotation
    /// follows the device.
    fn default() -> Self {
        Conf {
            header: Value::Pages,
            footer: Value::Pages,
            progress: true,
            bars: false,
            rotate: Rotate::Auto,
            // EVERY CONTROL UNTOUCHED, which is the shipping state and the
            // whole of the override policy: a device nobody has told anything
            // overrides nothing about any book.
            typography: Typography::default(),
            // And nobody has searched for anything.
            searches: Vec::new(),
            // STOCK'S OWN SHIPPING SETTINGS AGAIN, off `fb-120625`: Refresh
            // the screen every 5 pages, the two boxes unticked, the first of
            // the four drawings selected, the last two boxes ticked, Tapping
            // or swiping, and the buttons the way round the drawing labels.
            refresh: Refresh::default(),
            adobe_pages: false,
            dark: false,
            layout: Layout::default(),
            pinch: true,
            edge_brightness: true,
            turn_by: TurnBy::default(),
            buttons: Buttons::default(),
            // And a device that has read nothing has no speed to divide by,
            // which is what makes Time remaining draw nothing on a fresh
            // install rather than a number nobody measured.
            speed: Speed::default(),
            roll: Roll::default(),
            // And every dictionary this device finds is on, which is what a
            // reader who put one on the card meant by putting it there.
            dictionaries_off: Vec::new(),
        }
    }
}

impl Conf {
    /// Which bands draw at all, which is what the page box's top and foot
    /// depend on from round 56 on.
    ///
    /// THE SETTING AND NOT THE SENTENCE: `Value::draws` answers for the
    /// setting, so a `time` band with no reading record yet still holds its
    /// space and the book is not repaginated the day the record becomes
    /// usable. `libra2-ui/src/geom.rs`'s `Geom::body_in` is what takes it.
    pub fn bands(&self) -> crate::geom::Bands {
        crate::geom::Bands { header: self.header.draws(), footer: self.footer.draws() }
    }

    pub fn parse(text: &str) -> Conf {
        let mut c = Conf::default();
        for (k, v) in pairs(text) {
            match k.as_str() {
                "header" => c.header = Value::parse(&v, "header", c.header),
                "footer" => c.footer = Value::parse(&v, "footer", c.footer),
                "progress" => c.progress = switch(&v, "progress", c.progress),
                "bars" => c.bars = switch(&v, "bars", c.bars),
                "rotate" => c.rotate = Rotate::parse(&v),
                SEARCH_KEY => {
                    if !v.trim().is_empty() && c.searches.len() < crate::geom::SEARCH_HISTORY {
                        c.searches.push(v.clone());
                    }
                }
                // --- reader round 8 ---------------------------------------
                "refresh" => c.refresh = Refresh::parse(&v, c.refresh),
                "adobe-pages" => c.adobe_pages = switch(&v, "adobe-pages", c.adobe_pages),
                "dark" => c.dark = switch(&v, "dark", c.dark),
                "layout" => c.layout = word(&v, "layout", Layout::parse, c.layout),
                "pinch" => c.pinch = switch(&v, "pinch", c.pinch),
                "edge-brightness" => {
                    c.edge_brightness = switch(&v, "edge-brightness", c.edge_brightness)
                }
                "turn-by" => c.turn_by = word(&v, "turn-by", TurnBy::parse, c.turn_by),
                "buttons" => c.buttons = word(&v, "buttons", Buttons::parse, c.buttons),
                "read-pages" => c.speed.pages = count(&v, "read-pages"),
                "read-seconds" => c.speed.seconds = count(&v, "read-seconds"),
                "read-sessions" => c.speed.sessions = count(&v, "read-sessions"),
                "books-read" => c.roll.books = count(&v, "books-read"),
                "books-finished" => c.roll.finished = count(&v, "books-finished"),
                DICT_OFF_KEY => {
                    let folder = v.trim();
                    if !folder.is_empty() && !c.dictionaries_off.iter().any(|f| f == folder) {
                        c.dictionaries_off.push(folder.to_string());
                    }
                }
                other => c.typography.take(other, &v, "reader.conf"),
            }
        }
        c
    }

    /// The file as it goes back to disk, commented, because somebody will open
    /// it with a text editor.
    pub fn render(&self) -> String {
        format!(
            "# libra2-linux reader settings, written by the reader.\n\
             # Safe to edit: this file is read every time a book is opened.\n\
             #\n\
             # header and footer are one of pages, percent, time, off. pages is\n\
             # what stock calls Pages left in chapter for the header and Pages\n\
             # left in book for the footer. time draws nothing yet, because this\n\
             # device keeps no reading-speed record to estimate from.\n\
             # progress is the book progress bar along the bottom edge, on or off.\n\
             # bars is whether the top bar and the footer were up.\n\
             # rotate is auto, portrait or landscape, and it is written to the\n\
             # launcher's own auto-rotate switch on the card as well, so the\n\
             # whole device follows it.\n\
             #\n\
             # Under the five is the device's typography: one line per control\n\
             # a reader has moved, and no line at all for a control nobody has\n\
             # touched. An absent line means the book's own value stands, which\n\
             # is the point: this reader does not override a publisher until it\n\
             # is asked to. font-face is publisher or a family name;\n\
             # justification is off, left or full; vertical is kobo, which is\n\
             # stock's own box, or compact, which pulls the text up to the two\n\
             # bands; the other three are slider steps. A book that was given\n\
             # its own value keeps it whatever is written here.\n\
             #\n\
             # recent-search is one line per remembered in-book search, most\n\
             # recent first, at most ten. Delete them by hand or press Clear\n\
             # History in the Search sheet.\n\
             #\n\
             # The rest is Reading settings page 2 and the reading-speed\n\
             # record. refresh is 1 to 10 or chapter, and it is how many page\n\
             # turns pass between two flashing screen cleans. adobe-pages,\n\
             # dark, pinch and edge-brightness are on or off. layout is one of\n\
             # thirds, sides, sides-swapped, stacked, which are the four\n\
             # onscreen-control drawings left to right. turn-by is\n\
             # tap-or-swipe or swipe-only, and buttons is default or inverted.\n\
             #\n\
             # read-pages, read-seconds and read-sessions are every page and\n\
             # every second this device has read, over every book, and they\n\
             # are what Time remaining divides. books-read and books-finished\n\
             # are the two numbers the statistics sheet's donut is made of.\n\
             # Delete all five to start the record again.\n\
             #\n\
             # dictionary-off is one line per dictionary folder whose switch is\n\
             # off, by the folder's own name under dict on the card. A folder\n\
             # that is not named here is on, so a dictionary copied onto the\n\
             # card works the moment it is found. Turn them on and off under\n\
             # Reading settings, on the Dictionaries page.\n\
             header={}\n\
             footer={}\n\
             progress={}\n\
             bars={}\n\
             rotate={}\n\
             refresh={}\n\
             adobe-pages={}\n\
             dark={}\n\
             layout={}\n\
             pinch={}\n\
             edge-brightness={}\n\
             turn-by={}\n\
             buttons={}\n\
             read-pages={}\n\
             read-seconds={}\n\
             read-sessions={}\n\
             books-read={}\n\
             books-finished={}\n\
             {}{}{}",
            self.header.as_str(),
            self.footer.as_str(),
            on_off(self.progress),
            on_off(self.bars),
            self.rotate.as_str(),
            self.refresh.as_str(),
            on_off(self.adobe_pages),
            on_off(self.dark),
            self.layout.as_str(),
            on_off(self.pinch),
            on_off(self.edge_brightness),
            self.turn_by.as_str(),
            self.buttons.as_str(),
            self.speed.pages,
            self.speed.seconds,
            self.speed.sessions,
            self.roll.books,
            self.roll.finished,
            self.typography.render(),
            self.searches
                .iter()
                .take(crate::geom::SEARCH_HISTORY)
                .map(|w| format!("{SEARCH_KEY}={w}\n"))
                .collect::<String>(),
            self.dictionaries_off
                .iter()
                .map(|f| format!("{DICT_OFF_KEY}={f}\n"))
                .collect::<String>(),
        )
    }
}

fn on_off(v: bool) -> &'static str {
    if v {
        "on"
    } else {
        "off"
    }
}

/// Every `KEY=value` in a flat file, in the order they appear.
///
/// ONE PARSER FOR THREE FILES. `reader.conf` is this reader's own,
/// `home.conf` is the launcher's and holds the two keys the status strip's
/// clock needs, and `/etc/libra2-linux-release` is the image's and holds the
/// build date the clock is sanity-checked against. All three are the same
/// shape - the app contract's own `KEY=value`, `#` for a comment - so there is
/// one loop rather than three.
pub fn pairs(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            out.push((
                k.trim().to_string(),
                v.trim().trim_matches('"').to_string(),
            ));
        }
    }
    out
}

/// One key out of such a file.
pub fn value(text: &str, key: &str) -> Option<String> {
    pairs(text).into_iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The two keys the clock in the status strip reads out of the launcher's
/// `home.conf`: the reader's chosen time zone and whether they want 24 hours.
///
/// Read out of the launcher's own file rather than asked for through the app
/// contract, because the contract has no key for either and inventing one is
/// not this round's to do. What it costs is stated in the docs page: a reader
/// who has never opened Settings gets UTC, which is what the shell shows them
/// too.
pub fn clock_prefs(home_conf: &str) -> (String, bool) {
    let zone = value(home_conf, "time-zone").unwrap_or_default();
    let twenty_four = match value(home_conf, "time-24").as_deref() {
        Some("off") => false,
        _ => true,
    };
    (zone, twenty_four)
}

/// A key whose value is one of a small list of words, reported rather than
/// quietly defaulted, which is [`switch`]'s rule for a type that has more than
/// two values.
///
/// It takes the parser rather than the list so that the words a value may take
/// are written once, beside the type, and this file cannot come to disagree
/// with it.
fn word<T: Copy>(v: &str, key: &str, parse: fn(&str) -> Option<T>, default: T) -> T {
    match parse(v) {
        Some(value) => value,
        None => {
            say!(
                "libra2-reader: reader.conf: {key}={:?} is not one of the words this build \
                 knows - leaving it as it was",
                v.trim()
            );
            default
        }
    }
}

/// A counter out of the reading-speed record.
///
/// A value that is not a number at all is REPORTED and read as zero, which is
/// what an absent key means: the record starts again rather than the file
/// failing to open. A negative or enormous one cannot arrive, because the
/// parse is unsigned and saturates.
fn count(v: &str, key: &str) -> u64 {
    match v.trim().parse::<u64>() {
        Ok(n) => n,
        Err(_) => {
            say!(
                "libra2-reader: reader.conf: {key}={:?} is not a count - reading it as none",
                v.trim()
            );
            0
        }
    }
}

/// An on/off key, reported rather than quietly defaulted. `prefs::switch`'s
/// own shape and its own reason.
fn switch(v: &str, key: &str, default: bool) -> bool {
    match v.trim() {
        "on" => true,
        "off" => false,
        other => {
            say!(
                "libra2-reader: reader.conf: {key}={other:?} is neither on nor off - \
                 using {}",
                if default { "on" } else { "off" }
            );
            default
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipping_settings_are_stocks_own() {
        let c = Conf::default();
        assert_eq!(c.header, Value::Pages);
        assert_eq!(c.footer, Value::Pages);
        assert!(c.progress);
        assert!(!c.bars, "a book opens with the bars away");
        assert_eq!(c.rotate, Rotate::Auto);
    }

    #[test]
    fn the_file_survives_a_round_trip() {
        let want = Conf {
            header: Value::Percent,
            footer: Value::Off,
            progress: false,
            bars: true,
            rotate: Rotate::Landscape,
            ..Conf::default()
        };
        let text = want.render();
        assert_eq!(Conf::parse(&text), want);
        // And the header really is commented, because somebody will open it.
        assert!(text.starts_with("# libra2-linux reader settings"));
        assert!(text.contains("# rotate is auto, portrait or landscape"));
    }

    #[test]
    fn a_file_from_a_later_build_still_opens() {
        let text = "header=percent\nsomething-else=42\nfooter=off\n";
        let c = Conf::parse(text);
        assert_eq!(c.header, Value::Percent);
        assert_eq!(c.footer, Value::Off);
        // Everything it did not mention is the default.
        assert!(c.progress);
        assert_eq!(c.rotate, Rotate::Auto);
    }

    #[test]
    fn a_hand_edited_word_is_reported_and_the_default_stands() {
        let c = Conf::parse("header=Pages\nprogress=yes\nrotate=sideways\nbars=on\n");
        assert_eq!(c.header, Value::Pages, "the default, not the miscased word");
        assert!(c.progress, "the default, not \"yes\"");
        assert_eq!(c.rotate, Rotate::Auto);
        assert!(c.bars, "and the key that was written properly still took");
    }

    #[test]
    fn an_empty_or_absent_file_is_the_defaults() {
        assert_eq!(Conf::parse(""), Conf::default());
        assert_eq!(Conf::parse("# nothing but a comment\n\n"), Conf::default());
    }

    #[test]
    fn the_flat_file_parser_reads_the_three_files_it_is_used_on() {
        // reader.conf's own shape.
        assert_eq!(value("bars=on\n", "bars").as_deref(), Some("on"));
        // home.conf's, including a quoted value and a comment.
        let home = "# libra2-linux home screen\nreader=reader\ntime-zone=Europe/London\n\
                    time-24=off\nweather-place=\"Waddesdon\"\n";
        assert_eq!(clock_prefs(home), ("Europe/London".to_string(), false));
        assert_eq!(value(home, "weather-place").as_deref(), Some("Waddesdon"));
        // The release file's.
        let release = "LIBRA2_LINUX_VERSION=0.7.0\nLIBRA2_LINUX_P1_BUILD_DATE=2026-09-01T00:52:03Z\n";
        assert_eq!(
            value(release, "LIBRA2_LINUX_P1_BUILD_DATE").as_deref(),
            Some("2026-09-01T00:52:03Z")
        );
        // A device nobody has told anything: UTC and 24 hours, which is what
        // the shell shows too.
        assert_eq!(clock_prefs(""), (String::new(), true));
    }

    /// The device record, reader round 5: it round trips through the same
    /// file the five keys do, an absent key is untouched, and the shipping
    /// file overrides nothing about any book.
    #[test]
    fn the_devices_typography_rides_in_the_same_flat_file() {
        use crate::typography::{Control, Face, Justify};

        let c = Conf::default();
        assert_eq!(c.typography, crate::typography::Typography::default());
        assert!(!c.typography.touched_any(), "a fresh device overrides nothing");
        // And the shipped file therefore carries no typography line at all,
        // only the comment that says what would go there.
        let text = c.render();
        for control in Control::ALL {
            assert!(
                !text.lines().any(|l| l.starts_with(&format!("{}=", control.key()))),
                "{:?} should have no line", control
            );
        }
        assert!(text.contains("# Under the five is the device's typography"));

        let mut want = Conf::default();
        want.typography.face = Some(Face::Named("Noto Sans".to_string()));
        want.typography.set_step(Control::Size, 13);
        want.typography.set_step(Control::Weight, 6);
        want.typography.justify = Some(Justify::Left);
        assert_eq!(Conf::parse(&want.render()), want);
        // A hand-edited step out of range is reported and leaves the control
        // untouched rather than becoming a number.
        let c = Conf::parse("font-size=999\nmargins=5\n");
        assert!(c.typography.untouched(Control::Size));
        assert_eq!(c.typography.margins, Some(5));
    }

    /// The remembered searches, reader round 6: one key per search, in order,
    /// and a file that carries more than ten keeps the first ten.
    #[test]
    fn the_remembered_searches_ride_in_the_same_flat_file() {
        let c = Conf::default();
        assert!(c.searches.is_empty(), "a fresh device has searched for nothing");
        assert!(
            !c.render().lines().any(|l| l.starts_with(&format!("{SEARCH_KEY}="))),
            "and writes no line for it, only the comment that says what one would be"
        );

        let mut want = Conf::default();
        want.searches = vec!["allure".to_string(), "tariff".to_string()];
        let text = want.render();
        assert!(text.contains("recent-search=allure\n"));
        assert_eq!(Conf::parse(&text), want, "and the order comes back");

        // A search with a separator in it is a search, because there is no
        // separator: one key per line.
        let mut odd = Conf::default();
        odd.searches = vec!["a|b=c".to_string()];
        assert_eq!(Conf::parse(&odd.render()).searches, vec!["a|b=c".to_string()]);

        // A hand edited file with more than ten keeps ten, and an empty value
        // is not a search.
        let many: String = (0..15).map(|i| format!("recent-search=w{i}\n")).collect();
        let c = Conf::parse(&(many + "recent-search=\n"));
        assert_eq!(c.searches.len(), crate::geom::SEARCH_HISTORY);
        assert_eq!(c.searches[0], "w0");
    }

    /// Reader round 8's own eight settings, and the two frames they come from.
    #[test]
    fn the_reading_settings_pages_ship_at_the_survey_units_own_values() {
        let c = Conf::default();
        // fb-120625, row by row: 5 pages, both boxes unticked, the first
        // drawing selected, the last two boxes ticked, Tapping or swiping.
        assert_eq!(c.refresh, Refresh::Pages(5));
        assert!(!c.adobe_pages);
        assert!(!c.dark);
        assert_eq!(c.layout, Layout::Thirds);
        assert!(c.pinch);
        assert!(c.edge_brightness);
        assert_eq!(c.turn_by, TurnBy::TapOrSwipe);
        // fb-120604's BUTTON CONTROLS: Default is the filled cell.
        assert_eq!(c.buttons, Buttons::Default);
        // And a device that has read nothing.
        assert_eq!(c.speed, Speed::default());
        assert_eq!(c.roll, Roll::default());

        // Every one of them round trips through the file.
        let want = Conf {
            refresh: Refresh::Chapter,
            adobe_pages: true,
            dark: true,
            layout: Layout::Stacked,
            pinch: false,
            edge_brightness: false,
            turn_by: TurnBy::SwipeOnly,
            buttons: Buttons::Inverted,
            speed: Speed { pages: 1234, seconds: 56_789, sessions: 42, finished: false },
            roll: Roll { books: 9, finished: 3 },
            ..Conf::default()
        };
        assert_eq!(Conf::parse(&want.render()), want);
    }

    #[test]
    fn a_hand_edited_round_8_value_is_reported_and_the_one_before_it_stands() {
        let c = Conf::parse(
            "refresh=99\nlayout=corners\nturn-by=thinking\nbuttons=sideways\ndark=maybe\n\
             read-pages=lots\nbooks-read=4\n",
        );
        assert_eq!(c.refresh, Refresh::Pages(5), "the default, not 99");
        assert_eq!(c.layout, Layout::Thirds);
        assert_eq!(c.turn_by, TurnBy::TapOrSwipe);
        assert_eq!(c.buttons, Buttons::Default);
        assert!(!c.dark);
        assert_eq!(c.speed.pages, 0, "a count that is not a count is none");
        assert_eq!(c.roll.books, 4, "and the key that was written properly still took");
    }

    /// The two menus that offer the same three words have to be one list.
    #[test]
    fn the_rotate_menu_and_the_settings_page_offer_the_same_three_words() {
        let from_rotate: Vec<&str> = Rotate::ALL.iter().map(|r| r.label()).collect();
        assert_eq!(from_rotate, crate::settings::ORIENTATION_LABELS.to_vec());
        // And the words round trip through the file, which is the same key
        // both controls write.
        for r in Rotate::ALL {
            assert_eq!(Rotate::parse(r.as_str()), r);
        }
        assert_eq!(crate::settings::Row::Orientation.key(), "rotate");
    }

    #[test]
    fn a_lock_is_the_shells_switch_off_and_auto_is_it_on() {
        assert_eq!(Rotate::Auto.switch_word(), "on\n");
        assert_eq!(Rotate::Portrait.switch_word(), "off\n");
        assert_eq!(Rotate::Landscape.switch_word(), "off\n");
        // The path is the one prefs.rs builds, spelled out.
        assert_eq!(AUTO_ROTATE_PATH, "/mnt/onboard/libra2-linux/launcher/auto-rotate");
        assert!(AUTO_ROTATE_PATH.starts_with(ONBOARD));
        assert!(HOME_CONF_PATH.starts_with(ONBOARD));
    }

    /// ROUND 54: the dictionaries that are OFF, one line each, and nothing at
    /// all for the ones that are on.
    #[test]
    fn the_file_keeps_the_dictionaries_that_are_off_and_not_the_ones_that_are_on() {
        // A shipping file names none, so every dictionary a device finds is
        // on. That is the whole of the behaviour and it is asserted first.
        let fresh = Conf::default();
        assert!(fresh.dictionaries_off.is_empty());
        assert!(
            !fresh.render().lines().any(|l| l.starts_with(&format!("{DICT_OFF_KEY}="))),
            "a fresh file names no dictionary at all"
        );

        let mut c = Conf::default();
        c.dictionaries_off = vec!["wordnet".to_string(), "a folder with spaces".to_string()];
        let text = c.render();
        assert!(text.contains("dictionary-off=wordnet\n"));
        assert!(text.contains("dictionary-off=a folder with spaces\n"));

        // And it round trips, in the order it was written.
        let back = Conf::parse(&text);
        assert_eq!(back.dictionaries_off, c.dictionaries_off);

        // A blank value is not a folder, and a folder named twice is one
        // folder: both are what a hand-edited file can carry.
        let odd = Conf::parse("dictionary-off=\ndictionary-off=w\ndictionary-off=w\n");
        assert_eq!(odd.dictionaries_off, vec!["w".to_string()]);

        // The key is not one the typography parser would take, which is what
        // the `other =>` arm at the foot of `parse` would otherwise do with
        // it.
        assert_eq!(Conf::parse("dictionary-off=wordnet\n").typography, Typography::default());
    }
}
