//! The second layout of one book, at the other page size (round 58c).
//!
//! # What it is for
//!
//! Turning this project's device a quarter turn changes the page from 1264 by
//! 1680 to 1680 by 1264, and every line in the book breaks somewhere else. The
//! engine has no partial layout, so the reader paid a full render for it: 2.4
//! seconds on a 3,589 page book, measured on the device
//! (`docs/reader/round-58b-the-relayout.md`). Round 58c's answer is to stop
//! doing that work twice a turn and keep BOTH layouts: a second document of
//! the same file, laid out for the other orientation, so that a turn becomes a
//! position put back and one page rendered.
//!
//! # Why it lives inside the engine
//!
//! A [`Document`] holds `&mut Engine` for as long as it lives, so a second
//! document cannot be a second value beside it: the compiler would refuse the
//! second borrow, and it would be right to. So the second view is a FIELD of
//! the engine, and this is the handle onto it, reached through the document
//! that owns the front one. What can be asked of it here is short, because the
//! moment it comes to the front it IS the front and every ordinary [`Document`]
//! call reaches it: [`Document::swap_aside`] is the whole of a turn.
//!
//! # What it cannot do, and why
//!
//! **It has no document cache.** The engine's cache is one file per book, keyed
//! on the file's name, the CRC32 of its bytes and the persistence flags, so two
//! documents of one book map to one file, and one document's render rects read
//! back as the other's is the wrong words on the page rather than a slow open.
//! So the second view is told `cre_set_document_cache(0)`, and the engine
//! refuses it a cache file in both of the two places one is ever made. It
//! parses its book instead, which on the device is about four seconds against
//! about half a second from the cache. That is the price of the second layout
//! being provably its own.
//!
//! **It is on the caller's own thread.** crengine's font manager and its
//! hyphenation dictionary list are process wide and are not guarded for
//! concurrent use, which `crengine_shim.cpp` says at the top of the file, so
//! two documents of one engine are two documents on ONE thread. There is no
//! background here and there cannot be one: what a caller gets is work it may
//! choose to do at a moment when nobody is asking it for anything else.

use std::path::Path;

use crate::document::Position;
use crate::engine::{check, to_c_int, to_u32, Engine};
use crate::error::Result;
use crate::text::{c_path, c_str, out_string};

/// The engine's second view, and the book it has open.
///
/// Made by [`Document::start_aside`] and reached again by [`Document::aside`].
/// It borrows the document, so nothing can be asked of the front book while it
/// is held.
///
/// [`Document`]: crate::Document
/// [`Document::start_aside`]: crate::Document::start_aside
/// [`Document::aside`]: crate::Document::aside
/// [`Document::swap_aside`]: crate::Document::swap_aside
pub struct Aside<'e> {
    engine: &'e mut Engine,
}

