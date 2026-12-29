//! One page, as the engine draws it.
//!
//! One buffer and one step. The engine renders into an 8-bit greyscale page at
//! the panel's own pitch, which costs no copy inside the shim
//! (`docs/reader/round-1-engine.md` section 6), and that buffer is what the
//! rest of the reader works from.
//!
//! # What round 4 took out of this file, and what it saved
//!
//! Round 3 kept a second buffer here: the same page as `Rgb565Pixel`s, widened
//! through `libra2-ui/src/grey.rs`'s table, because this module blitted straight
//! into the panel through `fb::Framebuffer::paint`. Round 4 does not blit from
//! here at all. The page reaches the glass as a `slint::Image` inside the
//! reading view (`libra2-reader/src/view.rs`), and the software renderer does the
//! widening itself with the same arithmetic the table used - `(r & 0xf8) << 8
//! | (g & 0xfc) << 3 | b >> 3`, which is `TargetPixel::from_rgb` for
//! `Rgb565Pixel` - so a second copy here would have been 4.2 MB of RAM and one
//! more pass over 2,123,520 pixels per turn for a conversion that happens
//! anyway.
//!
//! `page_on_glass` in `libra2-preview/src/main.rs` is what makes that claim
//! measurable rather than argued: it walks every pixel of the engine's page
//! box in a rendered frame and requires it to equal `grey::TABLE[the byte the
//! engine drew]`, which is exactly the word round 3's blit would have put in
//! the framebuffer.
//!
//! # Why the whole page every time
//!
//! Because a page turn changes every line of it. The launcher's dirty-region
//! machinery exists for a screen where a clock's minute or a toggle moves and
//! the rest does not; a book has no such state. Slint's own damage region does
//! the honest thing with it either way: a turn changes the image and damages
//! the surface, and a band changing damages a band.

/// THE TWO ENDS OF THE CALL HOLD THE SAME NUMBER OF RECTANGLES, checked by
/// the compiler rather than by a test: `grey::MAX_PICTURES` is how many the
/// levels pass will paint and `crengine::MAX_PAGE_IMAGES` is how many the
/// binding will report, and a page that reported nine into room for eight
/// would be a page with a picture drawn in the wrong levels and no line in the
/// log about it.
const _: () = assert!(crate::grey::MAX_PICTURES == crengine::MAX_PAGE_IMAGES);

/// What one call of [`Surface::draw`] did, and where the pictures landed.
///
/// Picture rectangles always come from `Document::page_image_rects`, including
/// pages with a single image. The engine owns publisher image geometry.
///
/// It is a fixed array rather than a `Vec` for the reason [`Surface::new`]
/// allocates once: a page turn that allocates is a page turn that can fail.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Drawn {
    /// What `cre_render_page` cost.
    pub engine_ms: u128,
    /// What collecting the engine's picture rectangles cost.
    pub image_ms: u128,
    /// Where the pictures are, `count` of them.
    pictures: [(usize, usize, usize, usize); crate::grey::MAX_PICTURES],
    count: usize,
    image_inventory_unknown: bool,
}

impl Default for Drawn {
    fn default() -> Drawn {
        Drawn {
            engine_ms: 0,
            image_ms: 0,
            pictures: [(0, 0, 0, 0); crate::grey::MAX_PICTURES],
            count: 0,
            image_inventory_unknown: false,
        }
    }
}

impl Drawn {
    /// The rectangles, as `(x, y, width, height)` in the page's own pixels.
    pub fn pictures(&self) -> &[(usize, usize, usize, usize)] {
        &self.pictures[..self.count]
    }

    /// Remember one, or say that the bounded page inventory is full.
    /// Additional pictures retain the body's grey treatment.
    fn add(&mut self, at: (usize, usize, usize, usize)) -> bool {
        if self.count >= crate::grey::MAX_PICTURES {
            return false;
        }
        self.pictures[self.count] = at;
        self.count += 1;
        true
    }
}

/// The page as the engine draws it.
pub struct Surface {
    /// The page's width in pixels, which is also the pitch: at that pitch the
    /// engine draws straight into `grey` and the shim copies nothing.
    width: usize,
    /// What `cre_render_page` writes into, one byte a pixel, pitch = width, so
    /// the engine draws straight into it and the shim copies nothing.
    grey: Vec<u8>,
    /// Images on the currently rendered page, conservatively true on inventory failure.
    has_images: bool,
    pictures: Drawn,
    /// Whether the page in `grey` is on the panel's sixteen levels yet.
    ///
    /// A page is drawn at the 256 levels the engine has and then put on the
    /// panel tones, and since the fused turn those can be a statement apart: see
    /// [`Surface::draw_timed`]. Everything downstream of a turn reads this
    /// buffer expecting panel levels, so the flag is what a test asks and what
    /// says which of the two finishers a route owes.
    levelled: bool,
}

