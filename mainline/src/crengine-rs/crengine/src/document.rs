//! The open book: pages, positions, pixels, and the table of contents.

use std::fmt;

use crengine_sys as sys;
use crengine_sys::{PageOut, TocOut, WordOut};

use crate::aside::Aside;
use crate::engine::{check, to_c_int, to_u32, Engine};
use crate::error::{Error, ErrorKind, Result};
use crate::text::{c_str, decode, out_fields, out_string};

/// The most pictures [`Document::page_image_rects`] will report on one page.
///
/// Bounded room for illustrated pages and contact sheets. The FFI scratch
/// array uses 1024 bytes; the reader keeps the same bound for grey conversion.
/// Beyond this bound, additional pictures retain the body's grey treatment.
pub const MAX_PAGE_IMAGES: usize = 64;

/// What the engine's node storage has compressed, written, read back and
/// decompressed (round 58b).
///
/// One relayout's worth of it, when a caller resets the counters before the
/// render and reads them after. `write_us` and `read_us` are the time spent
/// inside zlib and the cache file, so a render's own formatting time is its
/// wall clock less those two.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Traffic {
    /// Chunks compressed and written to the cache file.
    pub writes: u64,
    /// Uncompressed bytes handed to the compressor.
    pub write_bytes: u64,
    /// Microseconds spent in those writes.
    pub write_us: u64,
    /// Chunks read back from the cache file.
    pub reads: u64,
    /// Uncompressed bytes those reads produced.
    pub read_bytes: u64,
    /// Microseconds spent in those reads.
    pub read_us: u64,
}

impl Traffic {
    /// The whole of the storage's own time, in milliseconds, which is what a
    /// relayout pays for rects that do not fit the budget.
    pub fn total_ms(&self) -> u64 {
        (self.write_us + self.read_us) / 1000
    }

    /// True when nothing at all was swapped, which is what a budget big enough
    /// for the book looks like.
    pub fn is_quiet(&self) -> bool {
        self.writes == 0 && self.reads == 0
    }
}

/// Where a full render's own time went (round 58b), in microseconds.
///
/// One relayout's worth of it, when a caller resets the counters before the
/// render and reads them after. The four add up to nearly the whole of a
/// relayout: what is left is the engine's own bookkeeping between them.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Phases {
    /// Full renders counted.
    pub renders: u64,
    /// `dropStyles`, two garbage collections, the stylesheet, and
    /// `initNodeStyleRecursive` over every node in the document.
    pub styles_us: u64,
    /// `initNodeRendMethodRecursive` over the same.
    pub rend_method_us: u64,
    /// `renderBlockElement`, where the lines are broken.
    pub format_us: u64,
    /// The page list finalised and serialised.
    pub pages_us: u64,
}

impl Phases {
    /// The four, in milliseconds, which is what a round note prints.
    pub fn ms(&self) -> (u64, u64, u64, u64) {
        (
            self.styles_us / 1000,
            self.rend_method_us / 1000,
            self.format_us / 1000,
            self.pages_us / 1000,
        )
    }
}

/// The engine's own xpointer for a place in a book: a path into the document
/// tree, which is why it survives a font size change when a page number does
/// not. A reader saves one of these, not a page number.
///
/// It is a string and it is opaque. Nothing in this crate parses one.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Position(String);

impl Position {
    /// Take a position back from wherever it was stored.
    pub fn new(text: impl Into<String>) -> Position {
        Position(text.into())
    }

    /// The string, to be stored.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The string, owned.
    pub fn into_string(self) -> String {
        self.0
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Position {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// One entry of the flattened table of contents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TocEntry {
    /// 1 for a top level entry, 2 for one nested under it, and so on.
    pub depth: u32,
    /// The entry's own text.
    pub title: String,
    /// The page it falls on in the current layout, 1 based. It changes when
    /// the font size does. Zero means the target has no rendered location.
    pub page: u32,
    /// Where it points, which is the thing worth storing.
    pub position: Position,
}

/// One entry of the book's own page list: the printed edition's page
/// boundaries, which EPUB 3 writes as a `page-list` navigation and EPUB 2 as
/// an Adobe `page-map`. Reader round 8.
///
/// The LABEL is a string and not a number, because a printed page is `iii` in
/// the front matter and can be `A-3` in an appendix. The `page` is where the
/// entry falls in the CURRENT layout and moves with the type; `position` does
/// not, which is why it is the field worth storing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageEntry {
    pub label: String,
    pub page: u32,
    pub position: Position,
}

/// A word the engine found under a point, as the range that bounds it.
///
/// The two positions are what a highlight is STORED as and the text is what it
/// quotes. Reader round 7.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub start: Position,
    pub end: Position,
    pub text: String,
}

/// One element between a link's target and the book's own body, as the engine
/// described it (reader round 12).
///
/// The first of a [`Link`]'s chain is the target itself and the rest are its
/// ancestors, outwards. Nothing here is interpreted: `tag`, `role` and `class`
/// are the document's own words, and what they mean about a link is the
/// reader's own decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ancestor {
    /// Where it is, which is what renders the note and what a jump goes to.
    pub position: Position,
    /// Its element name: `aside`, `div`, `p`.
    pub tag: String,
    /// Its `type` attribute in any namespace, which is where `epub:type`
    /// arrives. Empty when it has none.
    pub role: String,
    /// Its `class` attribute, whole. Empty when it has none.
    pub class: String,
}

/// A link the engine found under a point (reader round 12).
///
/// FACTS AND NOT A VERDICT. Whether this is a footnote, a plain link inside
/// the book or a link out of it is decided by `src/reader/links.rs`, where the
/// rules can be read and tested without an engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    /// The `<a>`'s own href. In an EPUB every in-book link has already been
    /// rewritten to `#<fragment>_ <id>`, so a leading `#` is what says the
    /// link stays in this book.
    pub href: String,
    /// The `<a>`'s own `type` attribute in any namespace: `noteref`, usually,
    /// or empty.
    pub role: String,
    /// True when the `<a>` is inside a `<sup>` or has one inside it.
    pub superscript: bool,
    /// The target and its ancestors, target first, or empty when the href
    /// names nothing in this document.
    pub chain: Vec<Ancestor>,
}

