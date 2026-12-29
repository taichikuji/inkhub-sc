//! Device facts read from the active reMarkable session, without Kobo defaults.
use std::path::Path;
use libra2_launcher::MainWindow;
use libra2_ui::sysfs;
use slint::ComponentHandle;
use std::{cell::RefCell, rc::Rc};
static SERIAL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
pub struct State {
    serial: Rc<RefCell<Option<sysfs::SerialGlass>>>,
    release: String,
    build: Option<u64>,
    checked: RefCell<std::time::Instant>,
}

pub fn attach(ui: &MainWindow, root: &Path) -> State {
    let serial = Rc::new(RefCell::new(None::<sysfs::SerialGlass>));
    let (release, build) = release_identity(root);
    let state = State { serial: serial.clone(), release, build,
        checked: RefCell::new(std::time::Instant::now()) };
    let weak = ui.as_weak();
    ui.on_serial_pressed(move || {
        if let (Some(ui), Some(glass)) = (weak.upgrade(), serial.borrow_mut().as_mut()) {
            ui.set_serial(glass.tapped().into());
        }
    });
    // The board says what it is. These were literals until the second
    // tablet arrived, and two boards that share this session would have
    // claimed to be the same device.
    let profile = libra2_ui::platform::current();
    ui.set_device_model(profile.map_or("reMarkable", |p| p.name).into());
    ui.set_device_board(profile.map_or("i.MX6SL", |p| p.soc).into());
    ui.set_device_display(profile.map_or_else(|| "1404 × 1872, 226 ppi".to_string(),
        |p| format!("{} × {}, {} ppi", p.display.width, p.display.height, p.display.dpi)).into());
    ui.set_device_kobo_controls(false);
    // SCREEN ORIENTATION, ON A BOARD WITH THE SENSOR (23 September 2026).
    // The Paper Pure has one; the row was a fixed "Portrait" on every
    // tablet. The switch is the same file the Kobo's launcher keeps, in this
    // session's preferences directory, and the reader reads it at start.
    let can_rotate = profile.is_some_and(|p| p.capabilities.gyro);
    ui.set_device_can_rotate(can_rotate);
    let rotate_store = std::rc::Rc::new(libra2_ui::prefs::Store::open(
        std::path::Path::new(libra2_ui::sysfs::BOOKS_MOUNT), std::path::Path::new(libra2_ui::prefs::MOUNTS)));
    ui.set_auto_rotate(can_rotate && rotate_store.auto_rotate());
    {
        let weak = ui.as_weak();
        let store = rotate_store.clone();
        ui.on_auto_rotate_changed(move || {
            let Some(ui) = weak.upgrade() else { return };
            let on = can_rotate && ui.get_auto_rotate();
            ui.set_auto_rotate(on);
            if !store.save_auto_rotate(on) {
                eprintln!("remarkable-session: auto rotate: nothing was saved, so this choice lasts until the next start");
            }
        });
    }
    ui.set_device_books_folder("inkhub-dev/books".into());
    ui.set_device_fonts_folder("inkhub-dev/user-fonts".into());
    ui.set_device_folders_note(slint::ModelRc::new(slint::VecModel::from(vec![
        "These folders are in /home/root. Transfer files over SSH.".into(),
        "Stock notebooks stay separate from InkHub books.".into(),
    ])));
    ui.set_device_storage_label("Storage used".into());
    ui.set_version(state.release.clone().into());
    ui.set_kernel(std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default().trim().into());
    ui.set_serial("Unavailable".into());
    // The SoC identifier is not the device serial printed on the enclosure.
    // Stock's device-info helper obtains the enclosure serial through CSL.
    std::thread::spawn(move || {
        let mut command = std::process::Command::new("/usr/bin/csl");
        command.args(["serialnumbers", "device"]);
        if let Ok((true, output, _)) = super::sharing::run_command(command, std::time::Duration::from_secs(2)) {
            if let Some(serial) = device_serial(&output) {
                let _ = SERIAL.set(serial.to_owned());
            }
        }
    });
    state.publish_session(ui);
    state
}

