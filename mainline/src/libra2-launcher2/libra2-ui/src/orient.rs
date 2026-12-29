//! What the device is doing, and what the launcher does about it.
//!
//! /usr/sbin/libra2-orientd owns the accelerometer and publishes one word to
//! `/run/libra2-orientation` whenever the device is turned, then sends the
//! launcher SIGUSR1. This module is the launcher's whole side of that: the
//! word, what it means as a `fb::Rotation`, and what it does to the page keys.
//! The contract is docs/apps.md section 10.
//!
//! Nothing in here does the turning. `main.rs` owns the choreography - set the
//! rotation, resize the window, reallocate the frame, repaint the whole panel -
//! because that is the same sequence an app handing the screen back already
//! runs, and there must be exactly one copy of it.
//!
//! # Why the launcher follows only the two portraits
//!
//! The daemon publishes all four, and it should: KOReader lays a book out in
//! landscape and reads the same events. The launcher does not. Every page in
//! ui/screens.slint is placed on a fixed `Theme.page-w` by `Theme.page-h`
//! portrait, so a landscape layout is not a rotation of what exists, it is a
//! second design that has not been drawn - and stock does not put its home
//! screen in landscape either. So the two landscape tokens are READ, LOGGED
//! and then dropped, and the launcher holds whichever portrait it was in.
//!
//! That is a comment in code and not a greyed-out control. A reader turning
//! the device sideways on the home screen sees the home screen, the right way
//! up, exactly as they do on stock.

use std::path::Path;

/// Where the daemon publishes. `LIBRA2_ORIENTATION_FILE` overrides it, which is
/// what lets the tests point the launcher at a file they wrote.
pub const FILE: &str = "/run/libra2-orientation";

/// The reader's Auto rotate switch, beside home.conf on the card. See
/// `prefs::Store::auto_rotate`.
pub const SWITCH: &str = "auto-rotate";

/// The init script that starts and stops the daemon. Toggling the checkbox
/// runs it, so that "off" means nothing is measuring rather than something
/// measuring that nobody reads.
pub const INIT_SCRIPT: &str = "/etc/init.d/S48libra2-orientd";

pub fn file_path() -> String {
    std::env::var("LIBRA2_ORIENTATION_FILE").unwrap_or_else(|_| FILE.to_string())
}

/// Apps follow the sensor by default on sensor-equipped boards. The launcher
/// can explicitly pass its saved policy; standalone apps read the same store.
pub fn app_auto_rotate() -> bool {
    let setting = std::env::var("LIBRA2_AUTO_ROTATE").ok();
    app_policy(setting.as_deref(), crate::platform::capabilities().gyro,
        || crate::prefs::Store::open(Path::new(crate::sysfs::BOOKS_MOUNT),
            Path::new(crate::prefs::MOUNTS)).auto_rotate())
}

fn app_policy(setting: Option<&str>, sensor: bool, saved: impl FnOnce() -> bool) -> bool {
    setting.map_or_else(|| sensor && saved(), |value| value == "1")
}

/// The four words the file can hold.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Orientation {
    PortraitRight,
    PortraitLeft,
    LandscapeButtonsDown,
    LandscapeButtonsUp,
}

impl Orientation {
    /// Full app/Reader rotation, accounting for the device's native panel.
    pub fn panel_rotation(self, native_portrait: bool) -> crate::fb::Rotation {
        use crate::fb::Rotation::*;
        match (self, native_portrait) {
            (Self::PortraitRight, false) | (Self::LandscapeButtonsUp, true) => Cw90,
            (Self::PortraitLeft, false) | (Self::LandscapeButtonsDown, true) => Cw270,
            (Self::LandscapeButtonsDown, false) | (Self::PortraitRight, true) => None,
            (Self::LandscapeButtonsUp, false) | (Self::PortraitLeft, true) => Cw180,
        }
    }