/// One rectangle a selection covers on the page that is showing, in the page's
/// own pixels: the same coordinates `render_page` draws into.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// An owned 8 bit greyscale image, rows tight: pixel `(x, y)` is
/// `pixels()[y * width + x]`, 0 is black and 255 is white, which is the
/// panel's own sense.
///
/// This is the shape the reader binary wants, and it is that shape for one
/// reason: the reader blits it into a page sized buffer of its own, row by
/// row, so a tight row stride and a `&[u8]` are the whole interface. There is
/// no pitch here on purpose. If a caller ever needs a strided image it should
/// take one from the shim directly rather than have this type grow a field
/// that is nearly always the width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grey {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Grey {
    /// Pixels across.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// Rows.
    pub fn height(&self) -> u32 {
        self.height
    }

    /// Every pixel, row by row, `width * height` of them.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// One row, or `None` past the bottom.
    pub fn row(&self, y: u32) -> Option<&[u8]> {
        if y >= self.height {
            return None;
        }
        let w = self.width as usize;
        let start = y as usize * w;
        Some(&self.pixels[start..start + w])
    }

    /// The pixels, owned, for a caller that wants to move them rather than
    /// copy them.
    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }
}

/// A book, open in the engine that opened it.
///
/// The borrow is the whole design. A `Document` holds its [`Engine`] for as
/// long as it lives, so the engine cannot be dropped first and a second book
/// cannot be opened alongside this one. The shim has one document per view and
/// this is that rule, enforced by the compiler rather than by a run time
/// check.
pub struct Document<'e> {
    engine: &'e mut Engine,
}

impl<'e> Document<'e> {
    pub(crate) fn new(engine: &'e mut Engine) -> Document<'e> {
        Document { engine }
    }

    // ---- the second layout of this book (round 58c) ----------------------
    //
    // `src/aside.rs` carries the reasoning. These five are the whole of what a
    // caller does with it, because once the second document is in front it IS
    // the front and every other method on this type reaches it.

    /// Start a second view in this engine, for a second layout of this book at
    /// the other page size.
    ///
    /// The view is made and told where the fonts and the engine's data are;
    /// nothing is opened. Fails with [`ErrorKind::Busy`] when there is one
    /// already.
    pub fn start_aside(&mut self) -> Result<Aside<'_>> {
        self.engine.start_aside()?;
        Ok(Aside::new(self.engine))
    }

