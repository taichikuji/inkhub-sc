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
    ui.set_screen("library".into());
    ui.set_library_menu("over".into());
    ui.set_library_menu_x(650.0); ui.set_library_menu_y(320.0); ui.set_library_menu_w(550.0);
    ui.set_library_menu_rows(std::rc::Rc::new(slint::VecModel::from(
        libra2_launcher::library::overflow(libra2_launcher::library::View::List).iter()
            .map(|s| libra2_launcher::library::menu_row(s,"",false)).collect::<Vec<_>>()
    )).into());
    shoot("library-export-menu")?;
    ui.set_library_menu("".into());
    let dismissed=Rc::new(std::cell::Cell::new(0));
    { let weak=ui.as_weak(); let count=dismissed.clone(); ui.on_library_export_dismissed(move|| {
        count.set(count.get()+1); weak.upgrade().unwrap().set_library_export_open(false);
    }); }
    ui.set_library_export_open(true); ui.set_library_export_busy(true);
    ui.set_library_export_notice("Exporting highlights and notes…".into()); shoot("library-export-busy")?;
    tap(&ui,630.0,864.0); assert_eq!(dismissed.get(),1); assert!(!ui.get_library_export_open());
    ui.set_library_export_open(true); ui.set_library_export_busy(false);
    ui.set_library_export_notice("Nothing to export yet. Add highlights or notes in a book.".into());
    shoot("library-export-result")?;
    tap(&ui,630.0,864.0); assert_eq!(dismissed.get(),2); assert!(!ui.get_library_export_open());
    println!("Library export menu, cancellation and result targets passed"); Ok(())
}
