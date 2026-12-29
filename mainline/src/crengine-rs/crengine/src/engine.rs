//! The engine: one per process, and it says so.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crengine_sys as sys;
use crengine_sys::View;

use crate::document::Document;
use crate::error::{Error, ErrorKind, Result};
use crate::text::{c_path, c_str};

/// True while an [`Engine`] exists.
///
/// crengine keeps its font manager and its hyphenation dictionary list in
/// process globals, which the shim's own README says in as many words: a
/// second engine would not be a second engine, it would be the same one with
/// two owners. `Send` and not `Sync` is not enough to prevent that on its own,
/// because two threads could each build one, so building the second is an
/// error and says why.
static ENGINE_ALIVE: AtomicBool = AtomicBool::new(false);

/// The claim on that flag, held for exactly as long as the engine is.
///
/// It is a field rather than a line in `Engine`'s own `Drop`, and the
/// difference matters: a type's `Drop` runs before its fields are dropped, so
/// releasing the flag there would open the slot while this engine's view was
/// still alive and about to call `ShutdownFontManager`. A second engine
/// starting in that window would be initialising the font manager while the
/// first was tearing it down. As a field declared after the view, it is
/// dropped after the view, which is the order the engine needs.
struct EngineSlot;

impl EngineSlot {
    fn claim() -> Result<EngineSlot> {
        if ENGINE_ALIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(Error::here(
                "Engine::new",
                ErrorKind::Busy,
                "an engine is already open in this process, and crengine's font manager and \
                 hyphenation dictionaries are process wide, so there can only be one",
            ));
        }
        Ok(EngineSlot)
    }
}

impl Drop for EngineSlot {
    fn drop(&mut self) {
        ENGINE_ALIVE.store(false, Ordering::Release);
    }
}

/// The typesetting engine, holding the fonts and the data it reads from disk.
///
/// It is `Send` and deliberately not `Sync`: it can be moved to the thread
/// that owns the reader, and it cannot be shared with another.
pub struct Engine {
    // Declaration order is drop order: the views go first, and the claim on
    // the process wide slot goes after them. See EngineSlot.
    view: View,
    /// The SECOND view, once a caller has asked for a second layout of the
    /// book the first has open (round 58c). See [`crate::Aside`].
    ///
    /// It is here, inside the engine, rather than a value of its own, and the
    /// reason is the borrow: a [`Document`] holds `&mut Engine` for as long as
    /// it lives, so nothing outside the engine can be held beside one. Kept
    /// here, the compiler still guarantees that the second view is dropped
    /// before the font manager is, which is the order the engine needs, and
    /// [`Document::swap_aside`] can trade the two over in one move.
    aside: Option<View>,
    // Never read, and the underscore says so: it is held for its Drop.
    _slot: EngineSlot,
    font_dir: PathBuf,
    data_dir: PathBuf,
    page_size: Option<(u32, u32)>,
    /// The page size the SECOND view was told, which is the other
    /// orientation's. Traded with `page_size` by [`Document::swap_aside`], so
    /// that whichever view is in front is the one `render_page` measures a
    /// caller's buffer against.
    aside_page_size: Option<(u32, u32)>,
    /// Where the document cache is and how big it may be, once
    /// [`Engine::set_cache_dir`] has said. `None` is an engine that parses
    /// every book on every open.
    cache: Option<(PathBuf, u32)>,
    /// How much node data a document may keep uncompressed, once
    /// [`Engine::set_storage_mb`] has said. `None` is the engine's own
    /// compiled in default.
    storage_mb: Option<u32>,
}

