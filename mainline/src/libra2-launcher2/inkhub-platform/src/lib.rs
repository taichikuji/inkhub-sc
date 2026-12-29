//! Device facts shared by every InkHub application.
//!
//! Profiles describe verified hardware, not current radio/charging state.
//! Unknown devices never inherit another board's display ABI or capabilities.
use std::{io, sync::OnceLock};

pub mod session;
pub mod storage;

pub const API_VERSION: u32 = 1;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceId { KoboLibra2, Remarkable1, Remarkable2, RemarkablePaperPure }
/// Signed private-tree userspace package compatibility, not a board image.
/// The original ARMv7 family retains its published manifest name on both
/// reMarkables. Paper Pure must never accept those 32-bit runtime packages.
pub const fn userspace_package_target(device: DeviceId) -> Option<&'static str> {
    match device {
        DeviceId::Remarkable1 | DeviceId::Remarkable2 => Some("remarkable-1"),
        DeviceId::RemarkablePaperPure => Some("remarkable-paper-pure"),
        DeviceId::KoboLibra2 => None,
    }
}
/// How a board is told to put a picture on its glass.
///
/// The two mxcfb backends hand a rectangle and a waveform to a kernel
/// that owns the panel's timing. [`Remarkable2Swtcon`](Self::Remarkable2Swtcon)
/// is not that: on the reMarkable 2 the timing controller is software and
/// it is ours, so the update goes to `inkhub-platform-linux`'s own
/// generator and vsync threads and no ioctl is ever sent to that fb0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayBackend { KoboMxcfb, Remarkable1Mxcfb, Remarkable2Swtcon, RemarkableVendorQt }

/// RM2 defaults to the installed vendor engine. The independent controller
/// remains an explicit development alternative, never an automatic retry.
pub fn rm2_uses_swtcon(value: Option<&str>) -> io::Result<bool> {
    match value {
        None | Some("") | Some("vendor") => Ok(false),
        Some("swtcon") => Ok(true),
        Some(_) => Err(io::Error::new(io::ErrorKind::InvalidInput,
            "INKHUB_RM2_DISPLAY must be vendor or swtcon")),
    }
}

#[test]
fn rm2_vendor_default_and_explicit_alternative() {
    for value in [None, Some(""), Some("vendor")] {
        assert!(!rm2_uses_swtcon(value).unwrap());
    }
    assert!(rm2_uses_swtcon(Some("swtcon")).unwrap());
    assert!(rm2_uses_swtcon(Some("vendro")).is_err());
}
/// Where a board's page keys are, or that it has none: the reMarkable 2
/// has no key at all but the power button, so the reader hides its
/// bottom keys and the launcher looks for no turner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageButtons { Side, Bottom, None }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities {
    pub frontlight: bool,
    pub bluetooth: bool,
    pub gyro: bool,
    pub pen: bool,
    pub home_button: bool,
}
impl Capabilities {
    pub const NONE: Self = Self { frontlight: false, bluetooth: false, gyro: false, pen: false, home_button: false };
}
/// Hardware availability and service state are separate from capabilities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState { Unsupported, Unavailable, Disabled, Idle, Active }
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub backend: DisplayBackend,
    pub width: u32,
    pub height: u32,
    pub dpi: u32,
    pub native_portrait: bool,
    /// The shared UI is laid out for [`SHARED_UI_DESIGN_WIDTH`]; a board
    /// whose panel is wider scales it to fill, a board it was drawn on does
    /// not, in either orientation.
    pub scales_shared_ui: bool,
}
/// The logical width the shared screens were designed at: the Kobo Libra 2
/// in portrait.
pub const SHARED_UI_DESIGN_WIDTH: u32 = 1264;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputProfile {
    pub mirror_x: bool,
    pub mirror_y: bool,
    /// How the pen's own axes meet the panel. A board with no pen
    /// carries [`PenTransform::NONE`].
    pub pen: PenTransform,
}
/// The quarter turn and the flips between a digitizer's axes and the
/// glass, as a fact about how the sensor is mounted.
///
/// It was a literal in `input_pen.rs` until the reMarkable 2 arrived:
/// one board's mounting, written into the code that maps every board's
/// pen. `swap_axes` says the digitizer's X drives the panel's Y (a
/// quarter turn); `invert_x` and `invert_y` say which way each output
/// axis runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PenTransform {
    pub swap_axes: bool,
    pub invert_x: bool,
    pub invert_y: bool,
    /// False while this is a guess carried from another board. The
    /// reMarkable 2's Wacom node is the same driver with the same axes
    /// and the same five flip flags in its device tree, so the
    /// reMarkable 1 map is what it starts with, and nobody has put a pen
    /// on that glass yet: the bench decides, and until it does this says
    /// so out loud rather than reading as measured.
    pub verified: bool,
}
impl PenTransform {
    /// A board with no pen: nothing to turn.
    pub const NONE: Self = Self { swap_axes: false, invert_x: false, invert_y: false, verified: true };
    /// The reMarkable 1 digitizer, 270 degrees into portrait, proved on
    /// the glass: the pen's Y runs the panel's X backwards and the pen's
    /// X runs the panel's Y forwards.
    pub const REMARKABLE: Self = Self { swap_axes: true, invert_x: true, invert_y: false, verified: true };
    /// The reMarkable 2 digitizer, proved on the glass 17 September 2026
    /// with pen taps in two corners: the top-left arrived as pen X 20570
    /// to 20738 (of 20967) and Y 102 to 224, the bottom-right as X 148 to
    /// 383 and Y 15496 to 15642 (of 15725). So the pen's Y runs the
    /// panel's X forwards (the reMarkable 1's runs it backwards: the
    /// device tree's flip-pos flags on this board) and the pen's X runs
    /// the finger frame's Y forwards as before, which the profile's
    /// mirror_y then turns the right way up. Until this, the reMarkable 1
    /// map made a pen tap on My Library open My Apps.
    pub const REMARKABLE2: Self = Self { swap_axes: true, invert_x: false, invert_y: false, verified: true };
}
/// Where a shell started on this board begins, and what it can reach.
///
/// The Terminal is a PAGE of the launcher rather than an app it starts
/// (libra2-ui/src/apps.rs says why), so the process it forks inherits
/// nothing: its whole environment is three variables handed to `execve`,
/// and they were the Kobo's rootfs written into `term::Session::open` as
/// C literals. `/root` is the Kobo's home; both reMarkables put root's
/// home at `/home/root`, so a shell started there began in a directory
/// that does not exist and `cd` with no argument went nowhere.
///
/// `TERM` is `xterm` on every board and is not a fact about the board at
/// all: it is what the emulator in `term.rs` implements. It is carried
/// here beside the other two so that the whole of a shell's environment
/// is in one place rather than two.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shell {
    /// The program, which is `/bin/sh` on all three: busybox ash on the
    /// Kobo, a symlink to bash on the reMarkables.
    pub program: &'static str,
    pub home: &'static str,
    pub path: &'static str,
    pub term: &'static str,
}

