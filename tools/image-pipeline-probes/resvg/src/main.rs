use resvg::{usvg,tiny_skia};
fn main() {
 let args:Vec<_>=std::env::args().collect();
 let start=std::time::Instant::now();
 let mut options=usvg::Options::default();
 options.fontdb_mut().load_font_data(std::fs::read(&args[3]).unwrap());
 options.font_family="Gelasio".into();
 let data=std::fs::read(&args[1]).unwrap();
 assert!(data.len()<1024*1024);
 let tree=usvg::Tree::from_data(&data,&options).unwrap();
 let mut pix=tiny_skia::Pixmap::new(400,400).unwrap();
 pix.fill(tiny_skia::Color::WHITE);
 resvg::render(&tree,tiny_skia::Transform::from_scale(400.0/tree.size().width(),400.0/tree.size().height()),&mut pix.as_mut());
 let mut pgm=b"P5\n400 400\n255\n".to_vec();
 for p in pix.data().chunks_exact(4) { pgm.push(((p[0] as u32*77+p[1] as u32*150+p[2] as u32*29)>>8) as u8); }
 std::fs::write(&args[2],pgm).unwrap();
 eprintln!("render_ms={:.1}",start.elapsed().as_secs_f64()*1000.0);
}
