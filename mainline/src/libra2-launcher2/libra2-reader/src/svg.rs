//! Book-scoped SVG rendering. No default filesystem/network image resolver.
use std::{ffi::{c_char,c_void,CStr,CString}, io::Cursor, path::{Path,PathBuf}, sync::{Arc,Mutex,atomic::{AtomicBool,AtomicU64,Ordering}}};
use resvg::{tiny_skia,usvg};
const INPUT:usize=2*1024*1024;
const PIXELS:u64=4_000_000;
const RESOURCE:usize=8*1024*1024;
type Resource=unsafe extern "C" fn(*mut c_void,*const c_char,i32,*mut u8,usize)->usize;
type Renderer=unsafe extern "C" fn(*const u8,usize,*const c_char,*mut c_void,Resource,*mut i32,*mut i32,*mut u8,usize)->i32;
unsafe extern "C" { fn inkhub_set_svg_renderer(renderer:Option<Renderer>); }
struct Cached { bytes:Vec<u8>, name:String, owner:usize, tree:usvg::Tree }
struct State { font_dir:PathBuf, fonts:Option<Arc<usvg::fontdb::Database>>, cached:Option<Cached> }
static STATE:Mutex<Option<State>>=Mutex::new(None);

/// Called before engine startup. Font files come only from its configured font directory.
fn load_fonts(font_dir:&Path)->Arc<usvg::fontdb::Database> {
    let mut fonts=usvg::fontdb::Database::new();
    let mut pending=vec![font_dir.to_path_buf()]; let mut used=0usize; let mut visited=0;
    while let Some(path)=pending.pop() {
        visited+=1; if visited>512 { break; }
        if path.is_symlink() { continue; }
        if path.is_dir() {
            let mut entries:Vec<_>=std::fs::read_dir(path).into_iter().flatten().filter_map(Result::ok).map(|e|e.path()).collect();
            entries.sort(); entries.reverse(); pending.extend(entries); continue;
        }
        if !path.extension().and_then(|v|v.to_str()).is_some_and(|e|matches!(e.to_ascii_lowercase().as_str(),"ttf"|"otf")) { continue; }
        let Ok(meta)=path.metadata() else {continue};
        if meta.len()>4*1024*1024 || used+meta.len() as usize>8*1024*1024 {continue;}
        if let Ok(data)=std::fs::read(path) { used+=data.len(); fonts.load_font_data(data); }
    }
    fonts.set_serif_family("Gelasio"); fonts.set_sans_serif_family("Gelasio");
    Arc::new(fonts)
}

/// Registration is cheap: ordinary prose never loads a second font database.
pub fn install(font_dir:&Path) {
    if let Ok(mut state)=STATE.lock() { *state=Some(State{font_dir:font_dir.into(),fonts:None,cached:None}); }
    // SAFETY: the callback lives for the program and the engine calls it synchronously.
    unsafe { inkhub_set_svg_renderer(Some(render)); }
}

