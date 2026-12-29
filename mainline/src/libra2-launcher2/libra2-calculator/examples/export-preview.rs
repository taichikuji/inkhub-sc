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
    use libra2_calculator::{calcui::CalcWindow, calcview, calcpad, calcengine};
    let out = std::env::args().nth(1).expect("output directory");
    let out = Path::new(&out);
    std::fs::create_dir_all(out)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    let win = CalcWindow::new()?;
    win.show()?;
    let pressed = Rc::new(std::cell::Cell::new(0));
    { let p = pressed.clone(); win.on_back(move || p.set(1)); }
    { let p = pressed.clone(); win.on_light_pressed(move || p.set(2)); }
    { let p = pressed.clone(); win.on_key_pressed(move |i| p.set(100 + i)); }
    let mut calc = calcengine::Calc::new();
    calc.press(calcengine::Key::Digit(4));
    calc.press(calcengine::Key::Digit(2));
    calc.press(calcengine::Key::MemStore);
    for (name, w, h) in [("portrait", 1264usize, 1680usize), ("landscape", 1680, 1264)] {
        let pad = calcpad::lay_out(w as i32, h as i32).unwrap();
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        calcview::publish_pad(&win, &pad);
        calcview::publish(&win, &calc);
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        let mut px = vec![Rgb565Pixel(0xffff); w*h];
        window.draw_if_needed(|r| { r.render(&mut px, w); });
        write_bmp(&out.join(format!("calculator-{name}.bmp")), &px, w, h)?;
        let tap = |x: f32, y: f32, expected: i32| {
            pressed.set(0);
            let position = slint::LogicalPosition::new(x, y);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
            window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
            assert_eq!(pressed.get(), expected, "{name} tap at {x},{y}");
        };
        tap(84.0, 70.0, 1);
        tap(250.0, 70.0, 1);
        tap((w-180) as f32, 70.0, 2);
        for (i, key) in pad.caps.iter().enumerate() {
            tap((key.x+key.w/2) as f32, (key.y+key.h/2) as f32, 100+i as i32);
        }
        win.set_light_open(true);
        window.request_redraw();
        window.draw_if_needed(|r| { r.render(&mut px, w); });
        write_bmp(&out.join(format!("calculator-{name}-light.bmp")), &px, w, h)?;
        win.set_light_open(false);
        assert!(pad.top - 232 >= 223 + 14);
        println!("{name}: back chevron, destination, Light and all 24 keys passed");
    }
    Ok(())
}
