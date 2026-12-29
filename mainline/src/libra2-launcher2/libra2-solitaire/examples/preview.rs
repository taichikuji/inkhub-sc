use libra2_solitaire::{SolitaireWindow,Host,Queue,Action,View,game::{Game,Card},layout::Layout,publish,wire};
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


fn tap(ui: &SolitaireWindow, x: f32, y: f32) {
    slint::platform::update_timers_and_animations();
    let position = slint::LogicalPosition::new(x, y);
    ui.window().dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    ui.window().dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
    slint::platform::update_timers_and_animations();
}


fn main()->Result<(),Box<dyn std::error::Error>> {
    let out=std::env::args().nth(1).unwrap();let out=Path::new(&out);std::fs::create_dir_all(out)?;
    let window=MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Host{window:window.clone(),start:Instant::now()}))?;
    let ui=SolitaireWindow::new()?;let q:Queue=Default::default();wire(&ui,&q);ui.show()?;
    for(w,h)in[(1264,1680),(1680,1264)] {
        window.set_size(slint::PhysicalSize::new(w as u32,h as u32));let l=Layout::new(w,h);
        let mut g=Game::new(41,3,2);g.draw_stock();let v=View::default();publish(&ui,l,&g,&v);
        let mut pixels=vec![Rgb565Pixel(0xffff);w*h];slint::platform::update_timers_and_animations();window.request_redraw();window.draw_if_needed(|r|{r.render(&mut pixels,w);});
        write_bmp(&out.join(format!("{}-{}.bmp",w,h)),&pixels,w,h)?;
        publish(&ui,l,&g,&v);window.request_redraw();let mut dirty=0;window.draw_if_needed(|r|{dirty=r.render(&mut pixels,w).iter().count();});assert_eq!(dirty,0,"idle board");
        let bw=(w as f32-176.)/3.;
        for(i,a)in[Action::DrawSetting,Action::Undo,Action::New].into_iter().enumerate(){tap(&ui,64.+i as f32*(bw+24.)+bw/2.,290.);assert_eq!(q.borrow_mut().pop_front(),Some(a));}
        tap(&ui,100.,70.);assert_eq!(q.borrow_mut().pop_front(),Some(Action::Back));tap(&ui,w as f32-150.,70.);assert_eq!(q.borrow_mut().pop_front(),Some(Action::Light));
        ui.set_new_open(true);slint::platform::update_timers_and_animations();tap(&ui,150.,290.);assert!(q.borrow().is_empty());
        tap(&ui,w as f32/2.-150.,h as f32/2.+90.);assert_eq!(q.borrow_mut().pop_front(),Some(Action::Cancel));
        tap(&ui,w as f32/2.+150.,h as f32/2.+90.);assert_eq!(q.borrow_mut().pop_front(),Some(Action::Confirm));ui.set_new_open(false);
        // Show every suit and a long stack for pixel review, independent of a deal.
        g.board.columns[6]=(0..19).map(|i|Card((i%4)*13+(12-i%13))).collect();g.board.hidden[6]=6;
        for i in 0..4{g.board.columns[i]=vec![Card(i as u8*13)];g.board.hidden[i]=0;}
        publish(&ui,l,&g,&v);window.request_redraw();window.draw_if_needed(|r|{r.render(&mut pixels,w);});write_bmp(&out.join(format!("{}-{}-suits-scroll.bmp",w,h)),&pixels,w,h)?;
        // Each central suit must contain actual ink; compiling alone missed this regression.
        let mut glyphs=Vec::new();
        for i in 0..4 {
            let mut ink=Vec::new();
            for y in l.table+68..l.table+l.ch-10 {for x in l.x(i)+12..l.x(i)+l.cw-12 {ink.push(pixels[y*w+x].0<0x8000);}}
            assert!(ink.iter().filter(|p|**p).count()>100,"missing suit {}",i);
            assert!(!glyphs.contains(&ink),"suits must be visually distinct");glyphs.push(ink);
        }
    }
    println!("All controls, modal shielding, both orientations and zero idle damage passed");Ok(())
}
