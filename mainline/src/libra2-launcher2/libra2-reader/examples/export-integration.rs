//! Run with --features reader, a fixture book, and disposable LIBRA2_DATA_DIR.
use libra2_reader::{app, book, chapter, notes, store};
use std::path::Path;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let path = Path::new(&args[1]); let out = Path::new(&args[2]);
    let data = store::data_dir(); std::fs::create_dir_all(&data)?;
    assert!(data.to_string_lossy().contains("round31-export"), "use disposable export fixtures");
    let settings = book::Settings::read(1264,1680)?.without_document_cache();
    let mut engine = book::start(&settings)?; let mut doc = engine.open(path)?;
    let pages = doc.page_count()? as usize;
    let first = doc.find("Bennet",None,true)?.unwrap();
    let second = doc.find("Bennet",Some(&first),true)?.unwrap();
    let toc = doc.toc()?.into_iter().map(|e|chapter::Entry{title:e.title,page:e.page as usize}).collect::<Vec<_>>();
    let title=doc.title()?;let author=doc.author()?;let current=doc.current_page()?;
    let annotation = |position: &crengine::Position, passage: &str| notes::Annotation {
        kind:notes::Kind::Note,start:position.as_str().into(),end:position.as_str().into(),created:1,
        passage:passage.into(),note:"Owner’s words with <angles> & *stars*".into(),page:0,chapter:String::new()
    };
    let source=store::notes_file_for_in(&data,path);
    let record=notes::render(&[annotation(&second,"LATER PASSAGE"),annotation(&first,"FIRST PASSAGE")]);
    std::fs::write(&source,&record)?;
    let exported=app::export_current_notes(&mut doc,path,&title,&author,&toc,pages,out)?;
    let text=std::fs::read_to_string(&exported)?;
    assert!(text.find("FIRST PASSAGE").unwrap()<text.find("LATER PASSAGE").unwrap());
    assert!(text.contains("Page "));assert!(!text.contains("Page unavailable"));
    assert_eq!(doc.current_page()?,current);
    let owned=format!("My introduction\r\n\r\n{text}\nMy ending\n");std::fs::write(&exported,&owned)?;
    assert_eq!(app::export_current_notes(&mut doc,path,&title,&author,&toc,pages,out)?,exported);
    assert_eq!(std::fs::read_to_string(&exported)?,owned);
    std::fs::write(&source,format!("{record}broken\n"))?;
    assert!(app::export_current_notes(&mut doc,path,&title,&author,&toc,pages,out).is_err());
    assert_eq!(std::fs::read_to_string(&exported)?,owned);
    std::fs::write(&source,&record)?;
    println!("Engine export: document order, chapter/page, unchanged position, owner text and damaged-record preservation passed.");
    println!("{}",exported.display());Ok(())
}
