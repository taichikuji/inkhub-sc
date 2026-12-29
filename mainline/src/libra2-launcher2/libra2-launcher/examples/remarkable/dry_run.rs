//! `INKHUB_DISPLAY_DRY_RUN=1`: what the session found, and nothing
//! driven.
//!
//! The installer's verify step, and the only way to start a session on a
//! tablet whose stock UI is still up. The session opens its input nodes
//! and its storage, runs the software TCON's own read-only device checks,
//! says what all of them found, and exits; /dev/fb0, the panel rails and
//! the governor file are not touched, because
//! `libra2_ui::fb::Framebuffer::open` answers a dry run with the
//! recording stand-in before it opens anything, and every check here
//! reads sysfs, lists a directory or walks /proc.
//!
//! IT IS A REPORT, AND IT IS ALSO A GATE. It used to be only the first:
//! the panel lines came from the adapter's own constants rather than from
//! the device, nothing ran `check_device`, and the session exited 0
//! whatever it found, so `dry run passed` appeared on a tablet with the
//! wrong fb0, no waveform file or no hwmon. The report still says
//! everything it found, beside what it expected; what changed is that the
//! session exits non-zero when a line that has to be right is not, so the
//! installer can act on it instead of the operator spending boot-counter
//! starts discovering it.
//!
//! One line is expected to be a refusal here and is not counted: xochitl
//! holding /dev/fb0. This run is meant to happen with stock on the glass.
//! It has to be nothing by the time InkHub boots, and the adapter refuses
//! at open if it is not.

use std::io;
use std::path::Path;

use libra2_ui::{fb::Framebuffer, input::Input, platform::DeviceProfile};

/// One read-only question and what the tablet answered.
pub struct Check {
    pub what: String,
    pub answer: String,
    /// True when an InkHub boot cannot draw unless this is right.
    pub required: bool,
    pub ok: bool,
}

// Built by the checks behind the `remarkable2` feature, and by the tests.
// A session built without the feature has no panel of its own to ask
// about, so on that build these are constructed nowhere.
#[allow(dead_code)]
impl Check {
    fn of(what: &str, answer: io::Result<String>, required: bool) -> Self {
        match answer {
            Ok(answer) => Self { what: what.into(), answer, required, ok: true },
            Err(e) => Self { what: what.into(), answer: format!("REFUSED: {e}"), required, ok: false },
        }
    }
    fn plain(what: &str, answer: String) -> Self {
        Self { what: what.into(), answer, required: false, ok: true }
    }
}

/// What one dry run found.
pub struct Found<'a> {
    pub profile: &'a DeviceProfile,
    pub panel: (usize, usize),
    pub bpp: u32,
    pub line_length: usize,
    pub drives_its_own_panel: bool,
    pub inputs: usize,
    pub touch: (i32, i32, i32, i32),
    pub root: &'a Path,
    /// The private tree and the four directories a session cannot start
    /// without.
    pub missing: Vec<String>,
    /// Directories the reader and the apps cannot open a book without,
    /// that are not on the tablet.
    ///
    /// REQUIRED SINCE THE DISPLAY OWNER ROUND. They used to be reported
    /// and not required, because on this board the reader and the apps
    /// did not run. They run now, so a payload missing its fonts, its
    /// engine data, its dictionary or an app's assets is an install that
    /// cannot open a book, and the installer has to be told. This is an
    /// install gate and not a way back: the four ways back are never
    /// gated on what an install needs.
    pub unstaged_required: Vec<String>,
    /// Directories the payload stages that belong to the package path
    /// rather than to opening a book: reported, never required.
    pub unstaged_reported: Vec<String>,
    /// The software TCON's device checks, when this binary carries it.
    pub display: Vec<Check>,
    /// What the one cpufreq policy reads now. Read, never written.
    pub governor: Option<String>,
}