fn release_identity(root: &Path) -> (String, Option<u64>) {
    // OTA metadata takes precedence over the original fresh-install VERSION.
    if let Some(m) = std::fs::read(root.join("packages/installed/runtime-inkhub.json")).ok()
        .and_then(|b| inkhub_packages::Manifest::parse(&b).ok())
        .filter(|m| m.kind == "runtime" && m.id == "inkhub") {
        return (m.version, Some(m.build));
    }
    let version = std::fs::read_to_string(root.join("VERSION")).ok()
        .and_then(|v| release_name(&v).map(str::to_owned))
        .unwrap_or_else(|| include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../VERSION")).trim().into());
    (version, None)
}

fn release_name(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty() && value.len() <= 64 && !value.chars().any(char::is_control)).then_some(value)
}

fn session_label(trial: bool, installed: bool) -> &'static str {
    if trial { "Temporary trial" } else if installed { "Installed" } else { "Temporary session" }
}

impl State {
    fn publish_session(&self, ui: &MainWindow) {
        let installed = ["/etc/systemd/system/inkhub.service", "/usr/lib/systemd/system/inkhub.service"]
            .iter().any(|p| Path::new(p).exists());
        let trial = Path::new("/run/inkhub-package-trial").exists()
            || (!installed && Path::new("/run/systemd/system/inkhub.service").exists());
        let mode = session_label(trial, installed);
        let detail = self.build.map(|b| format!("{mode} · Build {b}")).unwrap_or_else(|| mode.into());
        ui.set_commit(detail.into());
    }
}

/// Where the one-start request for the reMarkable software lives. The selector
/// (tools/remarkable-startup/select.sh) reads it, removes it and syncs on the
/// start it was meant for, so the start after comes back to InkHub by itself.
pub const NEXT_BOOT: &str = "preferences/next-boot";

/// Ask the selector for one start of the reMarkable software, synced, because
/// the restart follows at once and an unsynced write is the one a reboot loses.
pub fn next_boot_stock(root: &Path) -> std::io::Result<()> {
    let path = root.join(NEXT_BOOT);
    let dir = path.parent().expect("NEXT_BOOT has a directory");
    std::fs::create_dir_all(dir)?;
    std::fs::write(&path, "stock\n")?;
    std::fs::File::open(&path)?.sync_all()?;
    std::fs::File::open(dir)?.sync_all()?;
    Ok(())
}

/// Take a request back, for a restart that was refused: a request left
/// behind would turn the reader's next ordinary restart into a stock one.
pub fn clear_next_boot(root: &Path) {
    let _ = std::fs::remove_file(root.join(NEXT_BOOT));
}

