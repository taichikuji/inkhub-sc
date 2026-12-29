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
    use libra2_blocks::{blocksui::BlocksWindow, blocksview, blockslayout, blocksgame::Game};
    let out = std::env::args().nth(1).expect("output directory");
    let out = Path::new(&out); std::fs::create_dir_all(out)?;
    let window=MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host{window:window.clone(),start:Instant::now()}))?;
    let win=BlocksWindow::new()?;win.show()?;
    let pressed=Rc::new(std::cell::Cell::new(-1));
    {let p=pressed.clone();win.on_back(move || p.set(1));}
    {let p=pressed.clone();win.on_light_pressed(move || p.set(2));}
    {let p=pressed.clone();win.on_field_tapped(move || p.set(3));}
    {let p=pressed.clone();win.on_cap_pressed(move |i| p.set(10+i));}
    let mut game=Game::new(41,100);
    game.hard_drop(); game.shift(-3);game.hard_drop();game.set_paused(true);
    let saved=game.to_save();std::fs::write(out.join("game.save"),&saved)?;
    for (name,w,h) in [("portrait",1264,1680),("landscape",1680,1264)] {
        let layout=blockslayout::lay_out(w,h)?;
        window.set_size(slint::PhysicalSize::new(w as u32,h as u32));
        blocksview::publish_page(&win,&layout);
        blocksview::publish(&win,&layout,&game,blocksview::NONE);
        let mut pixels=vec![Rgb565Pixel(0xffff);(w*h) as usize];
        let render=|pixels:&mut [Rgb565Pixel]|{for _ in 0..2{slint::platform::update_timers_and_animations();window.request_redraw();window.draw_if_needed(|r|{r.render(pixels,w as usize);});}};
        let tap=|x:f32,y:f32,want:i32|{
            pressed.set(-1);let position=slint::LogicalPosition::new(x,y);
            window.dispatch_event(WindowEvent::PointerMoved{position});
            window.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});
            window.dispatch_event(WindowEvent::PointerReleased{position,button:PointerEventButton::Left});
            assert_eq!(pressed.get(),want,"{name} tap {x},{y}");
        };
        render(&mut pixels);write_bmp(&out.join(format!("blocks-{name}.bmp")),&pixels,w as usize,h as usize)?;
        tap(84.,70.,1);tap(250.,70.,1);tap((w-114) as f32,70.,2);
        for (i,cap) in layout.caps.iter().enumerate(){
            let x=(cap.hx+cap.hw/2) as f32;let y=(cap.hy+cap.hh/2) as f32;
            tap(x,y,10+i as i32);println!("{name} {:?}: {x},{y}",cap.control);
        }
        let field=layout.field();tap((field.x+field.w/2) as f32,(field.y+field.h/2) as f32,3);
        assert_eq!(game.to_save(),saved,"layout must preserve the game");
        game.set_paused(false);blocksview::open_light(&win,&mut game);
        assert!(game.paused);assert_eq!(game.to_save(),saved);
        blocksview::publish(&win,&layout,&game,blocksview::NONE);render(&mut pixels);
        write_bmp(&out.join(format!("blocks-{name}-light.bmp")),&pixels,w as usize,h as usize)?;
        tap(250.,70.,-1); // Light scrim consumes navigation under it.
        win.set_light_open(false);
    }
    let resumed=Game::from_save(&saved)?;
    assert_eq!(resumed.to_save(),saved,"saved paused game must round trip unchanged");
    println!("22 Blocks touch checks plus Light pause and state preservation passed");
    Ok(())
}
