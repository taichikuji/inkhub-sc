//! Focused checks of the real Cloud folder page.
//! Run on Max: cargo run --locked -p libra2-launcher --example cloud-preview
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
    let out = std::env::args().nth(1).unwrap_or_else(|| "/out/round33/preview".into());
    let out = Path::new(&out); std::fs::create_dir_all(out)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    let ui = MainWindow::new()?; window.set_size(slint::PhysicalSize::new(1264, 1680));
    ui.set_clock("10:24".into()); ui.set_bar_live("all".into()); ui.set_cloud_available(true);
    let actions=Rc::new(std::cell::RefCell::new(Vec::<String>::new()));
    { let actions=actions.clone(); ui.on_cloud_action(move |a| actions.borrow_mut().push(a.to_string())); }
    ui.set_screen("cloud".into()); ui.set_cloud_account("Home · Dropbox".into());
    ui.set_cloud_folder("Books/Unread".into()); ui.set_cloud_notice("Cloud books are up to date.".into()); ui.show()?;
    let shoot = |name: &str| -> Result<(), Box<dyn std::error::Error>> {
        let mut pixels = vec![Rgb565Pixel(0xffff); 1264 * 1680];
        for _ in 0..2 { slint::platform::update_timers_and_animations(); window.request_redraw(); window.draw_if_needed(|r| { r.render(&mut pixels,1264); }); }
        write_bmp(&out.join(format!("{name}.bmp")), &pixels,1264,1680)?; Ok(())
    };
    shoot("cloud-connected")?;
    tap(&ui,180.,210.); assert_eq!(ui.get_screen(), "settings");
    ui.set_screen("cloud".into()); shoot("cloud-connected")?;
    for (x,y,expected) in [(300.,360.,"account"),(300.,460.,"folder"),(300.,588.,"toggle"),(310.,973.,"sync"),(880.,973.,"import"),(350.,1090.,"notes")] {
        tap(&ui,x,y); assert_eq!(actions.borrow().last().map(String::as_str),Some(expected));
    }
    ui.set_cloud_busy(true); shoot("cloud-syncing")?; tap(&ui,310.,973.); assert_eq!(actions.borrow().last().map(String::as_str),Some("stop"));
    ui.set_screen("settings".into()); shoot("settings-cloud")?;
    tap(&ui,300.,914.); assert_eq!(actions.borrow().last().map(String::as_str),Some("open"));
    tap(&ui,300.,1490.); assert_eq!(ui.get_screen(), "about");
    println!("Cloud account, folder, switch, sync/stop, import and notes targets passed"); Ok(())
}