/// What every board this port knows can reach, read off each of them.
pub const SHELL_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

/// Where a board keeps InkHub's own files. A port that shares its storage
/// with the stock software keeps every app inside one private tree and never
/// touches the stock notebooks; Kobo owns its card and uses the card's layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoragePolicy {
    pub private_tree: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceProfile {
    pub id: DeviceId,
    pub package_target: &'static str,
    pub name: &'static str,
    /// The SoC, as a person would name it. Device screens print it, and
    /// it is a profile fact rather than a literal in a session so that
    /// two boards of one family cannot drift apart in what they claim.
    pub soc: &'static str,
    /// The process that starts and parks apps on this board, by argv[0]
    /// basename: what a parked app may treat as its supervisor.
    pub supervisor_process: &'static str,
    pub display: Display,
    pub capabilities: Capabilities,
    pub page_buttons: PageButtons,
    pub input: InputProfile,
    pub storage: StoragePolicy,
    /// What the Terminal page starts, and the environment it starts in.
    pub shell: Shell,
    /// The `/sys/class/power_supply` entry whose `online` says whether
    /// the cable is in, or `None` on a board that has no charger supply
    /// at all.
    ///
    /// A FACT ABOUT THE BOARD AND NOT ABOUT THE CABLE. What is in the
    /// file is state; which file to read is hardware, and the three
    /// boards disagree: the Kobo publishes `bd71828_ac`, type Mains, the
    /// reMarkable 2 publishes `max77818-charger`, type USB, and the
    /// reMarkable 1 publishes no charger supply at all, only the
    /// bq27441 gauge (the reMarkable 2's supplies as read on the unit:
    /// docs/plans/remarkable-2-port-round-2.md:241; the reMarkable 1's:
    /// docs/ports/remarkable-1.md:1200-1203).
    /// `None` is therefore an answer and not a gap: a board that cannot
    /// say whether it is plugged in must not be made to guess.
    pub charger_supply: Option<&'static str>,
    /// The USB gadget's network interface: the one the cable answers on
    /// when the device is plugged into a computer.
    ///
    /// A FACT ABOUT THE BOARD, and it was a constant everywhere until the
    /// reMarkable 2 arrived. The Kobo's gadget stack and the reMarkable
    /// 1's both bring up `usb0`, so four places in this tree simply said
    /// so. This tablet brings up TWO: `usb0` with carrier 0 and `usb1`
    /// with carrier 1 holding 10.11.99.1, measured on the unit on 17
    /// September 2026. Reading the wrong one made Connect to computer say
    /// the cable was out while the cable was carrying the session, made
    /// Device information print the Wi-Fi address instead of the cable's,
    /// and made About's last sentence untrue.
    pub usb_gadget_iface: &'static str,
}

