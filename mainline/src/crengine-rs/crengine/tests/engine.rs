//! The crate, against the same book, the same fonts and the same numbers the C
//! test produced.
//!
//! WHAT THESE PROVE. Round 1 already showed the engine works; the question
//! here is whether the Rust in front of it says the same things. So nothing
//! below asserts a number that was typed in by hand: the page count, the
//! title, the table of contents and the pixels all come out of
//! `report.txt` and the PGMs that
//! `scripts/in-container/build-crengine.sh` wrote when it ran `shim_test`.
//! If the Rust and the C ever disagree about this book, these fail, and it
//! does not matter which of the two was believed first.
//!
//! ONE AT A TIME. crengine's font manager and hyphenation dictionaries are
//! process globals, so `Engine::new` allows one engine at a time and these
//! tests take a lock rather than assume cargo's harness runs them in one
//! thread. A test that ignored the lock would fail with `ErrorKind::Busy`,
//! which is the type doing its job.
//!
//! WHERE THE FIXTURES ARE. All four paths are environment variables with the
//! container's own defaults, and every one of them fails loud rather than
//! skipping: a test that quietly passes because it could not find the book is
//! worse than no test. `tests/89b-crengine-rs.sh` is what decides to skip, and
//! it skips before it gets here.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crengine::{Engine, ErrorKind, Position};

/// The panel, and the C test's settings, which is what makes the pixels
/// comparable.
const PAGE_W: u32 = 1264;
const PAGE_H: u32 = 1680;
const PAGE_DPI: u32 = 300;
const FONT_FACE: &str = "Noto Serif";
const FONT_SIZE_ONE: u32 = 44;
const FONT_SIZE_TWO: u32 = 62;
const MARGIN_PX: u32 = 60;
const LINE_SPACING: u32 = 100;
const HYPH_LANG: &str = "en-GB";

/// The cover plate the sleep face asks for: the panel inset 80 px on every
/// side, which is stock's composition measured in
/// `docs/reader-survey/photos.md` section 3. The C test uses the same two
/// numbers, so its cover.pgm and this crate's `Document::cover` are
/// comparable.
const COVER_W: u32 = 1008;
const COVER_H: u32 = 1520;

/// One engine at a time, because there is one font manager.
static ENGINE_LOCK: Mutex<()> = Mutex::new(());

fn locked() -> std::sync::MutexGuard<'static, ()> {
    // A panicking test poisons the lock and its engine is dropped on the way
    // out, so the next test can have one. Poisoning here says nothing useful.
    ENGINE_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn env_path(name: &str, default: &str) -> PathBuf {
    let path = std::env::var_os(name)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(default));
    assert!(
        path.exists(),
        "{name} is {} and there is nothing there. Run ./mainline/build-crengine.sh, which \
         fills the build volume, then ./mainline/build-crengine-rs.sh, which runs these.",
        path.display()
    );
    path
}

/// Where `scripts/in-container/build-crengine.sh` left the generated book, the
/// C test's report and its PGMs.
fn test_dir() -> PathBuf {
    env_path("CRENGINE_TEST_DIR", "/build/reader/test")
}

fn font_dir() -> PathBuf {
    env_path("CRE_FONT_DIR", "/repo/mainline/src/libra2-launcher2/fonts")
}

fn data_dir() -> PathBuf {
    match std::env::var_os("CRE_DATA_DIR") {
        Some(dir) => env_path("CRE_DATA_DIR", &dir.to_string_lossy()),
        None => {
            let dir = Path::new(crengine::PREFIX).join("share/crengine-ng");
            assert!(
                dir.exists(),
                "the prefix this crate was linked against ({}) has no share/crengine-ng. \
                 Run ./mainline/build-crengine.sh.",
                crengine::PREFIX
            );
            dir
        }
    }
}

fn book() -> PathBuf {
    let path = test_dir().join("book.epub");
    assert!(
        path.is_file(),
        "no test book at {}. mainline/src/crengine-shim/test/make-book.sh makes it and \
         scripts/in-container/build-crengine.sh runs that.",
        path.display()
    );
    path
}

/// The same four chapters with no cover in the OPF, which is the fixture for
/// the `Ok(None)` half of `Document::cover`.
fn book_without_a_cover() -> PathBuf {
    let path = test_dir().join("book-nocover.epub");
    assert!(
        path.is_file(),
        "no coverless test book at {}. mainline/src/crengine-shim/test/make-book.sh \
         --no-cover makes it and scripts/in-container/build-crengine.sh runs that.",
        path.display()
    );
    path
}

/// The links book: three generated chapters carrying an internal link, an
/// external link and four note references, which is reader round 12's fixture.
fn links_book() -> PathBuf {
    let path = test_dir().join("book-links.epub");
    assert!(
        path.is_file(),
        "no links book at {}. mainline/src/crengine-shim/test/make-book.sh --links makes \
         it and scripts/in-container/build-crengine.sh runs that.",
        path.display()
    );
    path
}

/// The cache fixture: the same four chapters with the prose repeated and
/// stored, which is what puts it over crengine's 30,000 byte cache floor.
fn big_book() -> PathBuf {
    let path = test_dir().join("book-big.epub");
    assert!(
        path.is_file(),
        "no cache fixture at {}. mainline/src/crengine-shim/test/make-book.sh --big makes \
         it and scripts/in-container/build-crengine.sh runs that.",
        path.display()
    );
    path
}

