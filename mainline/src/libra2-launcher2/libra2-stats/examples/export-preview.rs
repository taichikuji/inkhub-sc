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
    use libra2_stats::{statsui::StatsWindow, statsview, statsmodel};
    let out=std::env::args().nth(1).unwrap(); let out=Path::new(&out); std::fs::create_dir_all(out)?;
    let (w,h)=(1264,1680);
    let window=MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window:window.clone(),start:Instant::now() }))?;
    let win=StatsWindow::new()?; window.set_size(slint::PhysicalSize::new(w as u32,h as u32));win.show()?;
    let mut model=statsmodel::Model { hours:"12".into(), session:"24".into(),rate:"1.5".into(),
        finished:"2".into(),total_hours:"12".into(),today_hours:"1".into(),streak:"4".into(),week_hours:"5".into(),..Default::default() };
    model.history=statsmodel::History::of(&[libra2_ui::speed::Session {started:Some(1788955200),pages:30,seconds:3600}],1788955200,3600);
    model.books=(0..8).map(|i| statsmodel::BookRow::of(
        &libra2_ui::recents::Recent {
            new: false, title:format!("A reader’s book {}",i+1),author:"Honoré de Balzac".into(),stem:format!("book{i}"),path:Default::default(),percent:25,finished:false,at:0,thumb:None},
        &libra2_ui::speed::Speed {seconds:3600,sessions:i+1,..Default::default()},
        &Default::default())).collect();
    let mut plates=statsview::Plates::in_dir(out);statsview::publish(&win,&model,0,&mut plates);
    let count=Rc::new(std::cell::Cell::new(0));{let n=count.clone();win.on_back(move||n.set(n.get()+1));}
    let render=|name:&str|{let mut px=vec![Rgb565Pixel(0xffff);w*h];window.request_redraw();slint::platform::update_timers_and_animations();
        window.draw_if_needed(|r|{r.render(&mut px,w);});
        if name == "stats-history.bmp" {
            // The seven single-letter labels must stay centred over the dots.
            // Eliding repeated Text labels displaced some initials on both the
            // software preview and the Kobo; a text-bounds lint cannot see it.
            for month in 0..3 {
                for day in 0..7 {
                    let centre = 64.0 + month as f64 * 402.0 + (day as f64 + 0.5) * 47.4;
                    let left = (centre - 18.0) as usize;
                    let right = (centre + 18.0) as usize;
                    let ink: Vec<_> = (left..right).filter(|&x|
                        (410..438).any(|y| ((px[y*w+x].0 >> 11) & 31) < 24)).collect();
                    assert!(!ink.is_empty(), "weekday {month}/{day} is missing from its column");
                    let middle = (ink[0] + ink[ink.len()-1]) as f64 / 2.0;
                    assert!((middle-centre).abs() < 3.0,
                        "weekday {month}/{day} is off-centre: {middle} vs {centre}");
                }
            }
        }
        write_bmp(&out.join(name),&px,w,h).unwrap();};
    let tap=|x,y|{let position=slint::LogicalPosition::new(x,y);win.window().dispatch_event(WindowEvent::PointerPressed{position,button:PointerEventButton::Left});win.window().dispatch_event(WindowEvent::PointerReleased{position,button:PointerEventButton::Left});};
    render("stats-fullscreen.bmp");
    tap(300.0,70.0); assert_eq!(count.get(),1,"label and chevron share Listen's back target");
    tap(80.0,70.0); assert_eq!(count.get(),2,"chevron uses the same back target");
    tap(1174.0,52.0); assert_eq!(count.get(),2,"no obsolete export action");
    statsview::publish(&win,&model,1,&mut plates);render("stats-history.bmp");
    statsview::publish(&win,&model,2,&mut plates);render("stats-more-books.bmp");
    println!("Stats shared app header, back target and history previews passed");Ok(())
}