impl<'a> Found<'a> {
    pub fn of(profile: &'a DeviceProfile, fb: &Framebuffer, input: &Input, root: &'a Path) -> Self {
        let mut missing = Vec::new();
        for relative in ["", "bin", "startup", "books", "preferences"] {
            let path = if relative.is_empty() { root.to_path_buf() } else { root.join(relative) };
            if !path.is_dir() {
                missing.push(path.display().to_string());
            }
        }
        let mut unstaged_required = Vec::new();
        for relative in ["fonts", "engine-data", "dictionary", "app-assets", "app-manifests"] {
            if !root.join(relative).is_dir() {
                unstaged_required.push(relative.to_owned());
            }
        }
        let mut unstaged_reported = Vec::new();
        for relative in ["package-keys", "share"] {
            if !root.join(relative).is_dir() {
                unstaged_reported.push(relative.to_owned());
            }
        }
        let (display, governor) = display_checks();
        Self {
            profile,
            panel: fb.logical_size(),
            bpp: fb.bpp,
            line_length: fb.line_length,
            drives_its_own_panel: fb.drives_its_own_panel(),
            inputs: input.found(),
            touch: (input.x_min, input.x_max, input.y_min, input.y_max),
            root,
            missing,
            unstaged_required,
            unstaged_reported,
            display,
            governor,
        }
    }

    /// Whether an InkHub boot could draw and be used, on what was read
    /// here. The one thing the installer tests.
    pub fn ready(&self) -> bool {
        self.missing.is_empty()
            && self.unstaged_required.is_empty()
            && self.inputs > 0
            && self.touch.1 > self.touch.0
            && self.display.iter().all(|c| c.ok || !c.required)
    }
}

/// The software TCON's own checks, and the governor, both read-only.
///
/// `check_device_parts` reads four sysfs files, tests a path, walks
/// /proc/*/fd, lists a directory and reads the hwmon names; `Governor::open`
/// reads `scaling_governor` and writes nothing. Neither opens /dev/fb0.
#[cfg(feature = "remarkable2")]
fn display_checks() -> (Vec<Check>, Option<String>) {
    let alternative = libra2_ui::platform::rm2_uses_swtcon(std::env::var("INKHUB_RM2_DISPLAY").ok().as_deref());
    match alternative {
        Ok(false) => return (vec![Check::of("vendor epaper bridge (no panel opened)",
            inkhub_platform_linux::paper_pure::preflight(), true)], None),
        Err(error) => return (vec![Check::of("display backend selection", Err(error), true)], None),
        Ok(true) => {},
    }
    use libra2_ui::fb::swtcon;
    let parts = swtcon::check_device_parts(Path::new("/"), None, None);
    let mut checks = vec![
        Check::of("the board, and the backend its profile asks for",
            parts.profile.map(|p| format!("{} on {:?}", p.name, p.display.backend)), true),
        Check::of("fb0 driver (a precondition: the ring and the pan ioctl are mxsfb's)",
            parts.fb_name, true),
        Check::of("fb0 geometry (reported only: the crate sets it at open and verifies what the kernel committed)",
            parts.geometry.map(|(v, b, s)| format!("virtual {v}, {b} bpp, stride {s}")), false),
        Check::of("the fb0 node", parts.fb.map(|p| p.display().to_string()), true),
        Check::plain("who else holds /dev/fb0 (xochitl is expected here, and must be gone before InkHub boots)",
            if parts.holders.is_empty() { "nothing".into() } else { parts.holders.join(", ") }),
        Check::of("the panel waveform file", parts.wbf.map(|p| p.display().to_string()), true),
        Check::of("the sy7636a hwmon, by name", parts.hwmon_dir.map(|p| p.display().to_string()), true),
    ];
    let governor = swtcon::Governor::open(Path::new("/"));
    if !governor.is_available() {
        checks.push(Check::of("the cpufreq policy",
            Err(io::Error::other("no policy under /sys/devices/system/cpu; the generator needs 1.2 GHz")), true));
    }
    (checks, governor.previous().map(str::to_string))
}

/// Without the feature there is no software TCON in this binary, so
/// there is nothing of the panel to check and nothing to report.
#[cfg(not(feature = "remarkable2"))]
fn display_checks() -> (Vec<Check>, Option<String>) { (Vec::new(), None) }

