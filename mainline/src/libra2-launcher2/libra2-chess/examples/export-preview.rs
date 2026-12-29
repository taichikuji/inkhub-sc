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
    use libra2_chess::{chessui::ChessWindow, chessview, chesslayout, chessgame::{Game, Phase}, chessengine::Strength};
    let out = std::env::args().nth(1).expect("output directory");
    let out = Path::new(&out);
    std::fs::create_dir_all(out)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    let win = ChessWindow::new()?;
    win.show()?;
    let pressed = Rc::new(std::cell::Cell::new(-1));
    { let p = pressed.clone(); win.on_back(move || p.set(1)); }
    { let p = pressed.clone(); win.on_light_pressed(move || p.set(2)); }
    { let p = pressed.clone(); win.on_control_pressed(move |i| p.set(10 + i)); }
    { let p = pressed.clone(); win.on_square_pressed(move |i| p.set(100 + i)); }
    let mut game = Game::new(Strength::Steady);
    std::fs::write(out.join("game.save"), game.to_save())?;
    let mut checks = 0;
    for (name, w, h, promoting) in [
        ("portrait", 1264, 1680, false), ("landscape", 1680, 1264, false),
        ("portrait-promotion", 1264, 1680, true), ("landscape-promotion", 1680, 1264, true),
    ] {
        game.phase = if promoting { Phase::Promoting { from: 48, to: 56 } } else { Phase::Yours };
        let layout = chesslayout::lay_out(w, h, game.controls(), game.strength)?;
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        chessview::publish_page(&win, &layout);
        chessview::publish(&win, &layout, &game, chessview::NONE);
        let mut pixels = vec![Rgb565Pixel(0xffff); (w*h) as usize];
        let render = |pixels: &mut [Rgb565Pixel]| {
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| { r.render(pixels, w as usize); });
            }
        };
        let mut tap = |x: f32, y: f32, want: i32| {
            pressed.set(-1);
            let position = slint::LogicalPosition::new(x, y);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
            window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
            assert_eq!(pressed.get(), want, "{name}: {x},{y}");
            checks += 1;
        };
        render(&mut pixels);
        write_bmp(&out.join(format!("chess-{name}.bmp")), &pixels, w as usize, h as usize)?;
        tap(84., 70., 1); tap(250., 70., 1); tap((w-114) as f32, 70., 2);
        for (i, cap) in layout.controls.iter().enumerate() {
            let x = (cap.hx+cap.hw/2) as f32; let y = (cap.hy+cap.hh/2) as f32;
            tap(x, y, 10+i as i32);
            println!("{name}: {} {x},{y}", cap.label);
        }
        for i in 0..64 {
            let cell = layout.square_rect(i);
            tap((cell.x+cell.w/2) as f32, (cell.y+cell.h/2) as f32, 100+i as i32);
        }
        win.set_light_open(true); render(&mut pixels);
        tap(250., 70., -1);
        for cap in &layout.controls { tap((cap.hx+cap.hw/2) as f32, (cap.hy+cap.hh/2) as f32, -1); }
        let cell = layout.square_rect(63); tap((cell.x+cell.w/2) as f32, (cell.y+cell.h/2) as f32, -1);
        write_bmp(&out.join(format!("chess-{name}-light.bmp")), &pixels, w as usize, h as usize)?;
        win.set_light_open(false);
    }
    println!("{checks} Chess touch checks passed");
    Ok(())
}