/// An engine with the C test's settings, and nothing else.
fn engine() -> Engine {
    let mut engine = Engine::new(&font_dir(), &data_dir()).expect("the engine starts");
    engine.set_page_size(PAGE_W, PAGE_H).expect("page size");
    engine.set_dpi(PAGE_DPI).expect("dpi");
    engine.set_font_face(FONT_FACE, false).expect("font face");
    engine.set_font_size(FONT_SIZE_ONE).expect("font size");
    engine.set_line_spacing(LINE_SPACING).expect("line spacing");
    engine
        .set_margins(MARGIN_PX, MARGIN_PX, MARGIN_PX, MARGIN_PX)
        .expect("margins");
    engine.set_justify(Some(true)).expect("justify");
    engine.set_embedded_styles(true).expect("embedded styles");
    engine
        .set_hyphenation_language(HYPH_LANG)
        .expect("hyphenation");
    engine
}

// ---------------------------------------------------------------------------
// the C test's own output, read rather than retyped
// ---------------------------------------------------------------------------

struct Report {
    text: String,
}

impl Report {
    fn read() -> Report {
        let path = test_dir().join("report.txt");
        let text = fs::read_to_string(&path).unwrap_or_else(|e| {
            panic!(
                "cannot read the C test's report at {}: {e}. It is written by \
                 scripts/in-container/build-crengine.sh.",
                path.display()
            )
        });
        Report { text }
    }

    /// One "key: value" line, whole, because titles have spaces in them.
    fn field(&self, key: &str) -> &str {
        let prefix = format!("{key}: ");
        self.text
            .lines()
            .find_map(|line| line.strip_prefix(prefix.as_str()))
            .unwrap_or_else(|| panic!("the C test's report has no {key} line"))
    }

    fn number(&self, key: &str) -> u32 {
        let value = self.field(key);
        value
            .parse()
            .unwrap_or_else(|_| panic!("the C test reported {key} as {value:?}, not a number"))
    }

    /// `toc[0]: depth=1 page=1 title=Volume the First`
    fn toc(&self, index: usize) -> (u32, u32, String) {
        let line = self.field(&format!("toc[{index}]"));
        let depth = field_of(line, "depth=");
        let page = field_of(line, "page=");
        let title = line
            .split_once("title=")
            .unwrap_or_else(|| panic!("no title in {line:?}"))
            .1
            .to_string();
        (
            depth.parse().expect("a depth"),
            page.parse().expect("a page"),
            title,
        )
    }

    fn toc_position(&self, index: usize) -> Position {
        Position::new(self.field(&format!("toc-pos[{index}]")))
    }

    /// `page-list[0]: page=1 label=i` (reader round 8).
    fn page_entry(&self, index: usize) -> (u32, String) {
        let line = self.field(&format!("page-list[{index}]"));
        let page = field_of(line, "page=");
        let label = line
            .split_once("label=")
            .unwrap_or_else(|| panic!("no label in {line:?}"))
            .1
            .to_string();
        (page.parse().expect("a page"), label)
    }

    fn page_position(&self, index: usize) -> Position {
        Position::new(self.field(&format!("page-list-pos[{index}]")))
    }
}

fn field_of<'a>(line: &'a str, key: &str) -> &'a str {
    let rest = line
        .split_once(key)
        .unwrap_or_else(|| panic!("no {key} in {line:?}"))
        .1;
    rest.split_whitespace().next().unwrap_or("")
}