fn device_serial(output: &str) -> Option<&str> {
    let value = output.trim();
    // Reject diagnostics and unrelated identifiers rather than displaying them.
    (value.starts_with("RM") && (8..=64).contains(&value.len())
        && value[2..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
        && value.bytes().last().is_some_and(|b| b.is_ascii_digit()))
        .then_some(value)
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn release_name_and_session_are_separate_facts() {
        assert_eq!(release_name("1.0.0_RC\n"), Some("1.0.0_RC"));
        assert_eq!(release_name("bad\nlabel"), None);
        assert_eq!(release_name(""), None);
        assert_eq!(session_label(true, false), "Temporary trial");
        assert_eq!(session_label(true, true), "Temporary trial");
        assert_eq!(session_label(false, true), "Installed");
        assert_eq!(session_label(false, false), "Temporary session");
    }
    #[test] fn device_release_follows_ota_then_fresh_kit_then_compiled_version() {
        let root = std::env::temp_dir().join(format!("inkhub-release-info-{}", std::process::id()));
        std::fs::create_dir_all(root.join("packages/installed")).unwrap();
        std::fs::write(root.join("VERSION"), "1.0.0_RC\n").unwrap();
        assert_eq!(release_identity(&root), ("1.0.0_RC".into(), None));
        // QEMU has no tablet device tree; match the package parser's offline fallback.
        let platform = libra2_ui::platform::current()
            .and_then(|p| libra2_ui::platform::userspace_package_target(p.id))
            .unwrap_or(inkhub_packages::PLATFORM);
        let manifest = serde_json::json!({"schema":1,"platform":platform,"kind":"runtime","id":"inkhub",
            "version":"1.1.0","build":42,"name":"InkHub","description":"Test release","files":[
                {"path":"bin/remarkable-session","size":1,"sha256":"a".repeat(64),"mode":493}]});
        let path = root.join("packages/installed/runtime-inkhub.json");
        std::fs::write(&path, serde_json::to_vec(&manifest).unwrap()).unwrap();
        assert_eq!(release_identity(&root), ("1.1.0".into(), Some(42)));
        std::fs::write(&path, b"broken manifest").unwrap();
        assert_eq!(release_identity(&root), ("1.0.0_RC".into(), None));
        std::fs::remove_file(root.join("VERSION")).unwrap();
        assert_eq!(release_identity(&root).0, include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../VERSION")).trim());
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test] fn the_one_start_request_is_the_word_the_selector_reads_and_goes_away() {
        let dir = std::env::temp_dir().join(format!("inkhub-next-boot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        next_boot_stock(&dir).expect("written");
        // The exact bytes select.sh compares against, and in the place it looks.
        assert_eq!(std::fs::read_to_string(dir.join("preferences/next-boot")).unwrap(), "stock\n");
        let select = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"),
            "/../../../../tools/remarkable-startup/select.sh")).expect("the selector is in the tree");
        assert!(select.contains("$root/preferences/next-boot"), "the selector reads the same file");
        assert!(select.contains(r#"[ "$next" = stock ]"#), "and the same word");
        clear_next_boot(&dir);
        assert!(!dir.join(NEXT_BOOT).exists(), "a refused restart takes its request back");
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test] fn serial_accepts_device_identifier_only() {
        assert_eq!(device_serial("RM100-123-45678\n"), Some("RM100-123-45678"));
        for bad in ["", "Unavailable", "123456789abcdef", "RM100-123-45678\nerror", "RM100-123-", "RM100-abc-12345"] {
            assert_eq!(device_serial(bad), None);
        }
    }
}
impl State { pub fn poll(&self, ui: &MainWindow) {
    if self.checked.borrow().elapsed() >= std::time::Duration::from_secs(1) {
        self.publish_session(ui);
        *self.checked.borrow_mut() = std::time::Instant::now();
    }
    // This backend drives Slint manually; apply worker results on its UI tick.
    let mut serial = self.serial.borrow_mut();
    if serial.is_none() {
        if let Some(full) = SERIAL.get() { *serial = Some(sysfs::SerialGlass::new(full)); }
    }
    if let Some(glass) = serial.as_mut() {
        let shown = if ui.get_screen() == sysfs::SERIAL_SCREEN { glass.shown() } else { glass.left() };
        if ui.get_serial() != shown { ui.set_serial(shown.into()); }
    }
} }
pub fn storage(ui: &MainWindow, root: &Path, book_bytes: u64) {
    // WLAN FIRST, THEN THE CABLE, AND THE CABLE IS THIS BOARD'S OWN. It
    // was the constant "usb0" until round 7, and on the reMarkable 2 that
    // is the interface with carrier 0: the cable answers on usb1, so this
    // row printed the Wi-Fi address on a tablet plugged into a computer
    // and would have read "Not connected" with the radio off while the
    // cable was carrying the session. About's last sentence promises this
    // row has the cable's address, so the promise and the row are the
    // same fact (`DeviceProfile::usb_gadget_iface`).
    let address=["wlan0",sysfs::usb_iface()].into_iter().find_map(|name| {
        let carrier=std::fs::read_to_string(format!("/sys/class/net/{name}/carrier")).ok()?;
        (carrier.trim()=="1").then(||sysfs::ipv4_addr(name)).flatten()
    });
    ui.set_ssh(address.map(|ip|format!("root@{ip}")).unwrap_or_else(||"Not connected".into()).into());
    ui.set_books_size(sysfs::fmt_size(book_bytes).into());
    match root.to_str().and_then(|p|sysfs::usage(p).ok()) {
        Some(usage)=> {
            ui.set_system_size(sysfs::fmt_size(usage.used).into());
            ui.set_free_size(sysfs::fmt_size(usage.avail).into());
            ui.set_used_fraction(usage.used_fraction());
        },
        None=> {
            ui.set_system_size("Unavailable".into());
            ui.set_free_size("Unavailable".into());
            ui.set_used_fraction(0.0);
        },
    }
}
