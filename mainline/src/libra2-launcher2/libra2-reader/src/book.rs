//! The engine, set up for this panel, and the book open in it.
//!
//! Every typographic number the reader has is here, in one screenful, because
//! there is no settings page yet and this is where one will read them from
//! when there is. Each carries where it came from: this round is measured
//! against a photograph of stock's reading view, so a number that came from a
//! photograph says so and a number that is a placeholder says that instead.
//!
//! Nothing here draws. `libra2-reader/src/page.rs` takes what this renders and puts
//! it on the glass.

use std::path::{Path, PathBuf};

use crengine::{Engine, Position};

/// The CSS reference resolution, a ninety sixth of an inch per `px`; the
/// engine is handed the panel's own resolution ([`render_dpi`]) and scales
/// every absolute CSS length by the ratio of the two. Ruling of 18 September
/// 2026, in `libra2_ui::geom::CSS_DPI`'s own comment: round 57 had handed
/// the engine this 96 so that a CSS pixel was one dot, to match two stock
/// Kobo captures, and a textbook's 230 px chapter box came out an inch wide.
pub use crate::geom::CSS_DPI;
pub use crate::geom::PANEL_DPI;

// THE FONT SIZE AND THE LINE SPACING ARE NOT HERE ANY MORE, and that is
// reader round 5's own change to this file.
//
// Round 3 shipped 24 px and 100 %, and said in this very comment that 24 px is
// 2.0 mm and about 5.8 pt, smaller than any book anyone has ever set; round 4's
// guess list kept it as item 8 and said a photograph would settle it. The
// photographs settled it. Stock's own body cap measures 46 px in `fb-120401`
// and its baselines are 140 px apart, which is a 65 px face on a 169 % leading
// - `libra2-ui/src/typography.rs`'s SIZE_BASE_STEP and SPACING_BASE_STEP, with
// the arithmetic beside each. So both numbers live with the rest of the
// typography now, where the Aa panel can move them, and this file hands the
// engine whatever that record resolves to.
//
// `LIBRA2_READER_FONT_PX` is still here and still overrides the lot, because
// the bench still wants to put two sizes side by side without a rebuild.

// THE MARGINS ARE THE CHROME'S NOW, and they are measured rather than chosen.
//
// Round 3 had a side margin of 126 - a tenth of the width, off a photograph -
// and 64 top and bottom, which was the brief's placeholder for "keep the first
// line off the bezel until there is chrome to measure". Round 4 measured it:
// `fb-114501` and `fb-114418` are the same page of the same book with the bars
// up and away, and their body ink is identical to the pixel, x 96 to 1172 and
// rows 256 to 1317 with the block's hairline at 1344. So the page box is the
// same in both states and the four margins that produce it are
// `libra2-ui/src/geom.rs`'s, which is also where the bars are laid out from - one
// table, so the engine's page and the chrome's pockets cannot drift apart.
//
// They are re-exported here rather than restated, because this is the file
// that hands them to the engine and the file a reader looks in for "every
// typographic number the reader has".
//
// ROUND 56 TOOK TWO OF THEM OUT OF THE ARITHMETIC AND LEFT THEM IN THE TABLE.
// The top and the foot the engine is handed now come from `Geom::box_head` and
// `Geom::box_foot`, because the two bands and the Margins sheet move them; the
// constants they are built from are still the numbers this file is asked
// about, so they are still re-exported here and the compiler is told that a
// name in a table is not an unused import.
#[allow(unused_imports)]
pub use crate::geom::{
    Bands, Geom, Vertical, BAND_CLEARANCE, ENGINE_MARGIN_TOP, FIRST_LINE_LEAD, MARGIN_BOTTOM,
    MARGIN_LEFT, MARGIN_RIGHT, MARGIN_TOP,
};

/// The hyphenation dictionary asked for by name.
///
/// en-GB rather than en-US, and the difference is not cosmetic: they are
/// different pattern files with different break points, `hyph-en-gb.pattern`
/// is 237,878 bytes against en-US's 138,380, and having a real British one is
/// among the reasons crengine-ng was chosen (`docs/reader/round-1-engine.md`).
/// The image ships both. A book that declares its own language does not change
/// this yet; that is a settings-page decision and there is no settings page.
pub const HYPHENATION: &str = "en-GB";

/// Where the reading faces are.
///
/// The six open faces reader round 10 put on the image, one directory per
/// family under this root: Gelasio, Literata, Cabin, ZillaSlab, SourceSerif4
/// and CrimsonPro, each with its four static faces and its own licence beside
/// them (`docs/reader/round-10-fonts.md`).
///
/// ONE CALL FOR THE WHOLE TREE, which is round 10's change to the shim.
/// `cre_set_font_dir` used to register only the files at the top of the
/// directory it was given, so a root of family directories registered nothing
/// at all and a reader had to call it once per family. It now walks one level
/// as well, and `libra2-reader/src/fonts.rs`'s `walk` follows the same rule on this
/// side, so what the panel offers and what the engine holds are read off the
/// same tree by the same rule.
///
/// Round 3 to round 9 read KOReader's own tree instead, and a bench still can:
/// `LIBRA2_READER_FONTS` overrides this, and a directory of files at the top
/// is what one level of a walk finds first, so
/// `/apps/koreader/koreader/fonts/noto` works exactly as it did.
pub const FONT_DIR: &str = "/usr/share/fonts/reader";

