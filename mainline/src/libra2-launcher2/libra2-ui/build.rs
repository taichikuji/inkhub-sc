// Bake the terminal's glyph atlas and the sleeping card's serif atlas.
//
// NO .slint IS COMPILED HERE. This crate has no Slint root of its own:
// every root belongs to the crate that draws it, and its build script
// compiles it. See libra2-ui/src/lib.rs for why.
//
// Embedding is not a preference: the p1 rootfs is a static musl Buildroot
// image with no fontconfig and no font tree, so anything the UI does not carry
// itself does not exist at runtime.

use std::io::Write;

include!("build/chars.rs");

// --- the terminal's glyph atlas ---------------------------------------------
//
// The terminal is the one surface in this UI that is NOT drawn by Slint. It is
// a grid of fixed cells rasterised straight into the render surface, so that
// one echoed character costs one cell rectangle on the panel instead of a
// whole-element repaint. See libra2-ui/src/termdraw.rs for the argument; this is the
// half that has to happen before the binary exists.
//
// Baking here rather than at run time buys three things: the shipped binary
// carries no rasteriser and no TTF, the atlas is identical on every build, and
// a font whose metrics do not fit the cell fails the BUILD rather than
// producing a screen full of clipped descenders.

/// The face. Droid Sans Mono, Apache-2.0, the same monospace KOReader's own
/// terminal plugin uses on this panel - which is where docs/terminal-survey.md
/// gets its "roughly 68 columns" figure, so the column count and the face it
/// was measured with now travel together. fonts/DroidSansMono-NOTICE.txt is
/// its licence, carried beside it.
const FACE: &str = "fonts/DroidSansMono.ttf";

/// The size the cell is derived FROM, in pixels of this panel.
///
/// Not chosen for looks and not a round number: it is the largest size whose
/// ink fits a 18x36 cell with no clipping at all, measured across every
/// character in the set below. 29 px on a 300 ppi panel is about 7 pt, which
/// is smaller than this UI's body serif and is what a terminal is: the panel
/// is 1264 px wide and 68 columns is the whole point of the exercise.
const PX: f32 = 29.0;

/// One cell, in panel pixels. The advance at PX is 17.403, so the cell carries
/// half a pixel of extra tracking, which a hard-thresholded raster wants.
const CELL_W: usize = 18;
/// The line box at PX is 33.984 tall. 36 is that rounded up to an even number,
/// and 21 of them is exactly the height between the page rule and the keyboard.
const CELL_H: usize = 36;

/// Coverage at or above this is ink; below it is paper.
///
/// The panel is driven with DU for a two-level rectangle and GC16 otherwise
/// (DEVIATIONS 235), so a grey anti-aliased edge would cost a full waveform on
/// every character. Pure black on white is not a stylistic choice here, it is
/// what keeps a keystroke cheap.
const INK: u8 = 128;

fn atlas_chars() -> Vec<char> {
    let mut v: Vec<char> = Vec::new();
    // Printable ASCII.
    for c in 0x20u32..=0x7e {
        v.push(char::from_u32(c).unwrap());
    }
    // Latin-1, which covers all but two of the characters the on-screen
    // keyboard can type. A character the board can produce and the grid cannot
    // draw would be typed, sent to the shell, echoed back, and rendered as a
    // hole - which is the exact fault ui/app.slint's glyph-coverage block
    // exists to prevent on the Slint side.
    for c in 0xa0u32..=0xff {
        v.push(char::from_u32(c).unwrap());
    }
    // The two the board has that Latin-1 does not.
    v.push('\u{178}'); // Y with diaeresis
    v.push('\u{20ac}'); // euro
    v
}