/// Where the power supplies are published, on every board here.
pub const POWER_SUPPLY_DIR: &str = "/sys/class/power_supply";
pub const KOBO_LIBRA2: DeviceProfile = DeviceProfile {
    id: DeviceId::KoboLibra2, package_target: "kobo-libra2", name: "Kobo Libra 2", soc: "i.MX6SLL",
    supervisor_process: "libra2-launcher2",
    display: Display { backend: DisplayBackend::KoboMxcfb, width: 1264, height: 1680, dpi: 300, native_portrait: false, scales_shared_ui: false },
    capabilities: Capabilities { frontlight: true, bluetooth: true, gyro: true, pen: false, home_button: false },
    page_buttons: PageButtons::Side,
    input: InputProfile { mirror_x: true, mirror_y: false, pen: PenTransform::NONE },
    storage: StoragePolicy { private_tree: false },
    shell: Shell { program: "/bin/sh", home: "/root", path: SHELL_PATH, term: "xterm" },
    // Type Mains, with `online`, and the only other supply is
    // `bd71828_bat` (DEVIATIONS 296 and the notes around it).
    charger_supply: Some("bd71828_ac"),
    usb_gadget_iface: "usb0",
};
pub const REMARKABLE1: DeviceProfile = DeviceProfile {
    id: DeviceId::Remarkable1, package_target: "remarkable-1", name: "reMarkable 1", soc: "i.MX6SL",
    supervisor_process: "remarkable-session",
    display: Display { backend: DisplayBackend::Remarkable1Mxcfb, width: 1404, height: 1872, dpi: 226, native_portrait: true, scales_shared_ui: true },
    capabilities: Capabilities { frontlight: false, bluetooth: false, gyro: false, pen: true, home_button: true },
    page_buttons: PageButtons::Bottom,
    input: InputProfile { mirror_x: true, mirror_y: true, pen: PenTransform::REMARKABLE },
    storage: StoragePolicy { private_tree: true },
    shell: Shell { program: "/bin/sh", home: "/home/root", path: SHELL_PATH, term: "xterm" },
    // NO CHARGER SUPPLY. This tablet's stock kernel exposes the bq27441
    // gauge and nothing of type Mains or USB, which is why
    // `pd_remarkable_power` has a ci_hdrc fallback at all
    // (docs/ports/remarkable-1.md and docs/ports/remarkable-2.md:315).
    charger_supply: None,
    usb_gadget_iface: "usb0",
};
/// The reMarkable 2: the board whose panel InkHub drives itself.
///
/// Everything here was read on the unit on 16 September 2026
/// (docs/ports/remarkable-2.md) rather than carried over from the
/// reMarkable 1, which shares its shape and almost nothing else:
///
/// - the display is 1404 by 1872 at 226 dpi, native portrait, and its
///   backend is the software TCON, because this board has no EPDC in use
///   and `/dev/fb0` is the LCDIF's drive buffer;
/// - no frontlight, no gyro, no Bluetooth that stock exposes, a pen, no
///   home button and no page keys at all: the power button is the only
///   key on the device (event0, snvs-powerkey);
/// - the touch node is event2, pt_mt, a Parade controller reporting
///   ABS_MT 0..1403 by 0..1871 with INPUT_PROP_DIRECT, which is the
///   panel's own portrait frame, so nothing is scaled;
/// - `input.mirror_x` is false and `mirror_y` is true, from the corner
///   taps of the first InkHub boot on the glass (16 September 2026,
///   evening): a tap in the top-left corner arrived as x 9 to 30 and
///   y 1841 to 1843, and one in the bottom-right as x 1158 and y 37,
///   so the controller's x runs with the panel and its y runs against
///   it. Round 1 shipped both false as a deliberate guess and the
///   Settings tile opened Search until LIBRA2_TOUCH_MIRROR_Y=1 was set
///   over the cable; this is that fact written down. The override
///   still corrects either axis without a rebuild.
pub const REMARKABLE2: DeviceProfile = DeviceProfile {
    id: DeviceId::Remarkable2, package_target: "remarkable-2", name: "reMarkable 2", soc: "i.MX7D",
    supervisor_process: "remarkable-session",
    display: Display { backend: DisplayBackend::RemarkableVendorQt, width: 1404, height: 1872, dpi: 226, native_portrait: true, scales_shared_ui: true },
    capabilities: Capabilities { frontlight: false, bluetooth: false, gyro: false, pen: true, home_button: false },
    page_buttons: PageButtons::None,
    input: InputProfile { mirror_x: false, mirror_y: true,
        pen: PenTransform::REMARKABLE2 },
    storage: StoragePolicy { private_tree: true },
    // Read on the unit, 17 September 2026: HOME=/home/root,
    // PATH=/usr/sbin:/usr/bin:/sbin:/bin, /bin/sh is a symlink to
    // /usr/bin/bash, devpts is mounted at /dev/pts and the session runs
    // as uid 0.
    shell: Shell { program: "/bin/sh", home: "/home/root", path: SHELL_PATH, term: "xterm" },
    // Type USB, `online` 1 with the cable in, read on the unit
    // (docs/plans/remarkable-2-port-round-2.md:241, the supply inventory:
    // "max77818-charger, type USB: online 1, status Charging"). Whether
    // it drops to 0 with the cable OUT is the bench's first question,
    // docs/ports/remarkable-2.md, "No deep sleep on the charger". This is the file
    // the sleep path branches on: stock never deep-sleeps on the cable
    // here, and the one time this session did, the charger driver's own
    // MODE rewrite on a level-triggered PMIC line woke it 8.5 s later.
    charger_supply: Some("max77818-charger"),
    // usb1, and usb0 exists beside it with carrier 0. Measured on the
    // unit: `usb1: <BROADCAST,MULTICAST,UP,LOWER_UP> ... inet 10.11.99.1/27`.
    usb_gadget_iface: "usb1",
};
/// Paper Pure facts inspected on the Tatsu board, firmware 3.28.0.172.
/// Display and physical pen orientation passed on 19 September 2026.
/// Bluetooth and motion policy are not yet
/// available through InkHub even though hardware is present on the board.
pub const REMARKABLE_PAPER_PURE: DeviceProfile = DeviceProfile {
    id: DeviceId::RemarkablePaperPure, package_target: "remarkable-paper-pure",
    name: "reMarkable Paper Pure", soc: "i.MX93", supervisor_process: "remarkable-session",
    display: Display { backend: DisplayBackend::RemarkableVendorQt,
        width: 1404, height: 1872, dpi: 226, native_portrait: true, scales_shared_ui: true },
    capabilities: Capabilities { frontlight: false, bluetooth: false, gyro: true, pen: true, home_button: false },
    page_buttons: PageButtons::None,
    input: InputProfile { mirror_x: false, mirror_y: false,
        // Physical pen bench, 19 Sep 2026: Home (bottom left), Search (top
        // right), Back (top left), Settings (bottom right), all confirmed.
        pen: PenTransform { swap_axes: false, invert_x: false, invert_y: false, verified: true } },
    storage: StoragePolicy { private_tree: true },
    shell: Shell { program: "/bin/sh", home: "/home/root", path: SHELL_PATH, term: "xterm" },
    charger_supply: Some("max77818-charger"), usb_gadget_iface: "usb1",
};

