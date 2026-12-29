//! Read only a declared EPUB jacket. Unsupported artwork uses the reader's
//! existing engine path; no archive member is extracted to its own filename.
use std::path::Path;
use crate::{epub, zip::Archive};

fn tags<'a>(xml: &'a str, name: &'a str) -> impl Iterator<Item=&'a str> {
    let mut at=0;
    std::iter::from_fn(move || loop {
        let start=at+xml.get(at..)?.find('<')?;
        let rest=&xml[start..];
        if rest.starts_with("<!--") {
            at=start+rest.find("-->")?+3;continue;
        }
        if rest.starts_with("<![CDATA[") {
            at=start+rest.find("]]>")?+3;continue;
        }
        let mut quote=None;
        let end=rest.as_bytes().iter().enumerate().skip(1).find_map(|(i,&b)| {
            if let Some(q)=quote { if b==q {quote=None;} return None; }
            if b==b'\'' || b==b'"' {quote=Some(b);None}
            else if b==b'>' {Some(start+i)} else {None}
        })?;
        at=end+1;
        let tag=&xml[start+1..end];
        if tag.split_whitespace().next().unwrap_or("").trim_end_matches('/').rsplit(':').next()==Some(name) {
            return Some(tag);
        }
    })
}

fn attr(tag: &str, key: &str) -> Option<String> { epub::attribute(tag,key).map(|s|epub::unentity(&s)) }

/// Resolve a package-relative URI within the archive, never onto the filesystem.
fn resolve(base: &str, href: &str) -> Option<String> {
    let href=href.split('#').next()?;
    if href.is_empty() || href.starts_with('/') || href.contains(':') || href.contains('\\') { return None; }
    let mut decoded=Vec::new(); let bytes=href.as_bytes(); let mut i=0;
    while i<bytes.len() {
        if bytes[i]==b'%' {
            let pair=bytes.get(i+1..i+3)?;
            decoded.push(u8::from_str_radix(std::str::from_utf8(pair).ok()?,16).ok()?); i+=3;
        } else { decoded.push(bytes[i]); i+=1; }
    }
    let href=String::from_utf8(decoded).ok()?;
    if href.starts_with('/') || href.contains([':', '\\', '\0']) { return None; }
    let mut path:Vec<&str>=base.rsplit_once('/').map(|(dir,_)|dir.split('/').collect()).unwrap_or_default();
    for part in href.split('/') {
        match part { ""|"."=>{}, ".."=>{path.pop()?;}, _=>path.push(part) }
    }
    Some(path.join("/"))
}

pub fn declared(opf: &str) -> Option<String> {
    let items:Vec<_>=tags(opf,"item").collect();
    if let Some(item)=items.iter().find(|t|attr(t,"properties").is_some_and(|p|p.split_whitespace().any(|p|p=="cover-image"))) {
        return attr(item,"href");
    }
    if let Some(id)=tags(opf,"meta").find(|t|attr(t,"name").as_deref()==Some("cover")).and_then(|t|attr(t,"content")) {
        if let Some(item)=items.iter().find(|t|attr(t,"id").as_deref()==Some(&id)) { return attr(item,"href"); }
    }
    tags(opf,"reference").find(|t|attr(t,"type").is_some_and(|p|p.split_whitespace().any(|p|p=="cover"))).and_then(|t|attr(t,"href"))
}