fn relative(source:&str,href:&str)->Option<String> {
    if href.is_empty() || href.len()>4096 || href.contains([':', '\\', '\0', '?', '#']) || href.starts_with('/') {return None;}
    let mut decoded=Vec::new();let bytes=href.as_bytes();let mut i=0;
    while i<bytes.len() {
        if bytes[i]==b'%' {let pair=std::str::from_utf8(bytes.get(i+1..i+3)?).ok()?;decoded.push(u8::from_str_radix(pair,16).ok()?);i+=3;}
        else {decoded.push(bytes[i]);i+=1;}
    }
    let href=std::str::from_utf8(&decoded).ok()?;
    if href.contains([':', '\\', '\0', '?', '#']) || href.starts_with('/') || source.starts_with('/') || source.contains([':', '\\']) { return None; }
    let mut parts:Vec<&str>=source.rsplit_once('/').map(|(dir,_)|dir.split('/').collect()).unwrap_or_default();
    for part in href.split('/') {match part {""|"."=>{},".."=>{parts.pop()?;},p=>parts.push(p)}}
    if parts.is_empty() || parts.iter().any(|p|*p=="..") {return None;} Some(parts.join("/"))
}
fn preflight(data:&[u8])->Option<bool> {
    if data.len()>INPUT {return None;}
    let text=std::str::from_utf8(data).ok()?;
    let doc=roxmltree::Document::parse(text).ok()?;
    if doc.root_element().tag_name().name()!="svg" {return None;}
    let mut count=0; let mut text_needed=false;
    for node in doc.descendants() {
        count+=1;if count>4096 || node.ancestors().take(66).count()>65 {return None;}
        let tag=node.tag_name().name();
        text_needed |= tag=="text";
        if matches!(tag,"filter"|"foreignObject"|"script"|"animate"|"animateTransform"|"set") || tag.starts_with("fe") {return None;}
        if node.attributes().any(|a|a.value().len()>INPUT || (a.name()=="d" && a.value().len()>128*1024)) {return None;}
    }
    Some(text_needed)
}
fn raster(data:Arc<Vec<u8>>, pixels:&AtomicU64, bytes:&AtomicU64)->Option<usvg::ImageKind> {
    if data.len()>RESOURCE || bytes.fetch_add(data.len() as u64,Ordering::Relaxed)+data.len() as u64>RESOURCE as u64 {return None;}
    let format=image::guess_format(&data).ok()?;
    if !matches!(format,image::ImageFormat::Jpeg|image::ImageFormat::Png) {return None;}
    let (w,h)=image::ImageReader::with_format(Cursor::new(data.as_slice()),format).into_dimensions().ok()?;
    let area=u64::from(w)*u64::from(h);
    if area==0 || area>PIXELS || pixels.fetch_add(area,Ordering::Relaxed)+area>PIXELS {return None;}
    Some(match format {image::ImageFormat::Jpeg=>usvg::ImageKind::JPEG(data),_=>usvg::ImageKind::PNG(data)})
}
// Only invoked synchronously during the engine's callback. A null output queries size.
fn resource(read:Resource,owner:usize,name:Option<&str>,index:i32)->Option<Vec<u8>> {
    let name=name.map(CString::new).transpose().ok()?;let ptr=name.as_ref().map_or(std::ptr::null(),|s|s.as_ptr());
    // SAFETY: owner and function are borrowed from the live engine call; C copies at most capacity bytes.
    let size=unsafe {read(owner as *mut c_void,ptr,index,std::ptr::null_mut(),0)};
    if size==0 || size>RESOURCE {return None;}
    let mut data=vec![0;size];
    let got=unsafe {read(owner as *mut c_void,ptr,index,data.as_mut_ptr(),data.len())};
    (got==size).then_some(data)
}
fn tree(data:&[u8],name:&str,owner:usize,read:Resource,fonts:Arc<usvg::fontdb::Database>)->Option<usvg::Tree> {
    let text_needed=preflight(data)?;
    let failed=AtomicBool::new(false);let pixels=AtomicU64::new(0);let bytes=AtomicU64::new(0);
    let mut options=usvg::Options::default();options.fontdb=fonts;options.font_family="Gelasio".into();
    let mut font_bytes=0;
    for index in 0..if text_needed {16} else {0} {
        let Some(font)=resource(read,owner,None,index) else {break};
        font_bytes+=font.len(); if font_bytes>8*1024*1024 {break;}
        options.fontdb_mut().load_font_data(font);
    }
    options.image_href_resolver=usvg::ImageHrefResolver {
        resolve_data:Box::new(|_,data,_| {let result=raster(data,&pixels,&bytes);if result.is_none(){failed.store(true,Ordering::Relaxed);}result}),
        resolve_string:Box::new(|href,_| {let result=relative(name,href).and_then(|path|resource(read,owner,Some(&path),0)).and_then(|data|raster(Arc::new(data),&pixels,&bytes));if result.is_none(){failed.store(true,Ordering::Relaxed);}result}),
    };
    let result=usvg::Tree::from_data(data,&options).ok()?;
    if failed.load(Ordering::Relaxed) {return None;}
    let size=result.size().to_int_size();
    (size.width()<=4096 && size.height()<=4096 && u64::from(size.width())*u64::from(size.height())<=PIXELS).then_some(result)
}
unsafe extern "C" fn render(data:*const u8,len:usize,name:*const c_char,owner:*mut c_void,read:Resource,w:*mut i32,h:*mut i32,out:*mut u8,capacity:usize)->i32 {
    // No panic crosses the C ABI. Allocation limits are checked before buffers are made.
    std::panic::catch_unwind(|| {
        if data.is_null() || name.is_null() || w.is_null() || h.is_null() || len>INPUT {return 0;}
        // SAFETY: engine supplies readable bytes/name and live output integers for this call.
        let data=unsafe {std::slice::from_raw_parts(data,len)};
        let Ok(name)=unsafe {CStr::from_ptr(name)}.to_str() else {return 0};
        if name.len()>4096 {return 0;}
        let Ok(mut guard)=STATE.lock() else {return 0};let Some(state)=guard.as_mut() else {return 0};
        if !state.cached.as_ref().is_some_and(|c|c.owner==owner as usize && c.name==name && c.bytes==data) {
            state.cached=None;
            let Some(text_needed)=preflight(data) else {return 0};
            if std::env::var_os("LIBRA2_SVG_TRACE").is_some() {eprintln!("SVG render: {name}, text fonts={text_needed}");}
            let fonts=if text_needed {state.fonts.get_or_insert_with(||load_fonts(&state.font_dir)).clone()} else {Arc::new(usvg::fontdb::Database::new())};
            let Some(tree)=tree(data,name,owner as usize,read,fonts) else {return 0};
            state.cached=Some(Cached{bytes:data.to_vec(),name:name.into(),owner:owner as usize,tree});
        }
        let tree=&state.cached.as_ref().unwrap().tree;let size=tree.size().to_int_size();
        unsafe {*w=size.width() as i32;*h=size.height() as i32;}
        if out.is_null() {return 1;}
        let needed=size.width() as usize*size.height() as usize*4;if capacity<needed{return 0;}
        let Some(mut pix)=tiny_skia::Pixmap::new(size.width(),size.height()) else {return 0};
        resvg::render(tree,tiny_skia::Transform::identity(),&mut pix.as_mut());
        // Convert premultiplied RGBA to the engine's straight BGR plus inverted alpha.
        let dest=unsafe {std::slice::from_raw_parts_mut(out,needed)};
        for (src,dst) in pix.data().chunks_exact(4).zip(dest.chunks_exact_mut(4)) {
            let a=u32::from(src[3]);
            for (to,from) in [(0,2),(1,1),(2,0)] {dst[to]=if a==0{0}else{((u32::from(src[from])*255+a/2)/a).min(255) as u8};}
            dst[3]=255-src[3];
        }
        1
    }).unwrap_or(0)
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn paths_stay_inside_book() {
        assert_eq!(relative("EPUB/images/a.svg","../photos/p%20q.jpg"),Some("EPUB/photos/p q.jpg".into()));
        for href in ["../../../secret","/etc/passwd","file:///etc/passwd","https://x/a","%2fetc/passwd","%2e%2e/%2e%2e/%2e%2e/a","x%00y","x\\y"] {assert!(relative("EPUB/images/a.svg",href).is_none(),"{href}");}
    }
    #[test] fn unsupported_and_excessive_svg_is_rejected() {
        assert!(preflight(b"<svg xmlns='http://www.w3.org/2000/svg'><filter/></svg>").is_none());
        assert!(preflight(b"<svg xmlns='http://www.w3.org/2000/svg'><circle r='3'/></svg>").is_some());
        let deep=format!("<svg>{}<path/>{}</svg>","<g>".repeat(70),"</g>".repeat(70));assert!(preflight(deep.as_bytes()).is_none());
    }
    unsafe extern "C" fn no_resource(_: *mut c_void,_:*const c_char,_:i32,_:*mut u8,_:usize)->usize {0}
    unsafe extern "C" fn font_resource(_: *mut c_void,name:*const c_char,index:i32,out:*mut u8,capacity:usize)->usize {
        static FONT:&[u8]=include_bytes!("../../libra2-ui/fonts/NotoSerif-Regular.ttf");
        if !name.is_null() || index!=0 {return 0;}
        if out.is_null() {return FONT.len();}
        if capacity<FONT.len() {return 0;}
        unsafe {std::ptr::copy_nonoverlapping(FONT.as_ptr(),out,FONT.len())};FONT.len()
    }
    fn draw(body:&str,read:Resource)->Option<tiny_skia::Pixmap> {
        let data=format!("<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'>{body}</svg>");
        let tree=tree(data.as_bytes(),"EPUB/images/test.svg",0,read,Arc::new(usvg::fontdb::Database::new()))?;
        let mut pix=tiny_skia::Pixmap::new(40,40)?;pix.fill(tiny_skia::Color::WHITE);
        resvg::render(&tree,tiny_skia::Transform::identity(),&mut pix.as_mut());Some(pix)
    }
    #[test] fn clips_masks_and_book_font_render() {
        let clip=draw("<defs><clipPath id='c'><circle cx='20' cy='20' r='10'/></clipPath></defs><rect width='40' height='40' clip-path='url(#c)'/>",no_resource).unwrap();
        assert_eq!(clip.pixel(20,20).unwrap().red(),0);assert_eq!(clip.pixel(2,2).unwrap().red(),255);
        let mask=draw("<defs><mask id='m'><rect width='40' height='40' fill='white'/><circle cx='20' cy='20' r='10' fill='black'/></mask></defs><rect width='40' height='40' mask='url(#m)'/>",no_resource).unwrap();
        assert_eq!(mask.pixel(20,20).unwrap().red(),255);assert_eq!(mask.pixel(2,2).unwrap().red(),0);
        let text=draw("<text x='2' y='25' font-family='Noto Serif' font-size='22'>Hi</text>",font_resource).unwrap();
        assert!(text.data().chunks_exact(4).filter(|p|p[0]<128).count()>40);
    }
    #[test] fn missing_external_nested_and_oversized_images_fail_closed() {
        for href in ["missing.png","file:///etc/passwd","https://example.com/a.png","data:image/svg+xml,%3Csvg/%3E"] {
            assert!(draw(&format!("<image href='{href}' width='40' height='40'/>"),no_resource).is_none(),"{href}");
        }
        let data=b"<svg xmlns='http://www.w3.org/2000/svg' width='10000' height='10000'><rect width='1' height='1'/></svg>";
        assert!(tree(data,"test.svg",0,no_resource,Arc::new(usvg::fontdb::Database::new())).is_none());
        assert!(raster(Arc::new(vec![0;RESOURCE+1]),&AtomicU64::new(0),&AtomicU64::new(0)).is_none());
    }

}