/// Where the OWNER'S own fonts are (round 45).
///
/// `/mnt/onboard/fonts/`, at the top of the card, which is where KOReader
/// already reads a reader's own fonts from. One folder serves both readers, and
/// a person who has been dropping fonts there for KOReader has nothing to move.
///
/// It is read RECURSIVELY and the shipped tree is not, which is not an
/// inconsistency: the shipped tree is one this project laid out, one directory
/// per family, and the card is a folder a person puts things in. See
/// `libra2-reader/src/fonts.rs`.
///
/// The installer puts the device's own Kobo fonts under `kobo/` inside it,
/// off the stock partition, before the flash takes that partition away. They
/// are the owner's, licensed with the device, and nothing is redistributed by
/// moving them from one partition of that device to another.
pub const CARD_FONT_DIR: &str = "/mnt/onboard/fonts";

/// Where the answer to "what is on the card" is remembered between runs.
///
/// Under `LIBRA2_STATE_DIR`, which is cache and is on p1, for the document
/// cache's own reason: it is a file that can always be made again by opening
/// every font on the card, and the whole point of it is not having to.
pub const CARD_FONT_MANIFEST: &str = "fonts.manifest";

/// How many megabytes of p1 the engine's document cache may have (round 38).
///
/// 48, and the derivation is the partition rather than a preference. p1 has
/// 110 MB free with the reader, the launcher, the fonts and the dictionary on
/// it, and this is the only thing in the system that grows without a reader
/// asking it to, so it may have a little under half of what is left and not
/// more. What that buys, from the shim test's own measurement: the fixture
/// book is 109,372 bytes and its cache entry is 72,704, so an entry runs at
/// about two thirds of the book. 48 MB is therefore something like seventy
/// ordinary novels, which is a card's worth on a device with one reader.
///
/// It is a BOUND ON THE DIRECTORY and never a bound on which books may be
/// opened: crengine keeps its own index, most recently used first, and drops
/// the entries past the budget from the far end of it. A reader with three
/// hundred books does not get told they have too many; the seventy they have
/// touched most recently open fast and the rest open as they always did.
///
/// KOReader over the same engine uses 64 MB and puts it under the user's own
/// data directory, which on this device is the card
/// (`frontend/document/credocument.lua`, `CreDocument.cacheInit`). The lower
/// number here is the partition, and the different place is `docs/apps.md`
/// section 4's cache rule.
pub const CACHE_BUDGET_MB: u32 = 48;

/// How much of a book's nodes, styles and RENDER RECTS the engine keeps
/// uncompressed while it is open, in megabytes (round 58b).
///
/// THIS IS THE RELAYOUT'S OWN NUMBER. The engine holds a document's text, its
/// elements, their styles and their render rects in four chunked stores that
/// share one budget: 25, 45, 45 and 10 percent of it. Everything past that is
/// compressed with zlib and, once a cache file exists, written into it and
/// read back on demand. A relayout rewrites EVERY element's render rect, so on
/// a book whose rects do not fit, the render stops being a formatter and
/// becomes a compressor.
///
/// The engine's own compiled in default is 10 MB, which round 58b measured on
/// this device: `docs/reader/round-58b-the-relayout.md` carries the table.
///
/// It is a bound and not an allocation: the stores hold what the book needs
/// and no more, so a short book costs what a short book costs whatever this
/// says. What the number buys is that a long book's rects stay in RAM for as
/// long as it is open.
///
/// `LIBRA2_READER_STORAGE_MB` overrides it, which is how the round's own
/// measuring run took the same book at two budgets in one build.
pub const STORAGE_MB: u32 = 10;

/// Where the engine's own stylesheets and hyphenation patterns are.
///
/// `share/crengine-ng` as the engine installs it, put on the image by
/// `scripts/in-container/build-p1-image.sh` out of `out/crengine/`.
pub const DATA_DIR: &str = "/usr/share/crengine-ng";