    /// The second view, when there is one.
    pub fn aside(&mut self) -> Option<Aside<'_>> {
        if self.engine.has_aside() {
            Some(Aside::new(self.engine))
        } else {
            None
        }
    }

    /// Is there a second view in this engine?
    pub fn has_aside(&self) -> bool {
        self.engine.has_aside()
    }

    /// Trade places with the second layout: it becomes the document every call
    /// on this type reaches, and this one becomes the second.
    ///
    /// **This is a turn.** Nothing is laid out, nothing is parsed and nothing
    /// is copied: two pointers and two page sizes change hands. What a caller
    /// does next is put the position back and render one page.
    ///
    /// Fails with [`ErrorKind::State`] when there is no second view.
    pub fn swap_aside(&mut self) -> Result<()> {
        self.engine.swap_aside()
    }

    /// Take the second view away, closing whatever it had open.
    ///
    /// A caller does this when the memory is wanted for something else, and
    /// BEFORE the front document writes its cache file at the end of a
    /// session, so that the two are never both alive around a write.
    pub fn close_aside(&mut self) {
        self.engine.drop_aside();
    }

    /// Finish this book's cache entry, and say whether THIS open read one.
    ///
    /// Two halves of one question, and one call because a caller asks both at
    /// the same moment: the first frame is on the glass, and now is when the
    /// write can be afforded and when the log wants to say which kind of open
    /// this was.
    ///
    /// The engine creates the cache file during the first render and then
    /// POSTPONES the body of the write; the only thing that finishes it on its
    /// own is the document's destructor, which a process that re-executes
    /// itself for another book never runs. This is the write, with no time
    /// limit. It costs nothing at all on an engine with no cache directory,
    /// and nothing but the answer on a book under the engine's own 30,000 byte
    /// floor.
    ///
    /// `true` means this open read the document out of the cache rather than
    /// parsing it.
    pub fn finish_cache(&mut self) -> Result<bool> {
        const OP: &str = "cre_finish_cache";
        let mut from_cache = 0;
        let rc = self.engine.view_mut().finish_cache(&mut from_cache);
        check(self.engine.view(), OP, rc)?;
        Ok(from_cache != 0)
    }

    /// What the engine's node storage has compressed, written, read back and
    /// decompressed since the counters were last reset (round 58b).
    ///
    /// The counters are PROCESS WIDE and count every document this process has
    /// open, which on this device is one. `reset` puts them back to zero after
    /// this call has read them, so a caller brackets a render with a reset
    /// before and a read after and gets that render's own traffic.
    ///
    /// WHAT IT IS FOR: the microseconds are the time inside the engine's own
    /// chunk write and chunk read, which is zlib plus the cache file.
    /// Subtracting them from a relayout's wall clock leaves the formatter's
    /// own share of it, which is the only way to tell a render that is slow
    /// because the book is long from one that is slow because its render rects
    /// do not fit [`crate::Engine::set_storage_mb`].
    pub fn storage_traffic(&mut self, reset: bool) -> Result<Traffic> {
        const OP: &str = "cre_storage_traffic";
        let mut out = sys::ffi::cre_traffic::default();
        let rc = self.engine.view_mut().storage_traffic(&mut out, reset);
        check(self.engine.view(), OP, rc)?;
        Ok(Traffic {
            writes: out.writes,
            write_bytes: out.write_bytes,
            write_us: out.write_us,
            reads: out.reads,
            read_bytes: out.read_bytes,
            read_us: out.read_us,
        })
    }

    /// Where a full render's own time went, since the counters were last
    /// reset (round 58b).
    ///
    /// A relayout is one `ldomDocument::render()`, and that is four pieces of
    /// work: every node's style computed again, every node's render method
    /// decided again, the formatter breaking lines, and the page list built.
    /// A caller that has measured a relayout at two and a half seconds and
    /// wants to know which of the four to attack has no other way to ask.
    ///
    /// The counters are PROCESS WIDE, and `reset` puts them back to zero after
    /// this call has read them.
    pub fn render_phases(&mut self, reset: bool) -> Result<Phases> {
        const OP: &str = "cre_render_phases";
        let mut out = sys::ffi::cre_phases::default();
        let rc = self.engine.view_mut().render_phases(&mut out, reset);
        check(self.engine.view(), OP, rc)?;
        Ok(Phases {
            renders: out.renders,
            styles_us: out.styles_us,
            rend_method_us: out.rend_method_us,
            format_us: out.format_us,
            pages_us: out.pages_us,
        })
    }

    /// Pages in the current layout. Changing the font size changes this.
    pub fn page_count(&mut self) -> Result<u32> {
        const OP: &str = "cre_page_count";
        let mut out = 0;
        let rc = self.engine.view_mut().page_count(&mut out);
        check(self.engine.view(), OP, rc)?;
        to_u32(OP, "page count", out)
    }

    /// The current page, 1 based.
    pub fn current_page(&mut self) -> Result<u32> {
        const OP: &str = "cre_current_page";
        let mut out = 0;
        let rc = self.engine.view_mut().current_page(&mut out);
        check(self.engine.view(), OP, rc)?;
        to_u32(OP, "current page", out)
    }

    /// Turn to a page, 1 based. [`ErrorKind::NotFound`] if there is no such
    /// page.
    ///
    /// The turn lands whether or not anything has been rendered yet, and that
    /// sentence used to need a workaround here to be true. crengine keeps a
    /// flag, `_posIsSet`, that every render clears, and `LVDocView::goToPage`
    /// ends by asking `getBookmark()`, which begins with `checkPos()`, which
    /// with the flag clear and no bookmark yet turns to page 0 and puts
    /// `_page` back to it: the first turn after an open, and the first after
    /// any setting that requests a re-render, was swallowed whole and still
    /// returned `CRE_OK` (DEVIATIONS 394). Round 2 worked around it here by
    /// asking `cre_current_page` first and throwing the answer away, because
    /// `getCurPage()` runs `checkPos()` and nothing else.
    ///
    /// Round 3 put the `checkPos()` in `cre_go_to_page` where it belongs, so
    /// the workaround is gone and this is one call again.
    /// `the_first_page_turn_lands_with_nothing_rendered_first` is unchanged
    /// and now passes for the right reason.
    pub fn go_to_page(&mut self, page: u32) -> Result<()> {
        const OP: &str = "cre_go_to_page";
        let page = to_c_int(OP, "page", page)?;
        let rc = self.engine.view_mut().go_to_page(page);
        check(self.engine.view(), OP, rc)
    }

    /// Where the top of the current page is, as a [`Position`].
    pub fn position(&mut self) -> Result<Position> {
        let text = out_string("cre_get_position", self.engine.view_mut(), |v, buf, needed| {
            v.get_position(buf, needed)
        })?;
        Ok(Position(text))
    }

    /// DOM version that gives the document's saved positions their meaning.
    pub fn position_version(&mut self) -> Result<u32> {
        const OP: &str = "cre_position_version";
        let mut out = 0;
        let rc = self.engine.view_mut().position_version(&mut out);
        check(self.engine.view(), OP, rc)?;
        to_u32(OP, "position version", out)
    }

    /// Turn to the page carrying a position.
    pub fn go_to_position(&mut self, pos: &Position) -> Result<()> {
        const OP: &str = "cre_go_to_position";
        let text = c_str(OP, "position", pos.as_str())?;
        let rc = self.engine.view_mut().go_to_position(&text);
        check(self.engine.view(), OP, rc)
    }

    /// The page a position falls on in the current layout, 1 based, without
    /// moving the view.
    pub fn position_page(&mut self, pos: &Position) -> Result<u32> {
        const OP: &str = "cre_position_page";
        let text = c_str(OP, "position", pos.as_str())?;
        let mut out = 0;
        let rc = self.engine.view_mut().position_page(&text, &mut out);
        check(self.engine.view(), OP, rc)?;
        to_u32(OP, "page", out)
    }

    /// Document order without changing the current page or position.
    pub fn compare_positions(&mut self, a: &Position, b: &Position) -> Result<std::cmp::Ordering> {
        const OP: &str = "cre_compare_positions";
        let a = c_str(OP, "first position", a.as_str())?;
        let b = c_str(OP, "second position", b.as_str())?;
        let mut out = 0;
        let rc = self.engine.view_mut().compare_positions(&a, &b, &mut out);
        check(self.engine.view(), OP, rc)?;
        Ok(out.cmp(&0))
    }

    /// The text of the paragraph a position names. This is how a caller checks
    /// that a saved position still means the same words after a reflow, and
    /// how a bookmark list shows what was bookmarked.
    pub fn position_text(&mut self, pos: &Position) -> Result<String> {
        const OP: &str = "cre_position_text";
        let text = c_str(OP, "position", pos.as_str())?;
        out_string(OP, self.engine.view_mut(), |v, buf, needed| {
            v.position_text(&text, buf, needed)
        })
    }

    /// The next place in the book whose text matches `needle`, or `Ok(None)`
    /// when there is none.
    ///
    /// `from` is where to start: `None` means the beginning of the book going
    /// forwards and the end of it going backwards. Pass the position a
    /// previous call handed back to get the one after it, which is how a whole
    /// list of results is gathered with one entry point.
    ///
    /// `Ok(None)` rather than an error, for [`Document::cover`]'s own reason:
    /// "this book does not contain that word" is an ordinary answer that a
    /// search sheet acts on, and a caller who has to tell it apart from a real
    /// failure by reading an error code is a caller who will get it wrong.
    ///
    /// Matching is case insensitive and there is no switch, because stock's
    /// own search sheet offers none. THE VIEW DOES NOT MOVE: this reports a
    /// place, and [`Document::go_to_position`] is what goes there.
    pub fn find(
        &mut self,
        needle: &str,
        from: Option<&Position>,
        forward: bool,
    ) -> Result<Option<Position>> {
        const OP: &str = "cre_find";
        let needle_c = c_str(OP, "search text", needle)?;
        let from_c = c_str(OP, "position", from.map(|p| p.as_str()).unwrap_or(""))?;
        let found = out_string(OP, self.engine.view_mut(), |v, buf, needed| {
            v.find(&needle_c, &from_c, forward, buf, needed)
        });
        match found {
            Ok(text) => Ok(Some(Position(text))),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// How far through the book, in hundredths of a percent: 0 to 10000. The
    /// engine's own unit, kept rather than rounded, because a reader that
    /// wants one decimal place should be the one to decide that.
    /// The word under a point on the page that is showing, or `None` when the
    /// point is not on one.
    ///
    /// `None` and not an error, for `find`'s own reason: a finger in a margin
    /// or between two lines is an ordinary thing to answer, not a failure to
    /// report. Reader round 7.
    pub fn word_at(&mut self, x: u32, y: u32) -> Result<Option<Word>> {
        const OP: &str = "cre_word_at";
        let px = to_c_int(OP, "x", x)?;
        let py = to_c_int(OP, "y", y)?;
        // The two positions and a word, at the sizes the rest of this crate
        // asks for first. A short buffer says how short and the call is made
        // once more; there is no third attempt because the shim's number is
        // the truth about the string.
        let mut start = vec![0u8; 512];
        let mut end = vec![0u8; 512];
        let mut text = vec![0u8; 256];
        let (mut sn, mut en, mut tn) = (0usize, 0usize, 0usize);
        let mut rc = self.engine.view_mut().word_at(
            px,
            py,
            &mut WordOut {
                start: &mut start,
                start_needed: &mut sn,
                end: &mut end,
                end_needed: &mut en,
                text: &mut text,
                text_needed: &mut tn,
            },
        );
        if rc == sys::CRE_ERR_RANGE {
            if sn == 0 || en == 0 || tn == 0 {
                return Err(Error::here(
                    OP,
                    ErrorKind::Internal,
                    "the shim asked for bigger buffers without saying how big",
                ));
            }
            start = vec![0u8; sn];
            end = vec![0u8; en];
            text = vec![0u8; tn];
            rc = self.engine.view_mut().word_at(
                px,
                py,
                &mut WordOut {
                    start: &mut start,
                    start_needed: &mut sn,
                    end: &mut end,
                    end_needed: &mut en,
                    text: &mut text,
                    text_needed: &mut tn,
                },
            );
        }
        if rc == sys::CRE_ERR_NOTFOUND {
            return Ok(None);
        }
        check(self.engine.view(), OP, rc)?;
        Ok(Some(Word {
            start: Position(decode(OP, &start)?),
            end: Position(decode(OP, &end)?),
            text: decode(OP, &text)?,
        }))
    }

    /// Every rectangle a range covers on the page that is showing, one per
    /// line, in the page's own pixels. Empty when none of it is on this page,
    /// which is an ordinary answer and not an error.
    ///
    /// The buffer grows the way every buffer in this crate grows: ask for a
    /// sensible number, and if the shim says there are more, ask again for
    /// exactly that many. No cap: a highlight over a whole page of a book set
    /// small is a page of lines and refusing to draw it would be a fault a
    /// reader could see. Reader round 7.
    pub fn select(&mut self, start: &Position, end: &Position) -> Result<Vec<Rect>> {
        const OP: &str = "cre_select";
        let a = c_str(OP, "start position", start.as_str())?;
        let b = c_str(OP, "end position", end.as_str())?;
        // Sixteen lines is more than any highlight the frames show and more
        // than a page of this book holds; a longer one costs one second call.
        let mut buf = vec![0i32; 16 * 4];
        let mut count = 0i32;
        let mut rc = self.engine.view_mut().select(&a, &b, &mut buf, &mut count);
        if rc == sys::CRE_ERR_RANGE {
            let want = to_u32(OP, "rectangle count", count)? as usize;
            if want == 0 {
                return Err(Error::here(
                    OP,
                    ErrorKind::Internal,
                    "the shim asked for a bigger buffer without saying how big",
                ));
            }
            buf = vec![0i32; want * 4];
            rc = self.engine.view_mut().select(&a, &b, &mut buf, &mut count);
        }
        check(self.engine.view(), OP, rc)?;
        let count = to_u32(OP, "rectangle count", count)? as usize;
        if count * 4 > buf.len() {
            return Err(Error::here(
                OP,
                ErrorKind::Internal,
                "the shim reported more rectangles than it was given room for",
            ));
        }
        Ok(buf[..count * 4]
            .chunks_exact(4)
            .map(|r| Rect { x: r[0], y: r[1], w: r[2], h: r[3] })
            .collect())
    }

    /// The text between two positions, whole, whatever page it is on.
    pub fn range_text(&mut self, start: &Position, end: &Position) -> Result<String> {
        const OP: &str = "cre_range_text";
        let a = c_str(OP, "start position", start.as_str())?;
        let b = c_str(OP, "end position", end.as_str())?;
        out_string(OP, self.engine.view_mut(), |v, buf, needed| {
            v.range_text(&a, &b, buf, needed)
        })
    }

    /// The link under a point on the page that is showing, or `None` when the
    /// point is not on one.
    ///
    /// `None` and not an error, for `word_at`'s own reason: a finger on the
    /// paper, between two lines or on ordinary prose is an ordinary thing to
    /// answer. Reader round 12.
    pub fn link_at(&mut self, x: u32, y: u32) -> Result<Option<Link>> {
        const OP: &str = "cre_link_at";
        let px = to_c_int(OP, "x", x)?;
        let py = to_c_int(OP, "y", y)?;
        let fields = match out_fields(OP, self.engine.view_mut(), |v, buf, needed| {
            v.link_at(px, py, buf, needed)
        }) {
            Ok(fields) => fields,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        // Three fields and then four per element, which is the header's own
        // layout. Anything else is a shim and a binding that disagree, and
        // that is worth saying loudly rather than reading past the end.
        if fields.len() < 3 || (fields.len() - 3) % 4 != 0 {
            return Err(Error::here(
                OP,
                ErrorKind::Internal,
                format!("the shim's link record has {} fields", fields.len()),
            ));
        }
        let chain = fields[3..]
            .chunks_exact(4)
            .map(|c| Ancestor {
                position: Position::new(c[0].clone()),
                tag: c[1].clone(),
                role: c[2].clone(),
                class: c[3].clone(),
            })
            .collect();
        Ok(Some(Link {
            href: fields[0].clone(),
            role: fields[1].clone(),
            superscript: fields[2] == "1",
            chain,
        }))
    }

    /// Follow a link that names a place inside this book, which is an href
    /// beginning with a `#`.
    ///
    /// The engine's own `goLink`. A link that leaves the book is an error and
    /// not a navigation: the shim refuses it rather than closing the document,
    /// and `crengine_shim.h` says why. Reader round 12.
    pub fn go_to_link(&mut self, href: &str) -> Result<()> {
        const OP: &str = "cre_go_to_link";
        let text = c_str(OP, "link", href)?;
        let rc = self.engine.view_mut().go_to_link(&text);
        check(self.engine.view(), OP, rc)
    }

    pub fn percent_read(&mut self) -> Result<u32> {
        const OP: &str = "cre_percent_read";
        let mut out = 0;
        let rc = self.engine.view_mut().percent_read(&mut out);
        check(self.engine.view(), OP, rc)?;
        to_u32(OP, "percentage", out)
    }

    /// Render the current page into an 8 bit greyscale buffer: 0 is black and
    /// 255 is white, which is the panel's own sense.
    ///
    /// `pitch` is the byte stride between rows. When it equals the page width
    /// the engine draws straight into this buffer and nothing is copied at
    /// all, which is what the panel wants; any other pitch costs one page
    /// sized buffer and a row by row copy inside the shim.
    ///
    /// The buffer is measured here, before crossing: too short is
    /// [`ErrorKind::Buffer`] and the engine is never called.
    pub fn render_page(&mut self, buf: &mut [u8], pitch: usize) -> Result<()> {
        const OP: &str = "cre_render_page";
        let (width, height) = self.engine.page_size().ok_or_else(|| {
            Error::here(
                OP,
                ErrorKind::State,
                "no page size has been set, so there is nothing to render into",
            )
        })?;
        if pitch < width as usize {
            return Err(Error::here(
                OP,
                ErrorKind::Buffer,
                format!("the pitch is {pitch} bytes and the page is {width} pixels wide"),
            ));
        }
        let wanted = pitch.checked_mul(height as usize).ok_or_else(|| {
            Error::here(
                OP,
                ErrorKind::Buffer,
                format!("a pitch of {pitch} over {height} rows does not fit a usize"),
            )
        })?;
        if buf.len() < wanted {
            return Err(Error::here(
                OP,
                ErrorKind::Buffer,
                format!(
                    "the buffer is {} bytes and a {width}x{height} page at a pitch of {pitch} \
                     needs {wanted}",
                    buf.len()
                ),
            ));
        }
        let w = to_c_int(OP, "width", width)?;
        let h = to_c_int(OP, "height", height)?;
        let p = i32::try_from(pitch).map_err(|_| {
            Error::here(
                OP,
                ErrorKind::Buffer,
                format!("the pitch is {pitch}, which does not fit the int the engine takes"),
            )
        })?;
        let rc = self.engine.view_mut().render_page(buf, w, h, p);
        check(self.engine.view(), OP, rc)
    }

    /// The book's cover image, scaled to fit a `width` by `height` field with
    /// its aspect ratio kept, or `Ok(None)` when the book has none.
    ///
    /// `Ok(None)` rather than an error is the whole point of the shape: most
    /// plain EPUBs carry no cover, and a reader that has to tell "no cover"
    /// apart from "the engine refused the file" by reading an error code is a
    /// reader that will get it wrong. Everything else that can go wrong is
    /// still an [`Error`], the file naming a cover the engine cannot decode
    /// among them ([`ErrorKind::Format`]).
    ///
    /// WHAT COMES BACK IS THE PICTURE, NOT THE PLATE. The shim letterboxes
    /// the cover into the field and fills the rest with paper white, because a
    /// C caller usually wants a plate it can blit whole. This returns the
    /// drawn picture, compacted out of that field: its `width` and `height`
    /// are the cover's own scaled size, at most the field asked for, and there
    /// are no white bars in it. A caller that wants a plate can centre this
    /// in one and know where it put it; a caller given a plate could not
    /// recover the picture from it.
    pub fn cover(&mut self, width: u32, height: u32) -> Result<Option<Grey>> {
        const OP: &str = "cre_cover_image";
        if width == 0 || height == 0 {
            return Err(Error::here(
                OP,
                ErrorKind::Buffer,
                format!("the field is {width}x{height} and both sides must be positive"),
            ));
        }
        let w = to_c_int(OP, "width", width)?;
        let h = to_c_int(OP, "height", height)?;
        let field = (width as usize).checked_mul(height as usize).ok_or_else(|| {
            Error::here(
                OP,
                ErrorKind::Buffer,
                format!("a {width}x{height} field does not fit a usize"),
            )
        })?;

        // The pitch is the width, which is the path the shim draws straight
        // into this buffer with no copy of its own.
        let mut buf = vec![0u8; field];
        let mut out_w = 0;
        let mut out_h = 0;
        let rc = self
            .engine
            .view_mut()
            .cover_image(&mut buf, w, h, w, &mut out_w, &mut out_h);
        if rc == sys::CRE_ERR_NO_COVER {
            return Ok(None);
        }
        check(self.engine.view(), OP, rc)?;

        let out_w = to_u32(OP, "cover width", out_w)?;
        let out_h = to_u32(OP, "cover height", out_h)?;
        if out_w == 0 || out_h == 0 || out_w > width || out_h > height {
            return Err(Error::here(
                OP,
                ErrorKind::Internal,
                format!(
                    "the shim drew {out_w}x{out_h} into a {width}x{height} field, which cannot                      be right"
                ),
            ));
        }

        // Compact the centred picture up to the front of the buffer. In place,
        // one row at a time: the destination row always starts at or before
        // the source row, so nothing is overwritten before it is read.
        let stride = width as usize;
        let picture_w = out_w as usize;
        let left = ((width - out_w) / 2) as usize;
        let top = ((height - out_h) / 2) as usize;
        for y in 0..out_h as usize {
            let from = (top + y) * stride + left;
            buf.copy_within(from..from + picture_w, y * picture_w);
        }
        buf.truncate(picture_w * out_h as usize);
        buf.shrink_to_fit();

        Ok(Some(Grey {
            width: out_w,
            height: out_h,
            pixels: buf,
        }))
    }

    /// The page that is SHOWING, when it is one image and no text, scaled to
    /// fit a `width` by `height` field with its aspect kept; `Ok(None)` when
    /// it is anything else.
    ///
    /// `Ok(None)` rather than an error for [`Document::cover`]'s reason and
    /// with far more force: nearly every page of nearly every book is a text
    /// page, so "not one image" is the ORDINARY answer and a caller that had
    /// to read an error code to find that out would get it wrong.
    ///
    /// **WHY A READER WANTS THIS.** The engine paginates a book once, against
    /// one page box, so a full page plate is fitted into the TEXT box: on
    /// stock's own capture of the same book the cover fills rows 221 to 1465
    /// and ours filled 223 to 1268, 84 per cent of it. The box cannot vary by
    /// page without repaginating, so the reader draws such a page itself, and
    /// this is the picture it draws.
    ///
    /// It is the page's own image and not the book's cover: a full page plate
    /// or a map in the middle of a book is the same case and gets the same
    /// box.
    ///
    /// WHAT COMES BACK IS THE PICTURE, NOT THE PLATE, exactly as
    /// [`Document::cover`]: the shim letterboxes into the field and this
    /// compacts the picture out of it, so the `width` and `height` on the
    /// [`Grey`] are the drawn size and there are no white bars in it.
    pub fn page_sole_image(&mut self, width: u32, height: u32) -> Result<Option<Grey>> {
        const OP: &str = "cre_page_sole_image";
        if width == 0 || height == 0 {
            return Err(Error::here(
                OP,
                ErrorKind::Buffer,
                format!("the field is {width}x{height} and both sides must be positive"),
            ));
        }
        let w = to_c_int(OP, "width", width)?;
        let h = to_c_int(OP, "height", height)?;
        let field = (width as usize).checked_mul(height as usize).ok_or_else(|| {
            Error::here(
                OP,
                ErrorKind::Buffer,
                format!("a {width}x{height} field does not fit a usize"),
            )
        })?;

        let mut buf = vec![0u8; field];
        let mut out_w = 0;
        let mut out_h = 0;
        let rc = self
            .engine
            .view_mut()
            .page_sole_image(&mut buf, w, h, w, &mut out_w, &mut out_h);
        if rc == sys::CRE_ERR_NOT_ONE_IMAGE {
            return Ok(None);
        }
        check(self.engine.view(), OP, rc)?;

        let out_w = to_u32(OP, "image width", out_w)?;
        let out_h = to_u32(OP, "image height", out_h)?;
        if out_w == 0 || out_h == 0 || out_w > width || out_h > height {
            return Err(Error::here(
                OP,
                ErrorKind::Internal,
                format!(
                    "the shim drew {out_w}x{out_h} into a {width}x{height} field, which cannot \
                     be right"
                ),
            ));
        }

        // Compact the centred picture up to the front of the buffer, exactly
        // as `cover` does and for its reason: the destination row always
        // starts at or before the source row, so nothing is overwritten before
        // it is read.
        let stride = width as usize;
        let picture_w = out_w as usize;
        let left = ((width - out_w) / 2) as usize;
        let top = ((height - out_h) / 2) as usize;
        for y in 0..out_h as usize {
            let from = (top + y) * stride + left;
            buf.copy_within(from..from + picture_w, y * picture_w);
        }
        buf.truncate(picture_w * out_h as usize);
        buf.shrink_to_fit();

        Ok(Some(Grey {
            width: out_w,
            height: out_h,
            pixels: buf,
        }))
    }

    /// Where every picture on the page that is showing landed, as
    /// `(x, y, width, height)` in the rendered page's own coordinates (round
    /// 64), and an empty vector for a page with no picture on it.
    ///
    /// # What a caller wants it for
    ///
    /// The panel this binding was written for drives sixteen levels of grey
    /// and a book's body is drawn in eight, which is what its own survey of
    /// the stock reader measured. Eight is right for antialiased type and
    /// wrong for a photograph: a continuous tone in eight levels is
    /// posterised. So the caller has to know which pixels of the page are
    /// photograph, and only the engine knows, because only the engine laid the
    /// page out.
    ///
    /// # Why it is not [`Document::page_sole_image`]
    ///
    /// That call answers ONE page shape - a plate on its own with no text -
    /// and draws it bigger than the pagination allowed, which is round 43. A
    /// picture that shares its page with a caption goes through the engine's
    /// own draw at the size the formatter gave it, and is the same photograph
    /// with the same problem. This is the question for every other page.
    ///
    /// [`MAX_PAGE_IMAGES`] is the most it will report; the extra ones on a
    /// contact sheet of a page are left out rather than the call failing.
    pub fn page_image_rects(&mut self) -> Result<Vec<Rect>> {
        const OP: &str = "cre_page_image_rects";
        let mut out = [0 as std::os::raw::c_int; MAX_PAGE_IMAGES * 4];
        let mut count = 0;
        let rc = self.engine.view_mut().page_image_rects(&mut out, &mut count);
        check(self.engine.view(), OP, rc)?;
        let count = to_u32(OP, "count", count)? as usize;
        if count > MAX_PAGE_IMAGES {
            return Err(Error::here(
                OP,
                ErrorKind::Internal,
                format!("the shim reported {count} rectangles into room for {MAX_PAGE_IMAGES}"),
            ));
        }
        let mut rects = Vec::with_capacity(count);
        for i in 0..count {
            let rect =
                Rect { x: out[i * 4], y: out[i * 4 + 1], w: out[i * 4 + 2], h: out[i * 4 + 3] };
            if rect.x < 0 || rect.y < 0 || rect.w <= 0 || rect.h <= 0 {
                return Err(Error::here(
                    OP,
                    ErrorKind::Internal,
                    format!("the shim reported {rect:?}, which cannot be a picture on a page"),
                ));
            }
            rects.push(rect);
        }
        Ok(rects)
    }

    /// How many inline spans in this book carry a border (round 44b), and 0
    /// for a book with none, which is nearly every book.
    ///
    /// A COUNT AND NOTHING ELSE. Round 44 found that the engine drew no inline
    /// border - `DrawBorder` is reached only from the block arms of the draw,
    /// and an inline element has no render box for it - and wrote `display:
    /// inline-block` onto every such span instead. An inline block wraps its
    /// own text, so a span wider than its line had the book's words broken
    /// mid-word. Round 44b took that out and taught the engine to draw the
    /// border under each line fragment, and to give the element's horizontal
    /// padding its space on the line.
    ///
    /// What is left is the price of the walk as a number, so a reader that
    /// wants to say what an open cost can say it as one.
    pub fn inline_borders(&mut self) -> Result<u32> {
        const OP: &str = "cre_inline_borders";
        let mut out = 0;
        let rc = self.engine.view_mut().inline_borders(&mut out);
        check(self.engine.view(), OP, rc)?;
        to_u32(OP, "count", out)
    }

    /// The whole table of contents, flattened, with the depth of each entry.
    /// An empty vector when the book has none.
    pub fn toc(&mut self) -> Result<Vec<TocEntry>> {
        const COUNT_OP: &str = "cre_toc_count";
        const OP: &str = "cre_toc_entry";
        let mut count = 0;
        let rc = self.engine.view_mut().toc_count(&mut count);
        check(self.engine.view(), COUNT_OP, rc)?;
        let count = to_u32(COUNT_OP, "entry count", count)?;

        let mut entries = Vec::with_capacity(count as usize);
        for index in 0..count {
            entries.push(self.toc_entry(to_c_int(OP, "index", index)?)?);
        }
        Ok(entries)
    }

    /// One entry. Two buffers grow together here rather than one at a time,
    /// because `cre_toc_entry` fills both in one call and reports what each
    /// needed whether it fitted or not.
    fn toc_entry(&mut self, index: i32) -> Result<TocEntry> {
        const OP: &str = "cre_toc_entry";
        let mut depth = 0;
        let mut page = 0;
        let mut title = vec![0u8; 512];
        let mut pos = vec![0u8; 512];
        let mut title_needed = 0usize;
        let mut pos_needed = 0usize;

        let mut rc = self.engine.view_mut().toc_entry(
            index,
            &mut TocOut {
                depth: &mut depth,
                page: &mut page,
                title: &mut title,
                title_needed: &mut title_needed,
                pos: &mut pos,
                pos_needed: &mut pos_needed,
            },
        );
        if rc == sys::CRE_ERR_RANGE {
            if title_needed == 0 || pos_needed == 0 {
                return Err(Error::here(
                    OP,
                    ErrorKind::Internal,
                    "the shim asked for bigger buffers without saying how big",
                ));
            }
            title = vec![0u8; title_needed];
            pos = vec![0u8; pos_needed];
            rc = self.engine.view_mut().toc_entry(
                index,
                &mut TocOut {
                    depth: &mut depth,
                    page: &mut page,
                    title: &mut title,
                    title_needed: &mut title_needed,
                    pos: &mut pos,
                    pos_needed: &mut pos_needed,
                },
            );
        }
        check(self.engine.view(), OP, rc)?;

        Ok(TocEntry {
            depth: to_u32(OP, "depth", depth)?,
            title: decode(OP, &title)?,
            page: to_u32(OP, "page", page)?,
            position: Position(decode(OP, &pos)?),
        })
    }

    /// The book's own page list, in document order, or an empty vector for a
    /// book that carries none - which is most books.
    ///
    /// It is what stock's `Show Adobe EPUB page numbers` counts, and it is a
    /// different thing from [`Document::page_count`]: these boundaries are the
    /// publisher's and do not move when the type does.
    pub fn page_list(&mut self) -> Result<Vec<PageEntry>> {
        const COUNT_OP: &str = "cre_page_list_count";
        const OP: &str = "cre_page_list_entry";
        let mut count = 0;
        let rc = self.engine.view_mut().page_list_count(&mut count);
        check(self.engine.view(), COUNT_OP, rc)?;
        let count = to_u32(COUNT_OP, "entry count", count)?;

        let mut entries = Vec::with_capacity(count as usize);
        for index in 0..count {
            entries.push(self.page_list_entry(to_c_int(OP, "index", index)?)?);
        }
        Ok(entries)
    }

    /// One entry. Two buffers grow together here for `toc_entry`'s own reason:
    /// the shim fills both in one call and reports what each needed whether it
    /// fitted or not.
    fn page_list_entry(&mut self, index: i32) -> Result<PageEntry> {
        const OP: &str = "cre_page_list_entry";
        let mut page = 0;
        // A printed page label is a handful of characters and an xpointer is a
        // few dozen bytes, so both start small and grow if the shim says so.
        let mut label = vec![0u8; 64];
        let mut pos = vec![0u8; 512];
        let mut label_needed = 0usize;
        let mut pos_needed = 0usize;

        let mut rc = self.engine.view_mut().page_list_entry(
            index,
            &mut PageOut {
                page: &mut page,
                label: &mut label,
                label_needed: &mut label_needed,
                pos: &mut pos,
                pos_needed: &mut pos_needed,
            },
        );
        if rc == sys::CRE_ERR_RANGE {
            if label_needed == 0 || pos_needed == 0 {
                return Err(Error::here(
                    OP,
                    ErrorKind::Internal,
                    "the shim asked for bigger buffers without saying how big",
                ));
            }
            label = vec![0u8; label_needed];
            pos = vec![0u8; pos_needed];
            rc = self.engine.view_mut().page_list_entry(
                index,
                &mut PageOut {
                    page: &mut page,
                    label: &mut label,
                    label_needed: &mut label_needed,
                    pos: &mut pos,
                    pos_needed: &mut pos_needed,
                },
            );
        }
        check(self.engine.view(), OP, rc)?;

        Ok(PageEntry {
            label: decode(OP, &label)?,
            page: to_u32(OP, "page", page)?,
            position: Position(decode(OP, &pos)?),
        })
    }

    /// The book's title, as the file gives it.
    pub fn title(&mut self) -> Result<String> {
        out_string("cre_get_title", self.engine.view_mut(), |v, buf, needed| {
            v.get_title(buf, needed)
        })
    }

    /// The book's author.
    pub fn author(&mut self) -> Result<String> {
        out_string("cre_get_author", self.engine.view_mut(), |v, buf, needed| {
            v.get_author(buf, needed)
        })
    }

    /// The book's own blurb, as the publisher wrote it.
    ///
    /// MARKUP AND ALL: `dc:description` ordinarily carries a run of `<p>` and
    /// `<i>`, and turning that into lines of prose is a decision about what a
    /// sheet draws rather than about what the book says.
    /// `src/reader/details.rs` in the launcher crate does the stripping.
    pub fn description(&mut self) -> Result<String> {
        out_string("cre_get_description", self.engine.view_mut(), |v, buf, needed| {
            v.get_description(buf, needed)
        })
    }

    /// The book's language, which is what a reader should hand to
    /// [`Engine::set_hyphenation_language`] unless the person has said
    /// otherwise.
    pub fn language(&mut self) -> Result<String> {
        out_string("cre_get_language", self.engine.view_mut(), |v, buf, needed| {
            v.get_language(buf, needed)
        })
    }

    /// Close the book and say whether the engine minded. Dropping the document
    /// closes it too, and is the ordinary way; this is for a caller who wants
    /// the answer, because a `Drop` has nowhere to put one.
    pub fn close(self) -> Result<()> {
        const OP: &str = "cre_close";
        let rc = self.engine.view_mut().close();
        check(self.engine.view(), OP, rc)
    }

    // ---- typography, while the book is open ------------------------------
    //
    // The engine applies a change to the live view and re-renders, so the page
    // count moves under the caller's feet and a saved position is how they get
    // back. These forward to the same Engine methods, which are unreachable
    // through the borrow while a document is open, and hold their meaning
    // exactly.

    /// See [`Engine::set_page_size`]. The book reflows.
    pub fn set_page_size(&mut self, width: u32, height: u32) -> Result<()> {
        self.engine.set_page_size(width, height)
    }

    /// See [`Engine::set_dpi`]. The book reflows.
    pub fn set_dpi(&mut self, dpi: u32) -> Result<()> {
        self.engine.set_dpi(dpi)
    }

    /// See [`Engine::set_font_face`]. The book reflows.
    pub fn set_font_face(&mut self, face: &str, override_book: bool) -> Result<()> {
        self.engine.set_font_face(face, override_book)
    }

    /// See [`Engine::set_font_size`]. The book reflows, so every page number
    /// in it moves and a [`Position`] is the only thing worth having kept.
    pub fn set_font_size(&mut self, px: u32) -> Result<()> {
        self.engine.set_font_size(px)
    }

    /// See [`Engine::set_line_spacing`]. The book reflows.
    pub fn set_line_spacing(&mut self, percent: u32) -> Result<()> {
        self.engine.set_line_spacing(percent)
    }

    /// See [`Engine::set_margins`]. The book reflows.
    pub fn set_margins(&mut self, left: u32, top: u32, right: u32, bottom: u32) -> Result<()> {
        self.engine.set_margins(left, top, right, bottom)
    }

    /// See [`Engine::set_justify`]. The book reflows.
    pub fn set_justify(&mut self, on: Option<bool>) -> Result<()> {
        self.engine.set_justify(on)
    }

    /// See [`Engine::set_embedded_styles`]. The book reflows.
    pub fn set_embedded_styles(&mut self, on: bool) -> Result<()> {
        self.engine.set_embedded_styles(on)
    }

    /// See [`Engine::set_font_weight`]. The book reflows: the base weight
    /// reaches the default font itself, not only the drawn glyphs.
    pub fn set_font_weight(&mut self, weight: u32) -> Result<()> {
        self.engine.set_font_weight(weight)
    }

    /// See [`Engine::set_font_gamma`]. The LAYOUT STANDS and only the drawn
    /// pages go: gamma changes a glyph's coverage and not its metrics, so no
    /// page boundary moves and a saved position still names the same page.
    pub fn set_font_gamma(&mut self, hundredths: u32) -> Result<()> {
        self.engine.set_font_gamma(hundredths)
    }

    /// See [`Engine::set_hyphenation_language`]. The book reflows.
    pub fn set_hyphenation_language(&mut self, lang_tag: &str) -> Result<()> {
        self.engine.set_hyphenation_language(lang_tag)
    }
}

impl Drop for Document<'_> {
    fn drop(&mut self) {
        // cre_close on a view with no document is a no-op and its only other
        // failure is a throw the shim already caught, so there is nothing to
        // report and nowhere to report it. A caller who wants the answer calls
        // close() instead.
        let _ = self.engine.view_mut().close();
    }
}
