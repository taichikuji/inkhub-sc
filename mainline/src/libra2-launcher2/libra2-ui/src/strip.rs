//! The status strip, in whichever process of ours is holding the panel.
//!
//! # The fault this exists for
//!
//! From the bench, 6 September 2026: "all the apps in My Apps except for
//! Terminal (not including KOReader, which has its own interface) render a
//! hardcoded top bar user cannot interact with. It works in Terminal."
//!
//! Terminal is a PAGE of the launcher, so its bar is the launcher's bar and
//! every icon on it has a handler behind it. Files, the Calculator, Notes and
//! the five games are processes of their own: they hold /dev/fb0 while they
//! run and draw their own copy of `ui/chrome.slint`'s `StatusBar`, and the
//! sheets four of those six icons drop - the Wi-Fi panel, the Bluetooth panel,
//! the battery card, the update page - are pages of the launcher, which is not
//! running its own loop while an app has the panel and cannot draw over it.
//! So an app drew six icons in ink and answered none of them, against the rule
//! this UI is built on: everything in ink is tappable.
//!
//! # What this module owns
//!
//! The MODEL of that strip, so that what each process draws and what each
//! control opens is decided in one file that `cargo test` walks, and not six
//! times over in six binaries:
//!
//! * [`LIVE_ALL`], [`LIVE_LIGHT`] and [`LIVE_SEARCH`], the three words
//!   `StatusBar.live` takes, held against ui/chrome.slint itself by the
//!   tests below, and [`session_live`], which says which of them a
//!   board's own session hands it;
//! * [`drawn`], which icons a process draws at all;
//! * [`opens`], what a press on each one opens in that process;
//! * [`Bar`], the four facts the strip shows - the clock, the battery and the
//!   two radios - read the same way in every app, where each app used to carry
//!   its own copy of the clock half and neither radio at all;
//! * and [`Light`], the frontlight the sheet drives: adopt what the hardware
//!   is doing, and write the pair back. One sysfs write each way, which is why
//!   this is the one control an app can honour by itself.
//!
//! Nothing here draws and nothing here opens a window. The launcher keeps its
//! own richer wiring in libra2-launcher/src/lib.rs - it has pages to go to - and takes
//! [`LIVE_ALL`] from here so there is one spelling of the word.

use std::path::Path;

/// Every icon on the strip has one, and this is the whole list in the order
/// the cluster draws them, left to right.
///
/// The strings are the ones `StatusBar.icon-pressed` emits. They are a `&str`
/// rather than an enum crossing the boundary because the callback carries a
/// string: the enum is on this side of it.
pub const ICONS: [&str; 6] = ["light", "bt", "wifi", "batt", "sync", "find"];

/// The launcher's own pages: six controls, every one of them live.
pub const LIVE_ALL: &str = "all";
/// An app: the frontlight live, the clock, the radios and the battery as
/// information, and the search and the sync not drawn at all.
pub const LIVE_LIGHT: &str = "light";
/// A session on a board whose software update this file does not know
/// about: the search is drawn and the sync is not.
///
/// It was `remarkable-session.rs`'s own literal for one round, on a
/// tablet that had no update path at all. It has one now (the package
/// worker, `examples/remarkable/packages.rs`), so no board this port
/// knows passes this word any more and it is what an UNPORTED board
/// would get: a glyph is not drawn where nothing can honour it.
pub const LIVE_SEARCH: &str = "search";

/// Does this board's own session have somewhere for the software update
/// glyph to go?
///
/// The Kobo takes releases through `libra2-launcher/src/update.rs` and
/// both reMarkables take packages through the package worker, whose
/// `on_update_open` puts the same Settings page up. So all three answer
/// yes, and this is a per-board fact rather than a constant because it
/// was one: the reMarkable session drew five icons and held the sixth
/// off with a literal, and a board with no update route must not draw a
/// control it cannot honour.
pub fn update_control(device: Option<crate::platform::DeviceId>) -> bool {
    use crate::platform::DeviceId::*;
    matches!(device, Some(KoboLibra2 | Remarkable1 | Remarkable2 | RemarkablePaperPure))
}

/// The word that board's session hands `StatusBar.live`.
pub fn session_live(device: Option<crate::platform::DeviceId>) -> &'static str {
    if update_control(device) { LIVE_ALL } else { LIVE_SEARCH }
}

