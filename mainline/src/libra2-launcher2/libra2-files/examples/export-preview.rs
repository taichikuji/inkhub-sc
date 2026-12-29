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
    use libra2_files::{filesui::FilesWindow, view, browse};
    let out = std::env::args().nth(1).expect("output directory");
    let out = Path::new(&out);
    let fixture=out.join("fixtures");
    std::fs::create_dir_all(fixture.join("Books/History"))?;
    for i in 0..12 { std::fs::write(fixture.join(format!("example-{i:02}.txt")), "Fixture text")?; }
    let window=MinimalSoftwareWindow::new(if std::env::args().any(|a| a=="--reused") { RepaintBufferType::ReusedBuffer } else { RepaintBufferType::NewBuffer });
    slint::platform::set_platform(Box::new(Host{window:window.clone(),start:Instant::now()}))?;
    let win=FilesWindow::new()?; win.show()?;
    window.dispatch_event(WindowEvent::ScaleFactorChanged {scale_factor:1404.0/1264.0});
    window.set_size(slint::PhysicalSize::new(1404,1872));
    let pressed=Rc::new(std::cell::Cell::new(-1));
    macro_rules! wire { ($cb:ident,$n:expr) => {{let p=pressed.clone();win.$cb(move || p.set($n));}}; }
    wire!(on_back,1);wire!(on_light_pressed,2);wire!(on_overflow,3);wire!(on_sheet_cancelled,4);
    {let p=pressed.clone();win.on_opened(move |i| p.set(100+i));}
    {let p=pressed.clone();win.on_row_menu(move |i| p.set(200+i));}
    {let p=pressed.clone();win.on_paged(move |i| p.set(300+i));}
    {let p=pressed.clone();win.on_menu_chosen(move |i| p.set(400+i));}
    {let p=pressed.clone();win.on_move_picked(move |i| p.set(500+i));}
    let mut pixels=vec![Rgb565Pixel(0xffff);1404*1872];
    let render=|pixels:&mut [Rgb565Pixel]| {slint::platform::update_timers_and_animations();window.request_redraw();window.draw_if_needed(|r|{r.render(pixels,1404);});};
    let tap=|x:f32,y:f32,want:i32| {
        pressed.set(-1);let position=slint::LogicalPosition::new(x,y);
        window.dispatch_event(WindowEvent::PointerMoved{position});
        window.dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});
        window.dispatch_event(WindowEvent::PointerReleased{position,button:PointerEventButton::Left});
        assert_eq!(pressed.get(),want,"tap {x},{y}");
    };
    let mut b=browse::Browser::new(fixture.clone(),true);b.rescan(true);
    view::publish(&win,&b,&[]);render(&mut pixels);
    assert_eq!(win.get_parent_label(),"");
    write_bmp(&out.join("files-root.bmp"),&pixels,1404,1872)?;
    tap(84.,70.,1);tap(250.,70.,1);tap(1150.,70.,2);tap(1150.,110.,2);tap(1164.,171.,3);
    for i in 0..8 {let y=view::LIST_TOP+(i as f32+0.5)*view::ROW_H;tap(400.,y,100+i);tap(view::CONTENT_RIGHT-view::VALUE_INSET,y,200+i);}
    let rail=view::LIST.rail();
    tap(1193.,rail.down_y,301);
    b.page=1;view::publish(&win,&b,&[]);render(&mut pixels);
    tap(400.,view::LIST_TOP+68.,108);
    tap(1193.,rail.up_y,300);
    b.page=0;b.here=fixture.join("Books/History");b.rescan(true);
    view::publish(&win,&b,&[]);render(&mut pixels);
    assert_eq!(win.get_parent_label(),"Card/Books");
    write_bmp(&out.join("files-folder.bmp"),&pixels,1404,1872)?;
    b.here=fixture.clone();b.rescan(true);
    b.menu=browse::Menu::Row(1);view::publish(&win,&b,&[]);render(&mut pixels);
    let (x,y,w,_,_)=view::row_menu_at(&b,1);
    for i in 0..4 {tap(x+w/2.,y+view::MENU_BORDER+view::MENU_PAD+(i as f32+0.5)*view::MENU_ROW_H,400+i);}
    b.menu=browse::Menu::None;
    for action in [1,3] {
        view::row_action(&win, &mut b,1,action);view::publish(&win,&b,&[]);render(&mut pixels);
        write_bmp(&out.join(format!("files-sheet-{action}.bmp")),&pixels,1404,1872)?;
        tap(84.,70.,4);tap(250.,70.,4);
    }
    // Seed the old filename once; a refused edit must keep the user's typing.
    view::row_action(&win,&mut b,1,0);view::publish(&win,&b,&[]);render(&mut pixels);
    assert_eq!(win.get_sheet_text(),"example-00.txt");
    let mut kb=libra2_files::keyboard::Keyboard::new(view::COMMIT_RENAME);
    win.set_sheet_text("bad/name.txt".into());
    assert!(!view::commit(&mut b,&win,&mut kb));
    view::publish(&win,&b,&[]);render(&mut pixels);
    assert_eq!(win.get_sheet_text(),"bad/name.txt");
    win.set_sheet_text("renamed.txt".into());
    assert!(view::commit(&mut b,&win,&mut kb));
    assert_eq!(std::fs::read_to_string(fixture.join("renamed.txt"))?,"Fixture text");
    assert!(!fixture.join("example-00.txt").exists());
    std::fs::rename(fixture.join("renamed.txt"),fixture.join("example-00.txt"))?;
    b.sheet=browse::Sheet::None;view::publish(&win,&b,&[]);win.set_light_open(true);render(&mut pixels);
    assert!(!view::pages_by_swipe(&win),"Light must block list navigation");
    write_bmp(&out.join("files-light.bmp"),&pixels,1404,1872)?;
    win.set_light_open(false);
    view::row_action(&win,&mut b,1,0);view::publish(&win,&b,&[]);
    view::press_keys(&win,&kb.caps(),-1);render(&mut pixels);
    write_bmp(&out.join("files-keyboard.bmp"),&pixels,1404,1872)?;
    // The embedded font subset must include labels absent from the Files UI.
    let dark_accent = (1750..1805).flat_map(|y| (295..340).map(move |x| y*1404+x))
        .filter(|&i| pixels[i].0 == 0).count();
    assert!(dark_accent > 30, "accent key label must be present");
    let before = pixels.clone();
    for key in [4,2,4,2,4] {
        let emit=kb.press(key);view::press_keys(&win,&kb.caps(),key as i32);
        libra2_files::keyboard::dispatch(win.window(),&emit);
        view::publish(&win,&b,&[]);render(&mut pixels);
    }
    write_bmp(&out.join("files-pressed.bmp"),&pixels,1404,1872)?;
    let mut memory = vec![0u8;1404*1872*2];
    let panel=unsafe {libra2_ui::fb::Framebuffer::over_slice(1404,1872,16,libra2_ui::fb::Rotation::None,&mut memory)};
    panel.paint(libra2_ui::refresh::for_reason(libra2_ui::refresh::Reason::ScreenChange),|p|p.frame(&before,1404));
    let mut zones=libra2_ui::twotone::Zones::new(libra2_ui::twotone::Quantise::Threshold);
    zones.add((0,1289,1404,583));
    libra2_ui::typing::paint_delta(&panel,&pixels,&before,1404,libra2_ui::refresh::for_reason(libra2_ui::refresh::Reason::InPage),&zones,libra2_ui::twotone::Ink::Normal);
    let copied:Vec<_>=memory.chunks_exact(2).map(|b|Rgb565Pixel(u16::from_ne_bytes([b[0],b[1]]))).collect();
    write_bmp(&out.join("files-panel.bmp"),&copied,1404,1872)?;
    let white_letter = (1340..1400).flat_map(|y| (617..655).map(move |x| y*1404+x))
        .filter(|&i| copied[i].0 == 0xffff).count();
    assert!(white_letter > 40, "pressed key must retain its white letter");

    println!("32 Files touch checks and parent-folder/modal-navigation and rename-preservation checks passed");
    Ok(())
}