impl Surface {
    /// One page-sized buffer, allocated once for the life of the reader.
    ///
    /// 1264 by 1680 is 2,123,520 pixels, so this is 2.1 MB on a device with
    /// 509 MB of RAM. It is allocated here and never again: a page turn that
    /// allocated two megabytes would be a page turn that can fail, and the
    /// whole point of round 3 was that a page turn is fast and cannot.
    /// `view::Pages` keeps the same rule on the other side of the join.
    pub fn new(width: usize, height: usize) -> Surface {
        Surface {
            width,
            grey: vec![0xff; width * height],
            has_images: false,
            pictures: Drawn::default(),
            // Paper is paper on all panel levels, so a surface nothing has
            // been drawn into yet is already on them.
            levelled: true,
        }
    }

    /// Render publisher layout, then map text to panel tones and dither photos.
    /// The engine remains the sole owner of image placement and sizing.
    pub fn render(&mut self, doc: &mut crengine::Document<'_>) -> Result<(), String> {
        self.render_timed(doc).map(|_| ())
    }

    /// The same two in a row, with each of them stamped.
    ///
    /// `(the engine's own draw, the levels pass over what it drew)`. One code
    /// path and two callers: [`Surface::render`] is every caller that does not
    /// care, and the page turn cares because its line says where the time
    /// went. The stamps are taken here rather than in the turn because a
    /// caller outside this file cannot get between the two halves without
    /// also taking over `has_images` and `pictures`, which is how a second
    /// route into this pair would be written and then get one of them wrong.
    pub fn render_timed(
        &mut self,
        doc: &mut crengine::Document<'_>,
    ) -> Result<(std::time::Duration, std::time::Duration), String> {
        let engine = self.draw_timed(doc)?;
        let levels = self.levels_now();
        Ok((engine, levels))
    }

    /// The engine's half alone, stamped, with the levels still owed.
    ///
    /// **THE BARE TURN IS WHY THE TWO CAN BE APART** (the fused turn): a page
    /// with no picture on it, under a scene with nothing but the two bands,
    /// pays for the levels inside [`Surface::fuse_into`] rather than here,
    /// because that pass is walking every byte anyway. Every other route calls
    /// [`Surface::render`] or [`Surface::render_timed`] and cannot tell the
    /// difference.
    ///
    /// Between this and whichever of the two finishes it, the page carries the
    /// 256 levels the ENGINE drew rather than the panel's sixteen, so nothing may
    /// read [`Surface::grey`] in between EXPECTING panel levels. The turn reads it
    /// once in between, to ask `fuse::margins_are_paper` whether the margin is
    /// paper, and paper is 0xff on both sides of the table. Nothing else in
    /// `libra2-reader/src/app.rs` stands between the two, and
    /// [`Surface::levelled`] is what says which of them is still owed.
    pub fn draw_timed(
        &mut self,
        doc: &mut crengine::Document<'_>,
    ) -> Result<std::time::Duration, String> {
        let began = std::time::Instant::now();
        let drawn = self.draw(doc)?;
        let engine = began.elapsed();
        self.has_images = drawn.count > 0 || drawn.image_inventory_unknown;
        self.pictures = drawn;
        self.levelled = false;
        Ok(engine)
    }

    /// The levels the last [`Surface::draw_timed`] left owed, stamped.
    pub fn levels_now(&mut self) -> std::time::Duration {
        let began = std::time::Instant::now();
        let drawn = self.pictures;
        self.to_greys(&drawn);
        self.levelled = true;
        began.elapsed()
    }

    /// Whether the page in this buffer is on the panel's sixteen levels.
    ///
    /// False only between [`Surface::draw_timed`] and whichever of
    /// [`Surface::levels_now`] and [`Surface::fuse_into`] finishes it.
    pub fn levelled(&self) -> bool {
        self.levelled
    }

    /// THE BARE TURN, in one pass: this page straight into the frame, and the
    /// body's own levels back into this buffer as it goes.
    ///
    /// `libra2-ui/src/fuse.rs` is the pass and the whole argument; this is the
    /// two lines that hand it the page and take the levels back. `top` and
    /// `bottom` are `fuse::rows` for the surface and the settings in force,
    /// which is the box the ENGINE was handed, and the caller has already
    /// asked `fuse::margins_are_paper` about everything outside it.
    ///
    /// Stamped, and the stamp is the turn line's `greys` span: it is the
    /// levels and the widen together, which is what that span has always been.
    pub fn fuse_into(
        &mut self,
        frame: &mut [slint::platform::software_renderer::Rgb565Pixel],
        stride: usize,
        top: usize,
        bottom: usize,
    ) -> std::time::Duration {
        let began = std::time::Instant::now();
        crate::fuse::fuse(&mut self.grey, frame, stride, top, bottom);
        self.levelled = true;
        began.elapsed()
    }

    pub fn pictures(&self) -> &[(usize, usize, usize, usize)] {
        self.pictures.pictures()
    }

    /// Whether leaving or entering this page needs a clearing image refresh.
    pub fn has_images(&self) -> bool {
        self.has_images
    }