/// Accept complete model strings only. A shared SoC or framebuffer name is not
/// enough to select a board's controls or update ABI.
pub fn profile_for_model(model: &[u8]) -> Option<&'static DeviceProfile> {
    match model.strip_suffix(&[0]).unwrap_or(model) {
        b"Kobo Libra 2" => Some(&KOBO_LIBRA2),
        b"reMarkable 1.0" => Some(&REMARKABLE1),
        b"reMarkable 2.0" => Some(&REMARKABLE2),
        b"reMarkable Tatsu" => Some(&REMARKABLE_PAPER_PURE),
        _ => None,
    }
}
pub fn current() -> Option<&'static DeviceProfile> {
    static PROFILE: OnceLock<Option<&'static DeviceProfile>> = OnceLock::new();
    *PROFILE.get_or_init(|| std::fs::read("/proc/device-tree/model").ok().and_then(|model| profile_for_model(&model)))
}
pub fn require_supported() -> io::Result<&'static DeviceProfile> {
    current().ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "No verified InkHub adapter for this device"))
}
pub fn capabilities() -> Capabilities { current().map_or(Capabilities::NONE, |p| p.capabilities) }
/// The board's storage policy; an unknown board is treated as owning nothing
/// private, which is the Kobo layout every existing consumer already had.
pub fn storage_policy() -> StoragePolicy { current().map_or(StoragePolicy { private_tree: false }, |p| p.storage) }

/// Shared network helper for Reader lookups. Private-tree ports use their
/// packaged curl and configuration without changing stock's filesystem.
pub fn reader_network_helper(private_tree: bool, root: &std::path::Path) -> (std::path::PathBuf, Vec<(String, String)>) {
    if !private_tree { return ("/usr/sbin/libra2-opds".into(), Vec::new()); }
    let file = |name: &str| root.join(name).to_string_lossy().into_owned();
    (root.join("bin/libra2-opds"), vec![
        ("LIBRA2_OPDS_LAYOUT".into(), file("opds.conf")),
        ("LIBRA2_OPDS_CURL".into(), file("bin/curl")),
        ("LIBRA2_OPDS_NAME_FILE".into(), file("os-name")),
        ("LIBRA2_OPDS_RESOLVE".into(), file("bin/remarkable-resolve")),
        ("LIBRA2_OPDS_CA_BUNDLE".into(), "/etc/ssl/certs/ca-certificates.crt".into()),
    ])
}

#[test]
fn reader_network_helper_follows_each_boards_storage_policy() {
    let root = std::path::Path::new("/custom/inkhub");
    for board in [&KOBO_LIBRA2, &REMARKABLE1, &REMARKABLE2, &REMARKABLE_PAPER_PURE] {
        let (helper, env) = reader_network_helper(board.storage.private_tree, root);
        if board.storage.private_tree {
            assert_eq!(helper, root.join("bin/libra2-opds"));
            assert!(env.contains(&("LIBRA2_OPDS_CURL".into(), "/custom/inkhub/bin/curl".into())));
        } else { assert_eq!(helper, std::path::Path::new("/usr/sbin/libra2-opds")); assert!(env.is_empty()); }
    }
}
/// The board's name for a person, or none for an unported board.
pub fn device_name() -> Option<&'static str> { current().map(|p| p.name) }
/// The scale the shared UI is drawn at on a panel `width` logical pixels
/// wide: 1 on the board it was designed on, the ratio on a board that fills.
pub fn ui_scale(width: u32) -> f32 { ui_scale_for(current(), width) }
fn ui_scale_for(profile: Option<&DeviceProfile>, width: u32) -> f32 {
    match profile {
        Some(p) if p.display.scales_shared_ui && width > 0 => width as f32 / SHARED_UI_DESIGN_WIDTH as f32,
        _ => 1.0,
    }
}
/// The supervisor's process name on this board, the Kobo launcher's when the
/// board is unknown, which is every reader before the profiles existed.
pub fn supervisor_process() -> &'static str { current().map_or(KOBO_LIBRA2.supervisor_process, |p| p.supervisor_process) }