fn build_atlas(out: &std::path::Path) {
    println!("cargo:rerun-if-changed={FACE}");

    let bytes = std::fs::read(FACE)
        .unwrap_or_else(|e| panic!("{FACE}: {e}. The terminal's face is missing."));
    let font = fontdue::Font::from_bytes(bytes.as_slice(), fontdue::FontSettings::default())
        .unwrap_or_else(|e| panic!("{FACE}: {e}"));

    let line = font
        .horizontal_line_metrics(PX)
        .unwrap_or_else(|| panic!("{FACE} carries no horizontal line metrics"));
    let advance = font.metrics('M', PX).advance_width;

    let chars = atlas_chars();

    // WHERE THE BASELINE GOES IS MEASURED, not taken from the ascent.
    //
    // The face's ascent rounds to 27 here, and at 27 the accented capitals -
    // A with a grave is the worst - put ink one row above the top of the cell,
    // where it would be clipped. One row lower every one of them fits and the
    // deepest descender still lands inside. So the baseline is chosen by
    // walking the whole character set and taking the highest position at which
    // nothing at all is cut off, which is a fact about this face at this size
    // rather than a number somebody liked.
    let ink_box = |ch: char| -> Option<(i32, i32)> {
        let m = font.metrics(ch, PX);
        if m.width == 0 || m.height == 0 {
            return None;
        }
        // Rows above and below the baseline that this glyph's ink occupies.
        Some((m.height as i32 + m.ymin, -m.ymin))
    };
    let above = chars.iter().filter_map(|&c| ink_box(c)).map(|(a, _)| a).max().unwrap_or(0);
    let below = chars.iter().filter_map(|&c| ink_box(c)).map(|(_, b)| b).max().unwrap_or(0);
    assert!(
        above + below <= CELL_H as i32,
        "{FACE} at {PX} px needs {} rows of ink and the cell is {CELL_H}",
        above + below
    );
    let baseline = above;

    // Measured, not assumed, and loud when it stops being true. A face swap or
    // a size change that overflows the cell must fail here rather than clip a
    // descender on the glass, where nobody would know why.
    assert!(
        advance <= CELL_W as f32,
        "{FACE} at {PX} px advances {advance}, wider than the {CELL_W} px cell"
    );
    assert!(
        line.new_line_size <= CELL_H as f32,
        "{FACE} at {PX} px has a {} px line, taller than the {CELL_H} px cell",
        line.new_line_size
    );

    let mut rows: Vec<[u32; CELL_H]> = Vec::with_capacity(chars.len());
    let mut codes: Vec<u32> = Vec::with_capacity(chars.len());
    // How far any glyph had to be nudged to stay inside its cell, reported so
    // that a face which needs a lot of nudging is visible in the build log
    // rather than silently squashed.
    let mut nudged = 0usize;

    for &ch in &chars {
        assert!(
            ch == ' ' || font.lookup_glyph_index(ch) != 0,
            "{FACE} has no glyph for {ch:?}, which the keyboard can type"
        );
        let (m, coverage) = font.rasterize(ch, PX);
        let mut bits = [0u32; CELL_H];
        if m.width > 0 && m.height > 0 {
            let want_x = m.xmin;
            let want_y = baseline - (m.height as i32 + m.ymin);
            let x0 = want_x.clamp(0, (CELL_W - m.width.min(CELL_W)) as i32);
            let y0 = want_y.clamp(0, (CELL_H - m.height.min(CELL_H)) as i32);
            if x0 != want_x || y0 != want_y {
                nudged += 1;
            }
            for gy in 0..m.height {
                let y = y0 + gy as i32;
                if y < 0 || y >= CELL_H as i32 {
                    continue;
                }
                let mut row = 0u32;
                for gx in 0..m.width {
                    let x = x0 + gx as i32;
                    if x < 0 || x >= CELL_W as i32 {
                        continue;
                    }
                    if coverage[gy * m.width + gx] >= INK {
                        row |= 1 << x;
                    }
                }
                bits[y as usize] |= row;
            }
        }
        codes.push(ch as u32);
        rows.push(bits);
    }

    // The codes are emitted in the order above, which is ascending, and the
    // lookup binary-searches them. Asserted rather than trusted, because a
    // future addition in the wrong place would make the search miss silently.
    assert!(codes.windows(2).all(|w| w[0] < w[1]), "the atlas code points are not ascending");

    let path = out.join("glyph_atlas.rs");
    let mut f = std::io::BufWriter::new(
        std::fs::File::create(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
    );
    writeln!(f, "// Generated by build.rs from {FACE} at {PX} px. Do not edit.").unwrap();
    writeln!(f, "pub const CELL_W: usize = {CELL_W};").unwrap();
    writeln!(f, "pub const CELL_H: usize = {CELL_H};").unwrap();
    writeln!(f, "/// The size the atlas was rasterised at, for the record.").unwrap();
    writeln!(f, "pub const GLYPH_PX: f32 = {PX:?};").unwrap();
    writeln!(f, "/// The baseline inside the cell, from the face's own ascent.").unwrap();
    writeln!(f, "pub const BASELINE: usize = {baseline};").unwrap();
    writeln!(f, "pub const GLYPHS: usize = {};", codes.len()).unwrap();
    writeln!(f, "/// Ascending code points, parallel to [`ROWS`].").unwrap();
    writeln!(f, "pub static CODES: [u32; GLYPHS] = [").unwrap();
    for c in &codes {
        writeln!(f, "    {c},").unwrap();
    }
    writeln!(f, "];").unwrap();
    writeln!(
        f,
        "/// One glyph per entry, one cell row per element, bit N set means ink\n\
         /// at column N counting from the left of the cell."
    )
    .unwrap();
    writeln!(f, "pub static ROWS: [[u32; CELL_H]; GLYPHS] = [").unwrap();
    for g in &rows {
        write!(f, "    [").unwrap();
        for r in g.iter() {
            write!(f, "{r},").unwrap();
        }
        writeln!(f, "],").unwrap();
    }
    writeln!(f, "];").unwrap();
    f.flush().unwrap();

    // In the build log, because the brief says measure and report rather than
    // guess, and a number in a log is a number somebody can check.
    println!(
        "cargo:warning=terminal atlas: {} at {PX} px, advance {advance:.3}, line {:.3}, \
         cell {CELL_W}x{CELL_H}, ink {above} above and {below} below a baseline at \
         {baseline}, {} glyphs, {nudged} nudged sideways",
        FACE,
        line.new_line_size,
        codes.len()
    );
}

// --- the sleep and powered-off faces' serif atlas -----------------------------
//
// Round 17c B3. The faces are composed as an 8 bit greymap in plain Rust -
// libra2-ui/src/face.rs - and not by Slint, for one reason worth writing down: the same
// picture has to go on the glass AND into a PGM the halt script draws after
// the launcher is gone, and stock's card is specified to the pixel (cap top at
// a row, a baseline at a row, an ink edge at a column). Slint places a line box
// and not a cap, so a geometry table and a Slint layout could not both be
// right. So the type is drawn from a baked atlas, exactly the way the terminal
// grid's is above and for one of the same three reasons: the shipped binary
// carries no rasteriser, the atlas is identical on every build, and a face
// whose glyphs are missing fails the build.
//
// TWO SIZES, and both are measurements rather than choices. docs/reader-survey/
// photos.md section 3.4 measured stock's sleep card: the heading `Sleeping` has
// an implied em of about 55 px (about 13 pt) and the status lines about 29 px
// (about 7 pt), with the title about 1.9 times the status lines.
//
// UNLIKE THE TERMINAL'S ATLAS THE COVERAGE IS KEPT. The terminal hard
// thresholds so a keystroke can go down as a two-level DU rectangle; this card
// is one GC16 full update over the whole panel either way, and photos.md 3.1
// measured stock's own `Sleeping` at 240 distinct grey levels. Throwing the
// greys away here would be throwing away the one thing that makes 13 pt serif
// readable at arm's length.

/// The face, and it is the launcher's own body serif: ui/theme.slint's
/// `face-serif`, so the words on the sleeping device are set in the same face
/// as the words on every page of it.
const SERIF: &str = "fonts/NotoSerif-Regular.ttf";

/// The heading's size. photos.md 3.4: `Sleeping` measures an ascender of 41 px,
/// a cap of 39 and an x-height of 27, and all three land on an em of about 55
/// within 3 %.
const SERIF_TITLE_PX: f32 = 55.0;

/// The status lines' size. Same table: ascender 23, cap 21, x-height 14, which
/// lands on an em of about 29 within 5 %.
const SERIF_LINE_PX: f32 = 29.0;


/// One size of the atlas: the metrics, and the coverage appended to `blob`.
fn serif_size(
    font: &fontdue::Font,
    chars: &[char],
    px: f32,
    blob: &mut Vec<u8>,
) -> (Vec<String>, i32, f32) {
    let mut rows = Vec::with_capacity(chars.len());
    for &ch in chars {
        let (m, coverage) = font.rasterize(ch, px);
        let at = blob.len();
        blob.extend_from_slice(&coverage);
        rows.push(format!(
            "    Glyph {{ w: {}, h: {}, xmin: {}, ymin: {}, adv: {:?}, at: {at} }},",
            m.width, m.height, m.xmin, m.ymin, m.advance_width
        ));
    }
    // THE CAP HEIGHT IS MEASURED OFF THE FACE, not read out of a table, which
    // is what tools/gen-splash.py does for the splash's own caption
    // (DEVIATIONS 405): `H` has a flat top and a flat bottom, so the rows its
    // ink occupies ARE the cap height at this size.
    let cap = font.metrics('H', px).height as i32;
    let line = font
        .horizontal_line_metrics(px)
        .unwrap_or_else(|| panic!("{SERIF} carries no horizontal line metrics"))
        .new_line_size;
    (rows, cap, line)
}

fn build_serif_atlas(out: &std::path::Path) {
    println!("cargo:rerun-if-changed={SERIF}");

    let bytes = std::fs::read(SERIF)
        .unwrap_or_else(|e| panic!("{SERIF}: {e}. The faces' serif is missing."));
    let font = fontdue::Font::from_bytes(bytes.as_slice(), fontdue::FontSettings::default())
        .unwrap_or_else(|e| panic!("{SERIF}: {e}"));

    let chars = serif_chars();
    for &ch in &chars {
        assert!(
            ch == ' ' || ch == '\u{a0}' || font.lookup_glyph_index(ch) != 0,
            "{SERIF} has no glyph for {ch:?}, which a book's title can carry"
        );
    }

    let mut blob: Vec<u8> = Vec::new();
    let (title_rows, title_cap, title_line) =
        serif_size(&font, &chars, SERIF_TITLE_PX, &mut blob);
    let (line_rows, line_cap, line_line) = serif_size(&font, &chars, SERIF_LINE_PX, &mut blob);

    // Measured against stock rather than assumed. photos.md 3.4 has a cap of
    // 39 px on the heading and 21 on the status lines; a face or a size that
    // walked away from those would make every geometry table in libra2-ui/src/face.rs
    // wrong by the difference, silently.
    assert!(
        (title_cap - 39).abs() <= 2,
        "{SERIF} at {SERIF_TITLE_PX} px has a cap of {title_cap}, and stock's heading measures 39"
    );
    assert!(
        (line_cap - 21).abs() <= 2,
        "{SERIF} at {SERIF_LINE_PX} px has a cap of {line_cap}, and stock's status line measures 21"
    );

    let bin = out.join("serif_atlas.bin");
    std::fs::write(&bin, &blob).unwrap_or_else(|e| panic!("{}: {e}", bin.display()));

    let path = out.join("serif_atlas.rs");
    let mut f = std::io::BufWriter::new(
        std::fs::File::create(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display())),
    );
    writeln!(f, "// Generated by build.rs from {SERIF}. Do not edit.").unwrap();
    writeln!(f, "/// The heading's size in pixels of this panel, photos.md 3.4's em.").unwrap();
    writeln!(f, "pub const TITLE_PX: f32 = {SERIF_TITLE_PX:?};").unwrap();
    writeln!(f, "/// The status lines' size, the same table's smaller em.").unwrap();
    writeln!(f, "pub const LINE_PX: f32 = {SERIF_LINE_PX:?};").unwrap();
    writeln!(f, "/// `H`'s own rows at [`TITLE_PX`], which is the cap height.").unwrap();
    writeln!(f, "pub const TITLE_CAP: i32 = {title_cap};").unwrap();
    writeln!(f, "/// And at [`LINE_PX`].").unwrap();
    writeln!(f, "pub const LINE_CAP: i32 = {line_cap};").unwrap();
    writeln!(f, "/// The face's own line box at each size, for wrapped text.").unwrap();
    writeln!(f, "pub const TITLE_LINE: f32 = {title_line:?};").unwrap();
    writeln!(f, "pub const LINE_LINE: f32 = {line_line:?};").unwrap();
    writeln!(f, "pub const GLYPHS: usize = {};", chars.len()).unwrap();
    writeln!(
        f,
        "/// One glyph: its ink box, where the box sits against the pen and the\n\
         /// baseline, how far the pen then moves, and where its coverage starts\n\
         /// in [`COVERAGE`]. `w * h` bytes from `at`, one byte a pixel, 0 paper\n\
         /// and 255 ink.\n\
         pub struct Glyph {{\n\
         \x20   pub w: u16,\n\
         \x20   pub h: u16,\n\
         \x20   pub xmin: i16,\n\
         \x20   pub ymin: i16,\n\
         \x20   pub adv: f32,\n\
         \x20   pub at: u32,\n\
         }}"
    )
    .unwrap();
    writeln!(f, "/// Ascending code points, parallel to both glyph tables.").unwrap();
    writeln!(f, "pub static CODES: [u32; GLYPHS] = [").unwrap();
    for c in &chars {
        writeln!(f, "    {},", *c as u32).unwrap();
    }
    writeln!(f, "];").unwrap();
    for (name, rows) in [("TITLE", &title_rows), ("LINE", &line_rows)] {
        writeln!(f, "pub static {name}_GLYPHS: [Glyph; GLYPHS] = [").unwrap();
        for r in rows.iter() {
            writeln!(f, "{r}").unwrap();
        }
        writeln!(f, "];").unwrap();
    }
    writeln!(
        f,
        "pub static COVERAGE: &[u8] = include_bytes!(concat!(env!(\"OUT_DIR\"), \
         \"/serif_atlas.bin\"));"
    )
    .unwrap();
    f.flush().unwrap();

    println!(
        "cargo:warning=face atlas: {SERIF} at {SERIF_TITLE_PX} and {SERIF_LINE_PX} px, \
         caps {title_cap} and {line_cap}, lines {title_line:.3} and {line_line:.3}, \
         {} glyphs, {} bytes of coverage",
        chars.len(),
        blob.len()
    );
}

fn main() {
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    build_atlas(&out);
    build_serif_atlas(&out);
}