impl Engine {
    /// Start the engine, register every font in `font_dir`, and read the
    /// stylesheets and hyphenation patterns from `data_dir`.
    ///
    /// `data_dir` is the `share/crengine-ng` the engine's own build installs;
    /// [`crate::PREFIX`] is where this binary's copy of it was linked from.
    ///
    /// Fails with [`ErrorKind::Busy`] if an engine already exists in this
    /// process, with [`ErrorKind::Io`] if the font directory holds no font the
    /// engine will take or the data directory has no `hyph/` in it.
    pub fn new(font_dir: &Path, data_dir: &Path) -> Result<Engine> {
        // Claimed first, so two threads cannot both get past this line, and
        // released by its own Drop if anything below fails.
        let slot = EngineSlot::claim()?;
        let fonts = c_path("Engine::new", font_dir)?;
        let data = c_path("Engine::new", data_dir)?;

        let mut view = View::create()
            .map_err(|code| Error::shim("cre_create", code, sys::global_last_error()))?;

        let rc = view.set_font_dir(&fonts);
        check(&view, "cre_set_font_dir", rc)?;
        let rc = view.set_data_dir(&data);
        check(&view, "cre_set_data_dir", rc)?;

        Ok(Engine {
            view,
            aside: None,
            _slot: slot,
            font_dir: font_dir.to_path_buf(),
            data_dir: data_dir.to_path_buf(),
            page_size: None,
            aside_page_size: None,
            cache: None,
            storage_mb: None,
        })
    }

    /// The directory every registered font came from.
    pub fn font_dir(&self) -> &Path {
        &self.font_dir
    }

    /// Register the fonts in one MORE directory (round 45).
    ///
    /// The engine's font manager is cumulative: `cre_set_font_dir` registers
    /// the files at the top of the directory it is given and the files in
    /// every directory directly under it, and the faces it has already got
    /// stay. So a reader with fonts in more than one place hands each place
    /// over in turn, and [`Engine::new`]'s directory is simply the first of
    /// them.
    ///
    /// It exists for the owner's own fonts, which live on the card while the
    /// six the image ships live on p1, and which are walked to any depth: the
    /// caller hands over every directory its own walk found a font in, because
    /// the shim looks one level down and no further.
    ///
    /// A directory with no font the engine will take answers
    /// [`ErrorKind::Io`], which is not a failure worth stopping a reader for
    /// and is what a caller sweeping a folder tree should expect to see; the
    /// directory named by [`Engine::font_dir`] does not change, because that
    /// is where the reader's own six came from.
    pub fn add_font_dir(&mut self, dir: &Path) -> Result<()> {
        let path = c_path("Engine::add_font_dir", dir)?;
        let rc = self.view.set_font_dir(&path);
        check(&self.view, "cre_set_font_dir", rc)
    }

    /// The faces the engine consults, in order, for a glyph the body face
    /// lacks (round 78): every face registered out of a `fallback/`
    /// directory directly under a font root. Empty when no root had one.
    pub fn fallback_faces(&mut self) -> Result<Vec<String>> {
        let chain = crate::text::out_string("cre_fallback_faces", &mut self.view, |v, buf, needed| {
            v.fallback_faces(buf, needed)
        })?;
        Ok(chain.split(';').filter(|s| !s.is_empty()).map(str::to_string).collect())
    }

    /// The directory the stylesheets and hyphenation patterns came from.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Where the engine keeps the parsed DOM and the rendered layout between
    /// opens, and how many megabytes of the disk it may have for them.
    ///
    /// Without it every open parses and lays out the whole book. With it the
    /// second open of a book the engine has already seen reads a serialised
    /// document out of this directory instead. The entry is keyed by the
    /// book's file name, the CRC32 of its bytes and the engine's persistence
    /// flags, so a book replaced by another edition of the same name cannot be
    /// read out of the old one's cache.
    ///
    /// PROCESS WIDE, like the font directory and the hyphenation dictionaries,
    /// because crengine keeps the cache manager in one static. Call it before
    /// [`Engine::open`]: an open decides whether to look in the cache as it
    /// builds the document.
    ///
    /// The budget is a bound on the DIRECTORY and never on which books may be
    /// opened: the engine keeps its own index, most recently used first, and
    /// drops the entries past the budget from the far end of it.
    ///
    /// Fails with [`ErrorKind::Io`] when the directory cannot be made or its
    /// index cannot be written, which is a caller whose opens are all cold and
    /// not a caller who cannot read.
    pub fn set_cache_dir(&mut self, dir: &Path, megabytes: u32) -> Result<()> {
        const OP: &str = "cre_set_cache_dir";
        let path = c_path(OP, dir)?;
        let mb = to_c_int(OP, "cache budget in megabytes", megabytes)?;
        let rc = self.view.set_cache_dir(&path, mb);
        check(&self.view, OP, rc)?;
        self.cache = Some((dir.to_path_buf(), megabytes));
        Ok(())
    }

