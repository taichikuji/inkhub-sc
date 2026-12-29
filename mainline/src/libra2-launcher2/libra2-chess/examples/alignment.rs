use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, WindowAdapter};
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
    use libra2_chess::{chessui::{ChessWindow, BoardSquare}, chessview, chesslayout, chessgame::Game, chessengine::Strength};
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Host { window:window.clone(),start:Instant::now() }))?;
    let win=ChessWindow::new()?;win.show()?;
    let out=std::env::args().nth(1).expect("output directory");std::fs::create_dir_all(&out)?;
    for(w,h)in[(1264,1680),(1680,1264)] {
        let g=Game::new(Strength::Steady);let l=chesslayout::lay_out(w,h,g.controls(),g.strength)?;
        window.set_size(slint::PhysicalSize::new(w as u32,h as u32));chessview::publish_page(&win,&l);
        let cells:Vec<_>=(0..12).map(|i|{let r=l.square_rect(i);BoardSquare{x:r.x as f32,y:r.y as f32,w:r.w as f32,h:r.h as f32,piece:char::from_u32(0x2654+i as u32).unwrap().to_string().into(),..Default::default()}}).collect();
        win.set_squares(Rc::new(slint::VecModel::from(cells.clone())).into());
        let mut pixels=vec![Rgb565Pixel(0xffff);(w*h)as usize];
        slint::platform::update_timers_and_animations();window.request_redraw();window.draw_if_needed(|r|{r.render(&mut pixels,w as usize);});
        for i in 0..12 {
            let r=l.square_rect(i);let(mut xmin,mut ymin,mut xmax,mut ymax)=(r.w,r.h,0,0);
            for y in 2..r.h-2 {for x in 2..r.w-2 {if pixels[((r.y+y)*w+r.x+x)as usize].0<0x8000 {xmin=xmin.min(x);ymin=ymin.min(y);xmax=xmax.max(x);ymax=ymax.max(y);}}}
            assert!(xmin<=xmax&&ymin<=ymax,"missing piece");
            assert!((r.w-1-xmin-xmax).abs()<=1 && (r.h-1-ymin-ymax).abs()<=1,"piece U+{:04X} off centre",0x2654+i as u32);
            let inset=(r.w as f32*0.14).ceil() as i32;
            assert!(xmin>=inset+3 && ymin>=inset+3 && xmax<r.w-inset-3 && ymax<r.h-inset-3,"piece exceeds backing");
            println!("{} U+{:04X} square={} ink={},{},{},{} shift={},{}",w,0x2654+i as u32,r.w,xmin,ymin,xmax,ymax,(r.w-1-xmin-xmax)as f32/2.,(r.h-1-ymin-ymax)as f32/2.);
        }
        write_bmp(&Path::new(&out).join(format!("alignment-{}.bmp",w)),&pixels,w as usize,h as usize)?;
        let white=pixels.clone();
        let dark=cells.into_iter().map(|mut c|{c.dark=true;c}).collect::<Vec<_>>();
        win.set_squares(Rc::new(slint::VecModel::from(dark)).into());
        slint::platform::update_timers_and_animations();window.request_redraw();window.draw_if_needed(|r|{r.render(&mut pixels,w as usize);});
        for i in 0..12 {
            let r=l.square_rect(i);
            for y in 3..r.h-3 {for x in 3..r.w-3 {
                if white[((r.y+y)*w+r.x+x)as usize].0<0x8000 {
                    for dy in -1..=1 {for dx in -1..=1 {
                        let index=((r.y+y+dy)*w+r.x+x+dx)as usize;
                        assert_eq!(pixels[index],white[index],"dark backing must preserve the whole piece and its clear edge");
                    }}
                }
            }}
        }
        write_bmp(&Path::new(&out).join(format!("alignment-{}-dark.bmp",w)),&pixels,w as usize,h as usize)?;
    }
    Ok(())
}