/// What the Terminal page starts on this board, and where.
///
/// An unported board gets the Kobo's, which is what every reader had
/// before the profiles existed and before this was a profile fact at
/// all: the same three values that were C literals in `term.rs`.
pub fn shell() -> Shell { current().map_or(KOBO_LIBRA2.shell, |p| p.shell) }

/// The whole environment a shell is started in, as `KEY=VALUE` strings.
///
/// THREE VARIABLES ON A BOARD THAT OWNS ITS CARD AND SIX ON A PORT, and the
/// difference is the private tree. A Kobo's own binaries are installed on the
/// rootfs and are on [`SHELL_PATH`]; a port installs nothing outside
/// `/home/root/inkhub-dev`, so the binaries this build ships are on no PATH at
/// all and a reader who typed `fastfetch` in the Terminal was told there was
/// no such command. The tree's own `bin` goes first, and the board's own PATH
/// after it, so everything of ours is reachable by name.
///
/// FIRST IS WHAT SHADOWS, AND THAT IS THE ORDER WANTED. The four upstream
/// binaries this payload carries - `curl`, `rclone`, `dufs` and `minisign` -
/// win over anything of the same name on `/usr/bin`, which is the point: they
/// are the versions `mainline/*.lock` pins and the ones every path in this
/// build was tested against, and a board that happened to ship an older `curl`
/// would otherwise decide which one a reader got. Nothing of the board's is
/// removed or hidden from a full path.
///
/// IT CANNOT BE A LITERAL IN THE PROFILE. `INKHUB_REMARKABLE_ROOT` moves the
/// whole tree, which is how a development session runs beside an installed
/// one, so the PATH is composed at the moment a shell is started and from the
/// root that session is actually using.
///
/// THE OTHER TWO ARE FOR THE THINGS IN THAT bin. `INKHUB_REMARKABLE_ROOT` is
/// how a program finds the tree it was started from, and `XDG_CONFIG_HOME` is
/// how fastfetch finds `share/fastfetch/config.jsonc` without a wrapper
/// standing between the reader and the binary they typed the name of.
///
/// `XDG_CONFIG_HOME` IS SET FOR THE WHOLE SHELL AND NOT FOR fastfetch ALONE,
/// which is a deliberate side effect and is stated rather than left to be
/// found. Every XDG-aware program a reader starts from the Terminal looks in
/// `<root>/share` for its own configuration, so `rclone config` typed there
/// writes `<root>/share/rclone/rclone.conf` and `git config --global` writes
/// `<root>/share/git/config`. That is a private tree the install owns and the
/// uninstall removes, which is the right place for a file a reader made on the
/// device; and the Cloud folder is unaffected either way, because it passes
/// `--config <root>/preferences/rclone.conf` on every rclone command it runs
/// (`libra2-launcher/src/cloud.rs`) and reads no XDG path at all. The
/// alternative was a wrapper script named `fastfetch` in that same `bin`,
/// which is the one thing the paragraph above is avoiding.
///
/// AND `ENV`, BECAUSE THE PROFILE THROWS THE PATH AWAY. The Terminal starts
/// `/bin/sh` as a login shell; on the reMarkables that is bash, and a login
/// `sh` reads the tablet's own `/etc/profile`, which replaces PATH with the
/// board's directories, so the bin put first above was gone before the
/// prompt appeared and `fastfetch` was "not found" at the bench (17 September
/// 2026, 16:20). bash invoked as `sh` reads the file `ENV` names after the
/// profiles when the shell is interactive, and busybox ash does the same, so
/// `share/inkhub-shell.rc` (tools/remarkable-shell/inkhub.rc, staged by the
/// deploy) puts the tree's bin back in front once the profile has run. The
/// PATH above still stands for what the shell does BEFORE the profile and for
/// a program started with this environment that is not a shell.
///
/// THE KOBO'S ENVIRONMENT IS UNCHANGED, to the byte: `private_tree` is false
/// there, so this returns the same three variables `term::Session::open` has
/// always set.
pub fn shell_env(profile: &DeviceProfile, root: &std::path::Path) -> Vec<String> {
    let shell = profile.shell;
    let mut out = vec![
        format!("TERM={}", shell.term),
        format!("HOME={}", shell.home),
    ];
    if profile.storage.private_tree {
        out.push(format!("PATH={}/bin:{}", root.display(), shell.path));
        out.push(format!("INKHUB_REMARKABLE_ROOT={}", root.display()));
        out.push(format!("XDG_CONFIG_HOME={}/share", root.display()));
        out.push(format!("ENV={}/share/inkhub-shell.rc", root.display()));
    } else {
        out.push(format!("PATH={}", shell.path));
    }
    out
}