/// What a press on an icon opens in this process.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    /// The frontlight sheet, which is `ui/chrome.slint`'s `LightSheet` in an
    /// app and the same controls inside `FrontlightCard` in the launcher.
    Light,
    /// The Wi-Fi panel, the Bluetooth panel and the battery card: the
    /// launcher's own, and only the launcher's.
    Wifi,
    Bluetooth,
    Battery,
    /// The Settings page that carries the update, which is where the sync
    /// glyph goes on this device (docs/apps.md section 13).
    Update,
    /// The search page.
    Search,
    /// Nothing at all. TWO DIFFERENT NOTHINGS live here and the difference is
    /// [`drawn`]: an icon an app draws and cannot answer - the two radios and
    /// the battery, which are information - and an icon an app does not draw,
    /// where there is no ink and nothing to press.
    Nothing,
}

/// Is this icon drawn in a process with this `live`?
///
/// The search and the sync are the launcher's alone: an app can neither search
/// the library nor take an update, and an icon that cannot be honoured is not
/// drawn rather than drawn dead. THE FOUR THAT REMAIN KEEP THEIR OWN SLOT
/// CENTRES - nothing closes the gap - so the bar is in the same place on every
/// screen of the device and a reader's thumb finds the same glyph.
pub fn drawn(live: &str, icon: &str) -> bool {
    match icon {
        "sync" => live == LIVE_ALL,
        // AND THE SEARCH HAS A THIRD ANSWER, which this model did not
        // have until the update control became a board fact: the scene
        // has drawn the magnifier for `LIVE_SEARCH` since the reMarkable
        // session existed, and this file said it did not.
        "find" => live == LIVE_ALL || live == LIVE_SEARCH,
        _ => ICONS.contains(&icon),
    }
}

/// What that icon opens here, and [`Opens::Nothing`] where it opens nothing.
///
/// The three that answer nothing in an app are INFORMATION and not failures:
/// the Wi-Fi and Bluetooth glyphs carry the radios' own state, with the slash
/// on a radio that is off exactly as the launcher draws it, and the battery
/// carries the gauge. They keep their touch targets so that a press on the bar
/// cannot fall through onto the page under it.
pub fn opens(live: &str, icon: &str) -> Opens {
    if !drawn(live, icon) {
        return Opens::Nothing;
    }
    match icon {
        "light" => Opens::Light,
        "wifi" if live == LIVE_ALL => Opens::Wifi,
        "bt" if live == LIVE_ALL => Opens::Bluetooth,
        "batt" if live == LIVE_ALL => Opens::Battery,
        "sync" => Opens::Update,
        "find" => Opens::Search,
        _ => Opens::Nothing,
    }
}

/// The four facts the strip shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bar {
    /// `22:19`, or empty on a device that has never been told the time. Never
    /// dashes and never an invented hour: see `crate::clock::bar_text`.
    pub clock: String,
    /// Percent, or below zero for no gauge at all.
    pub battery: i32,
    pub wifi_on: bool,
    pub bt_on: bool,
}

/// Where an app reads the reader's clock preferences from, which is the
/// launcher's own home.conf on the card.
pub const HOME_CONF: &str = "/mnt/onboard/libra2-linux/launcher/home.conf";
/// And the build stamp, for the one clock line that needs it.
pub const RELEASE_FILE: &str = "/etc/libra2-linux-release";

/// The interface the Wi-Fi helper drives, and where the kernel publishes it.
pub const NET: &str = "/sys/class/net";
pub const WIFI_IFACE: &str = "wlan0";
/// Where the kernel publishes a Bluetooth controller.
pub const BLUETOOTH: &str = "/sys/class/bluetooth";

/// A `key=value` out of one of those flat files.
pub fn flat_value(text: &str, key: &str) -> Option<String> {
    text.lines()
        .map(str::trim)
        .find_map(|l| l.strip_prefix(key)?.strip_prefix('=').map(|v| v.trim().to_string()))
        .filter(|v| !v.is_empty())
}

/// The reader's zone and their 24 hour choice, out of home.conf.
pub fn clock_prefs(home: &str) -> (String, bool) {
    (
        flat_value(home, "timezone").unwrap_or_default(),
        flat_value(home, "clock24").as_deref() == Some("yes"),
    )
}

/// The clock the strip draws, composed exactly as the launcher composes it.
///
/// `now` is passed in rather than read here so that this is a function of its
/// arguments and the tests can stand a device at a known minute.
pub fn clock_text(home: &str, built: Option<i64>, now: i64) -> String {
    let (zone, twenty_four) = clock_prefs(home);
    let mut page = crate::clock::Page::new();
    page.chosen = zone;
    page.twenty_four = twenty_four;
    crate::clock::bar_text(now, built, page.offset(now), page.twenty_four, page.named())
}