/// Everything the engine is told before a book is opened.
pub struct Settings {
    pub font_dir: PathBuf,
    pub data_dir: PathBuf,
    /// Where the engine keeps the parsed DOM and the laid out pages between
    /// opens (round 38). Under `LIBRA2_STATE_DIR`, which is cache and is on
    /// p1. `None` turns the cache off, which is what every build before round
    /// 38 was: every open parses and lays out the whole book.
    pub cache_dir: Option<PathBuf>,
    /// The card's own font folder, read recursively (round 45).
    pub card_font_dir: PathBuf,
    /// The family name, chosen by reading both font directories. See
    /// `libra2-reader/src/fonts.rs`. This is the face `Publisher Default` means, and
    /// it is Georgia when the owner's own Georgia is on the card.
    pub face: String,
    /// Every family the two directories carry, the shipped ones first, which
    /// is the font list.
    pub faces: Vec<String>,
    /// Every directory on the card that holds a font, so the engine can be
    /// handed each of them: it registers a directory and one level under it,
    /// and the card is walked to any depth.
    pub card_dirs: Vec<PathBuf>,
    /// The bench's override, when `LIBRA2_READER_FONT_PX` is set. `None` is
    /// the ordinary case and means the typography record decides.
    pub font_px_override: Option<u32>,
    /// How much node data the engine may keep uncompressed, in megabytes.
    /// [`STORAGE_MB`] unless `LIBRA2_READER_STORAGE_MB` says otherwise.
    pub storage_mb: u32,
    pub width: u32,
    pub height: u32,
}

impl Settings {
    /// These settings with the document cache off, for a run that opens a
    /// book ANOTHER PROCESS may be reading.
    ///
    /// The engine's document cache is one file per book and nothing locks
    /// it. A reader that opened the book out of that file keeps only part of
    /// the document in memory and reads the rest back from the file as it
    /// needs it, which a re-layout does for the whole book. A second process
    /// that opens the same book with the same cache, and then closes, writes
    /// the file again on the way out, and the first reader's next read back
    /// finds blocks that are not where it left them: "restoreFromCache()
    /// failed for chunk", and the engine ends the process with exit code
    /// 111. Bench, 7 September 2026: the launcher's cover job for The Wealth
    /// of Nations ran under the reader it had just pre-opened on the same
    /// book, and the first Justification tap in that reader went to Home.
    /// Reproduced natively in the same order. The one-shot jobs (a cover, a
    /// word count) parse instead, which costs them seconds at nice 19 and
    /// costs the reader nothing.
    pub fn without_document_cache(mut self) -> Settings {
        self.cache_dir = None;
        self
    }

    /// Read the environment and the font directory, and settle every number.
    ///
    /// Fails with a sentence when the font directory holds nothing this reader
    /// can name a family in, because the alternative is a page set in whatever
    /// the engine fell back to, which nobody chose and nobody can explain.
    pub fn read(width: u32, height: u32) -> Result<Settings, String> {
        let font_dir = env_path("LIBRA2_READER_FONTS", FONT_DIR);
        let data_dir = env_path("LIBRA2_READER_DATA", DATA_DIR);
        // THE CACHE FOLLOWS THE STATE DIRECTORY and is not an environment
        // variable of its own, so a bench that moves the reader's state with
        // `LIBRA2_READER_STATE_DIR` moves the cache with it and cannot end up
        // measuring one run's warm open against another run's cache.
        // `LIBRA2_READER_NO_CACHE=1` turns it off, which is the only way to
        // take a cold number on a device that has already read the book.
        let cache_dir = match std::env::var_os("LIBRA2_READER_NO_CACHE") {
            Some(v) if v == "1" => None,
            _ => Some(crate::store::doc_cache_dir(&crate::store::state_dir())),
        };

        // ONE LEVEL, which is what the shim registers. See fonts::walk.
        let names = crate::fonts::walk(&font_dir)?;

        // AND THE CARD, RECURSIVELY (round 45). Every `.ttf`, `.otf` and
        // `.ttc` under `/mnt/onboard/fonts/`, each FACE named by the family
        // its own name table declares, leaning on a manifest of paths and
        // sizes so a card with fifty fonts does not cost fifty opens per book.
        // A collection is one file and several faces, which is what the faces
        // a Kobo came with turn out to be (round 45b).
        //
        // A card with no font folder is the ordinary case and is silent. A
        // file that will not parse is skipped, said once here, and remembered
        // as unreadable in the manifest, which is what keeps it to once.
        let card_font_dir = env_path("LIBRA2_READER_CARD_FONTS", CARD_FONT_DIR);
        let manifest_path = crate::store::state_dir().join(CARD_FONT_MANIFEST);
        let was = std::fs::read_to_string(&manifest_path).unwrap_or_default();
        let card = crate::fonts::scan_card(&card_font_dir, &was);
        for line in &card.refused {
            say!(
                "libra2-reader: {line}. That file is not offered as a face; every other font \
                 on the card is unaffected."
            );
        }
        if !card.families.is_empty() || !was.is_empty() {
            say!(
                "libra2-reader: {} family(ies) on the card under {}, {} file(s) opened and {} \
                 remembered",
                card.families.len(),
                card_font_dir.display(),
                card.opened,
                card.remembered
            );
        }
        if card.manifest != was {
            if let Some(parent) = manifest_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Err(e) = std::fs::write(&manifest_path, &card.manifest) {
                // NOT A FAILURE. The manifest is a cache: without it every
                // font on the card is opened on every start, which is slower
                // and is not wrong.
                say!(
                    "libra2-reader: cannot write {}: {e}. The fonts on the card will be read \
                     again on the next start.",
                    manifest_path.display()
                );
            }
        }

        let face = crate::fonts::pick_offered(&names, &card.families).ok_or_else(|| {
            format!(
                "{} holds no font this reader knows the family name of, at the top of it or in \
                 any directory directly under it, and {} holds none either ({} files, {} of \
                 them fonts the engine would register). See src/reader/fonts.rs for the \
                 families it knows.",
                font_dir.display(),
                card_font_dir.display(),
                names.len(),
                names.iter().filter(|n| crate::fonts::is_font_file(n)).count()
            )
        })?;

        let faces = crate::fonts::offered(&names, &card.families);

        let font_px_override = match std::env::var("LIBRA2_READER_FONT_PX") {
            Ok(text) => {
                let px = text.trim().parse::<u32>().map_err(|_| {
                    format!("LIBRA2_READER_FONT_PX is {text:?}, which is not a number of pixels")
                })?;
                if px == 0 {
                    return Err("LIBRA2_READER_FONT_PX is 0, which is not a font size".to_string());
                }
                Some(px)
            }
            Err(_) => None,
        };

        // THE RELAYOUT'S OWN BUDGET, and the one thing on this device that is
        // measured in megabytes of RAM rather than in pixels. See STORAGE_MB.
        let storage_mb = match std::env::var("LIBRA2_READER_STORAGE_MB") {
            Ok(text) => {
                let mb = text.trim().parse::<u32>().map_err(|_| {
                    format!(
                        "LIBRA2_READER_STORAGE_MB is {text:?}, which is not a number of megabytes"
                    )
                })?;
                if mb == 0 {
                    return Err(
                        "LIBRA2_READER_STORAGE_MB is 0, which is not a storage budget".to_string()
                    );
                }
                mb
            }
            Err(_) => STORAGE_MB,
        };

        Ok(Settings {
            font_dir,
            card_font_dir,
            data_dir,
            cache_dir,
            face,
            faces,
            card_dirs: card.dirs,
            font_px_override,
            storage_mb,
            width,
            height,
        })
    }
}