pub fn read(path: &Path) -> Result<Option<(Vec<u8>, u32, u32)>, String> {
    if !path.extension().is_some_and(|e|e.to_str().is_some_and(|e|e.eq_ignore_ascii_case("epub"))) { return Ok(None); }
    let archive=Archive::open(path)?;
    let member=|name:&str,limit:u64| -> Result<Vec<u8>,String> {
        let entry=archive.entries().iter().find(|e|e.name==name).ok_or_else(||format!("missing cover member {name}"))?;
        if entry.size>limit || entry.packed>limit { return Err("cover member exceeds budget".into()); }
        archive.read(path,entry)
    };
    let container=String::from_utf8(member("META-INF/container.xml",1024*1024)?).map_err(|e|e.to_string())?;
    let package=epub::root_file(&container).ok_or("no EPUB package")?;
    let opf=String::from_utf8(member(&package,2*1024*1024)?).map_err(|e|e.to_string())?;
    let Some(href)=declared(&opf) else {return Ok(None)};
    let Some(mut name)=resolve(&package,&href) else {return Ok(None)};
    let mut bytes=member(&name,16*1024*1024)?;
    if dimensions(&bytes).is_none() && (name.ends_with(".xhtml") || name.ends_with(".html")) {
        let html=std::str::from_utf8(&bytes).map_err(|e|e.to_string())?;
        let Some(src)=tags(html,"img").find_map(|t|attr(t,"src")) else {return Ok(None)};
        let Some(image)=resolve(&name,&src) else {return Ok(None)};
        name=image; bytes=member(&name,16*1024*1024)?;
    }
    let Some((w,h))=dimensions(&bytes) else {return Ok(None)};
    if w==0 || h==0 || u64::from(w)*u64::from(h)>20_000_000 { return Ok(None); }
    Ok(Some((bytes,w,h)))
}

/// Dimensions only. The engine validates the entire PNG/JPEG before drawing.
pub fn dimensions(bytes:&[u8])->Option<(u32,u32)> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16)==Some(b"IHDR") {
        return Some((u32::from_be_bytes(bytes.get(16..20)?.try_into().ok()?),u32::from_be_bytes(bytes.get(20..24)?.try_into().ok()?)));
    }
    if !bytes.starts_with(&[0xff,0xd8]) {return None;}
    let mut at=2;
    while at<bytes.len() {
        if *bytes.get(at)?!=0xff {return None;} at+=1;
        while *bytes.get(at)?==0xff {at+=1;}
        let marker=*bytes.get(at)?;at+=1;
        if marker==0xda || marker==0xd9 {return None;}
        if marker==0x01 || (0xd0..=0xd7).contains(&marker) {continue;}
        let len=u16::from_be_bytes(bytes.get(at..at+2)?.try_into().ok()?) as usize;
        if len<2 {return None;} let segment=bytes.get(at..at+len)?;
        if matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
            let h=u16::from_be_bytes(segment.get(3..5)?.try_into().ok()?);
            let w=u16::from_be_bytes(segment.get(5..7)?.try_into().ok()?);
            return Some((w.into(),h.into()));
        }
        at+=len;
    }
    None
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn declarations_and_relative_uris() {
        assert_eq!(declared("<item properties='nav cover-image' href='art.jpg'/>"),Some("art.jpg".into()));
        assert_eq!(declared("<meta name='cover' content='c'/><item id='c' href='j.png'/>"),Some("j.png".into()));
        assert_eq!(declared("<reference type='cover' href='cover.xhtml'/>"),Some("cover.xhtml".into()));
        assert_eq!(declared("<item href='random.jpg'/>"),None);
        assert_eq!(declared("<!-- <item properties='cover-image' href='wrong.jpg'/> --><item properties='cover-image' href='right.jpg'/>"),Some("right.jpg".into()));
        assert_eq!(resolve("EPUB/text/cover.xhtml","../images/a%20b.jpg#x"),Some("EPUB/images/a b.jpg".into()));
        for href in ["../../escape.jpg","https://host/a.jpg","%2Fetc/passwd","%2e%2e/%2e%2e/a"] { assert_eq!(resolve("EPUB/package.opf",href),None); }
    }
    #[test] fn bounded_image_headers() {
        let jpeg=[0xff,0xd8,0xff,0xc0,0,8,8,0,100,0,50,1];
        assert_eq!(dimensions(&jpeg),Some((50,100)));
        for n in 0..jpeg.len() { assert_eq!(dimensions(&jpeg[..n]),None); }
        assert_eq!(dimensions(&[0xff,0xd8,0xff,0xe0,0,0]),None);
    }
}

#[cfg(test)] mod archive_tests {
    #[test] fn actual_epubs_locate_only_declared_artwork() {
        let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/covers");
        for name in ["epub3","epub2","guide"] {
            let (bytes,w,h)=super::read(&root.join(format!("{name}.epub"))).unwrap().unwrap();
            assert_eq!((w,h),(16,24));assert!(bytes.starts_with(b"\x89PNG"));
        }
        assert!(super::read(&root.join("none.epub")).unwrap().is_none());
    }
}