    pub fn app_rotation(self) -> crate::fb::Rotation {
        self.panel_rotation(crate::platform::native_portrait())
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Orientation::PortraitRight => "portrait-right",
            Orientation::PortraitLeft => "portrait-left",
            Orientation::LandscapeButtonsDown => "landscape-buttons-down",
            Orientation::LandscapeButtonsUp => "landscape-buttons-up",
        }
    }

    /// What Home turns to on a board whose panel is `native_portrait` or not:
    /// only the two portraits, as the note at the top of the file says. On a
    /// landscape-native panel (the Kobo) that is `rotation`; on a
    /// portrait-native one (the Paper Pure) it is the upright panel and the
    /// half turn, so a left-handed reader holding it upside down gets Home the
    /// right way up, and the two landscapes are held.
    pub fn home_rotation(self, native_portrait: bool) -> Option<crate::fb::Rotation> {
        if !native_portrait {
            return self.rotation();
        }
        match self.panel_rotation(true) {
            r @ (crate::fb::Rotation::None | crate::fb::Rotation::Cw180) => Some(r),
            _ => None,
        }
    }

    /// The quarter turn this orientation asks the panel for, or None for the
    /// two the launcher does not follow. See the note at the top of the file.
    pub fn rotation(self) -> Option<crate::fb::Rotation> {
        match self {
            Orientation::PortraitRight => Some(crate::fb::Rotation::Cw90),
            Orientation::PortraitLeft => Some(crate::fb::Rotation::Cw270),
            Orientation::LandscapeButtonsDown | Orientation::LandscapeButtonsUp => None,
        }
    }
}

/// One line of the file. Anything else is None, and the caller says so out
/// loud: a word this launcher does not know is a daemon from a later round or
/// a file somebody edited, and either way guessing at it would turn the
/// screen for a reason nobody can name.
pub fn parse(text: &str) -> Option<Orientation> {
    match text.trim() {
        "portrait-right" => Some(Orientation::PortraitRight),
        "portrait-left" => Some(Orientation::PortraitLeft),
        "landscape-buttons-down" => Some(Orientation::LandscapeButtonsDown),
        "landscape-buttons-up" => Some(Orientation::LandscapeButtonsUp),
        _ => None,
    }
}