/// The three a shell has always been started with, for a caller that has no
/// tree to name: [`shell_env`] with the board's own answer and nothing added.
pub fn shell_vars(shell: Shell) -> Vec<String> {
    vec![
        format!("TERM={}", shell.term),
        format!("HOME={}", shell.home),
        format!("PATH={}", shell.path),
    ]
}

#[cfg(test)] mod tests {
    #[test]
    fn userspace_packages_share_only_a_compatible_architecture() {
        use super::*;
        assert_eq!(userspace_package_target(DeviceId::Remarkable1), Some("remarkable-1"));
        assert_eq!(userspace_package_target(DeviceId::Remarkable2), Some("remarkable-1"));
        assert_eq!(userspace_package_target(DeviceId::RemarkablePaperPure), Some("remarkable-paper-pure"));
        assert_eq!(userspace_package_target(DeviceId::KoboLibra2), None);
    }
    use super::*;
    #[test] fn the_terminals_path_is_the_boards_and_the_trees_bin_comes_first() {
        // A TEST PER BOARD, because the rule is a board fact and not a
        // preference. The two tablets keep their whole tree under one root and
        // nothing of ours is installed outside it, so `fastfetch`, `rclone`,
        // `dufs` and the thirteen apps are reachable by name only if that
        // root's `bin` is on the PATH. The Kobo installs its binaries on the
        // rootfs and its PATH is unchanged.
        let root = std::path::Path::new("/home/root/inkhub-dev");
        let kobo = shell_env(&KOBO_LIBRA2, root);
        assert_eq!(kobo, vec![
            "TERM=xterm".to_string(),
            "HOME=/root".to_string(),
            format!("PATH={SHELL_PATH}"),
        ], "the Kobo's environment is the three it has always had");

        for profile in [&REMARKABLE1, &REMARKABLE2] {
            let env = shell_env(profile, root);
            assert_eq!(env, vec![
                "TERM=xterm".to_string(),
                "HOME=/home/root".to_string(),
                format!("PATH=/home/root/inkhub-dev/bin:{SHELL_PATH}"),
                "INKHUB_REMARKABLE_ROOT=/home/root/inkhub-dev".to_string(),
                "XDG_CONFIG_HOME=/home/root/inkhub-dev/share".to_string(),
                "ENV=/home/root/inkhub-dev/share/inkhub-shell.rc".to_string(),
            ], "{}", profile.name);
        }

        // AND IT FOLLOWS THE ROOT RATHER THAN NAMING ONE. A session started
        // with INKHUB_REMARKABLE_ROOT somewhere else gets a PATH into that
        // tree, which is the whole reason this is composed and not a literal.
        let other = std::path::Path::new("/home/root/inkhub-next");
        let env = shell_env(&REMARKABLE2, other);
        assert!(env.contains(&format!("PATH=/home/root/inkhub-next/bin:{SHELL_PATH}")), "{env:?}");
        assert!(env.contains(&"XDG_CONFIG_HOME=/home/root/inkhub-next/share".to_string()), "{env:?}");
        assert!(env.contains(&"ENV=/home/root/inkhub-next/share/inkhub-shell.rc".to_string()), "{env:?}");

        // And the three-variable form is the same three, for a caller with no
        // tree to name.
        assert_eq!(shell_vars(KOBO_LIBRA2.shell), kobo);
    }

    #[test] fn supported_models_select_distinct_display_contracts() {
        assert_eq!(profile_for_model(b"Kobo Libra 2\0"), Some(&KOBO_LIBRA2));
        assert_eq!(profile_for_model(b"reMarkable 1.0"), Some(&REMARKABLE1));
        assert_eq!(profile_for_model(b"reMarkable 2.0\0"), Some(&REMARKABLE2));
        assert_eq!(profile_for_model(b"reMarkable Tatsu\0"), Some(&REMARKABLE_PAPER_PURE));
        // RM2 and Paper Pure share the vendor bridge; the kernel EPDC
        // boards retain their distinct ioctl contracts.
        let backends = [KOBO_LIBRA2.display.backend, REMARKABLE1.display.backend,
            REMARKABLE2.display.backend];
        for (i, a) in backends.iter().enumerate() {
            for b in &backends[i + 1..] {
                assert_ne!(a, b, "{a:?} and {b:?} are the same backend");
            }
        }
        assert_eq!(REMARKABLE2.display.backend, REMARKABLE_PAPER_PURE.display.backend);
    }
    #[test] fn paper_pure_uses_the_shared_contract_with_its_measured_board_facts() {
        let p = &REMARKABLE_PAPER_PURE;
        assert!(p.capabilities.gyro);
        assert_eq!((p.display.width, p.display.height, p.display.dpi), (1404, 1872, 226));
        assert_eq!(p.display.backend, DisplayBackend::RemarkableVendorQt);
        assert!(p.storage.private_tree && p.display.native_portrait && p.display.scales_shared_ui);
        assert_eq!(p.supervisor_process, REMARKABLE2.supervisor_process);
        assert_eq!(p.page_buttons, PageButtons::None);
        assert_eq!(p.charger_supply, Some("max77818-charger"));
        assert_eq!(p.usb_gadget_iface, "usb1");
        assert_eq!(p.input.pen, PenTransform { swap_axes: false, invert_x: false, invert_y: false, verified: true });
        for model in [b"reMarkable Tatsu other".as_slice(), b"reMarkable Tatsu\0extra", b"reMarkable Tatsu\0\0"] {
            assert_eq!(profile_for_model(model), None);
        }
    }
    #[test] fn unported_or_malformed_models_never_fall_back_to_kobo() {
        for model in [b"".as_slice(), b"reMarkable 2.0 other", b"reMarkable 2", b"Paper Pure", b"reMarkable 1.0 other", b"Kobo Libra 2\0extra", b"Kobo Libra 2\0\0"] {
            assert_eq!(profile_for_model(model), None);
        }
    }
    #[test] fn existing_hardware_keeps_its_controls_and_density() {
        assert!(KOBO_LIBRA2.capabilities.gyro && KOBO_LIBRA2.capabilities.frontlight && KOBO_LIBRA2.capabilities.bluetooth);
        assert_eq!(REMARKABLE1.capabilities, Capabilities { frontlight: false, bluetooth: false, gyro: false, pen: true, home_button: true });
        assert_eq!(REMARKABLE2.capabilities, Capabilities { frontlight: false, bluetooth: false, gyro: false, pen: true, home_button: false });
        assert_eq!(KOBO_LIBRA2.display.dpi, 300);
        assert_eq!(REMARKABLE1.display.dpi, 226);
        assert_eq!(REMARKABLE2.display.dpi, 226);
        assert_eq!(KOBO_LIBRA2.page_buttons, PageButtons::Side);
        assert_eq!(REMARKABLE1.page_buttons, PageButtons::Bottom);
        assert_eq!(REMARKABLE2.page_buttons, PageButtons::None,
            "the power button is the only key on this board");
        assert_eq!((KOBO_LIBRA2.soc, REMARKABLE1.soc, REMARKABLE2.soc), ("i.MX6SLL", "i.MX6SL", "i.MX7D"));
    }

    #[test] fn a_board_with_no_page_keys_offers_none_to_the_reader() {
        // bottom_page_buttons() is what the reader reads to decide
        // whether to draw its bottom keys: None must not look like
        // Bottom to it, and the launcher must find no turner either.
        assert!(!matches!(REMARKABLE2.page_buttons, PageButtons::Bottom | PageButtons::Side));
        assert_eq!(REMARKABLE2.page_buttons, PageButtons::None);
    }
    #[test] fn the_shared_ui_scales_only_on_a_board_it_was_not_drawn_on() {
        assert_eq!(ui_scale_for(Some(&KOBO_LIBRA2), 1264), 1.0);
        assert_eq!(ui_scale_for(Some(&KOBO_LIBRA2), 1680), 1.0, "landscape on the design board is not a zoom");
        assert!((ui_scale_for(Some(&REMARKABLE1), 1404) - 1404.0 / 1264.0).abs() < 1e-6);
        assert!((ui_scale_for(Some(&REMARKABLE1), 1872) - 1872.0 / 1264.0).abs() < 1e-6);
        assert!((ui_scale_for(Some(&REMARKABLE2), 1404) - 1404.0 / 1264.0).abs() < 1e-6);
        assert!((ui_scale_for(Some(&REMARKABLE2), 1872) - 1872.0 / 1264.0).abs() < 1e-6);
        assert_eq!(ui_scale_for(Some(&REMARKABLE1), 0), 1.0);
        assert_eq!(ui_scale_for(None, 1404), 1.0, "an unported board is not scaled by guesswork");
    }
    /// WHICH INTERFACE THE CABLE ANSWERS ON, per board.
    ///
    /// It was the constant "usb0" in four places until this lane, because
    /// the two boards that had a gadget both called it that. The
    /// reMarkable 2 brings up usb0 AND usb1 and it is usb1 that carries
    /// the cable, so the constant made Connect to computer say the cable
    /// was out while this very session was riding on it.
    #[test] fn each_board_names_the_interface_its_cable_answers_on() {
        assert_eq!(KOBO_LIBRA2.usb_gadget_iface, "usb0");
        assert_eq!(REMARKABLE1.usb_gadget_iface, "usb0");
        assert_eq!(REMARKABLE2.usb_gadget_iface, "usb1",
            "usb0 is there on this board too, with carrier 0 and no address");
        // Never empty: every board this port runs on has a gadget, and a
        // blank name would read as /sys/class/net//carrier.
        for profile in [&KOBO_LIBRA2, &REMARKABLE1, &REMARKABLE2] {
            assert!(!profile.usb_gadget_iface.is_empty());
        }
    }
    #[test] fn each_board_names_the_process_that_parks_its_apps() {
        assert_eq!(KOBO_LIBRA2.supervisor_process, "libra2-launcher2");
        assert_eq!(REMARKABLE1.supervisor_process, "remarkable-session");
        // One session binary serves both tablets, so a parked app keeps
        // the supervisor name it already knows; the package target is
        // what tells them apart.
        assert_eq!(REMARKABLE2.supervisor_process, "remarkable-session");
        assert_eq!(REMARKABLE2.package_target, "remarkable-2");
    }
    /// WHICH FILE SAYS THE CABLE IS IN, per board, and the board that
    /// cannot say so at all.
    ///
    /// The reMarkable 2's sleep path branches on this: stock never deep
    /// sleeps on the cable there, and the one session that did woke
    /// itself 8.5 s later off the charger driver's own MODE rewrite. A
    /// board with no charger supply keeps the path it had.
    #[test] fn each_board_names_the_supply_that_says_the_cable_is_in() {
        assert_eq!(KOBO_LIBRA2.charger_supply, Some("bd71828_ac"));
        assert_eq!(REMARKABLE2.charger_supply, Some("max77818-charger"));
        assert_eq!(REMARKABLE1.charger_supply, None,
            "this tablet publishes a gauge and no charger supply at all");
        // Two boards, two different files, and neither inherits the
        // other's: a reMarkable 2 reading the Kobo's node would answer
        // "not charging" for ever.
        assert_ne!(KOBO_LIBRA2.charger_supply, REMARKABLE2.charger_supply);
        assert_eq!(POWER_SUPPLY_DIR, "/sys/class/power_supply");
    }

    #[test] fn a_port_that_shares_stock_storage_keeps_a_private_tree() {
        assert!(!KOBO_LIBRA2.storage.private_tree);
        assert!(REMARKABLE1.storage.private_tree);
        assert!(REMARKABLE2.storage.private_tree);
    }
}

