use libra2_minesweeper::{MinesweeperWindow,Host,Queue,Action,game::{Game,Level},layout::Layout,publish,wire};
use slint::platform::software_renderer::{MinimalSoftwareWindow,RepaintBufferType,Rgb565Pixel};
use slint::platform::{WindowEvent,PointerEventButton};
use slint::ComponentHandle;
use std::{path::Path,time::Instant};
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


fn tap(ui: &MinesweeperWindow, x: f32, y: f32) {
    slint::platform::update_timers_and_animations();
    let position = slint::LogicalPosition::new(x, y);
    ui.window().dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    ui.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
    slint::platform::update_timers_and_animations();
}

fn main()->Result<(),Box<dyn std::error::Error>>{
    let out=std::env::args().nth(1).unwrap();let out=Path::new(&out);std::fs::create_dir_all(out)?;
    let window=MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Host{window:window.clone(),start:Instant::now()}))?;
    let ui=MinesweeperWindow::new()?;let q:Queue=Default::default();wire(&ui,&q);ui.show()?;
    for(w,h)in[(1264,1680),(1680,1264)]{window.set_size(slint::PhysicalSize::new(w as u32,h as u32));
        for level in[Level::Small,Level::Medium,Level::Large]{
            let l=Layout::new(w,h,level);let mut g=Game::new(level,41);g.reveal(0);g.flag(g.cells.len()-1);publish(&ui,l,&g);
            let mut pixels=vec![Rgb565Pixel(0xffff);w*h];
            slint::platform::update_timers_and_animations();window.request_redraw();window.draw_if_needed(|r|{r.render(&mut pixels,w);});
            write_bmp(&out.join(format!("{}-{}-{}.bmp",w,h,level.index())),&pixels,w,h)?;
            // Publishing the same game must not repaint an idle board.
            publish(&ui,l,&g);window.request_redraw();let mut dirty=0;
            window.draw_if_needed(|r|{dirty=r.render(&mut pixels,w).iter().count();});assert_eq!(dirty,0,"idle board");
            let bw=(w as f32-128.-64.)/5.;
            for(i,action)in[Action::Choose(0),Action::Choose(1),Action::Choose(2),Action::New,Action::Flag].into_iter().enumerate(){tap(&ui,64.+i as f32*(bw+16.)+bw/2.,280.);assert_eq!(q.borrow_mut().pop_front(),Some(action));}
            tap(&ui,100.,70.);assert_eq!(q.borrow_mut().pop_front(),Some(Action::Back));
            tap(&ui,w as f32-150.,70.);assert_eq!(q.borrow_mut().pop_front(),Some(Action::Light));
            ui.set_new_open(true);slint::platform::update_timers_and_animations();
            tap(&ui,64.+bw/2.,280.);assert!(q.borrow().is_empty(),"modal blocks underlying controls");
            tap(&ui,w as f32/2.-150.,h as f32/2.+90.);assert_eq!(q.borrow_mut().pop_front(),Some(Action::Cancel));
            tap(&ui,w as f32/2.+150.,h as f32/2.+90.);assert_eq!(q.borrow_mut().pop_front(),Some(Action::Confirm));
            ui.set_new_open(false);
        }
    }
    println!("Every control, both orientations, all board sizes, modal shielding and idle damage passed");Ok(())
}
