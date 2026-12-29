//! Focused checks of the real Energy saving page and status bar.
//! Run on Max: cargo run --locked -p libra2-launcher --example energy-preview -- /out/round31-energy
use libra2_launcher::MainWindow;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::ComponentHandle;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

struct Host {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for Host {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }

    fn cursor_flash_cycle(&self) -> Duration {
        Duration::ZERO
    }
}

fn write_bmp(path: &Path, pixels: &[Rgb565Pixel], w: usize, h: usize) -> std::io::Result<()> {
    // w * 3 is already aligned to a four-byte BMP row.
    let mut bytes = Vec::with_capacity(54 + w * h * 3);
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&((54 + w * h * 3) as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&(w as i32).to_le_bytes());
    bytes.extend_from_slice(&(h as i32).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let pixel = pixels[y * w + x].0;
            bytes.extend_from_slice(&[
                ((pixel & 31) * 255 / 31) as u8,
                (((pixel >> 5) & 63) * 255 / 63) as u8,
                (((pixel >> 11) & 31) * 255 / 31) as u8,
            ]);
        }
    }
    std::fs::write(path, bytes)
}


fn tap(ui: &MainWindow, x: f32, y: f32) {
    slint::platform::update_timers_and_animations();
    let position = slint::LogicalPosition::new(x, y);
    ui.window().dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    ui.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
    slint::platform::update_timers_and_animations();
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).unwrap_or_else(|| "/out/round31-energy".into());
    let out = Path::new(&out);
    std::fs::create_dir_all(out)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    let ui = MainWindow::new()?;
    window.set_size(slint::PhysicalSize::new(1264, 1680));
    ui.set_screen("power".into());
    ui.set_clock("15:45".into());
    ui.set_sleep_after("Never".into());
    ui.set_power_off_after("Never".into());
    ui.set_battery(100);
    ui.set_runtime("About 3 days".into());
    ui.set_bar_live("all".into());
    ui.show()?;
    let shoot = |name: &str| -> Result<(), Box<dyn std::error::Error>> {
        let mut pixels = vec![Rgb565Pixel(0xffff); 1264 * 1680];
        for _ in 0..2 {
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|renderer| { renderer.render(&mut pixels, 1264); });
        }
        write_bmp(&out.join(format!("{name}.bmp")), &pixels, 1264, 1680)?;
        Ok(())
    };
    shoot("energy-default")?;
    tap(&ui, 632.0, 960.0);
    assert!(ui.get_show_battery_percentage());
    shoot("energy-percentage")?;
    for (x, card) in [(596.0, "light"), (692.0, "wifi"), (788.0, "bt"), (970.0, "batt"), (890.0, "batt")] {
        ui.set_open_card("".into());
        tap(&ui, x, 80.0);
        assert_eq!(ui.get_open_card().as_str(), card, "status tap at {x}");
        shoot(&format!("percentage-{card}"))?;
    }
    ui.set_open_card("".into());
    for charge in [0, 9, 99, -1] {
        ui.set_battery(charge);
        shoot(&format!("charge-{charge}"))?;
    }
    ui.set_battery(100);
    tap(&ui, 1120.0, 1360.0);
    shoot("energy-power-key")?;
    assert_eq!(ui.get_power_page(), 1);
    let lock_taps = Rc::new(std::cell::Cell::new(0));
    { let taps = lock_taps.clone(); ui.on_lock_toggled(move || taps.set(taps.get() + 1)); }
    tap(&ui, 632., 752.);
    assert!(ui.get_lock_on());
    assert_eq!(lock_taps.get(), 1);
    // A PIN sheet temporarily destroys PowerScreen. Its page must survive.
    ui.set_screen("lock".into());
    shoot("pin-sheet")?;
    ui.set_screen("power".into());
    shoot("privacy-return")?;
    assert_eq!(ui.get_power_page(), 1);
    tap(&ui, 632., 752.);
    assert!(!ui.get_lock_on());
    assert_eq!(lock_taps.get(), 2);

    tap(&ui, 100.0, 200.0);
    ui.set_screen("appearance".into());
    shoot("appearance")?;
    tap(&ui, 600.0, 962.0);
    assert_eq!(ui.get_screen().as_str(), "sleep-appearance");
    shoot("sleep-appearance")?;
    assert!(!ui.get_covers_full_screen());
    tap(&ui, 632.0, 442.0);
    assert!(ui.get_covers_full_screen());
    tap(&ui, 632.0, 442.0);
    assert!(!ui.get_covers_full_screen());
    assert!(!ui.get_sleep_without_text());
    tap(&ui, 632.0, 546.0);
    assert!(ui.get_sleep_without_text());
    shoot("energy-clean-sleep")?;
    tap(&ui, 632.0, 546.0);
    assert!(!ui.get_sleep_without_text());
    tap(&ui, 950.0, 650.0);
    shoot("energy-image-choices")?;
    tap(&ui, 1000.0, 815.0);
    assert!(ui.get_sleep_my_images());
    shoot("energy-my-images")?;
    tap(&ui, 950.0, 650.0);
    tap(&ui, 1000.0, 710.0);
    assert!(!ui.get_sleep_my_images());
    tap(&ui, 100.0, 200.0);
    assert_eq!(ui.get_screen().as_str(), "appearance");
    ui.set_power_page(0);
    ui.set_screen("power".into());
    shoot("energy-return")?;
    tap(&ui, 632.0, 960.0);
    assert!(!ui.get_show_battery_percentage());
    let facts = libra2_ui::face::Facts { title: "Preview cover".into(), ..Default::default() };
    let cover = libra2_ui::face::Grey { w: 300, h: 450, px: vec![96; 300 * 450] };
    for full_screen in [false, true] {
        let grey = libra2_ui::face::compose(&libra2_ui::face::Card {
            word: libra2_ui::face::Word::Sleeping, power: libra2_ui::face::Power::Charging(100),
            facts: &facts, cover: Some(&cover), full_screen, without_text: true,
        });
        std::fs::write(out.join(format!("clean-face-{full_screen}.pgm")), grey.pgm())?;
    }
    println!("Energy saving: toggles, two-page navigation, and five status-panel taps passed");
    Ok(())
}