/// Is the Wi-Fi radio up?
///
/// THE INTERFACE IS THE FACT AN APP CAN READ. The launcher asks
/// `libra2-wifi status` and believes the supplicant answering on its control
/// socket (`wifi::Page::on`); an app has no helper to spawn and no reason to
/// fork one every minute for a glyph. What it reads instead is what
/// `libra2-wifi off` actually does: it stops the supplicant AND unloads the
/// radio module, so the interface goes with it. An interface that is present
/// and not `down` is the same answer in every state either side of that.
///
/// `up`, `dormant` and `unknown` all count as up, because a joined interface
/// with no traffic on it reports `dormant` on this kernel and an interface a
/// driver has not classified reports `unknown`. `down` is the only word that
/// means off, and a missing interface means the module is not loaded.
pub fn wifi_up(net: &Path, iface: &str) -> bool {
    let dir = net.join(iface);
    if !dir.exists() {
        return false;
    }
    match std::fs::read_to_string(dir.join("operstate")) {
        Ok(state) => state.trim() != "down",
        // The interface is there and would not say. Present is up: the module
        // is loaded, which is the half of the fact this can see.
        Err(_) => true,
    }
}

/// Is there a Bluetooth controller, and is it powered?
///
/// The launcher believes `bluetoothd` running with an adapter (`bt::Page::on`).
/// What is readable without a helper is the controller itself: a directory
/// under /sys/class/bluetooth, and its `rfkill*/soft` if the kernel published
/// one. No controller is off, and a controller blocked in rfkill is off.
pub fn bt_up(root: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(root) else {
        return false;
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.join("address").exists() {
            continue;
        }
        let blocked = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().starts_with("rfkill"))
            .any(|e| {
                std::fs::read_to_string(e.path().join("soft"))
                    .map(|v| v.trim() == "1")
                    .unwrap_or(false)
            });
        if !blocked {
            return true;
        }
    }
    false
}

impl Bar {
    /// Read all four off the device.
    ///
    /// One function, called by every app once a minute and after every turn,
    /// where each app used to carry its own copy of the clock half and drew
    /// both radios crossed out whatever the device was doing.
    pub fn read(now: i64) -> Bar {
        let home = std::fs::read_to_string(HOME_CONF).unwrap_or_default();
        let built = std::fs::read_to_string(RELEASE_FILE)
            .ok()
            .and_then(|text| flat_value(&text, "LIBRA2_LINUX_P1_BUILD_DATE"))
            .and_then(|stamp| crate::sysfs::epoch_from_iso8601(&stamp));
        Bar {
            clock: clock_text(&home, built, now),
            // The displayed figure, so an app's strip reads 100 at Full the
            // way the launcher's and the reader's do (round 85).
            battery: match crate::sysfs::find_battery(Path::new(crate::sysfs::POWER_SUPPLY)) {
                Some((_, b)) => b.display_capacity().unwrap_or(-1),
                None => -1,
            },
            wifi_on: wifi_up(Path::new(NET), WIFI_IFACE),
            bt_on: bt_up(Path::new(BLUETOOTH)),
        }
    }
}

/// The frontlight, as the sheet's three properties.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Light {
    /// The total output, 0..=1.
    pub brightness: f32,
    /// The warm channel's share of it.
    pub warmth: f32,
    /// True only when both channels are bound: warmth is one balanced against
    /// the other, so with one lamp it is not a control.
    pub available: bool,
}

impl Light {
    /// What the hardware is doing right now.
    ///
    /// The launcher's own `adopt_frontlight` reads the same two channels the
    /// same way and says a good deal more about them in the log; an app says
    /// one line if there is nothing to drive and otherwise gets on with it.
    pub fn adopt(root: &Path) -> Light {
        let fl = crate::sysfs::frontlight(root);
        let (brightness, warmth) = crate::sysfs::frontlight_adopt(&fl);
        Light { brightness, warmth, available: fl.can_warm() }
    }