    /// The cache directory and its budget in megabytes, once one has been set.
    pub fn cache_dir(&self) -> Option<(&Path, u32)> {
        self.cache.as_ref().map(|(d, mb)| (d.as_path(), *mb))
    }

    /// How much of a document's node data the engine keeps UNCOMPRESSED, in
    /// megabytes (round 58b).
    ///
    /// The engine holds a document's text, its elements, their styles and
    /// their RENDER RECTS in four chunked stores that share one budget.
    /// Everything past it is compressed with zlib and, once a cache file
    /// exists, written out to it and read back on demand. Upstream that budget
    /// is a compile time constant of 10 MB; this build makes it a setting.
    ///
    /// WHY A READER MOVES IT: a relayout rewrites every element's render rect,
    /// so on a book whose rects do not fit the budget the render spends its
    /// time in the compressor rather than in the formatter.
    /// [`Document::storage_traffic`] is how that is seen rather than guessed.
    ///
    /// PROCESS WIDE, and read when a DOCUMENT IS CONSTRUCTED, so this must be
    /// called before [`Engine::open`] to affect the book being opened.
    pub fn set_storage_mb(&mut self, megabytes: u32) -> Result<()> {
        const OP: &str = "cre_set_storage_mb";
        let mb = to_c_int(OP, "node storage budget in megabytes", megabytes)?;
        let rc = self.view.set_storage_mb(mb);
        check(&self.view, OP, rc)?;
        self.storage_mb = Some(megabytes);
        Ok(())
    }

    /// The node storage budget in megabytes, once one has been set. `None` is
    /// the engine's own compiled in default.
    pub fn storage_mb(&self) -> Option<u32> {
        self.storage_mb
    }

    /// The page area in pixels: the whole render target, because the shim asks
    /// the engine for no header and no footer. Must be set before a book is
    /// opened.
    pub fn set_page_size(&mut self, width: u32, height: u32) -> Result<()> {
        const OP: &str = "cre_set_page_size";
        let w = to_c_int(OP, "width", width)?;
        let h = to_c_int(OP, "height", height)?;
        let rc = self.view.set_page_size(w, h);
        check(&self.view, OP, rc)?;
        self.page_size = Some((width, height));
        Ok(())
    }

    /// The page size, once one has been set. [`Document::render_page`] checks
    /// the caller's buffer against it.
    pub fn page_size(&self) -> Option<(u32, u32)> {
        self.page_size
    }

    /// The panel's dots per inch, which is what turns CSS lengths in mm, pt
    /// and in into pixels. The Libra 2's panel is 300.
    pub fn set_dpi(&mut self, dpi: u32) -> Result<()> {
        const OP: &str = "cre_set_dpi";
        let dpi = to_c_int(OP, "dpi", dpi)?;
        let rc = self.view.set_dpi(dpi);
        check(&self.view, OP, rc)
    }

    /// The face the book is set in, for example "Noto Serif".
    ///
    /// `override_book` is the whole of the difference between a fallback and a
    /// choice. False makes this the face the document falls back to WHERE IT
    /// NAMES NONE, so a book with its own `font-family` keeps it, which is
    /// what "Publisher Default" means. True makes it beat the book, the way
    /// stock's font chooser does, through one `!important` rule the shim
    /// appends to the base stylesheet.
    pub fn set_font_face(&mut self, face: &str, override_book: bool) -> Result<()> {
        const OP: &str = "cre_set_font_face";
        let face = c_str(OP, "font face", face)?;
        let rc = self.view.set_font_face(&face, override_book);
        check(&self.view, OP, rc)
    }