/// Read the published orientation.
///
/// `Ok(None)` is a file that is not there, which is the ordinary state of a
/// device that has been lying flat since it was switched on and of one whose
/// reader has auto rotate off. `Err` is a file that is there and says
/// something this launcher cannot read, which is worth a line in the log.
pub fn read(path: &Path) -> Result<Option<Orientation>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => match parse(&text) {
            Some(o) => Ok(Some(o)),
            None => Err(format!("{:?} is not one of the four orientations", text.trim())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// What a turn does to the panel: the rotation to move to and the portrait
/// surface it presents, or None when nothing changes.
///
/// The arithmetic of the turn with no Framebuffer, no window and no Slint
/// round it, so the sibling of round 7e's one-signal-one-repaint guard can
/// assert it on the build host. `follow_orientation` in main.rs is the caller
/// and does the acting.
///
/// THE TWO PORTRAITS ARE THE SAME SIZE, and that is the useful thing this
/// returns. A half turn swaps nothing: Cw90 and Cw270 both present (yres,
/// xres), so the window is not resized and the frame is not reallocated when
/// a reader turns the device over. Only a quarter turn into a landscape the
/// launcher does not follow would change the shape, which is why the caller
/// still compares rather than assuming.
pub fn turn(
    current: crate::fb::Rotation,
    xres: usize,
    yres: usize,
    want: Orientation,
) -> Option<(crate::fb::Rotation, (usize, usize))> {
    let rotation = want.rotation()?;
    if rotation == current {
        return None;
    }
    Some((rotation, rotation.logical_size(xres, yres)))
}

/// True when the page keys have swapped ends.
///
/// The keys are physical, and a rotation moves them. In the canonical portrait
/// (Cw90, keys on the right) KEY_F23 is the TOP key and means "previous". Turn
/// the device over into the other portrait and F23 is at the BOTTOM, so the key
/// under the reader's thumb at the top is F24 - and if nothing swaps, the top
/// key starts meaning "next" halfway through a book.
///
/// In landscape, previous is the LEFT key. F23 moves to the right in
/// buttons-down (None), and to the left in buttons-up (Cw180). The landscape
/// pair therefore needs the opposite mapping from the old half-turn rule.
pub fn page_keys_swapped(rotation: crate::fb::Rotation) -> bool {
    match rotation {
        crate::fb::Rotation::Cw90 | crate::fb::Rotation::Cw180 => false,
        crate::fb::Rotation::Cw270 | crate::fb::Rotation::None => true,
    }
}

/// One input event, seen through the rotation.
///
/// Applied once, where the events come off the nodes, so every consumer below
/// it sees previous/next (top/bottom in portrait, left/right in landscape).
/// Touch already works this way through `Framebuffer::touch_to_logical`;
/// this is the same idea for the two keys.
pub fn through(ev: crate::input::Event, rotation: crate::fb::Rotation) -> crate::input::Event {
    through_with_native_portrait(ev, rotation, crate::platform::native_portrait())
}

fn through_with_native_portrait(
    ev: crate::input::Event, rotation: crate::fb::Rotation, native_portrait: bool,
) -> crate::input::Event {
    // reMarkable's Left and Right keys start below a portrait panel.
    // Kobo's key ordering starts beside a landscape framebuffer instead.
    let swapped = if native_portrait {
        matches!(rotation, crate::fb::Rotation::Cw180 | crate::fb::Rotation::Cw270)
    } else { page_keys_swapped(rotation) };
    if !swapped { return ev; }
    match ev {
        crate::input::Event::PageUp { long } => crate::input::Event::PageDown { long },
        crate::input::Event::PageDown { long } => crate::input::Event::PageUp { long },
        other => other,
    }
}

/// What the Display page's paragraph says about where the keys are.
///
/// Two sentences, one per portrait, and the difference between them is the
/// whole reason this is published from Rust rather than baked into the .slint:
/// before this round the page said "The page keys sit on the right in this
/// orientation" whatever the device was doing, which was a sentence that
/// became false the moment auto rotate worked.
pub fn page_key_side(rotation: crate::fb::Rotation) -> &'static str {
    match rotation {
        crate::fb::Rotation::Cw90 => "right",
        crate::fb::Rotation::Cw270 => "left",
        crate::fb::Rotation::None => "bottom",
        crate::fb::Rotation::Cw180 => "top",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fb::Rotation;
    use crate::input::Event;

    #[test]
    fn remarkable_keys_follow_the_native_portrait_panel() {
        for (rotation, reversed) in [(Rotation::None, false), (Rotation::Cw90, false),
            (Rotation::Cw180, true), (Rotation::Cw270, true)] {
            assert_eq!(through_with_native_portrait(Event::PageDown { long: false }, rotation, true),
                if reversed { Event::PageUp { long: false } } else { Event::PageDown { long: false } });
            assert_eq!(through_with_native_portrait(Event::Home, rotation, true), Event::Home);
        }
    }


    #[test]
    fn the_four_words_are_the_daemons_four_words() {
        // These strings are the interface to libra2-orientd, and the daemon's
        // own od_orientation_token is the other half of it. A typo here is a
        // device that stops rotating and says nothing.
        for (text, want) in [
            ("portrait-right", Orientation::PortraitRight),
            ("portrait-left", Orientation::PortraitLeft),
            ("landscape-buttons-down", Orientation::LandscapeButtonsDown),
            ("landscape-buttons-up", Orientation::LandscapeButtonsUp),
        ] {
            assert_eq!(parse(text), Some(want));
            assert_eq!(want.as_str(), text);
            // The daemon writes the token with a trailing newline.
            assert_eq!(parse(&format!("{text}\n")), Some(want));
        }
    }

    #[test]
    fn a_word_this_launcher_does_not_know_is_refused_rather_than_guessed_at() {
        for bad in ["", "\n", "sideways", "portrait", "PORTRAIT-RIGHT", "portrait-right x"] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn the_two_portraits_turn_the_panel_and_the_two_landscapes_do_not() {
        assert_eq!(Orientation::PortraitRight.rotation(), Some(Rotation::Cw90));
        assert_eq!(Orientation::PortraitLeft.rotation(), Some(Rotation::Cw270));
        // Not a rotation the launcher has a layout for. It holds what it has.
        assert_eq!(Orientation::LandscapeButtonsDown.rotation(), None);
        assert_eq!(Orientation::LandscapeButtonsUp.rotation(), None);
    }

    #[test]
    fn full_app_rotation_is_relative_to_the_native_panel() {
        for (direction, kobo, portrait) in [
            (Orientation::PortraitRight, Rotation::Cw90, Rotation::None),
            (Orientation::PortraitLeft, Rotation::Cw270, Rotation::Cw180),
            (Orientation::LandscapeButtonsDown, Rotation::None, Rotation::Cw270),
            (Orientation::LandscapeButtonsUp, Rotation::Cw180, Rotation::Cw90),
        ] {
            assert_eq!(direction.panel_rotation(false), kobo);
            assert_eq!(direction.panel_rotation(true), portrait);
            assert_eq!(kobo.logical_size(1680, 1264).0 > kobo.logical_size(1680, 1264).1,
                portrait.logical_size(1404, 1872).0 > portrait.logical_size(1404, 1872).1);
        }
    }

    #[test]
    fn apps_default_to_the_sensor_and_preserve_explicit_off() {
        assert!(app_policy(None, true, || true));
        assert!(!app_policy(None, true, || false));
        assert!(!app_policy(None, false, || panic!("no sensor needs no preferences")));
        assert!(!app_policy(Some("0"), true, || panic!("explicit choice")));
        assert!(app_policy(Some("1"), true, || panic!("explicit choice")));
        assert!(!app_policy(Some("bad"), true, || true));
    }

    #[test]
    fn a_missing_file_is_a_state_and_not_an_error() {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-orient-missing-{}", std::process::id()));
        let _ = std::fs::remove_file(&p);
        assert_eq!(read(&p), Ok(None));
    }

    #[test]
    fn a_file_that_says_something_else_is_reported_rather_than_acted_on() {
        let mut p = std::env::temp_dir();
        p.push(format!("libra2-orient-junk-{}", std::process::id()));
        std::fs::write(&p, "upside-down\n").expect("write");
        assert!(read(&p).is_err());
        std::fs::write(&p, "portrait-left\n").expect("write");
        assert_eq!(read(&p), Ok(Some(Orientation::PortraitLeft)));
        let _ = std::fs::remove_file(&p);
    }

    /// The sibling round 7e's guard asked for, in the form that can be
    /// checked without a device: the panel, the token, and what the launcher
    /// does about it.
    #[test]
    fn a_turn_moves_the_rotation_and_leaves_the_shape_alone() {
        // The panel as this device reports it.
        const PX: usize = 1680;
        const PY: usize = 1264;

        // Turned over: the rotation moves and the portrait surface does NOT.
        // A half turn swaps nothing, so no window resize and no frame
        // reallocation - which is the difference between a repaint and a
        // reallocation on every turn of the device.
        let t = turn(Rotation::Cw90, PX, PY, Orientation::PortraitLeft);
        assert_eq!(t, Some((Rotation::Cw270, (PY, PX))));
        assert_eq!(t.expect("a turn").1, Rotation::Cw90.logical_size(PX, PY));

        // And back.
        assert_eq!(
            turn(Rotation::Cw270, PX, PY, Orientation::PortraitRight),
            Some((Rotation::Cw90, (PY, PX)))
        );

        // A token naming the rotation the launcher is already in is not a
        // turn. Without this the SIGUSR1 that comes with every publish would
        // cost a resize and a reallocation for nothing.
        assert_eq!(turn(Rotation::Cw90, PX, PY, Orientation::PortraitRight), None);

        // The two the launcher does not follow leave it exactly where it is,
        // whichever portrait that happens to be.
        for held in [Rotation::Cw90, Rotation::Cw270] {
            for token in [
                Orientation::LandscapeButtonsDown,
                Orientation::LandscapeButtonsUp,
            ] {
                assert_eq!(turn(held, PX, PY, token), None, "{held:?} {token:?}");
            }
        }
    }

    #[test]
    fn the_page_keys_change_ends_with_the_half_turn() {
        assert!(!page_keys_swapped(Rotation::Cw90));
        assert!(page_keys_swapped(Rotation::Cw270));
        assert!(page_keys_swapped(Rotation::None));
        assert!(!page_keys_swapped(Rotation::Cw180));

        // In the canonical portrait the top key is F23 and it stays F23.
        assert_eq!(
            through(Event::PageUp { long: false }, Rotation::Cw90),
            Event::PageUp { long: false }
        );
        // Turned over, the key at the top is the OTHER one, so the event that
        // arrives as PageDown is what the reader pressed at the top.
        assert_eq!(
            through(Event::PageDown { long: false }, Rotation::Cw270),
            Event::PageUp { long: false }
        );
        assert_eq!(
            through(Event::PageUp { long: true }, Rotation::Cw270),
            Event::PageDown { long: true }
        );
        // A long press is still a long press: the swap changes which key, not
        // what holding it means.
        assert_eq!(
            through(Event::PageDown { long: true }, Rotation::Cw270),
            Event::PageUp { long: true }
        );
        // Touch is not a key and is handed through untouched: it has already
        // been turned by Framebuffer::touch_to_logical.
        assert_eq!(
            through(Event::TouchDown { x: 7, y: 9 }, Rotation::Cw270),
            Event::TouchDown { x: 7, y: 9 }
        );
    }

    #[test]
    fn previous_is_top_in_portrait_and_left_in_landscape() {
        // F23 is the top key in canonical portrait. In native framebuffer
        // coordinates that puts it at the right end of the buttons-down edge.
        // Transform physical positions with the same geometry as the screen,
        // independently of the page-key swap table.
        for rotation in [Rotation::None, Rotation::Cw90, Rotation::Cw180, Rotation::Cw270] {
            let f23 = rotation.touch_to_logical(1680, 1264, 1100, 1263);
            let f24 = rotation.touch_to_logical(1680, 1264, 580, 1263);
            let portrait = matches!(rotation, Rotation::Cw90 | Rotation::Cw270);
            let f23_previous = if portrait { f23.1 < f24.1 } else { f23.0 < f24.0 };
            for long in [false, true] {
                let previous = Event::PageUp { long };
                let next = Event::PageDown { long };
                assert_eq!(
                    through(previous, rotation),
                    if f23_previous { previous } else { next },
                    "{rotation:?}"
                );
                assert_eq!(
                    through(next, rotation),
                    if f23_previous { next } else { previous },
                    "{rotation:?}"
                );
            }
        }
    }

    #[test]
    fn swapping_twice_is_swapping_not_at_all() {
        // The property that makes this safe to apply at one point in the loop:
        // it is its own inverse, so no path can half apply it.
        for ev in [Event::PageUp { long: false }, Event::PageDown { long: true }] {
            assert_eq!(through(through(ev, Rotation::Cw270), Rotation::Cw270), ev);
        }
    }

    #[test]
    fn the_display_pages_sentence_follows_the_keys() {
        assert_eq!(page_key_side(Rotation::Cw90), "right");
        assert_eq!(page_key_side(Rotation::Cw270), "left");
    }

    #[test]
    fn home_follows_only_the_two_portraits_on_either_panel() {
        use crate::fb::Rotation;
        // The Kobo: landscape-native, the launcher's own quarter turns.
        assert_eq!(Orientation::PortraitRight.home_rotation(false), Some(Rotation::Cw90));
        assert_eq!(Orientation::PortraitLeft.home_rotation(false), Some(Rotation::Cw270));
        assert_eq!(Orientation::LandscapeButtonsUp.home_rotation(false), None);
        // The Paper Pure: portrait-native, upright and the half turn.
        assert_eq!(Orientation::PortraitRight.home_rotation(true), Some(Rotation::None));
        assert_eq!(Orientation::PortraitLeft.home_rotation(true), Some(Rotation::Cw180));
        assert_eq!(Orientation::LandscapeButtonsDown.home_rotation(true), None);
        assert_eq!(Orientation::LandscapeButtonsUp.home_rotation(true), None);
    }
}