fn env_path(name: &str, default: &str) -> PathBuf {
    match std::env::var_os(name) {
        Some(value) if !value.is_empty() => PathBuf::from(value),
        _ => PathBuf::from(default),
    }
}

/// Start the engine and tell it everything above.
///
/// The engine is returned rather than a document, because a `Document` borrows
/// its `Engine` for as long as it lives: the two have to be locals of the same
/// scope, and that scope is the reader's `run`.
pub fn start(s: &Settings) -> Result<Engine, String> {
    crate::svg::install(&s.font_dir);
    let mut engine = Engine::new(&s.font_dir, &s.data_dir).map_err(|e| {
        format!(
            "the engine would not start with fonts from {} and data from {}: {e}",
            s.font_dir.display(),
            s.data_dir.display()
        )
    })?;

    // AND THE OWNER'S OWN FONTS, off the card (round 45). One call per
    // directory the walk found a font in, because the engine registers a
    // directory and one level under it and the card is walked to any depth.
    // The faces are cumulative, so each call adds to what the first one
    // registered.
    //
    // A DIRECTORY THAT REGISTERS NOTHING IS SAID AND NOT FATAL. The engine
    // answers "no usable font" for a folder whose files it would not take, and
    // a reader with one broken font on their card must still get their book.
    for dir in &s.card_dirs {
        match engine.add_font_dir(dir) {
            Ok(()) => say!("libra2-reader: fonts from {} are registered", dir.display()),
            Err(e) => say!(
                "libra2-reader: the engine took no font from {}: {e}. Every other font on \
                 this device is unaffected.",
                dir.display()
            ),
        }
    }

    // AND THE CHAIN FOR THE SCRIPTS NO BODY FACE CARRIES (round 78), said
    // once so a page of question marks can be read against what the engine
    // actually holds. A device with no fallback/ under its font root says
    // that too, because that is the state build 629 shipped in.
    match engine.fallback_faces() {
        Ok(faces) if faces.is_empty() => say!(
            "libra2-reader: no fallback faces: a glyph the body face lacks is drawn as a \
             question mark (no {}/ under {})",
            crate::fonts::FALLBACK_DIR,
            s.font_dir.display()
        ),
        Ok(faces) => say!(
            "libra2-reader: {} fallback face(s) for glyphs the body face lacks: {}",
            faces.len(),
            faces.join("; ")
        ),
        Err(e) => say!("libra2-reader: the fallback chain could not be read: {e}"),
    }

    // The page area is the WHOLE panel: the shim asks the engine for no header
    // and no footer, so every pixel of this is page, and the margins below are
    // inside it. The chrome draws over the pockets the margins leave, which is
    // why the four of them are the ones geom.rs measured off the frames.
    let say = |what: &str, e: crengine::Error| format!("the engine refused {what}: {e}");
    engine.set_page_size(s.width, s.height).map_err(|e| say("the page size", e))?;
    engine.set_dpi(render_dpi()).map_err(|e| say("the resolution", e))?;
    // EMBEDDED STYLES ON, and it is the foundation of the whole override
    // policy rather than a setting: with the book's own CSS applied, a control
    // the reader has not touched leaves the publisher's own value standing.
    // See `libra2-ui/src/typography.rs`.
    engine.set_embedded_styles(true).map_err(|e| say("the book's own styles", e))?;

    // THE NODE STORAGE'S BUDGET, BEFORE THE OPEN AND ONLY BEFORE IT (round
    // 58b). The engine reads it when it CONSTRUCTS a document, so a budget set
    // after `Engine::open` would take effect on the next book and not on this
    // one, which is the document cache's rule below for the same reason.
    //
    // Loud and not fatal: an engine that refuses the number goes on with its
    // own 10 MB, which is what every build before this round had, and the only
    // thing that costs is the relayout on the longest books.
    if let Err(e) = engine.set_storage_mb(s.storage_mb) {
        say!(
            "libra2-reader: the engine would not take a {} MB node storage budget: {e}. It \
             keeps its own, so a long book pays the compressor on every relayout.",
            s.storage_mb
        );
    } else {
        say!(
            "libra2-reader: the engine keeps {} MB of nodes, styles and render rects \
             uncompressed while a book is open",
            s.storage_mb
        );
    }

    // THE DOCUMENT CACHE, BEFORE THE OPEN AND ONLY BEFORE IT (round 38). The
    // engine decides whether to look in the cache as it builds the document,
    // so a cache turned on after `Engine::open` would take effect on the next
    // book and not on this one.
    //
    // Loud and not fatal, exactly like the hyphenation below: a device whose
    // p1 will not take the directory is a device where every open is a cold
    // one, which is what every build before this round did on purpose.
    if let Some(dir) = &s.cache_dir {
        // Made here rather than left to the engine, so that a failure says
        // which directory and why rather than arriving as the engine's own
        // "could not open a document cache".
        if let Err(e) = std::fs::create_dir_all(dir) {
            say!(
                "libra2-reader: cannot make {}: {e}. Every open of every book parses and \
                 lays the whole thing out.",
                dir.display()
            );
        } else if let Err(e) = engine.set_cache_dir(dir, CACHE_BUDGET_MB) {
            say!(
                "libra2-reader: the engine would not use {} as a document cache: {e}. Every \
                 open of every book parses and lays the whole thing out.",
                dir.display()
            );
        } else {
            say!(
                "libra2-reader: the document cache is {} with a {CACHE_BUDGET_MB} MB budget, \
                 so a book this device has already opened is read back rather than parsed",
                dir.display()
            );
        }
    } else {
        say!(
            "libra2-reader: the document cache is off for this run{}, so this open parses and \
             lays the whole book out",
            if std::env::var_os("LIBRA2_READER_NO_CACHE").is_some() {
                " (LIBRA2_READER_NO_CACHE is set)"
            } else {
                " (a job that must not write under a reader)"
            }
        );
    }

    // Loud and not fatal, and it is the only setting here that is allowed to
    // fail: a book with no hyphenation is a book with worse line breaks, and a
    // reader who cannot open it at all is worse than that.
    if let Err(e) = engine.set_hyphenation_language(HYPHENATION) {
        say!(
            "libra2-reader: no {HYPHENATION} hyphenation dictionary in {}: {e}. The book \
             opens without hyphenation.",
            s.data_dir.display()
        );
    }

    Ok(engine)
}

