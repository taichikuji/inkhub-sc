//! Inspect contents positions without opening the display or writing reading records.
use libra2_reader::book;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("provide a book path")?;
    let settings = book::Settings::read(1404, 1872)?.without_document_cache();
    let mut engine = book::start(&settings)?;
    let mut doc = engine.open(Path::new(&path))?;
    println!("pages: {}", doc.page_count()?);
    for entry in doc.toc()? {
        println!("{}\t{}\t{:?}\t{}\t{}", entry.depth, entry.page,
            doc.position_page(&entry.position), entry.title, entry.position);
    }
    Ok(())
}
