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
    ui.set_screen("home".into()); ui.set_bar_live("all".into());
    ui.set_clock("18:50".into()); ui.set_open_card("batt".into());
    ui.set_battery(98);
    ui.show()?;
    let mut buf = vec![Rgb565Pixel(0xffff); 1264 * 1680];
    let mut previous = Vec::new();
    for dark in [false, true] {
        ui.global::<Appearance>().set_dark(dark);
        let mut battery_pixels = Vec::new();
        for (name, status, percent) in [("battery", "Discharging", 98),
            ("charging", "Charging", 98), ("full", "Full", 98), ("paused", "Not charging", 98),
            ("unknown", "Unknown", 98), ("missing", "", -1)] {
            ui.set_battery(percent); ui.set_battery_status(status.into());
            ui.set_runtime("discharging".into());
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.draw_if_needed(|r| { r.render(&mut buf, 1264); });
            }
            let pixels = libra2_ui::png::from_frame(buf.iter().map(|p| p.0), false);
            assert_ne!(previous, pixels, "status-only change must invalidate the scene: {name}");
            if name == "battery" { battery_pixels = pixels.clone(); }
            if name == "full" || name == "charging" {
                // The status bar's housing must stay intact: only its inner
                // fill may change when the completed-charge check appears.
                for y in 55..105 { for x in 940..1005 {
                    if !(948..991).contains(&x) || !(70..90).contains(&y) {
                        assert_eq!(pixels[y * 1264 + x], battery_pixels[y * 1264 + x],
                            "{name} mark escapes the battery interior at {x},{y}");
                    }
                }}
                // The same glyph is larger in the dropdown. Its housing
                // must remain intact in both light and dark themes too.
                for y in 280..392 { for x in 360..472 {
                    if !(375..445).contains(&x) || !(320..352).contains(&y) {
                        assert_eq!(pixels[y * 1264 + x], battery_pixels[y * 1264 + x],
                            "{name} mark escapes the dropdown battery interior at {x},{y}");
                    }
                }}
            }
            let png = libra2_ui::png::grey(&pixels, 1264, 1680)?;
            std::fs::write(format!("{dir}/{name}-{dark}.png"), png)?;
            previous = pixels;
            let mut redrew = false;
            // An unchanged reading must not request another e-ink frame.
            ui.set_battery(percent); ui.set_battery_status(status.into());
            window.draw_if_needed(|_| { redrew = true; });
            assert!(!redrew, "unchanged telemetry repainted");
        }
    }
    Ok(())
}
