//! A safe Rust API over crengine-ng, the engine libra2-linux typesets books
//! with.
//!
//! Round 1 built the engine and put a flat C boundary on it
//! (`mainline/src/crengine-shim/`). This crate is the other side of that
//! boundary: an [`Engine`] that owns the fonts and the engine's data, a
//! [`Document`] per open book, UTF-8 strings both ways, and a [`Result`] on
//! everything that can fail. Nothing here panics on a bad book, a missing
//! font, a short buffer or a position that no longer resolves.
//!
//! ```no_run
//! use std::path::Path;
//! use crengine::Engine;
//!
//! # fn main() -> crengine::Result<()> {
//! let mut engine = Engine::new(Path::new("/usr/share/fonts"), Path::new("/usr/share/crengine-ng"))?;
//! engine.set_page_size(1264, 1680)?;
//! engine.set_dpi(300)?;
//! engine.set_font_face("Noto Serif", false)?;
//! engine.set_font_size(44)?;
//!
//! let mut book = engine.open(Path::new("/mnt/books/persuasion.epub"))?;
//! let pages = book.page_count()?;
//! let mut page = vec![0u8; 1264 * 1680];
//! book.go_to_page(1)?;
//! book.render_page(&mut page, 1264)?;
//! let where_we_are = book.position()?;
//! # let _ = (pages, where_we_are);
//! # Ok(())
//! # }
//! ```
//!
//! **One engine per process.** crengine keeps its font manager and its
//! hyphenation dictionaries in globals, so [`Engine::new`] refuses a second
//! one while the first is alive. The engine is `Send`, so it can be moved to
//! whichever thread owns the reader, and deliberately not `Sync`.
//!
//! **Two documents of one book, on that one thread** (round 58c). One engine
//! may hold a SECOND view, so a caller can keep a second layout of the book it
//! has open, laid out for another page size, and turn to it in the time it
//! takes to render one page instead of the time it takes to re-lay the book
//! out. [`Aside`] is that second view and carries the whole of the reasoning,
//! including the two things it cannot have: a document cache entry of its own,
//! and a thread of its own.
//!
//! **No raw pointers.** This crate forbids them outright; every call into C is
//! one line in `crengine-sys`, which exists for that reason and no other.
//! `tests/89b-crengine-rs.sh` greps this package to keep it true.
//!
//! Part of libra2-linux, reader round 2. `docs/reader/round-2-binding.md` has
//! the link order, the leak numbers and the sizes.

#![forbid(unsafe_code)]

mod aside;
mod document;
mod engine;
mod error;
mod text;

pub use aside::Aside;
pub use document::{
    Ancestor, Document, Grey, Link, PageEntry, Phases, Position, Rect, TocEntry, Traffic, Word,
    MAX_PAGE_IMAGES,
};
pub use engine::Engine;
pub use error::{Error, ErrorKind, Result};

/// The staging prefix this binary's engine was linked from.
/// `share/crengine-ng` under it holds the stylesheets and the hyphenation
/// patterns, which is what [`Engine::new`] wants as its data directory when
/// nothing has moved them somewhere else.
pub const PREFIX: &str = crengine_sys::PREFIX;

/// The engine's own version string, for example "0.9.13". Needs no engine, so
/// it can be asked before one is started.
pub fn engine_version() -> Result<String> {
    text::engine_version_string()
}
