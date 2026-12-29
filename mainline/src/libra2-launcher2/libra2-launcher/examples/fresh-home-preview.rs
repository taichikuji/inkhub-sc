//! Fresh-card Home using the actual Slint layouts.
//! Run on Max: cargo run --locked -p libra2-launcher --example fresh-home-preview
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
    use libra2_launcher::{recents, index, files};
    use slint::Model;
    let out=std::env::args().nth(1).unwrap_or_else(||"/out/round52/preview".into());
    let out=Path::new(&out);std::fs::create_dir_all(out)?;
    let window=MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host{window:window.clone(),start:Instant::now()}))?;
    let ui=MainWindow::new()?;window.set_size(slint::PhysicalSize::new(1264,1680));
    ui.set_clock("10:24".into());ui.set_screen("home".into());ui.show()?;
    let data=out.join("empty-history");std::fs::create_dir_all(&data)?;
    let files:Vec<_>=(0..6).map(|n|files::BookFile{path:data.join(format!("New book {}.epub",n+1)),mtime:n,size:1}).collect();
    let mut books=Vec::new();recents::fill_newest(&mut books,&files,&index::Index::default(),&data);
    let plates=recents::Plates::none();
    recents::publish_books(&ui,&books,files.len(),&plates);
    recents::publish_carousel(&ui,&books,0,&plates);
    assert_eq!(ui.get_recents().row_count(),4);
    assert_eq!(ui.get_recents().row_data(0).unwrap().percent,"New");
    let actions=Rc::new(std::cell::RefCell::new(Vec::new()));
    {let actions=actions.clone();ui.on_recent_pressed(move |n|actions.borrow_mut().push(n));}
    for layout in ["stock","read","wide"] {
        ui.set_home_carousel(layout != "stock"); ui.set_home_carousel_wide(layout == "wide");
        let mut pixels=vec![Rgb565Pixel(0xffff);1264*1680];
        for _ in 0..2 {slint::platform::update_timers_and_animations();window.request_redraw();window.draw_if_needed(|r|{r.render(&mut pixels,1264);});}
        write_bmp(&out.join(format!("fresh-{layout}.bmp")),&pixels,1264,1680)?;
        actions.borrow_mut().clear();
        let (x,y)=if layout=="stock" {(200.,350.)} else {(632.,700.)};
        tap(&ui,x,y);assert_eq!(actions.borrow().last(),Some(&0),"{layout} opens its newest book");
    }
    assert_eq!(std::fs::read_dir(&data)?.count(),0);
    println!("Fresh Home: six unopened books, New labels, all existing layouts, no reading records");
    Ok(())
}