    /// The engine's page at its full 256 levels, with picture rectangles
    /// retained exactly where the publisher layout placed them.
    /// [`Surface::to_greys`] is what comes next.
    pub fn draw(&mut self, doc: &mut crengine::Document<'_>) -> Result<Drawn, String> {
        let began = std::time::Instant::now();
        doc.render_page(&mut self.grey, self.width)
            .map_err(|e| format!("the engine would not render the page: {e}"))?;
        let engine_ms = began.elapsed().as_millis();
        // Keep the engine's publisher-styled image geometry. A page containing
        // one image is not permission to erase its margins and enlarge it to
        // a Nickel-derived box after pagination.
        let began = std::time::Instant::now();
        let mut drawn = Drawn { engine_ms, ..Drawn::default() };
        match doc.page_image_rects() {
            Ok(rects) => {
                for rect in rects {
                    let at = (rect.x as usize, rect.y as usize, rect.w as usize, rect.h as usize);
                    if !drawn.add(at) {
                        say!(
                            "libra2-reader: this page carries more than {} pictures, so the \
                             rest are drawn in the panel's sixteen levels of grey.",
                            crate::grey::MAX_PICTURES
                        );
                        break;
                    }
                }
            }
            // NOT A REFUSAL AND NOT A SILENCE: the page still goes on the
            // glass, drawn the way every page was drawn before this round,
            // and the reason is in the log.
            Err(e) => {
                drawn.image_inventory_unknown = true;
                say!(
                    "libra2-reader: the engine would not say where this page's pictures are \
                     ({e}), so all of it is drawn in the panel's sixteen levels of grey, with a full refresh."
                );
            }
        }
        drawn.image_ms = began.elapsed().as_millis();
        Ok(drawn)
    }

    /// Map the page to panel tones, dithering only photographs. Text edges
    /// remain untextured; publisher greys are no longer reduced to eight tones.
    pub fn to_greys(&mut self, drawn: &Drawn) {
        // THE DITHER FIRST AND THE BODY SECOND, and the order is not free: the
        // dither reads the levels the engine drew, so a body pass over the
        // picture before it would discard the intermediate tones it needs.
        // They never touch the same byte, which `grey`'s own tests hold, so
        // the page is covered exactly once either way round.
        for at in drawn.pictures() {
            crate::grey::dither_photo(&mut self.grey, self.width, *at);
        }
        crate::grey::quantise_body_outside(&mut self.grey, self.width, drawn.pictures());
    }
    /// The page, one byte a pixel with tight rows, for the image the window
    /// draws.
    pub fn grey(&self) -> &[u8] {
        &self.grey
    }
}

#[cfg(test)]
mod publisher_tests {
    use super::*;

    /// Real engine fixture: one image must not be erased and enlarged after
    /// pagination. Kept opt-in because ordinary unit runs have no font/data tree.
    #[test]
    #[ignore = "needs INKHUB_TEST_FONTS and INKHUB_TEST_ENGINE_DATA"]
    fn publisher_single_image_geometry_survives_surface_draw() {
        let fonts = std::path::PathBuf::from(std::env::var("INKHUB_TEST_FONTS").unwrap());
        let data = std::path::PathBuf::from(std::env::var("INKHUB_TEST_ENGINE_DATA").unwrap());
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("inkhub-publisher-image-{}-{stamp}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("square.svg"), r#"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="60"><rect width="80" height="60" fill="black"/></svg>"#).unwrap();
        let path = dir.join("image.html");
        std::fs::write(&path, r#"<html><head><title>Publisher image size</title><style>body,p {margin:0;padding:0} img {width:40px;height:30px;margin-left:70px}</style></head><body><p><img src="square.svg"/></p></body></html>"#).unwrap();
        let mut engine = crengine::Engine::new(&fonts, &data).unwrap();
        engine.set_dpi(96).unwrap();
        engine.set_font_face("Gelasio", false).unwrap();
        engine.set_font_size(24).unwrap();
        engine.set_line_spacing(100).unwrap();
        engine.set_margins(20, 20, 20, 20).unwrap();
        engine.set_embedded_styles(true).unwrap();
        for (w, h) in [(600u32, 800u32), (800, 600)] {
            engine.set_page_size(w, h).unwrap();
            let mut doc = engine.open(&path).unwrap();
            doc.go_to_page(1).unwrap();
            let mut expected = vec![255; (w * h) as usize];
            doc.render_page(&mut expected, w as usize).unwrap();
            assert!(expected.iter().any(|p| *p < 128), "fixture must draw actual ink");
            let mut surface = Surface::new(w as usize, h as usize);
            let drawn = surface.draw(&mut doc).unwrap();
            assert_eq!(drawn.pictures().len(), 1, "exercise the old single-image enlargement route");
            assert_eq!(surface.grey(), expected.as_slice(), "publisher image geometry must survive unchanged");
        }
        drop(engine);
        std::fs::remove_file(&path).unwrap();
        std::fs::remove_file(dir.join("square.svg")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }
}