    /// Write the pair back, and say what refused.
    ///
    /// Returns the channels' own complaints, empty when both took it. Never
    /// swallowed: a frontlight that has stopped answering is something the
    /// reader can see, and an app that quietly did nothing would send them to
    /// the launcher to try the same control again.
    pub fn drive(root: &Path, brightness: f32, warmth: f32) -> Vec<String> {
        let fl = crate::sysfs::frontlight(root);
        crate::sysfs::set_frontlight(&fl, brightness.clamp(0.0, 1.0), warmth.clamp(0.0, 1.0))
            .errors
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHROME: &str = include_str!("../ui/chrome.slint");

    /// The strip shows the displayed capacity, which is 100 at Full whatever
    /// the raw figure says, and the raw figure otherwise. Bar::read touches
    /// the real /sys, so the mapping is tested on the Battery it reads.
    #[test]
    fn the_strip_reads_100_at_full_and_the_raw_figure_otherwise() {
        let full = crate::sysfs::Battery {
            capacity: Some(97),
            status: Some("Full".into()),
            ..crate::sysfs::Battery::default()
        };
        assert_eq!(full.display_capacity().unwrap_or(-1), 100);
        let discharging = crate::sysfs::Battery {
            capacity: Some(97),
            status: Some("Discharging".into()),
            ..crate::sysfs::Battery::default()
        };
        assert_eq!(discharging.display_capacity().unwrap_or(-1), 97);
        let none = crate::sysfs::Battery::default();
        assert_eq!(none.display_capacity().unwrap_or(-1), -1);
    }

    /// The two words are one spelling, here and in the scene.
    #[test]
    fn the_two_words_the_scene_takes_are_the_two_words_here() {
        assert!(
            CHROME.contains(&format!("in property <string> live: \"{LIVE_ALL}\";")),
            "ui/chrome.slint's StatusBar must default to {LIVE_ALL:?}"
        );
        // Sync belongs to the full launcher strip. Search may also be shown
        // by the search-only mode used by the reMarkable session.
        assert!(CHROME.contains(&format!("if root.live == \"{LIVE_ALL}\": BarSlot {{")));
        assert!(CHROME.contains(&format!("if root.live == \"{LIVE_ALL}\" || root.live == \"search\": BarSlot {{")));
        assert_ne!(LIVE_ALL, LIVE_LIGHT);
    }

    /// Standalone apps own their screen and use the shared app header.
    #[test]
    fn standalone_app_roots_omit_the_launcher_status_bar() {
        const ROOTS: [(&str, &str); 8] = [
            ("files", include_str!("../ui/files.slint")),
            ("notes", include_str!("../ui/notes.slint")),
            ("calculator", include_str!("../ui/calculator.slint")),
            ("chess", include_str!("../ui/chess.slint")),
            ("sudoku", include_str!("../ui/sudoku.slint")),
            ("2048", include_str!("../ui/2048.slint")),
            ("blocks", include_str!("../ui/blocks.slint")),
            ("fiveletters", include_str!("../ui/fiveletters.slint")),
        ];
        for (name, text) in ROOTS {
            assert!(text.contains("AppHeader {"), "ui/{name}.slint needs its app header");
            assert!(!text.contains("StatusBar {"), "ui/{name}.slint must not draw the launcher status bar");
            // AND THE SHEET IS DRAWN, because the one live control has to open
            // something in every one of them.
            assert!(
                text.contains("if root.light-open: LightSheet {")
                    || text.contains("if root.light-open && root.has-frontlight: LightSheet {"),
                "ui/{name}.slint draws no frontlight sheet"
            );
        }
    }

    /// Every icon the bar emits is one this file knows, and the six are the
    /// six the scene lays out.
    #[test]
    fn the_six_names_are_the_six_slots_the_scene_draws() {
        for icon in ICONS {
            assert!(
                CHROME.contains(&format!("root.icon-pressed(\"{icon}\");")),
                "ui/chrome.slint has no slot emitting {icon:?}"
            );
        }
        assert_eq!(ICONS.len(), 6);
    }

    #[test]
    fn the_launcher_draws_six_and_answers_all_six() {
        for icon in ICONS {
            assert!(drawn(LIVE_ALL, icon), "the launcher draws {icon}");
            assert_ne!(opens(LIVE_ALL, icon), Opens::Nothing, "{icon} opens nothing");
        }
        assert_eq!(opens(LIVE_ALL, "light"), Opens::Light);
        assert_eq!(opens(LIVE_ALL, "wifi"), Opens::Wifi);
        assert_eq!(opens(LIVE_ALL, "bt"), Opens::Bluetooth);
        assert_eq!(opens(LIVE_ALL, "batt"), Opens::Battery);
        assert_eq!(opens(LIVE_ALL, "sync"), Opens::Update);
        assert_eq!(opens(LIVE_ALL, "find"), Opens::Search);
    }

    /// AN APP DRAWS FOUR AND ANSWERS ONE, and which is which is the round's
    /// whole rule: the frontlight opens its sheet, the two radios and the
    /// battery are information, and the search and the sync are not there.
    #[test]
    fn an_app_draws_four_and_the_frontlight_is_the_live_one() {
        assert_eq!(opens(LIVE_LIGHT, "light"), Opens::Light);
        for icon in ["wifi", "bt", "batt"] {
            assert!(drawn(LIVE_LIGHT, icon), "{icon} is drawn in an app");
            assert_eq!(opens(LIVE_LIGHT, icon), Opens::Nothing, "{icon} opens nothing in an app");
        }
        for icon in ["sync", "find"] {
            assert!(!drawn(LIVE_LIGHT, icon), "{icon} is not drawn in an app");
            assert_eq!(opens(LIVE_LIGHT, icon), Opens::Nothing);
        }
        // A name off the end of the list is nothing anywhere, rather than a
        // panic in a process holding the panel.
        assert!(!drawn(LIVE_LIGHT, "moon"));
        assert_eq!(opens(LIVE_ALL, "moon"), Opens::Nothing);
    }

    /// EVERY BOARD THIS PORT KNOWS DRAWS ITS SOFTWARE UPDATE, and the
    /// reMarkables did not.
    ///
    /// `remarkable-session.rs` passed the literal "search", which was
    /// honest on a tablet with no update path and stopped being honest
    /// the day the package worker landed: Settings has had a Software
    /// update page on both tablets since, and the glyph that opens it
    /// was the one control the strip held off.
    #[test]
    fn the_software_update_is_drawn_on_every_board_that_can_take_one() {
        use crate::platform::DeviceId;
        for id in [DeviceId::KoboLibra2, DeviceId::Remarkable1, DeviceId::Remarkable2] {
            assert!(update_control(Some(id)), "{id:?} takes software updates");
            let live = session_live(Some(id));
            assert_eq!(live, LIVE_ALL, "{id:?}");
            for icon in ICONS {
                assert!(drawn(live, icon), "{id:?} draws {icon}");
            }
            assert_eq!(opens(live, "sync"), Opens::Update, "{id:?}");
            assert_eq!(opens(live, "find"), Opens::Search, "{id:?}");
        }
        // A board nobody has read gets the search alone: a glyph is not
        // drawn where nothing can honour it.
        assert!(!update_control(None));
        assert_eq!(session_live(None), LIVE_SEARCH);
        assert!(!drawn(LIVE_SEARCH, "sync"));
        assert_eq!(opens(LIVE_SEARCH, "sync"), Opens::Nothing);
        // AND THE SCENE DRAWS THE MAGNIFIER FOR THAT WORD, which this
        // model used to deny.
        assert!(drawn(LIVE_SEARCH, "find"));
        assert_eq!(opens(LIVE_SEARCH, "find"), Opens::Search);
        assert!(CHROME.contains(&format!("root.live == \"{LIVE_SEARCH}\"")));
        // The radios and the battery are drawn either way, and answer
        // nothing outside the full strip.
        for icon in ["light", "wifi", "bt", "batt"] {
            assert!(drawn(LIVE_SEARCH, icon));
        }
    }

    /// The cluster's order, left to right, and it is not stock's.
    ///
    /// Wi-Fi and bluetooth are swapped against Nickel on every board
    /// (Theme.bar-slot-wifi, DEVIATIONS 542), so this list and the
    /// centres in ui/theme.slint have to say the same thing: the list is
    /// documented as the draw order, and a stale one would be a comment
    /// that lies about where a reader's thumb lands.
    #[test]
    fn the_icons_are_listed_in_the_order_the_cluster_draws_them() {
        const THEME: &str = include_str!("../ui/theme.slint");
        assert_eq!(ICONS, ["light", "bt", "wifi", "batt", "sync", "find"]);
        // Slot 0 is the right-hand end and every slot before it is one
        // more pitch to the left, so the pitches run 5, 4, 3, 2, 1, 0.
        let pitches: Vec<u32> = ICONS.iter().map(|icon| {
            let line = THEME.lines()
                .find(|l| l.contains(&format!("bar-slot-{icon}:")))
                .unwrap_or_else(|| panic!("ui/theme.slint has no bar-slot-{icon}"));
            let value = line.split_once(':').expect("a property").1;
            match value.split_once(" - ") {
                Some((_, rest)) => rest.trim().split_whitespace().next()
                    .and_then(|n| n.parse().ok())
                    .unwrap_or_else(|| panic!("bar-slot-{icon} is not a pitch: {line}")),
                None => 0,
            }
        }).collect();
        assert_eq!(pitches, vec![5, 4, 3, 2, 1, 0],
            "the slot centres and this list disagree about the cluster's order");
    }

    #[test]
    fn the_clock_is_the_launchers_own_and_an_unset_device_shows_nothing() {
        // 6 September 2026, 22:19 UTC.
        let now = 1_788_732_000 - 1_788_732_000 % 60;
        let home = "timezone=UTC\nclock24=yes\n";
        let text = clock_text(home, Some(now - 86_400), now);
        assert!(text.contains(':'), "a device with a build stamp shows a time: {text:?}");
        // AND A DEVICE THAT HAS NEVER BEEN TOLD THE TIME SHOWS NOTHING AT ALL,
        // which is `clock::bar_text`'s own rule: never dashes, never 1970.
        assert_eq!(clock_text(home, None, 0), "");
        assert_eq!(clock_prefs(home), ("UTC".to_string(), true));
        assert_eq!(clock_prefs(""), (String::new(), false));
    }

    #[test]
    fn the_radios_are_read_off_the_kernels_own_files() {
        let dir = std::env::temp_dir().join(format!("strip-radios-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let net = dir.join("net");
        std::fs::create_dir_all(&net).expect("a temporary directory");

        // No interface at all: the module is not loaded, so the fan is crossed
        // out.
        assert!(!wifi_up(&net, "wlan0"));

        let wlan = net.join("wlan0");
        std::fs::create_dir_all(&wlan).expect("wlan0");
        std::fs::write(wlan.join("operstate"), "down\n").expect("operstate");
        assert!(!wifi_up(&net, "wlan0"), "down is the one word that means off");
        for word in ["up", "dormant", "unknown"] {
            std::fs::write(wlan.join("operstate"), format!("{word}\n")).expect("operstate");
            assert!(wifi_up(&net, "wlan0"), "{word} is a radio that is on");
        }

        // Bluetooth: no controller, a controller, and a controller blocked in
        // rfkill.
        let bt = dir.join("bluetooth");
        std::fs::create_dir_all(&bt).expect("bluetooth");
        assert!(!bt_up(&bt), "no controller is a radio that is off");
        let hci = bt.join("hci0");
        std::fs::create_dir_all(&hci).expect("hci0");
        assert!(!bt_up(&bt), "a directory with no address in it is not a controller");
        std::fs::write(hci.join("address"), "00:00:00:00:00:00\n").expect("address");
        assert!(bt_up(&bt));
        let rfkill = hci.join("rfkill0");
        std::fs::create_dir_all(&rfkill).expect("rfkill0");
        std::fs::write(rfkill.join("soft"), "1\n").expect("soft");
        assert!(!bt_up(&bt), "a controller blocked in rfkill is off");
        std::fs::write(rfkill.join("soft"), "0\n").expect("soft");
        assert!(bt_up(&bt));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The sheet drives the same two channels the launcher drives, and reads
    /// them back the same way.
    #[test]
    fn the_frontlight_is_adopted_and_written_through_sysfs() {
        let dir = std::env::temp_dir().join(format!("strip-light-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // NOTHING BOUND: no lamp, no warmth, no write, and no panic.
        std::fs::create_dir_all(&dir).expect("a temporary directory");
        let none = Light::adopt(&dir);
        assert_eq!(none, Light { brightness: 0.0, warmth: 0.0, available: false });
        assert!(Light::drive(&dir, 0.5, 0.5).is_empty(), "nothing to refuse");

        for name in [crate::sysfs::FRONTLIGHT_WARM, crate::sysfs::FRONTLIGHT_COOL] {
            let ch = dir.join(name);
            std::fs::create_dir_all(&ch).expect("a channel");
            std::fs::write(ch.join("max_brightness"), "2047\n").expect("max");
            std::fs::write(ch.join("brightness"), "0\n").expect("level");
        }
        let both = Light::adopt(&dir);
        assert!(both.available, "two channels is a warmth control");
        assert!(Light::drive(&dir, 0.4, 0.5).is_empty(), "both channels took it");
        let back = Light::adopt(&dir);
        assert!(
            (back.brightness - 0.4).abs() < 0.06,
            "what was written comes back: {} against 0.4",
            back.brightness
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