    /// Font size in pixels.
    pub fn set_font_size(&mut self, px: u32) -> Result<()> {
        const OP: &str = "cre_set_font_size";
        let px = to_c_int(OP, "font size", px)?;
        let rc = self.view.set_font_size(px);
        check(&self.view, OP, rc)
    }

    /// Line height as a percentage of the normal one. 100 is normal.
    pub fn set_line_spacing(&mut self, percent: u32) -> Result<()> {
        const OP: &str = "cre_set_line_spacing";
        let percent = to_c_int(OP, "line spacing", percent)?;
        let rc = self.view.set_line_spacing(percent);
        check(&self.view, OP, rc)
    }

    /// Page margins in pixels.
    pub fn set_margins(&mut self, left: u32, top: u32, right: u32, bottom: u32) -> Result<()> {
        const OP: &str = "cre_set_margins";
        let l = to_c_int(OP, "left margin", left)?;
        let t = to_c_int(OP, "top margin", top)?;
        let r = to_c_int(OP, "right margin", right)?;
        let b = to_c_int(OP, "bottom margin", bottom)?;
        let rc = self.view.set_margins(l, t, r, b);
        check(&self.view, OP, rc)
    }

    /// `Some(true)` justifies body text, `Some(false)` sets it flush left, and
    /// `None` puts the book's own alignment back.
    ///
    /// Three states because the reader's own control has three. Either
    /// `Some` OVERRIDES the book, the way stock's Left and Justified cells do;
    /// `None` appends no rule, which is stock's `Off` and the state a fresh
    /// engine is already in.
    pub fn set_justify(&mut self, on: Option<bool>) -> Result<()> {
        const OP: &str = "cre_set_justify";
        let rc = self.view.set_justify(on);
        check(&self.view, OP, rc)
    }

    /// True lets the document's own CSS apply, false ignores it.
    pub fn set_embedded_styles(&mut self, on: bool) -> Result<()> {
        const OP: &str = "cre_set_embedded_styles";
        let rc = self.view.set_embedded_styles(on);
        check(&self.view, OP, rc)
    }

    /// The base weight every glyph's weight is shifted by, 1 to 999.
    ///
    /// 400 is the engine's own, so a view that has never been told this and a
    /// view told 400 lay the same page out. It is the reader's Weight control
    /// in the Aa panel's Advanced sheet, and it is PROCESS WIDE: crengine
    /// keeps it in one static in its renderer.
    pub fn set_font_weight(&mut self, weight: u32) -> Result<()> {
        const OP: &str = "cre_set_font_weight";
        let weight = to_c_int(OP, "base weight", weight)?;
        let rc = self.view.set_font_weight(weight);
        check(&self.view, OP, rc)
    }

    /// Glyph gamma in HUNDREDTHS, 30 to 400, where 100 is 1.00 and no
    /// correction.
    ///
    /// Under 100 the page reads darker and over 100 it reads lighter, which is
    /// the sharpness half of the same Advanced control. Hundredths rather than
    /// an `f32` because no floating point crosses the C boundary anywhere else
    /// in this binding; the engine snaps the value to the nearest of its own
    /// 48 gamma levels. PROCESS WIDE, on the one font manager.
    pub fn set_font_gamma(&mut self, hundredths: u32) -> Result<()> {
        const OP: &str = "cre_set_font_gamma";
        let hundredths = to_c_int(OP, "gamma in hundredths", hundredths)?;
        let rc = self.view.set_font_gamma(hundredths);
        check(&self.view, OP, rc)
    }