/// Everything the typography record decides, handed to the engine.
///
/// FIVE SETTERS ALWAYS AND TWO SOMETIMES, and which is which is the whole
/// override policy in one function. The face, the size, the leading, the page
/// box and the alignment always go, because each of those five has a value the
/// engine has to be given: the first four have no "unset" at all, and the
/// fifth has one but it has to be ASKED FOR, which is reader round 6's fix. A
/// reader who chose Left and then chose Off used to keep Left, because round 5
/// simply skipped the call; now `Off` is a call that says "put the book's own
/// back". Weight and gamma still go only when the reader has moved them,
/// because the engine's own values are the right answer for an untouched
/// control and there is nothing to say.
///
/// The face carries `a.face_chosen` with it, which is the difference between a
/// fallback and an override, and `libra2-ui/src/typography.rs`'s own table says
/// the same thing control by control.
pub fn apply<T: Typeset>(
    engine: &mut T,
    a: &crate::typography::Applied,
    px_override: Option<u32>,
    w: usize,
    h: usize,
    bands: Bands,
) -> Result<(), String> {
    let say = |what: &str, e: crengine::Error| format!("the engine refused {what}: {e}");
    engine.face(&a.face, a.face_chosen).map_err(|e| say("the face", e))?;
    engine
        .size(font_pixels(a.font_px, px_override))
        .map_err(|e| say("the font size", e))?;
    engine.spacing(a.spacing_percent).map_err(|e| say("the line spacing", e))?;
    let (l, t, r, b) = page_box(a.margin_extra, a.vertical, bands, w, h);
    engine.margins(l, t, r, b).map_err(|e| say("the margins", e))?;
    engine.justify(a.justify).map_err(|e| say("justification", e))?;
    if let Some((weight, gamma)) = a.weight {
        engine.weight(weight).map_err(|e| say("the base weight", e))?;
        engine.gamma(gamma).map_err(|e| say("the glyph gamma", e))?;
    }
    Ok(())
}