/// Legacy field overrides remain supported in this one place during migration.
pub fn touch_mirror_x() -> bool { input_override("LIBRA2_TOUCH_MIRROR_X", current().is_some_and(|p|p.input.mirror_x)) }
pub fn touch_mirror_y() -> bool { input_override("LIBRA2_TOUCH_MIRROR_Y", current().is_some_and(|p|p.input.mirror_y)) }
fn input_override(name: &str, default: bool) -> bool {
    override_value(std::env::var(name).ok().as_deref(), default)
}
pub fn native_portrait() -> bool { current().is_some_and(|p|p.display.native_portrait) }
pub fn bottom_page_buttons() -> bool { current().is_some_and(|p|p.page_buttons == PageButtons::Bottom) }
/// Where this board's page keys are, as the three-state the profile carries.
///
/// The reader asks this rather than [`bottom_page_buttons`] because it has
/// three answers to give and not two: the Kobo draws its side keys, the
/// reMarkable 1 its bottom keys, and the reMarkable 2 has no key but the
/// power button, so the whole BUTTON CONTROLS band of Reading settings page
/// one is absent there rather than drawn about keys the board has not got.
/// An unported board is treated as keyless, which is the honest answer: a
/// drawing of somebody else's buttons is worse than no drawing.
pub fn page_buttons() -> PageButtons { current().map_or(PageButtons::None, |p| p.page_buttons) }