    /// A BCP 47 style tag, for example "en-GB", or one of the three built in
    /// names "@none", "@algorithm", "@softhyphens". Longest match first, so
    /// "en-GB" never quietly becomes American.
    ///
    /// Fails with [`ErrorKind::NotFound`] when no pattern file matches, which
    /// the caller decides what to do about.
    pub fn set_hyphenation_language(&mut self, lang_tag: &str) -> Result<()> {
        const OP: &str = "cre_set_hyphenation_language";
        let tag = c_str(OP, "language tag", lang_tag)?;
        let rc = self.view.set_hyphenation_language(&tag);
        check(&self.view, OP, rc)
    }

    /// Open a book. The page size must be set first, and every typography
    /// setting made before this call is applied as the document is rendered.
    ///
    /// The [`Document`] borrows the engine for as long as it lives, so a book
    /// cannot outlive the engine that opened it and a second book cannot be
    /// opened while the first is still around. Both are compile errors rather
    /// than run time ones.
    pub fn open(&mut self, path: &Path) -> Result<Document<'_>> {
        const OP: &str = "cre_open_file";
        let file = c_path(OP, path)?;
        let rc = self.view.open_file(&file);
        check(&self.view, OP, rc)?;
        Ok(Document::new(self))
    }

    /// Decode a raster image without registering fonts or loading language data.
    /// The process-wide engine claim still protects the decoder's shared state.
    pub fn fit_raster(path: &Path, width: u32, height: u32) -> Result<Vec<u8>> {
        let _slot = EngineSlot::claim()?;
        // Locals drop in reverse order: destroy the view before releasing its claim.
        let mut view = View::create()
            .map_err(|code| Error::shim("cre_create", code, sys::global_last_error()))?;
        Self::fit_image_view(&mut view, path, width, height)
    }

    /// Fit an image on a white greyscale panel without opening a book.
    pub fn fit_image(&mut self, path: &Path, width: u32, height: u32) -> Result<Vec<u8>> {
        Self::fit_image_view(&mut self.view, path, width, height)
    }

    fn fit_image_view(view: &mut View, path: &Path, width: u32, height: u32) -> Result<Vec<u8>> {
        let path = c_path("cre_fit_image", path)?;
        let w = to_c_int("cre_fit_image", "width", width)?;
        let h = to_c_int("cre_fit_image", "height", height)?;
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Err(Error::here("cre_fit_image", ErrorKind::Arg, "invalid panel dimensions"));
        }
        let mut pixels = vec![255; width as usize * height as usize];
        let rc = view.fit_image(&path, &mut pixels, w, h);
        check(view, "cre_fit_image", rc)?; Ok(pixels)
    }

    pub(crate) fn view_mut(&mut self) -> &mut View {
        &mut self.view
    }

    pub(crate) fn view(&self) -> &View {
        &self.view
    }

    // ---- the second view (round 58c) -------------------------------------

    /// Is there a second view?
    pub(crate) fn has_aside(&self) -> bool {
        self.aside.is_some()
    }

    /// Build the second view and tell it where the engine's data is.
    ///
    /// **NO FONT DIRECTORY, AND THAT IS NOT AN OMISSION.** The engine's font
    /// manager is process wide and every face this engine was given is already
    /// in it, so a second registration would find nothing new: the manager
    /// refuses a face it already holds, `cre_set_font_dir` counts what it
    /// registered, and a directory that registers nothing is an error by that
    /// call's own contract. Measured on the device, 6 September 2026:
    /// "no usable font in /usr/share/fonts/reader or in any directory directly
    /// under it". The data directory IS per view, because it is where the
    /// format's own base stylesheet is read from when a book is opened.
    ///
    /// THE SECOND VIEW IS TOLD IT MAY NOT HAVE A CACHE FILE, and that is not a
    /// preference. The engine's document cache is keyed on the book's file
    /// name, its CRC and the persistence flags, so two documents of one book
    /// map to one cache file, and one document's render rects read back as the
    /// other's is the wrong words on the page. See `cre_set_document_cache`.
    pub(crate) fn start_aside(&mut self) -> Result<()> {
        if self.aside.is_some() {
            return Err(Error::here(
                "Engine::start_aside",
                ErrorKind::Busy,
                "there is already a second view in this engine",
            ));
        }
        let data = c_path("Engine::start_aside", &self.data_dir)?;
        let mut view = View::create()
            .map_err(|code| Error::shim("cre_create", code, sys::global_last_error()))?;
        let rc = view.set_data_dir(&data);
        check(&view, "cre_set_data_dir", rc)?;
        let rc = view.set_document_cache(false);
        check(&view, "cre_set_document_cache", rc)?;
        self.aside = Some(view);
        self.aside_page_size = None;
        Ok(())
    }

    /// Take the second view away, closing whatever it had open.
    pub(crate) fn drop_aside(&mut self) {
        self.aside = None;
        self.aside_page_size = None;
    }

    /// Trade the two views over, so the second becomes the one every
    /// [`Document`] call reaches.
    ///
    /// The page sizes go with them, because that is what `render_page`
    /// measures a caller's buffer against.
    pub(crate) fn swap_aside(&mut self) -> Result<()> {
        let Some(aside) = self.aside.take() else {
            return Err(Error::here(
                "Engine::swap_aside",
                ErrorKind::State,
                "there is no second view to trade places with",
            ));
        };
        let front = std::mem::replace(&mut self.view, aside);
        self.aside = Some(front);
        std::mem::swap(&mut self.page_size, &mut self.aside_page_size);
        Ok(())
    }

    pub(crate) fn aside_view_mut(&mut self) -> Result<&mut View> {
        match self.aside {
            Some(ref mut v) => Ok(v),
            None => Err(Error::here(
                "Engine::aside_view_mut",
                ErrorKind::State,
                "this engine has no second view",
            )),
        }
    }

    pub(crate) fn aside_view(&self) -> Result<&View> {
        match self.aside {
            Some(ref v) => Ok(v),
            None => Err(Error::here(
                "Engine::aside_view",
                ErrorKind::State,
                "this engine has no second view",
            )),
        }
    }

    pub(crate) fn set_aside_page_size(&mut self, width: u32, height: u32) {
        self.aside_page_size = Some((width, height));
    }

    pub(crate) fn aside_page_size(&self) -> Option<(u32, u32)> {
        self.aside_page_size
    }
}