/// Typography steps use Kobo's 300 DPI reference. Preserve their physical
/// size on the measured 226 DPI reMarkable panel. A bench pixel override is
/// already in native pixels and must not be scaled a second time.
pub fn font_pixels(reference_px: u32, override_px: Option<u32>) -> u32 {
    font_pixels_at_dpi(reference_px, override_px, panel_dpi())
}

pub fn panel_dpi() -> u32 {
    libra2_ui::platform::current().map_or(PANEL_DPI, |p| p.display.dpi)
}

/// What the engine is handed as its render DPI: the panel's own, so that a
/// CSS `px` is a ninety sixth of an inch on every board (see [`CSS_DPI`]).
pub fn render_dpi() -> u32 {
    panel_dpi()
}

fn font_pixels_at_dpi(reference_px: u32, override_px: Option<u32>, dpi: u32) -> u32 {
    override_px.unwrap_or_else(|| {
        ((u64::from(reference_px) * u64::from(dpi) + u64::from(PANEL_DPI / 2))
            / u64::from(PANEL_DPI)).clamp(1, u64::from(u32::MAX)) as u32
    })
}

/// The seven setters [`apply`] needs, on either side of the open.
///
/// A TRAIT AND NOT TWO COPIES, and the reason is a measurement rather than
/// tidiness. Every setting has to be in place BEFORE `cre_open_file`, because
/// the shim records what it is told on the handle and applies the whole set as
/// the document is built (its README's first decision). Applying afterwards
/// would lay a 501 page book out twice on every open. But the same seven have
/// to reach a LIVE document as well, because that is what the Aa panel does,
/// and `Document` borrows its `Engine` so the two cannot be one value. The
/// two sets of methods are identical; this is the one line that says so.
pub trait Typeset {
    /// The face, and whether it is a CHOICE rather than the family the book
    /// falls back to where it names none. See `crengine_shim.h`.
    fn face(&mut self, f: &str, override_book: bool) -> crengine::Result<()>;
    fn size(&mut self, px: u32) -> crengine::Result<()>;
    fn spacing(&mut self, percent: u32) -> crengine::Result<()>;
    fn margins(&mut self, l: u32, t: u32, r: u32, b: u32) -> crengine::Result<()>;
    /// `None` is the shim's third value: append no `text-align` rule and let
    /// the publisher's alignment stand.
    fn justify(&mut self, on: Option<bool>) -> crengine::Result<()>;
    fn weight(&mut self, weight: u32) -> crengine::Result<()>;
    fn gamma(&mut self, hundredths: u32) -> crengine::Result<()>;
}

macro_rules! typeset_for {
    ($t:ty) => {
        impl Typeset for $t {
            fn face(&mut self, f: &str, override_book: bool) -> crengine::Result<()> {
                self.set_font_face(f, override_book)
            }
            fn size(&mut self, px: u32) -> crengine::Result<()> {
                self.set_font_size(px)
            }
            fn spacing(&mut self, percent: u32) -> crengine::Result<()> {
                self.set_line_spacing(percent)
            }
            fn margins(&mut self, l: u32, t: u32, r: u32, b: u32) -> crengine::Result<()> {
                self.set_margins(l, t, r, b)
            }
            fn justify(&mut self, on: Option<bool>) -> crengine::Result<()> {
                self.set_justify(on)
            }
            fn weight(&mut self, weight: u32) -> crengine::Result<()> {
                self.set_font_weight(weight)
            }
            fn gamma(&mut self, hundredths: u32) -> crengine::Result<()> {
                self.set_font_gamma(hundredths)
            }
        }
    };
}