fn override_value(value: Option<&str>, default: bool) -> bool {
    match value { Some("0") => false, Some("1") => true, _ => default }
}

#[cfg(test)] mod input_tests {
    use super::*;
    #[test] fn sensor_direction_is_independent_of_orientation_and_buttons() {
        assert_eq!(KOBO_LIBRA2.input, InputProfile { mirror_x: true, mirror_y: false, pen: PenTransform::NONE });
        assert_eq!(REMARKABLE1.input, InputProfile { mirror_x: true, mirror_y: true, pen: PenTransform::REMARKABLE });
        // The reMarkable 2 starts with no mirror: its pt_mt node reports
        // the panel's own frame, and a mirror nobody has tapped is a
        // finger in the wrong place. The bench decides, and the
        // LIBRA2_TOUCH_MIRROR_X/Y overrides are what it decides with.
        assert_eq!(REMARKABLE2.input.mirror_x, false);
        assert_eq!(REMARKABLE2.input.mirror_y, true, "the y axis runs against the panel: the corner taps of 16 September 2026");
        // The pen map is the reMarkable 1's and is marked unverified:
        // the same driver, the same axes and the same flip flags in the
        // device tree, and nobody has put a pen on that glass.
        assert_eq!(REMARKABLE2.input.pen,
            PenTransform { swap_axes: true, invert_x: false, invert_y: false, verified: true },
            "the pen's Y runs the panel's X forwards on this board: the corner taps of 17 September 2026");
        assert!(REMARKABLE1.input.pen.verified);
        assert!(!KOBO_LIBRA2.capabilities.pen, "and a board with no pen carries no turn");
        assert_eq!(KOBO_LIBRA2.input.pen, PenTransform::NONE);
        assert!(!KOBO_LIBRA2.display.native_portrait);
        assert!(REMARKABLE1.display.native_portrait);
        assert!(REMARKABLE2.display.native_portrait);
        assert!(!REMARKABLE1.capabilities.gyro);
        assert!(!REMARKABLE2.capabilities.gyro);
    }
    #[test] fn field_overrides_keep_each_boards_default_unless_explicit() {
        for default in [false, true] {
            assert!(!override_value(Some("0"), default));
            assert!(override_value(Some("1"), default));
            for value in [None, Some(""), Some("invalid")] {
                assert_eq!(override_value(value, default), default);
            }
        }
    }
}