impl fmt::Debug for Engine {
    /// Written out rather than derived: the view is an opaque C pointer and
    /// printing it tells nobody anything, while the three settings that decide
    /// what a page looks like are worth having in a test failure.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Engine")
            .field("font_dir", &self.font_dir)
            .field("data_dir", &self.data_dir)
            .field("page_size", &self.page_size)
            .field("cache", &self.cache)
            .finish()
    }
}

/// Turn a shim return code into a `Result`, taking the text off the view.
pub(crate) fn check(view: &View, op: &'static str, rc: i32) -> Result<()> {
    if rc == sys::CRE_OK {
        Ok(())
    } else {
        Err(Error::shim(op, rc, view.last_error()))
    }
}

/// A number this crate takes as `u32`, as the C int the shim takes.
pub(crate) fn to_c_int(op: &'static str, what: &str, value: u32) -> Result<i32> {
    i32::try_from(value).map_err(|_| {
        Error::here(
            op,
            ErrorKind::Arg,
            format!("the {what} is {value}, which does not fit the int the engine takes"),
        )
    })
}

/// A number the shim hands back as a C int, as the `u32` this crate returns.
pub(crate) fn to_u32(op: &'static str, what: &str, value: i32) -> Result<u32> {
    u32::try_from(value).map_err(|_| {
        Error::here(
            op,
            ErrorKind::Internal,
            format!("the engine answered {value} for the {what}, which cannot be negative"),
        )
    })
}