/// The report, as a block of lines. Returned rather than printed so the
/// shape of it can be checked here rather than on a tablet.
pub fn report(found: &Found<'_>) -> String {
    let mut out = String::new();
    out.push_str("remarkable-session: display dry run (INKHUB_DISPLAY_DRY_RUN=1)\n");
    out.push_str(&format!("  device: {} ({}), package target {}\n",
        found.profile.name, found.profile.soc, found.profile.package_target));
    out.push_str(&format!("  panel: {}x{} at {} bpp, stride {}, backend {:?}\n",
        found.panel.0, found.panel.1, found.bpp, found.line_length, found.profile.display.backend));
    out.push_str("  fb0: not opened. The panel rails, the waveform tables and the governor file were not touched.\n");
    for check in &found.display {
        out.push_str(&format!("  display: {}: {}\n", check.what, check.answer));
    }
    match &found.governor {
        Some(value) => out.push_str(&format!(
            "  governor: the policy reads {value}; a session would hold performance and put this back\n")),
        None => out.push_str("  governor: not read on this board\n"),
    }
    out.push_str(&format!("  input: {} node(s); touch axes x {}..{} y {}..{}; mirrors x {} y {}\n",
        found.inputs, found.touch.0, found.touch.1, found.touch.2, found.touch.3,
        libra2_ui::platform::touch_mirror_x(), libra2_ui::platform::touch_mirror_y()));
    out.push_str(&format!("  storage: {}\n", found.root.display()));
    out.push_str(&format!("  display: the owner would bind {} and share a {} byte surface\n",
        libra2_ui::display::SOCKET_PATH,
        libra2_ui::display::surface_len(found.panel.0, found.panel.1)));
    if found.missing.is_empty() {
        out.push_str("  storage: the private tree and its directories are all there\n");
    } else {
        for path in &found.missing {
            out.push_str(&format!("  storage: MISSING {path}\n"));
        }
    }
    if found.unstaged_required.is_empty() {
        out.push_str("  payload: fonts, engine data, dictionary, app assets and app manifests are all here\n");
    } else {
        out.push_str(&format!("  payload: MISSING and needed to open a book: {}\n",
            found.unstaged_required.join(", ")));
    }
    if found.unstaged_reported.is_empty() {
        out.push_str("  payload: package keys and share are both here\n");
    } else {
        out.push_str(&format!("  payload: staged by --stage and not on this tablet: {}\n",
            found.unstaged_reported.join(", ")));
    }
    out.push_str(if found.ready() {
        "  dry run passed: input, storage and the panel's own checks are there, and nothing was driven.\n"
    } else {
        "  dry run INCOMPLETE: see the lines above. Nothing was driven either way.\n"
    });
    if found.drives_its_own_panel {
        out.push_str("  note: this session is holding the panel, which a dry run must never do.\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found<'a>(root: &'a Path, missing: Vec<String>, inputs: usize) -> Found<'a> {
        Found {
            profile: &libra2_ui::platform::REMARKABLE2,
            panel: (1404, 1872),
            bpp: 16,
            line_length: 2808,
            drives_its_own_panel: false,
            inputs,
            touch: (0, 1403, 0, 1871),
            root,
            missing,
            unstaged_required: Vec::new(),
            unstaged_reported: Vec::new(),
            display: vec![
                Check::of("fb0 driver", Ok("mxs-lcdif".into()), true),
                Check::plain("who else holds /dev/fb0", "nothing".into()),
            ],
            governor: Some("ondemand".into()),
        }
    }

    #[test]
    fn a_clean_dry_run_says_what_it_found_and_that_it_drove_nothing() {
        let text = report(&found(Path::new("/home/root/inkhub-dev"), Vec::new(), 3));
        assert!(text.contains("reMarkable 2 (i.MX7D)"), "{text}");
        assert!(text.contains("1404x1872 at 16 bpp, stride 2808"), "{text}");
        assert!(text.contains("backend RemarkableVendorQt"), "{text}");
        assert!(text.contains("fb0: not opened"), "{text}");
        assert!(text.contains("display: fb0 driver: mxs-lcdif"), "{text}");
        assert!(text.contains("governor: the policy reads ondemand"), "{text}");
        assert!(text.contains("touch axes x 0..1403 y 0..1871"), "{text}");
        assert!(text.contains("dry run passed"), "{text}");
        assert!(!text.contains("MISSING"), "{text}");
    }

    #[test]
    fn a_tree_that_is_not_there_yet_is_named_line_by_line() {
        let f = found(Path::new("/home/root/inkhub-dev"),
            vec!["/home/root/inkhub-dev/startup".into(), "/home/root/inkhub-dev/books".into()], 3);
        let text = report(&f);
        assert!(text.contains("MISSING /home/root/inkhub-dev/startup"), "{text}");
        assert!(text.contains("MISSING /home/root/inkhub-dev/books"), "{text}");
        assert!(text.contains("dry run INCOMPLETE"), "{text}");
        assert!(!f.ready(), "and the session exits non-zero on it");
    }

    #[test]
    fn a_session_with_no_input_node_has_not_passed_anything() {
        let f = found(Path::new("/home/root/inkhub-dev"), Vec::new(), 0);
        let text = report(&f);
        assert!(text.contains("input: 0 node(s)"), "{text}");
        assert!(text.contains("dry run INCOMPLETE"), "{text}");
        assert!(!f.ready());
    }

    #[test]
    fn a_panel_check_that_refused_is_a_refusal_and_xochitl_holding_fb0_is_not() {
        // The one the installer must catch: a tablet whose waveform file
        // is not there draws nothing, and used to read "dry run passed".
        let mut f = found(Path::new("/home/root/inkhub-dev"), Vec::new(), 3);
        f.display.push(Check::of("the panel waveform file",
            Err(io::Error::other("no .wbf under /var/lib/uboot")), true));
        let text = report(&f);
        assert!(text.contains("REFUSED: no .wbf"), "{text}");
        assert!(text.contains("dry run INCOMPLETE"), "{text}");
        assert!(!f.ready());

        // And the one it must not: this run happens with stock up, so
        // xochitl is expected to be holding the node.
        let mut f = found(Path::new("/home/root/inkhub-dev"), Vec::new(), 3);
        f.display.push(Check::plain("who else holds /dev/fb0", "pid 289 (xochitl)".into()));
        let text = report(&f);
        assert!(text.contains("pid 289 (xochitl)"), "{text}");
        assert!(text.contains("dry run passed"), "{text}");
        assert!(f.ready());
    }

    #[test]
    fn what_the_reader_needs_fails_the_install_and_what_the_packages_need_does_not() {
        // Round 1 staged eleven files, so the session exported
        // LIBRA2_READER_FONTS, LIBRA2_READER_DATA and LIBRA2_READER_DICT
        // at directories that were not there and nothing said a word.
        // Round 1 then reported all seven and required none, because the
        // reader and the apps did not run on this board. They run now.
        let clean = report(&found(Path::new("/home/root/inkhub-dev"), Vec::new(), 3));
        assert!(clean.contains("payload: fonts, engine data, dictionary"), "{clean}");
        assert!(clean.contains("payload: package keys and share are both here"), "{clean}");

        let mut f = found(Path::new("/home/root/inkhub-dev"), Vec::new(), 3);
        f.unstaged_required = vec!["fonts".into(), "dictionary".into()];
        let text = report(&f);
        assert!(text.contains("payload: MISSING and needed to open a book: fonts, dictionary"),
            "{text}");
        assert!(text.contains("dry run INCOMPLETE"), "{text}");
        assert!(!f.ready(), "a payload with no fonts is an install that cannot open a book");

        let mut f = found(Path::new("/home/root/inkhub-dev"), Vec::new(), 3);
        f.unstaged_reported = vec!["package-keys".into(), "share".into()];
        let text = report(&f);
        assert!(text.contains("payload: staged by --stage and not on this tablet: package-keys, share"),
            "{text}");
        assert!(text.contains("dry run passed"), "{text}");
        assert!(f.ready(), "those two belong to the package path, not to opening a book");
    }

    #[test]
    fn the_dry_run_says_what_the_display_owner_would_bind_and_opens_nothing() {
        let text = report(&found(Path::new("/home/root/inkhub-dev"), Vec::new(), 3));
        assert!(text.contains("display: the owner would bind /run/inkhub-startup/display.sock"),
            "{text}");
        assert!(text.contains("5256576 byte surface"), "{text}");
        assert!(text.contains("fb0: not opened"), "{text}");
    }

    #[test]
    fn a_dry_run_that_somehow_holds_the_panel_says_so() {
        let mut f = found(Path::new("/home/root/inkhub-dev"), Vec::new(), 2);
        f.drives_its_own_panel = true;
        let text = report(&f);
        assert!(text.contains("which a dry run must never do"), "{text}");
    }
}