typeset_for!(crengine::Engine);
typeset_for!(crengine::Document<'_>);
// ROUND 58c: AND THE SECOND LAYOUT OF THE BOOK, which is the third value with
// the same seven setters on it. It is the trait's whole argument again: the
// second document has to be given exactly what the first was given, because
// two layouts of one book that were typeset differently would show a reader
// two different books when they turned the device.
typeset_for!(crengine::Aside<'_>);

/// The four margins the engine is handed: round 4's measured page box with the
/// Margins slider's own inset on the two SIDES, and round 56's own top and
/// foot.
///
/// THE MARGINS SLIDER STILL MOVES THE SIDES ONLY, and that is not a
/// simplification: stock's own control moves the sides, which is what the
/// frames show. What moves the top and the bottom is the two BANDS and the
/// Margins sheet's own choice, and both of those move the chrome's pockets
/// with them, so nothing is ever drawn over anything. `libra2-ui/src/geom.rs`'s
/// `Geom::box_head` and `Geom::box_foot` are the whole of that rule and this
/// hands their answer over as insets.
///
/// Clamped so a side margin can never eat the page: a quarter of the surface
/// each way is the floor, and the slider cannot reach it anyway.
pub fn page_box(
    extra: i32,
    vertical: Vertical,
    bands: Bands,
    w: usize,
    h: usize,
) -> (u32, u32, u32, u32) {
    let cap = (w / 4) as i32;
    let left = (MARGIN_LEFT as i32 + extra).clamp(0, cap) as u32;
    let right = (MARGIN_RIGHT as i32 + extra).clamp(0, cap) as u32;
    let g = Geom::new(w, h);
    // THE TOP IS THE BOX'S HEAD AND NOT ITS FIRST INK, which is reader round
    // 10's change and the one line in this file that says why the two numbers
    // exist: 256 is where stock's first ascender is and 221 is where an engine
    // has to be told the page starts for its first ascender to land there.
    // `libra2-ui/src/geom.rs` carries the measurement.
    let top = g.box_head(bands, vertical) as u32;
    let bottom = h.saturating_sub(g.box_foot(bands, vertical)) as u32;
    (left, top, right, bottom)
}

/// Where to open at: the saved position for this book, or nothing.
///
/// A position that no longer resolves is REPORTED and then dropped. It is the
/// ordinary consequence of a book being replaced on the card by a different
/// edition with the same file name, and the reader should open at the
/// beginning rather than refuse.
pub fn restore(doc: &mut crengine::Document<'_>, book: &Path) -> bool {
    let Some(saved) = crate::store::load(book) else { return false };
    let position = Position::new(saved);
    match doc.go_to_position(&position) {
        Ok(()) => true,
        Err(e) => {
            say!(
                "libra2-reader: the saved position no longer resolves in {}: {e}. Opening at \
                 the beginning.",
                book.display()
            );
            false
        }
    }
}

/// Keep where we are, whether the bars were up, and what this book's last
/// relayout cost, for the next open.
///
/// `bars` goes in the same file for reader round 9's reason: it is this BOOK's
/// state and not the device's, and the position file is the only thing this
/// reader keeps per book that is written on every close.
///
/// `relayout_ms` is round 58b's, and it is in the same file for the same
/// reason: a quarter turn costs whatever the engine takes to lay THIS book out
/// again, and the reader decides how many frames a turn is worth from it. It
/// rides along here rather than being written when it is measured, because
/// this file's modification time is what round 30 compares between devices,
/// and a write on every turn would make a reader who rotated their device look
/// like a reader who had read on. `None` is a book that has not been turned
/// since it was opened, and it leaves whatever the file already had.
pub fn remember(
    doc: &mut crengine::Document<'_>,
    book: &Path,
    bars: bool,
    relayout_ms: Option<u128>,
) {
    // A session that turned nothing must not erase what an earlier one
    // measured: the cost of a relayout does not stop being true because this
    // reader did not turn the device today.
    let relayout_ms = relayout_ms.or_else(|| crate::store::load_relayout(book));
    match doc.position() {
        Ok(position) => crate::store::save(book, position.as_str(), bars, relayout_ms),
        Err(e) => say!(
            "libra2-reader: the engine would not say where we are ({e}), so this page is not \
             being remembered."
        ),
    }
}

/// Open a SECOND document of this book, laid out for the other surface, and
/// hand back what it laid out to (round 58c).
///
/// # What it costs and why it is worth it
///
/// A parse and a full layout: about four seconds on the largest book on this
/// card, measured on the device. It buys every quarter turn of that book
/// afterwards, in both directions, for the life of the session: the reader
/// swaps the two documents over, puts the position back and renders one page,
/// which is a page turn rather than a two and a half second reflow.
///
/// **IT PARSES RATHER THAN READING THE CACHE**, and that is not an oversight:
/// the engine's document cache is one file per book, keyed on the book and not
/// on the page size, so the front document owns it and the second is given
/// none at all. `mainline/src/crengine-rs/crengine/src/aside.rs` carries the
/// whole of that reasoning.
///
/// **IT RUNS ON THE CALLER'S THREAD.** crengine's font manager and hyphenation
/// dictionaries are process wide and are not guarded for concurrent use, which
/// the shim says at the top of `crengine_shim.cpp`, so there is no thread to
/// put this on. The caller chooses the moment instead: `turn::Other` and
/// `turn::SECOND_LAYOUT_IDLE_MS`.
pub fn open_aside(
    doc: &mut crengine::Document<'_>,
    book: &Path,
    a: &crate::typography::Applied,
    px_override: Option<u32>,
    bands: Bands,
    w: usize,
    h: usize,
) -> Result<usize, String> {
    let mut aside = doc.start_aside().map_err(|e| {
        format!("the engine would not open a second layout of {}: {e}", book.display())
    })?;
    let say = |what: &str, e: crengine::Error| format!("the second layout refused {what}: {e}");
    // THE PAGE SIZE AND THE DPI BEFORE THE OPEN, exactly as `start` does for
    // the first document: the shim records what it is told and applies the
    // whole set as the document is built, so a setting made afterwards would
    // lay a long book out twice.
    aside.set_page_size(w as u32, h as u32).map_err(|e| say("the page size", e))?;
    aside.set_dpi(render_dpi()).map_err(|e| say("the resolution", e))?;
    aside.set_embedded_styles(true).map_err(|e| say("the book's own styles", e))?;
    apply(&mut aside, a, px_override, w, h, bands)?;
    aside
        .open(book)
        .map_err(|e| format!("{} would not open a second time: {e}", book.display()))?;
    let pages = aside
        .page_count()
        .map_err(|e| format!("the second layout of {} laid out to nothing: {e}", book.display()))?;
    Ok(pages as usize)
}

/// Lay the second document out again, for `w` by `h` and for the settings now
/// in force, and hand back its page count (round 58c).
///
/// This is what a setting change owes the second document, and what a turn
/// that could NOT swap owes it: either way the layout it holds is not the one
/// a reader would be shown.
pub fn lay_out_aside(
    doc: &mut crengine::Document<'_>,
    a: &crate::typography::Applied,
    px_override: Option<u32>,
    bands: Bands,
    w: usize,
    h: usize,
) -> Result<usize, String> {
    let Some(mut aside) = doc.aside() else {
        return Err("there is no second layout of this book to lay out".to_string());
    };
    let say = |what: &str, e: crengine::Error| format!("the second layout refused {what}: {e}");
    aside.set_page_size(w as u32, h as u32).map_err(|e| say("the page size", e))?;
    apply(&mut aside, a, px_override, w, h, bands)?;
    // AND THIS IS THE LINE THAT COSTS THE SECONDS, as it is in `turn_panel`:
    // `page_count` runs the engine's `checkRender`, and a page size or a
    // setting that moved has left the document unrendered.
    let pages =
        aside.page_count().map_err(|e| format!("the second layout laid out to nothing: {e}"))?;
    Ok(pages as usize)
}

/// A page turn. `Forward` and `Back` are the only two there are.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Turn {
    Forward,
    Back,
}

/// Turn a page, and say whether the view actually moved.
///
/// False at either end of the book, which is not an error and must not be
/// treated as one: the caller repaints nothing, so the last page does not
/// flash every time a thumb asks for one more.
pub fn turn(doc: &mut crengine::Document<'_>, which: Turn) -> Result<bool, String> {
    let count = doc.page_count().map_err(|e| format!("the engine lost the page count: {e}"))?;
    let here = doc.current_page().map_err(|e| format!("the engine lost the page: {e}"))?;
    let want = match which {
        Turn::Forward if here >= count => return Ok(false),
        Turn::Forward => here + 1,
        Turn::Back if here <= 1 => return Ok(false),
        Turn::Back => here - 1,
    };
    doc.go_to_page(want)
        .map_err(|e| format!("the engine would not turn to page {want} of {count}: {e}"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn native_font_size_preserves_physical_size_and_explicit_pixels() {
        assert_eq!(super::font_pixels_at_dpi(65, None, 300), 65);
        assert_eq!(super::font_pixels_at_dpi(65, None, 226), 49);
        assert_eq!(super::font_pixels_at_dpi(65, Some(72), 226), 72);
        for px in 1..200 {
            let native = super::font_pixels_at_dpi(px, None, 226);
            assert!((native * 300).abs_diff(px * 226) <= 150,
                "rounding must stay within half a native pixel");
        }
    }

    use super::*;

    #[test]
    fn a_one_shot_job_runs_without_the_document_cache() {
        let s = Settings {
            font_dir: PathBuf::from("/f"),
            data_dir: PathBuf::from("/d"),
            cache_dir: Some(PathBuf::from("/var/lib/libra2/reader/doccache")),
            card_font_dir: PathBuf::from("/c"),
            face: "Georgia".to_string(),
            faces: vec!["Georgia".to_string()],
            card_dirs: Vec::new(),
            font_px_override: None,
            storage_mb: 10,
            width: 1264,
            height: 1680,
        };
        assert!(s.cache_dir.is_some(), "the reader itself keeps the cache");
        let job = s.without_document_cache();
        assert_eq!(job.cache_dir, None, "the job must not open the reader's cache file");
        assert_eq!(job.storage_mb, 10, "and everything else is as it was");
        assert_eq!((job.width, job.height, job.face.as_str()), (1264, 1680, "Georgia"));
    }
}