/// The pixels out of one of the C test's PGMs, with its header checked.
fn c_test_pgm(name: &str, width: u32, height: u32) -> Vec<u8> {
    let path = test_dir().join(name);
    let bytes = fs::read(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let header = format!("P5\n{width} {height}\n255\n");
    assert!(
        bytes.starts_with(header.as_bytes()),
        "{} does not start with the header the C test writes",
        path.display()
    );
    let pixels = bytes[header.len()..].to_vec();
    assert_eq!(
        pixels.len(),
        (width * height) as usize,
        "{} has the wrong number of pixels",
        path.display()
    );
    pixels
}

fn c_test_page(name: &str) -> Vec<u8> {
    c_test_pgm(name, PAGE_W, PAGE_H)
}

// ---------------------------------------------------------------------------
// the tests
// ---------------------------------------------------------------------------

#[test]
fn the_version_is_the_pinned_one() {
    let _guard = locked();
    let report = Report::read();
    assert_eq!(crengine::engine_version().expect("a version"), report.field("engine"));
}

#[test]
fn the_book_reads_the_same_as_it_did_from_c() {
    let _guard = locked();
    let report = Report::read();
    let mut engine = engine();
    let mut doc = engine.open(&book()).expect("the book opens");

    assert_eq!(doc.page_count().expect("a page count"), report.number("pagecount"));
    assert_eq!(doc.title().expect("a title"), report.field("title"));
    assert_eq!(doc.author().expect("an author"), report.field("author"));
    assert_eq!(doc.language().expect("a language"), report.field("language"));

    let toc = doc.toc().expect("a table of contents");
    assert_eq!(toc.len(), report.number("toc-count") as usize);
    // The C test prints the first three, which is what there is to compare.
    for (index, entry) in toc.iter().take(3).enumerate() {
        let (depth, page, title) = report.toc(index);
        assert_eq!(entry.depth, depth, "toc[{index}] depth");
        assert_eq!(entry.page, page, "toc[{index}] page");
        assert_eq!(entry.title, title, "toc[{index}] title");
        assert_eq!(entry.position, report.toc_position(index), "toc[{index}] position");
    }
    // The nesting the book was built to have: a volume, with chapters under it.
    assert_eq!(toc[0].depth, 1);
    assert_eq!(toc[1].depth, 2);
}

/// Reader round 8's two calls, from the safe side, against the same report.
///
/// The description is the details sheet's Synopsis tab and the page list is
/// what `Show Adobe EPUB page numbers` counts. Both are asked here rather than
/// only in C for `the_book_reads_the_same_as_it_did_from_c`'s own reason: a
/// call that is right in the shim and wrong in the binding is a call nobody
/// would notice until a sheet was empty on the glass.
#[test]
fn the_description_and_the_page_list_are_the_ones_the_c_test_found() {
    let _guard = locked();
    let report = Report::read();
    let mut engine = engine();
    let mut doc = engine.open(&book()).expect("the book opens");

    // MARKUP AND ALL: the field carries what the publisher wrote, and the
    // reader strips it. A binding that had helpfully cleaned it up here would
    // be deciding what a sheet draws from inside the engine.
    let description = doc.description().expect("a description");
    assert_eq!(description, report.field("description"));
    assert!(description.contains("<p>"), "{description}");
    assert!(description.contains('"'), "the entity resolved: {description}");

    let list = doc.page_list().expect("a page list");
    assert_eq!(list.len(), report.number("page-list-count") as usize);
    assert_eq!(list.len(), 4, "the test book carries four printed pages");
    // The C test prints the first two, which is what there is to compare.
    for index in 0..2 {
        let (page, label) = report.page_entry(index);
        assert_eq!(list[index].page, page, "page-list[{index}] page");
        assert_eq!(list[index].label, label, "page-list[{index}] label");
        assert_eq!(list[index].position, report.page_position(index));
    }
    // THE LABEL IS A STRING AND NOT A NUMBER, which is the whole reason the
    // call hands one back: this book's first two printed pages are `i` and
    // `ii` and its next two are `1` and `2`, which is what a real book's front
    // matter looks like.
    let labels: Vec<&str> = list.iter().map(|e| e.label.as_str()).collect();
    assert_eq!(labels, vec!["i", "ii", "1", "2"]);
    // And the entries are in document order, which is what the reader's own
    // "which one am I inside" rule depends on.
    for pair in list.windows(2) {
        assert!(pair[0].page <= pair[1].page, "{:?} then {:?}", pair[0], pair[1]);
    }
}

#[test]
fn pages_one_and_two_are_the_c_test_s_pixels() {
    let _guard = locked();
    let mut engine = engine();
    let mut doc = engine.open(&book()).expect("the book opens");

    let pitch = PAGE_W as usize;
    let mut ours = vec![0u8; pitch * PAGE_H as usize];
    for (page, name) in [(1u32, "page1.pgm"), (2, "page2.pgm")] {
        doc.go_to_page(page).expect("the page turns");
        doc.render_page(&mut ours, pitch).expect("the page renders");

        let ink = ours.iter().filter(|b| **b < 250).count();
        assert!(
            ink > 10_000,
            "page {page} has {ink} inked pixels, which is a blank sheet"
        );

        let theirs = c_test_page(name);
        assert_eq!(
            ours, theirs,
            "page {page} from Rust is not the page the C test wrote to {name}"
        );
    }
}

#[test]
fn a_font_size_change_moves_the_pages_and_not_the_position() {
    let _guard = locked();
    let report = Report::read();
    let mut engine = engine();
    let mut doc = engine.open(&book()).expect("the book opens");

    let pages = doc.page_count().expect("a page count");
    let probe = report.number("probe-page");
    doc.go_to_page(probe).expect("the page turns");

    let position = doc.position().expect("a position");
    let before = doc.position_text(&position).expect("the paragraph");
    let page_before = doc.position_page(&position).expect("the page");
    assert_eq!(page_before, report.number("position-page-before"));
    assert_eq!(position.as_str(), report.field("position"));

    doc.set_font_size(FONT_SIZE_TWO).expect("the font grows");
    let pages_after = doc.page_count().expect("a page count");
    assert_ne!(pages_after, pages, "the font size changed and the page count did not");
    assert_eq!(pages_after, report.number("pagecount2"));

    let page_after = doc.position_page(&position).expect("the page");
    assert_eq!(page_after, report.number("position-page-after"));
    assert_ne!(page_after, page_before, "the paragraph did not move, so nothing was proved");

    doc.go_to_position(&position).expect("the position resolves");
    assert_eq!(doc.current_page().expect("a page"), page_after);

    let after = doc.position_text(&position).expect("the paragraph");
    assert_eq!(after, before, "the position stopped naming the same paragraph");
    assert!(
        report.field("paragraph-head").starts_with(&after[..40.min(after.len())]),
        "and it is not the paragraph the C test found either"
    );
}

#[test]
fn a_buffer_of_the_wrong_length_is_an_error() {
    let _guard = locked();
    let mut engine = engine();
    let mut doc = engine.open(&book()).expect("the book opens");
    doc.go_to_page(1).expect("the page turns");

    let pitch = PAGE_W as usize;
    let full = pitch * PAGE_H as usize;

    let mut short = vec![0u8; full - 1];
    let err = doc.render_page(&mut short, pitch).expect_err("a page does not fit");
    assert_eq!(err.kind(), ErrorKind::Buffer);
    assert_eq!(err.code(), None, "this one never reached the engine");

    let mut empty: [u8; 0] = [];
    assert_eq!(
        doc.render_page(&mut empty, pitch).expect_err("nothing fits").kind(),
        ErrorKind::Buffer
    );

    // A pitch narrower than the page is the other way to get it wrong.
    let mut whole = vec![0u8; full];
    assert_eq!(
        doc.render_page(&mut whole, pitch - 1).expect_err("too narrow").kind(),
        ErrorKind::Buffer
    );

    // And the buffer that does fit still works afterwards, so the checks
    // above refused rather than broke something.
    doc.render_page(&mut whole, pitch).expect("the page renders");
    assert!(whole.iter().any(|b| *b < 250), "the page came back blank");
}

/// The regression round 2 found and round 3 fixed. Nothing is rendered before
/// the turn, on purpose: with a render in front of it the bug hides, which is
/// how round 1's C test missed it.
///
/// It is unchanged from the round that wrote it. What changed underneath is
/// why it passes: round 2 made it pass with a workaround in
/// `Document::go_to_page`, and round 3 put the `checkPos()` into
/// `cre_go_to_page` in the shim and deleted the workaround, so this now
/// exercises the fix rather than the way round it.
#[test]
fn the_first_page_turn_lands_with_nothing_rendered_first() {
    let _guard = locked();
    let mut engine = engine();
    let mut doc = engine.open(&book()).expect("the book opens");

    doc.go_to_page(7).expect("the page turns");
    assert_eq!(
        doc.current_page().expect("a page"),
        7,
        "the first page turn after an open was swallowed"
    );

    // A font size change requests a re-render, which clears the same flag, so
    // the first turn after one is the same bug again.
    doc.set_font_size(FONT_SIZE_TWO).expect("the font grows");
    doc.go_to_page(12).expect("the page turns");
    assert_eq!(
        doc.current_page().expect("a page"),
        12,
        "the first page turn after a font size change was swallowed"
    );
}

/// The cover, and the one comparison that proves both sides of it at once.
///
/// The shim letterboxes the cover into the field and the crate hands back the
/// picture, so the two are inverses: pad the picture back out to the field, on
/// paper white, centred, and it has to be the field the C test wrote to
/// cover.pgm, byte for byte. Anything wrong with the scale, the centring or
/// the compaction shows up here as a difference in pixels rather than as a
/// number nobody checked.
#[test]
fn the_cover_is_the_plate_the_c_test_rendered() {
    let _guard = locked();
    let report = Report::read();
    let mut engine = engine();
    let mut doc = engine.open(&book()).expect("the book opens");

    let cover = doc
        .cover(COVER_W, COVER_H)
        .expect("the cover renders")
        .expect("the test book has a cover");

    // The C test reports the drawn size as "1008x1512".
    assert_eq!(
        format!("{}x{}", cover.width(), cover.height()),
        report.field("cover-size"),
        "the Rust and the C disagree about the drawn size"
    );
    assert!(cover.width() <= COVER_W && cover.height() <= COVER_H);
    assert!(
        cover.width() == COVER_W || cover.height() == COVER_H,
        "the cover touches neither side of the field, so it was not scaled to fit"
    );
    assert_eq!(
        cover.pixels().len(),
        (cover.width() * cover.height()) as usize,
        "the rows are not tight"
    );

    // A picture, not a blank plate. The generated cover is a frame, two
    // blocks, a ramp and a bar, so it has ink everywhere and many levels.
    let ink = cover.pixels().iter().filter(|b| **b < 250).count();
    assert!(ink > 100_000, "the cover has {ink} inked pixels, which is a blank plate");
    let levels = cover.pixels().iter().collect::<std::collections::BTreeSet<_>>().len();
    assert!(levels >= 16, "the cover has {levels} grey levels, so the ramp did not survive");

    // Pad it back out and compare with the C test's field.
    let mut field = vec![255u8; (COVER_W * COVER_H) as usize];
    let left = ((COVER_W - cover.width()) / 2) as usize;
    let top = ((COVER_H - cover.height()) / 2) as usize;
    for y in 0..cover.height() {
        let row = cover.row(y).expect("a row");
        let start = (top + y as usize) * COVER_W as usize + left;
        field[start..start + row.len()].copy_from_slice(row);
    }
    assert_eq!(
        field,
        c_test_pgm("cover.pgm", COVER_W, COVER_H),
        "the cover, letterboxed back into its field, is not the plate the C test wrote"
    );

    // The last row of the pad is paper white on both sides of the picture,
    // which is the letterbox rule stated as pixels.
    if cover.height() < COVER_H {
        assert!(
            field[..COVER_W as usize].iter().all(|b| *b == 255),
            "the top of the field is not paper white"
        );
    }
}

#[test]
fn a_book_with_no_cover_answers_none_rather_than_failing() {
    let _guard = locked();
    let mut engine = engine();
    let mut doc = engine.open(&book_without_a_cover()).expect("the book opens");

    // The same book otherwise: this is the cover and nothing else.
    assert_eq!(doc.title().expect("a title"), "Pride and Prejudice");
    assert!(
        doc.cover(COVER_W, COVER_H).expect("no cover is not a failure").is_none(),
        "a book with no cover in its OPF handed one back"
    );
}

#[test]
fn a_cover_field_with_no_area_is_an_error() {
    let _guard = locked();
    let mut engine = engine();
    let mut doc = engine.open(&book()).expect("the book opens");

    for (w, h) in [(0, COVER_H), (COVER_W, 0), (0, 0)] {
        let err = doc.cover(w, h).expect_err("a field with no area");
        assert_eq!(err.kind(), ErrorKind::Buffer);
        assert_eq!(err.code(), None, "this one never reached the engine");
    }

    // And a real field still works afterwards.
    assert!(doc.cover(64, 96).expect("the cover renders").is_some());
}

#[test]
fn a_second_engine_is_refused_while_the_first_is_alive() {
    let _guard = locked();
    let first = engine();
    let err = Engine::new(&font_dir(), &data_dir()).expect_err("only one engine");
    assert_eq!(err.kind(), ErrorKind::Busy);
    drop(first);
    // And the slot comes back, rather than being lost for the process.
    let _second = Engine::new(&font_dir(), &data_dir()).expect("the engine starts again");
}

// ---------------------------------------------------------------------------
// the leak tests
// ---------------------------------------------------------------------------

/// How much the resident set may grow across the loops below.
///
/// It is not zero and cannot be. Two things move it without anything leaking:
/// glibc's allocator keeps freed spans on its own free lists rather than
/// handing every one back to the kernel, and crengine's caches (the glyph
/// cache, the style and font instance caches) are filled on demand and are
/// process wide, so a page rendered for the first time at a size costs memory
/// that is then reused. Both are bounded; a leak is not.
///
/// The number is chosen against what a real leak would look like here. The
/// page buffer alone is 2,123,520 bytes, so one leaked buffer per render in
/// the thousand render loop would be two gigabytes, and one leaked document
/// per cycle in the hundred open loop would be far past this too. Anything
/// this catches, it catches by orders of magnitude.
///
/// Measured on the bench, over several runs: the thousand renders and hundred
/// opens moved the resident set by 61 kB to 193 kB, and the twenty five engine
/// lifetimes by 200 kB to 315 kB. Four megabytes is more than ten times the
/// worst of those and a thousandth of what one leaked page per render would
/// be.
const RSS_MARGIN: u64 = 4 * 1024 * 1024;

/// The resident set, from `/proc/self/statm`, in bytes.
fn rss_bytes() -> u64 {
    let statm = fs::read_to_string("/proc/self/statm").expect("/proc/self/statm reads");
    let resident: u64 = statm
        .split_whitespace()
        .nth(1)
        .expect("statm has a resident field")
        .parse()
        .expect("a number of pages");
    resident * page_size()
}

/// statm counts pages and does not say how big one is, and this crate has no
/// dependencies to ask. `/proc/self/status` reports the same figure in kB, so
/// the ratio of the two is the page size; it is rounded to a power of two
/// because the two files are read a moment apart and the resident set can move
/// between them.
fn page_size() -> u64 {
    let statm = fs::read_to_string("/proc/self/statm").expect("/proc/self/statm reads");
    let status = fs::read_to_string("/proc/self/status").expect("/proc/self/status reads");
    let pages: u64 = statm
        .split_whitespace()
        .nth(1)
        .expect("statm has a resident field")
        .parse()
        .expect("a number of pages");
    let kb: u64 = status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .expect("status has VmRSS")
        .split_whitespace()
        .next()
        .expect("VmRSS has a number")
        .parse()
        .expect("a number of kB");
    assert!(pages > 0, "the process has no resident pages, which cannot be");
    let approx = (kb * 1024) as f64 / pages as f64;
    let size = 1u64 << (approx.log2().round() as u32);
    assert!(
        (4096..=65536).contains(&size),
        "worked the page size out as {size} bytes from {kb} kB over {pages} pages, which is \
         not a page size this runs on"
    );
    size
}

fn grew_by(before: u64, after: u64) -> u64 {
    after.saturating_sub(before)
}

#[test]
fn a_thousand_renders_and_a_hundred_opens_do_not_grow_the_process() {
    let _guard = locked();
    let book = book();
    let mut engine = engine();
    let pitch = PAGE_W as usize;
    let mut pixels = vec![0u8; pitch * PAGE_H as usize];

    // Warm up first, and measure after. The first open fills the font and
    // glyph caches, which are process wide and are not a leak; measuring
    // before them would charge the loop for work it did once.
    {
        let mut doc = engine.open(&book).expect("the book opens");
        doc.go_to_page(1).expect("the page turns");
        doc.render_page(&mut pixels, pitch).expect("the page renders");
    }

    let before = rss_bytes();

    {
        let mut doc = engine.open(&book).expect("the book opens");
        let pages = doc.page_count().expect("a page count");
        for i in 0..1000u32 {
            doc.go_to_page(i % pages + 1).expect("the page turns");
            doc.render_page(&mut pixels, pitch).expect("the page renders");
        }
    }

    for _ in 0..100 {
        let mut doc = engine.open(&book).expect("the book opens");
        doc.go_to_page(1).expect("the page turns");
        doc.render_page(&mut pixels, pitch).expect("the page renders");
        // Dropped here, which closes the document. A Document cannot outlive
        // its Engine: the borrow makes the wrong order a compile error.
    }

    let after = rss_bytes();
    let grew = grew_by(before, after);
    println!("leak-renders-and-opens: before {before} bytes, after {after}, grew {grew}");
    assert!(
        grew <= RSS_MARGIN,
        "1000 renders and 100 opens grew the resident set by {grew} bytes, more than the \
         {RSS_MARGIN} this test allows for allocator and cache behaviour"
    );
}

#[test]
fn engines_come_and_go_without_growing_the_process() {
    let _guard = locked();
    let book = book();
    let pitch = PAGE_W as usize;
    let mut pixels = vec![0u8; pitch * PAGE_H as usize];

    // The same warm up, for the same reason: the first engine of the process
    // pays for the font manager and the hyphenation dictionaries.
    {
        let mut engine = engine();
        let mut doc = engine.open(&book).expect("the book opens");
        doc.render_page(&mut pixels, pitch).expect("the page renders");
    }

    let before = rss_bytes();

    // Each turn of this loop starts the engine, registers the fonts, reads the
    // dictionaries, opens the book, renders, then drops the document and the
    // engine in that order, which is the only order the borrow allows. The
    // last view going takes the process wide font manager down with it.
    for _ in 0..25 {
        let mut engine = engine();
        let mut doc = engine.open(&book).expect("the book opens");
        doc.go_to_page(2).expect("the page turns");
        doc.render_page(&mut pixels, pitch).expect("the page renders");
        drop(doc);
        drop(engine);
    }

    let after = rss_bytes();
    let grew = grew_by(before, after);
    println!("leak-engine-cycles: before {before} bytes, after {after}, grew {grew}");
    assert!(
        grew <= RSS_MARGIN,
        "25 engine lifetimes grew the resident set by {grew} bytes, more than the \
         {RSS_MARGIN} this test allows"
    );
}

/// The search call, from the safe side, over the same book the C test uses.
///
/// The shim's own proof is in `shim_test.c` and reaches the pixels; what this
/// adds is the SHAPE the safe crate gives it, which is the half a reader
/// writes against: `Ok(Some(position))` for a match, `Ok(None)` for none, and
/// a view that has not moved.
#[test]
fn a_search_walks_the_book_and_a_miss_is_ok_none() {
    let _guard = locked();
    let book = book();
    let mut engine = engine();
    let mut doc = engine.open(&book).expect("the book opens");
    doc.go_to_page(1).expect("the first page");

    // A word this book certainly has, found from the beginning.
    let first = doc
        .find("Bennet", None, true)
        .expect("the search ran")
        .expect("Pride and Prejudice contains Bennet");
    println!("find-first: {first}");

    // Asking again FROM that place finds the next one and not the same one,
    // which is the whole of how a caller gathers a list with one entry point.
    let next = doc
        .find("Bennet", Some(&first), true)
        .expect("the search ran")
        .expect("and there is more than one of them");
    assert_ne!(next, first, "searching on from a match found the same match");
    println!("find-next: {next}");

    // And walking to the end terminates, which is the property that matters
    // most: a call that returned the same place twice would be an infinite
    // loop in the reader's own results gathering.
    let mut at = next.clone();
    let mut found = 2;
    while let Some(more) = doc.find("Bennet", Some(&at), true).expect("the search ran") {
        assert_ne!(more, at, "the engine gave the same place twice");
        at = more;
        found += 1;
        assert!(found < 5000, "a book of four chapters cannot have 5000 of one word");
    }
    println!("find-total: {found}");
    assert!(found > 2, "only {found} matches, which is not a walk of the book");

    // Backwards from the end lands on the LAST one rather than the first.
    let last = doc
        .find("Bennet", None, false)
        .expect("the search ran")
        .expect("there is a last one too");
    assert_eq!(last, at, "backwards from the end is where forwards stopped");

    // A word that is not there is Ok(None) and not an error, which is the
    // whole reason this method has that shape.
    assert_eq!(
        doc.find("chrysanthemum", None, true).expect("the search ran"),
        None
    );

    // THE VIEW HAS NOT MOVED. A search reports a place; going there is
    // go_to_position's job and a caller decides whether to.
    assert_eq!(doc.current_page().expect("the page"), 1);

    // And an empty needle is refused rather than matching everything.
    assert!(doc.find("", None, true).is_err(), "an empty needle is not a search");
}

/// The selection, over the same book and against the C test's own answer.
///
/// The point is not typed in: it is the one the C test found by walking the
/// pixels of the page it had just rendered, read out of its report. So the
/// two sides of the wall are asked the same question about the same page, and
/// a Rust binding that mapped the point differently fails here.
#[test]
fn the_word_under_a_point_is_the_one_the_c_test_found() {
    let _guard = locked();
    let report = Report::read();
    let point = report.field("word-point").to_string();
    let (px, py) = point.split_once(',').expect("word-point is x,y");
    let (px, py): (u32, u32) = (px.parse().expect("an x"), py.parse().expect("a y"));
    let want = report.field("word-text").to_string();
    let want_start = report.field("word-start").to_string();

    let book = book();
    let mut engine = engine();
    let mut doc = engine.open(&book).expect("the book opens");
    // The C test was on page 2 when it pressed: the loop that renders pages
    // one and two leaves it there, and the point is a point on that page.
    doc.go_to_page(2).expect("the second page");
    let mut page = vec![0u8; (PAGE_W * PAGE_H) as usize];
    doc.render_page(&mut page, PAGE_W as usize).expect("the page renders");

    let word = doc
        .word_at(px, py)
        .expect("the engine answered")
        .expect("there is a word under the point the C test pressed");
    assert_eq!(word.text, want, "the C test read {want:?} under {point}");
    assert_eq!(word.start.as_str(), want_start);
    println!("word: {:?} {} .. {}", word.text, word.start, word.end);

    // The rectangles it covers, and the claim that ties the engine to the
    // pixels: the point pressed is inside one of them.
    let rects = doc.select(&word.start, &word.end).expect("the engine placed it");
    assert_eq!(
        rects.len(),
        report.number("select-count") as usize,
        "the C test found a different number of rectangles"
    );
    assert!(
        rects.iter().any(|r| {
            px as i32 >= r.x
                && px as i32 <= r.x + r.w
                && py as i32 >= r.y
                && py as i32 <= r.y + r.h
        }),
        "the word is drawn somewhere other than where it was pressed: {rects:?}"
    );
    // And every rectangle is on the page rather than off it.
    for r in &rects {
        assert!(r.w > 0 && r.h > 0, "an empty rectangle: {r:?}");
        assert!(r.x >= 0 && r.y >= 0, "a rectangle off the page: {r:?}");
        assert!(
            r.x + r.w <= PAGE_W as i32 && r.y + r.h <= PAGE_H as i32,
            "a rectangle past the page: {r:?}"
        );
    }

    // The text between the word's own two ends is the word.
    assert_eq!(
        doc.range_text(&word.start, &word.end).expect("the range reads"),
        word.text
    );

    // A press in the margin is None and not an error, which is the answer a
    // finger on the paper gets.
    assert_eq!(doc.word_at(2, 2).expect("the engine answered"), None);

    // A range on ANOTHER page covers nothing on this one, which is what makes
    // a highlight over a page break paint only its own half.
    doc.go_to_page(1).expect("back to the first page");
    let elsewhere = doc.select(&word.start, &word.end).expect("the engine answered");
    assert!(
        elsewhere.is_empty(),
        "a word on page two was placed on page one: {elsewhere:?}"
    );
    // And its text still reads, because the text is not a page.
    assert_eq!(
        doc.range_text(&word.start, &word.end).expect("the range reads"),
        word.text
    );

    // A position this book does not have is an error rather than an empty
    // answer: it is a caller's mistake and not a page turn.
    let nowhere = Position::new("/body/DocFragment[99]/body/p[99]/text().1");
    assert!(doc.select(&nowhere, &nowhere).is_err());
}

/// Reader round 12: the link under a point, and following one.
///
/// THE POINTS ARE FOUND AND NOT TYPED IN, for `word_at`'s own reason: what is
/// claimed is that a finger lands on the link a reader can see. One pass over
/// page one at the C test's own step remembers where each of the six links
/// first answered, and the assertions are about the records, not the pixels.
#[test]
fn a_point_on_a_link_reports_the_link_and_following_one_moves_the_page() {
    let _guard = locked();
    let book = links_book();
    let mut engine = engine();
    let mut doc = engine.open(&book).expect("the links book opens");
    doc.go_to_page(1).expect("the first page");

    let mut found: Vec<(String, crengine::Link, u32, u32)> = Vec::new();
    let mut plain: Option<(u32, u32)> = None;
    for y in (0..PAGE_H).step_by(6) {
        for x in (0..PAGE_W).step_by(6) {
            match doc.link_at(x, y).expect("the engine answered") {
                Some(link) => {
                    if !found.iter().any(|(h, _, _, _)| *h == link.href) {
                        found.push((link.href.clone(), link, x, y));
                    }
                }
                None => {
                    // A point that is a word and not a link is what proves
                    // the call says no to ordinary prose.
                    if plain.is_none()
                        && doc.word_at(x, y).expect("the engine answered").is_some()
                    {
                        plain = Some((x, y));
                    }
                }
            }
        }
    }
    for (href, link, x, y) in &found {
        println!("{x},{y} {href:?} role={:?} sup={}", link.role, link.superscript);
    }
    assert_eq!(found.len(), 6, "page one of the links book carries six links");
    assert!(plain.is_some(), "no point on page one is prose rather than a link");

    let of = |mark: &str| -> crengine::Link {
        found
            .iter()
            .find(|(h, _, _, _)| h.contains(mark))
            .unwrap_or_else(|| panic!("no link to {mark} on page one"))
            .1
            .clone()
    };

    // The external one: a scheme, and nothing in this document to point at.
    let away = of("example.org");
    assert_eq!(away.href, "https://example.org/manual");
    assert!(away.chain.is_empty(), "an external link resolved to something: {away:?}");

    // The modern note reference: the attribute, the superscript and a marked
    // up target, all three.
    let note = of("fn1");
    assert_eq!(note.role, "noteref");
    assert!(note.superscript);
    assert_eq!(note.chain[0].tag, "aside");
    assert_eq!(note.chain[0].role, "footnote");

    // The older one: a superscript and nothing else at all.
    let old = of("fn2");
    assert_eq!(old.role, "");
    assert!(old.superscript);
    assert_eq!(old.chain[0].tag, "p");
    assert_eq!(old.chain[0].role, "");
    assert_eq!(old.chain[0].class, "");

    // The plain one, whose only mark is the block ABOVE its target.
    let inside = of("fn3");
    assert!(!inside.superscript);
    assert_eq!(inside.role, "");
    assert_eq!(inside.chain[0].tag, "p");
    assert_eq!(inside.chain[1].tag, "div");
    assert_eq!(inside.chain[1].class, "footnotes");

    // The note's own words come back through the target's position, which is
    // how the reader fills its popup.
    let text = doc.position_text(&note.chain[0].position).expect("the note reads");
    assert!(text.starts_with("Zanzibar"), "the note reads {text:?}");

    // A press on the paper is None and not an error.
    assert_eq!(doc.link_at(2, 2).expect("the engine answered"), None);

    // AND THE JUMP. The internal link names a heading two chapters away, so
    // following it has to move the page and land on that heading.
    let inside_book = of("target");
    assert!(inside_book.href.starts_with('#'));
    let was = doc.current_page().expect("the page");
    doc.go_to_link(&inside_book.href).expect("the link is followed");
    let now = doc.current_page().expect("the page");
    assert_ne!(now, was, "following the internal link did not move the page");
    let landed = doc.position().expect("where we are");
    let landed_text = doc.position_text(&landed).expect("what is there");
    assert!(
        landed_text.contains("Target") || landed_text.contains("Timbuktu"),
        "the jump landed on {landed_text:?}"
    );

    // A link that leaves the book is refused rather than followed: the shim
    // will not let a tap close the document.
    let out = doc.go_to_link("https://example.org/manual");
    assert!(out.is_err(), "an external link was followed");
    assert_eq!(out.unwrap_err().kind(), ErrorKind::Arg);

    // And an id this book has not is NotFound, which is an error and not a
    // silent nothing: the reader says so on the log.
    let missing = doc.go_to_link("#no-such-anchor-in-this-book");
    assert_eq!(missing.unwrap_err().kind(), ErrorKind::NotFound);
}

/// ROUND 38: THE DOCUMENT CACHE, THROUGH THE SAFE API.
///
/// The C test proves the engine's behaviour; this proves that the two calls
/// this crate wraps reach it. Two ENGINES, one after the other, because that
/// is the shape a reader has: crengine's cache manager is a process global
/// that outlives a view, and the second engine is standing in for the second
/// launch of a book.
///
/// The cache directory is emptied first, so the run is cold whatever the last
/// one left, and it is a scratch directory of this test's own. Two reasons and
/// both are load bearing: `ldomDocCacheImpl` DELETES any `.cr3` in its
/// directory that its index does not name, so the engine is only ever given a
/// directory of its own; and the build volume's test directory belongs to root
/// while `cargo test` runs as the container's ordinary user, so a cache made
/// beside the books would be a permission error rather than a measurement.
#[test]
fn the_second_open_of_a_book_reads_the_engines_cache() {
    let _lock = locked();
    let cache =
        std::env::temp_dir().join(format!("crengine-doccache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&cache);
    std::fs::create_dir_all(&cache).expect("the cache directory");

    let (first, pages_first) = {
        let mut engine = engine();
        engine.set_cache_dir(&cache, 48).expect("the cache directory is taken");
        assert_eq!(engine.cache_dir(), Some((cache.as_path(), 48)));
        let mut doc = engine.open(&big_book()).expect("the book opens");
        let pages = doc.page_count().expect("pages");
        (doc.finish_cache().expect("the cache entry is written"), pages)
    };
    assert!(!first, "the first open of a book into an empty cache came from the cache");

    // One file, named after the book, and the engine's own index beside it.
    let mut cr3: Vec<String> = std::fs::read_dir(&cache)
        .expect("the cache directory")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".cr3"))
        .collect();
    cr3.sort();
    assert_eq!(cr3.len(), 1, "one open left {cr3:?}");
    assert!(cr3[0].starts_with("book-big.epub."), "{cr3:?} does not name the book");
    assert!(cache.join("cr3cache.inx").is_file(), "the engine wrote no index");

    let (second, pages_second) = {
        let mut engine = engine();
        engine.set_cache_dir(&cache, 48).expect("the cache directory is taken again");
        let mut doc = engine.open(&big_book()).expect("the book opens again");
        let pages = doc.page_count().expect("pages");
        (doc.finish_cache().expect("the cache entry is still written"), pages)
    };
    assert!(second, "the second open parsed the book again rather than reading the cache");
    assert_eq!(
        pages_first, pages_second,
        "the cached open laid the book out to a different number of pages"
    );

    // AND AN ENGINE WITH NO CACHE DIRECTORY IS EVERY BUILD BEFORE THIS ROUND:
    // the call is still answerable and the answer is still false.
    {
        let mut engine = engine();
        assert_eq!(engine.cache_dir(), None);
        let mut doc = engine.open(&big_book()).expect("the book opens with no cache");
        assert!(!doc.finish_cache().expect("no cache is not a failure"));
    }

    let _ = std::fs::remove_dir_all(&cache);
}

#[test]
fn annotation_positions_compare_in_document_order_without_moving_the_page() {
    let _guard = locked();
    let mut engine = engine();
    let mut doc = engine.open(&book()).unwrap();
    doc.go_to_page(1).unwrap();
    let first = doc.find("Bennet", None, true).unwrap().unwrap();
    let next = doc.find("Bennet", Some(&first), true).unwrap().unwrap();
    let page = doc.current_page().unwrap();
    assert_eq!(doc.position_page(&first).unwrap(), doc.position_page(&next).unwrap(), "fixture positions must share a page");
    assert_eq!(doc.compare_positions(&first, &next).unwrap(), std::cmp::Ordering::Less);
    assert_eq!(doc.compare_positions(&next, &first).unwrap(), std::cmp::Ordering::Greater);
    assert_eq!(doc.compare_positions(&first, &first).unwrap(), std::cmp::Ordering::Equal);
    assert!(doc.compare_positions(&first, &Position::new("/not/a/position")).is_err());
    assert_eq!(doc.current_page().unwrap(), page);
}

#[test]
fn twelve_picture_contact_sheet_reports_every_illustration() {
    let _guard = locked();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let dir = std::env::temp_dir().join(format!("cre-contact-sheet-{}-{stamp}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("plate.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="40"><rect width="40" height="40" fill="gray"/></svg>"#).unwrap();
    let row = r#"<p><img src="plate.svg" width="40" height="40"/> <img src="plate.svg" width="40" height="40"/> <img src="plate.svg" width="40" height="40"/> <img src="plate.svg" width="40" height="40"/></p>"#;
    let html = format!("<html><head><title>Contact sheet</title></head><body>{}<p>Twelve pictures and their caption.</p></body></html>", row.repeat(3));
    let path = dir.join("sheet.html");
    fs::write(&path, html).unwrap();
    let mut engine = engine();
    let mut doc = engine.open(&path).expect("contact sheet opens");
    let mut pixels = vec![255; (PAGE_W * PAGE_H) as usize];
    doc.render_page(&mut pixels, PAGE_W as usize).unwrap();
    let rects = doc.page_image_rects().unwrap();
    assert_eq!(rects.len(), 12, "every illustration needs image grey treatment");
    for rect in rects {
        assert!(rect.w > 0 && rect.h > 0);
        assert!(rect.x + rect.w <= PAGE_W as i32);
        assert!(rect.y + rect.h <= PAGE_H as i32);
    }
    drop(doc);
    drop(engine);
    fs::remove_dir_all(dir).unwrap();
}
