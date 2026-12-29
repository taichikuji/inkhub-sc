//! Focused visual regression without compiling unrelated full-screen apps.
use std::{rc::Rc, time::Instant};
use slint::{ComponentHandle, platform::{Platform, WindowAdapter, software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel}}};
use libra2_launcher::{MainWindow, Appearance};
struct Host { window: Rc<MinimalSoftwareWindow>, start: Instant }
impl Platform for Host {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> { Ok(self.window.clone()) }
    fn duration_since_start(&self) -> std::time::Duration { self.start.elapsed() }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args().nth(1).expect("output directory");
    std::fs::create_dir_all(&dir)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    window.set_size(slint::PhysicalSize::new(1264, 1680));
    let ui = MainWindow::new()?;
    ui.set_bar_live("all".into()); ui.set_clock("09:15".into()); ui.set_battery(82);
    let deck = libra2_launcher::board::Board::new();
    ui.set_keys(deck.model());
    ui.show()?;
    let picked = Rc::new(std::cell::Cell::new(-1));
    let receiver = picked.clone();
    ui.on_wifi_picked(move |index| receiver.set(index));
    let mut buf = vec![Rgb565Pixel(0xffff); 1264 * 1680];
    use libra2_launcher::wifi::{self, Page, Job};
    for dark in [false, true] {
        ui.global::<Appearance>().set_dark(dark);
        for name in ["off", "empty", "connected", "weak", "unknown", "scanning", "connecting", "disconnecting", "error", "long-name", "settings", "networks", "login", "hidden", "saved"] {
            let mut page = Page::new();
            page.began(Job::Status);
            page.finished(true, if name == "off" { "supplicant\tstopped\nstate\tOFF\n" }
                else if name == "empty" { "supplicant\trunning\nstate\tDISCONNECTED\n" }
                else { "supplicant\trunning\nstate\tCOMPLETED\nssid\tHome\nip\t192.168.4.70\nsignal\t-42\n" }, "");
            if name != "off" && name != "empty" {
                page.began(Job::Scan); page.finished(true, "Home\t-42\twpa2\tknown\nGuest\t-72\twpa2\tnew\nCafe\t-87\topen\tnew\n", "");
            }
            match name {
                "weak" => { page.status.signal = Some(-87); },
                "unknown" => { page.status.signal = None; page.nets.clear(); },
                "scanning" => page.began(Job::Scan),
                "connecting" => page.began(Job::Join { ssid: "Guest".into(), from_login: false }),
                "disconnecting" => page.began(Job::Disconnect),
                "error" => { page.began(Job::Scan); page.finished(false, "", "libra2-wifi: The network could not be reached. Check the router and try again."); },
                "long-name" => { page.status.ssid = "A very long household Wi-Fi name".into(); },
                "login" => { page.open_login("Guest"); if let Some(login) = page.login.as_mut() { login.notice = "The password was not accepted. Try again.".into(); } },
                "hidden" => page.open_add(),
                "saved" => { page.began(Job::Known); page.finished(true, "Home\nGuest\n", ""); },
                _ => (),
            }
            wifi::publish(&ui, &page);
            if let Some(login) = page.login.as_ref() {
                ui.set_wifi_login_ssid(login.ssid.clone().into());
                ui.set_commit_label("Join".into());
                deck.publish(&ui, &libra2_launcher::keyboard::Keyboard::new("Join"));
            }
            let screen = match name { "settings" => "wifi", "networks" => "wifi-join", "login" | "hidden" => "wifi-login", "saved" => "wifi-edit", _ => "home" };
            ui.set_screen(screen.into()); ui.set_open_card(if screen == "home" { "wifi" } else { "" }.into());
            for _ in 0..2 { slint::platform::update_timers_and_animations(); window.draw_if_needed(|r| { r.render(&mut buf, 1264); }); }
            if name == "connected" || name == "connecting" || name == "networks" {
                use slint::platform::{WindowEvent, PointerEventButton};
                picked.set(-1);
                let position = slint::LogicalPosition::new(1060.0, if name == "networks" { 350.0 } else { 365.0 });
                ui.window().dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
                ui.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
                assert_eq!(picked.get(), if name == "connecting" { -1 } else { 0 }, "{name}: action target or busy guard");
            }
            let pixels = libra2_ui::png::from_frame(buf.iter().map(|p| p.0), false);
            if name == "off" || name == "empty" || name == "weak" || name == "unknown" {
                wifi::publish(&ui, &page);
                let mut redrew = false;
                window.draw_if_needed(|_| redrew = true);
                assert!(!redrew, "{name}: unchanged network telemetry must not repaint");
            }
            std::fs::write(format!("{dir}/{name}-{dark}.png"), libra2_ui::png::grey(&pixels,1264,1680)?)?;
        }
    }
    Ok(())
}
