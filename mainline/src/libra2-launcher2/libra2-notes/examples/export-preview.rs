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
    use libra2_notes::{notesui::NotesWindow, notesview, notesapp, keyboard};
    let out = std::env::args().nth(1).expect("output directory");
    let out = Path::new(&out);
    std::fs::create_dir_all(out.join("fixtures"))?;
    std::fs::write(out.join("fixtures/check.md"), "# A long note title to check the Edit and Read controls remain clear\n\nA note with **bold** and *italic* words.\n\n- [ ] Keep this task\n")?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    let win = NotesWindow::new()?;
    win.show()?;
    let pressed = Rc::new(std::cell::Cell::new(0));
    { let p=pressed.clone(); win.on_back(move || p.set(1)); }
    { let p=pressed.clone(); win.on_light_pressed(move || p.set(2)); }
    { let p=pressed.clone(); win.on_title_pressed(move || p.set(5)); }
    { let p=pressed.clone(); win.on_to_edit(move || p.set(3)); }
    { let p=pressed.clone(); win.on_to_read(move || p.set(4)); }
    for (name,w,h) in [("portrait",1264usize,1680usize),("landscape",1680,1264)] {
        let mut app=notesapp::App::new(out.join("fixtures"),true);
        app.rescan(true,h as f32);
        window.set_size(slint::PhysicalSize::new(w as u32,h as u32));
        let mut kb=keyboard::Keyboard::new("Return");
        kb.fit_editor(w as i32,h as i32);
        win.set_board_top(kb.top() as f32);
        notesview::press_keys(&win,&kb.caps(),-1);
        let mut px=vec![Rgb565Pixel(0xffff);w*h];
        let tap=|x:f32,y:f32,expected:i32| {
            pressed.set(0);
            let position=slint::LogicalPosition::new(x,y);
            window.dispatch_event(WindowEvent::PointerMoved{position});
            window.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});
            window.dispatch_event(WindowEvent::PointerReleased{position,button:PointerEventButton::Left});
            assert_eq!(pressed.get(),expected,"{name}: tap {x},{y}");
        };
        for screen in [notesapp::Screen::List,notesapp::Screen::Read,notesapp::Screen::Editor] {
            if screen != notesapp::Screen::List {
                let text=app.open_note(0).expect("fixture");
                app.set_read_text(&text);
                app.screen=screen;
                notesview::open_editor(&win, &text);
            }
            notesview::publish(&win,&mut app,w as f32,h as f32);
            for _ in 0..2 {
                slint::platform::update_timers_and_animations();
                window.request_redraw();
                window.draw_if_needed(|r| {r.render(&mut px,w);});
            }
            write_bmp(&out.join(format!("notes-{name}-{}.bmp",screen.word())),&px,w,h)?;
            tap(84.0,70.0,1); tap(250.0,70.0,1); tap((w-114) as f32,70.0,if screen == notesapp::Screen::List { 2 } else { 5 });
            if screen != notesapp::Screen::List {
                let edit_x=w as f32-64.0-win.get_toggle_w()+win.get_toggle_edit_w()/2.0;
                let read_x=w as f32-64.0-win.get_toggle_read_w()/2.0;
                tap(edit_x,171.0,3); tap(read_x,171.0,4);
                // The title-row targets must not steal the Light command.
                tap(read_x,110.0,5);
            }
            println!("{name} {}: header and mode controls passed",screen.word());
        }
    }
    Ok(())
}