impl<'e> Aside<'e> {
    pub(crate) fn new(engine: &'e mut Engine) -> Aside<'e> {
        Aside { engine }
    }

    /// The page area this second layout is for, once it has been set.
    pub fn page_size(&self) -> Option<(u32, u32)> {
        self.engine.aside_page_size()
    }

    /// The page area in pixels, which for this view is the OTHER
    /// orientation's: a second document laid out for the surface the front one
    /// is already showing would be two copies of one answer.
    pub fn set_page_size(&mut self, width: u32, height: u32) -> Result<()> {
        const OP: &str = "cre_set_page_size";
        let w = to_c_int(OP, "width", width)?;
        let h = to_c_int(OP, "height", height)?;
        let rc = self.engine.aside_view_mut()?.set_page_size(w, h);
        self.checked(OP, rc)?;
        self.engine.set_aside_page_size(width, height);
        Ok(())
    }

    /// See [`Engine::set_dpi`].
    pub fn set_dpi(&mut self, dpi: u32) -> Result<()> {
        const OP: &str = "cre_set_dpi";
        let dpi = to_c_int(OP, "dpi", dpi)?;
        let rc = self.engine.aside_view_mut()?.set_dpi(dpi);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_embedded_styles`].
    pub fn set_embedded_styles(&mut self, on: bool) -> Result<()> {
        const OP: &str = "cre_set_embedded_styles";
        let rc = self.engine.aside_view_mut()?.set_embedded_styles(on);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_font_face`].
    pub fn set_font_face(&mut self, face: &str, override_book: bool) -> Result<()> {
        const OP: &str = "cre_set_font_face";
        let face = c_str(OP, "font face", face)?;
        let rc = self.engine.aside_view_mut()?.set_font_face(&face, override_book);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_font_size`].
    pub fn set_font_size(&mut self, px: u32) -> Result<()> {
        const OP: &str = "cre_set_font_size";
        let px = to_c_int(OP, "font size", px)?;
        let rc = self.engine.aside_view_mut()?.set_font_size(px);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_line_spacing`].
    pub fn set_line_spacing(&mut self, percent: u32) -> Result<()> {
        const OP: &str = "cre_set_line_spacing";
        let percent = to_c_int(OP, "line spacing", percent)?;
        let rc = self.engine.aside_view_mut()?.set_line_spacing(percent);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_margins`]. They are the OTHER orientation's, because
    /// a page box is measured off the surface it is drawn on.
    pub fn set_margins(&mut self, left: u32, top: u32, right: u32, bottom: u32) -> Result<()> {
        const OP: &str = "cre_set_margins";
        let l = to_c_int(OP, "left margin", left)?;
        let t = to_c_int(OP, "top margin", top)?;
        let r = to_c_int(OP, "right margin", right)?;
        let b = to_c_int(OP, "bottom margin", bottom)?;
        let rc = self.engine.aside_view_mut()?.set_margins(l, t, r, b);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_justify`].
    pub fn set_justify(&mut self, on: Option<bool>) -> Result<()> {
        const OP: &str = "cre_set_justify";
        let rc = self.engine.aside_view_mut()?.set_justify(on);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_font_weight`]. The engine keeps this one in a static,
    /// so both documents already have whatever the front was told; it is here
    /// so that one caller can hand the same set of settings to either document
    /// without having to know which of them are process wide.
    pub fn set_font_weight(&mut self, weight: u32) -> Result<()> {
        const OP: &str = "cre_set_font_weight";
        let weight = to_c_int(OP, "base weight", weight)?;
        let rc = self.engine.aside_view_mut()?.set_font_weight(weight);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_font_gamma`]. Process wide, as the weight above.
    pub fn set_font_gamma(&mut self, hundredths: u32) -> Result<()> {
        const OP: &str = "cre_set_font_gamma";
        let hundredths = to_c_int(OP, "gamma in hundredths", hundredths)?;
        let rc = self.engine.aside_view_mut()?.set_font_gamma(hundredths);
        self.checked(OP, rc)
    }

    /// See [`Engine::set_hyphenation_language`].
    pub fn set_hyphenation_language(&mut self, lang_tag: &str) -> Result<()> {
        const OP: &str = "cre_set_hyphenation_language";
        let tag = c_str(OP, "language tag", lang_tag)?;
        let rc = self.engine.aside_view_mut()?.set_hyphenation_language(&tag);
        self.checked(OP, rc)
    }

    /// Open the book, which is the same file the front document has open.
    ///
    /// This crate does not check that it is the same file: a caller that
    /// opened another book here would get a second document of another book,
    /// which is not a failure and only a waste. The page size must be set
    /// first, exactly as [`Engine::open`] requires.
    ///
    /// **This PARSES the book.** See the module note: the second view has no
    /// cache file, because there is one per book and the front document owns
    /// it.
    pub fn open(&mut self, path: &Path) -> Result<()> {
        const OP: &str = "cre_open_file";
        let file = c_path(OP, path)?;
        let rc = self.engine.aside_view_mut()?.open_file(&file);
        self.checked(OP, rc)
    }

    /// How many pages this second layout has, which is the call that LAYS THE
    /// BOOK OUT. It is where the seconds go.
    pub fn page_count(&mut self) -> Result<u32> {
        const OP: &str = "cre_page_count";
        let mut out = 0;
        let rc = self.engine.aside_view_mut()?.page_count(&mut out);
        self.checked(OP, rc)?;
        to_u32(OP, "page count", out)
    }

    /// Where this second layout is, as an xpointer.
    pub fn position(&mut self) -> Result<Position> {
        let text = out_string("cre_get_position", self.engine.aside_view_mut()?, |v, buf, n| {
            v.get_position(buf, n)
        })?;
        Ok(Position::new(text))
    }

    /// Put this second layout where the front one is.
    ///
    /// The xpointer is a path into the document tree, and both documents are
    /// the same tree of the same book, so it names the same words in both.
    /// That is the whole reason a turn can be a position and one render.
    pub fn go_to_position(&mut self, pos: &Position) -> Result<()> {
        const OP: &str = "cre_go_to_position";
        let text = c_str(OP, "position", pos.as_str())?;
        let rc = self.engine.aside_view_mut()?.go_to_position(&text);
        self.checked(OP, rc)
    }

    /// Close the book this second view has open, leaving the view itself.
    pub fn close(&mut self) -> Result<()> {
        const OP: &str = "cre_close";
        let rc = self.engine.aside_view_mut()?.close();
        self.checked(OP, rc)
    }

    /// The shim's return code, with the text off the SECOND view rather than
    /// the first: an error about the second document that read the first
    /// view's error buffer would say nothing, or worse, something stale.
    fn checked(&self, op: &'static str, rc: i32) -> Result<()> {
        check(self.engine.aside_view()?, op, rc)
    }
}

impl std::fmt::Debug for Aside<'_> {
    /// Written out rather than derived: the view is an opaque C pointer, and
    /// the one thing worth having in a test failure is which page size this
    /// second layout is for.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Aside").field("page_size", &self.engine.aside_page_size()).finish()
    }
}
