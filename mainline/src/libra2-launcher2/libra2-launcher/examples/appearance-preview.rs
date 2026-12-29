//! Focused checks of Home and appearance and Device information.
//! Run on Max: cargo run --locked -p libra2-launcher --example appearance-preview -- /out/round75/appearance-preview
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
    use libra2_launcher::Appearance;
    let out = std::env::args().nth(1).unwrap();
    let out = Path::new(&out); std::fs::create_dir_all(out)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    let ui = MainWindow::new()?;
    window.set_size(slint::PhysicalSize::new(1264, 1680));
    ui.set_screen("appearance".into());
    ui.set_app_tile_options(slint::ModelRc::new(slint::VecModel::from(vec!["Ink plate, bold glyph".into(), "Outline".into()])));
    ui.set_app_tile_current(0);
    ui.set_home_layout_options(slint::ModelRc::new(slint::VecModel::from(vec!["Stock".into(), "Carousel".into()])));
    ui.set_home_layout_current(1);
    ui.set_stats_card_options(slint::ModelRc::new(slint::VecModel::from(vec!["This week".into(), "This book".into(), "This year".into()])));
    ui.set_stats_card_current(1);
    let picked=Rc::new(std::cell::RefCell::new(String::new()));
    { let p=picked.clone(); ui.on_app_tile_picked(move|s| *p.borrow_mut()=s.to_string()); }
    { let p=picked.clone(); ui.on_home_layout_picked(move|s| *p.borrow_mut()=s.to_string()); }
    { let p=picked.clone(); ui.on_stats_card_picked(move|s| *p.borrow_mut()=s.to_string()); }
    let dark=Rc::new(std::cell::Cell::new(false));
    { let d=dark.clone(); ui.on_dark_picked(move|on| d.set(on)); }
    ui.set_card_left_name("weather".into());
    ui.set_card_right_name("stats".into());
    let card_pick = Rc::new(std::cell::Cell::new((-1, -1)));
    { let p=card_pick.clone(); ui.on_home_card_picked(move |slot, choice| p.set((slot, choice))); }
    let view_pick = Rc::new(std::cell::Cell::new(-1));
    { let p=view_pick.clone(); ui.on_library_view_picked(move |choice| p.set(choice)); }
    ui.show()?;
    let shoot=|name:&str| -> Result<(), Box<dyn std::error::Error>> {
        let mut pixels=vec![Rgb565Pixel(0xffff);1264*1680];
        for _ in 0..2 { slint::platform::update_timers_and_animations(); window.request_redraw();
            window.draw_if_needed(|r| { r.render(&mut pixels,1264); }); }
        write_bmp(&out.join(format!("{name}.bmp")),&pixels,1264,1680)?; Ok(())
    };
    shoot("appearance")?;
    tap(&ui,600.,442.); assert!(dark.get()); assert!(ui.global::<Appearance>().get_dark());
    shoot("appearance-dark")?;
    tap(&ui,600.,442.); assert!(!dark.get());
    for (y,option_y,expected) in [(546.,603.,"Ink plate, bold glyph"),(650.,707.,"Stock"),(754.,811.,"This week")] {
        tap(&ui,1000.,y); shoot("chooser")?; tap(&ui,1000.,option_y);
        assert_eq!(picked.borrow().as_str(),expected);
    }
    tap(&ui,600.,858.); assert_eq!(ui.get_screen().as_str(),"weather-setup");
    shoot("weather")?; tap(&ui,100.,200.); assert_eq!(ui.get_screen().as_str(),"appearance");
    for (slot, row, option, name) in [(0,1066.,1217.,"left-card"),(1,1170.,1227.,"right-card")] {
        tap(&ui,1000.,row); shoot(name)?; tap(&ui,1000.,option);
        assert_eq!(card_pick.get(), (slot, if slot == 0 { 1 } else { 0 }));
    }
    tap(&ui,1000.,1274.); shoot("library-view")?; tap(&ui,1000.,1425.);
    assert_eq!(view_pick.get(),1);
    tap(&ui,1000.,1274.); tap(&ui,1000.,1331.); assert_eq!(view_pick.get(),0);
    let setup_taps = Rc::new(std::cell::Cell::new(0));
    { let p=setup_taps.clone(); let weak=ui.as_weak(); ui.on_setup_again(move || {
        p.set(p.get()+1); weak.unwrap().set_screen("welcome".into());
    }); }
    shoot("appearance-setup")?;
    tap(&ui,600.,1484.);
    assert_eq!(setup_taps.get(),1);
    assert_eq!(ui.get_screen().as_str(),"welcome");
    shoot("setup-welcome")?;
    ui.set_screen("language".into()); shoot("language")?;
    tap(&ui,1000.,442.); shoot("language-after-tap")?;
    assert_eq!(std::fs::read(out.join("language.bmp"))?, std::fs::read(out.join("language-after-tap.bmp"))?);
    ui.set_setup_step(1); ui.set_setup_left("Skip".into()); ui.set_setup_right("Next".into());
    let next = Rc::new(std::cell::Cell::new(0));
    { let p=next.clone(); ui.on_setup_right_pressed(move || p.set(p.get()+1)); }
    shoot("setup-language")?; tap(&ui,900.,1610.); assert_eq!(next.get(),1);
    ui.set_setup_step(-1);
    ui.set_screen("device".into()); shoot("device")?;
    tap(&ui,1120.,1360.); shoot("device-storage")?;
    tap(&ui,1120.,1360.); shoot("device-network")?;
    tap(&ui,1120.,1360.); shoot("device-last")?;
    println!("Appearance controls, weather return and three Device pages checked");
    Ok(())
}
