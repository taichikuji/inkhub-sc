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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    use libra2_reader::{readerui::ReaderWindow, view, sheets};
    let (w,h) = if std::env::args().any(|a| a == "--landscape") { (1680,1264) } else { (1264,1680) };
    let out = std::env::args().nth(1).unwrap(); let out = Path::new(&out); std::fs::create_dir_all(out)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    let win = ReaderWindow::new()?; window.set_size(slint::PhysicalSize::new(w as u32,h as u32)); win.show()?;
    let mut v = view::View::new(w,h); v.sheet = sheets::Sheet::Annot; v.at.title = "Pride and Prejudice".into();
    let opened = Rc::new(std::cell::RefCell::new(String::new()));
    { let result = opened.clone(); win.on_annot_menu_opened(move |name| *result.borrow_mut() = name.to_string()); }
    let picked = Rc::new(std::cell::Cell::new(-1));
    { let result = picked.clone(); win.on_annot_menu_picked(move |i| result.set(i)); }
    view::publish(&win, &v);
    let render = |name: &str| {
        let mut px = vec![Rgb565Pixel(0xffff);w*h]; window.request_redraw();
        slint::platform::update_timers_and_animations();
        window.draw_if_needed(|r| { r.render(&mut px,w); });
        write_bmp(&out.join(name), &px,w,h).unwrap();
    };
    let tap = |x,y| { let position=slint::LogicalPosition::new(x,y);
        win.window().dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        win.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
    };
    render("annotations.bmp");
    // Sheet content is inset 25 pixels: use the same actual control centre.
    tap(w as f32 - 137.0, 253.0);
    assert_eq!(&*opened.borrow(), "more");
    v.menu = view::Menu::More; view::publish(&win,&v); render("export-menu.bmp");
    tap(w as f32 - 280.0, 330.0); assert_eq!(picked.get(),0);
    v.menu = view::Menu::None; v.annot_notice="Exported to Notes\nPride and Prejudice - Jane Austen.md".into();
    view::publish(&win,&v); render("export-result.bmp");
    tap(w as f32 / 2.0,h as f32 / 2.0 + 120.0); assert_eq!(&*opened.borrow(), "");
    println!("Reader export menu and acknowledgement taps passed at {w}x{h}");
    Ok(())
}
