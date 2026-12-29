//! cre-dump: render one page of a book to a PGM, from Rust.
//!
//! The same thing `mainline/src/crengine-shim/test/shim_test.c` does from C,
//! with the same page size, the same font, the same margins and the same
//! hyphenation language, so the two can be compared byte for byte. That
//! comparison is round 2's acceptance:
//! `mainline/build-crengine-rs.sh` builds this natively and again for armv7,
//! runs the armv7 one under qemu-arm-static, and requires the three PGMs, C
//! and native Rust and armv7 Rust, to be identical.
//!
//!     cre-dump BOOK PAGE OUT.pgm [--font-size N] [--fonts DIR] [--data DIR]
//!
//! The font directory comes from `--fonts` or `CRE_FONT_DIR`, and there is no
//! default: the engine has no font database to fall back on, and a reader that
//! guessed would render a page of nothing. The data directory comes from
//! `--data` or `CRE_DATA_DIR`, and falls back to the `share/crengine-ng` of
//! the prefix this binary was linked against, which is the one that matches
//! the engine inside it.

use std::env;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crengine::Engine;

/// The panel, portrait, as the launcher presents it. Same numbers as the C
/// test, on purpose.
const PAGE_W: u32 = 1264;
const PAGE_H: u32 = 1680;
const PAGE_DPI: u32 = 300;
const FONT_FACE: &str = "Noto Serif";
const FONT_SIZE: u32 = 44;
const MARGIN_PX: u32 = 60;
const LINE_SPACING: u32 = 100;
const HYPH_LANG: &str = "en-GB";

const USAGE: &str = "\
usage: cre-dump BOOK PAGE OUT.pgm [--font-size N] [--fonts DIR] [--data DIR]

Renders one page of a book into an 8 bit greyscale PGM, at 1264x1680 and 300
dpi with Noto Serif, which is what the panel gets.

  --font-size N   pixels, default 44
  --fonts DIR     the font directory, or CRE_FONT_DIR. Required.
  --data DIR      the engine's data directory, or CRE_DATA_DIR. Defaults to
                  share/crengine-ng under the prefix this binary was linked
                  against.
";

struct Args {
    book: PathBuf,
    page: u32,
    out: PathBuf,
    font_size: u32,
    fonts: PathBuf,
    data: PathBuf,
}

fn main() -> ExitCode {
    let args = match parse_args() {
        Ok(Some(args)) => args,
        Ok(None) => {
            print!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("cre-dump: {message}");
            eprint!("{USAGE}");
            return ExitCode::from(2);
        }
    };

    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("cre-dump: {message}");
            ExitCode::FAILURE
        }
    }
}

fn parse_args() -> Result<Option<Args>, String> {
    let mut positional: Vec<String> = Vec::new();
    let mut font_size = FONT_SIZE;
    let mut fonts: Option<PathBuf> = None;
    let mut data: Option<PathBuf> = None;

    let mut argv = env::args().skip(1);
    while let Some(arg) = argv.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(None),
            "--font-size" => {
                let value = argv.next().ok_or("--font-size needs a number")?;
                font_size = value
                    .parse()
                    .map_err(|_| format!("--font-size {value} is not a number of pixels"))?;
            }
            "--fonts" => {
                fonts = Some(PathBuf::from(
                    argv.next().ok_or("--fonts needs a directory")?,
                ));
            }
            "--data" => {
                data = Some(PathBuf::from(argv.next().ok_or("--data needs a directory")?));
            }
            other if other.starts_with("--") => {
                return Err(format!("unknown argument: {other}"));
            }
            other => positional.push(other.to_string()),
        }
    }

    if positional.len() != 3 {
        return Err(format!(
            "expected BOOK PAGE OUT.pgm, got {} argument(s)",
            positional.len()
        ));
    }
    let page: u32 = positional[1]
        .parse()
        .map_err(|_| format!("{} is not a page number", positional[1]))?;
    if page == 0 {
        return Err("pages are numbered from 1".to_string());
    }

    let fonts = match fonts.or_else(|| env::var_os("CRE_FONT_DIR").map(PathBuf::from)) {
        Some(dir) => dir,
        None => {
            return Err(
                "no font directory. Pass --fonts DIR or set CRE_FONT_DIR: the engine has no \
                 font database to fall back on"
                    .to_string(),
            )
        }
    };
    let data = data
        .or_else(|| env::var_os("CRE_DATA_DIR").map(PathBuf::from))
        .unwrap_or_else(|| Path::new(crengine::PREFIX).join("share/crengine-ng"));

    Ok(Some(Args {
        book: PathBuf::from(&positional[0]),
        page,
        out: PathBuf::from(&positional[2]),
        font_size,
        fonts,
        data,
    }))
}

fn run(args: &Args) -> Result<(), String> {
    let version = crengine::engine_version().map_err(|e| e.to_string())?;
    println!("engine: {version}");
    println!("fonts: {}", args.fonts.display());
    println!("data: {}", args.data.display());

    let mut engine = Engine::new(&args.fonts, &args.data).map_err(|e| e.to_string())?;
    engine.set_page_size(PAGE_W, PAGE_H).map_err(str_of)?;
    engine.set_dpi(PAGE_DPI).map_err(str_of)?;
    engine.set_font_face(FONT_FACE, false).map_err(str_of)?;
    engine.set_font_size(args.font_size).map_err(str_of)?;
    engine.set_line_spacing(LINE_SPACING).map_err(str_of)?;
    engine
        .set_margins(MARGIN_PX, MARGIN_PX, MARGIN_PX, MARGIN_PX)
        .map_err(str_of)?;
    engine.set_justify(Some(true)).map_err(str_of)?;
    engine.set_embedded_styles(true).map_err(str_of)?;
    engine
        .set_hyphenation_language(HYPH_LANG)
        .map_err(str_of)?;

    let mut book = engine.open(&args.book).map_err(str_of)?;
    let pages = book.page_count().map_err(str_of)?;
    println!("font: {FONT_FACE} {}", args.font_size);
    println!("pagecount: {pages}");
    println!("title: {}", book.title().map_err(str_of)?);
    if args.page > pages {
        return Err(format!(
            "asked for page {} of a {pages} page book",
            args.page
        ));
    }

    book.go_to_page(args.page).map_err(str_of)?;
    let pitch = PAGE_W as usize;
    let mut pixels = vec![0u8; pitch * PAGE_H as usize];
    book.render_page(&mut pixels, pitch).map_err(str_of)?;

    write_pgm(&args.out, &pixels, PAGE_W, PAGE_H)?;
    println!("page: {}", args.page);
    println!("file: {}", args.out.display());
    println!("ink: {}", pixels.iter().filter(|b| **b < 250).count());
    let mut seen = [false; 256];
    for b in &pixels {
        seen[*b as usize] = true;
    }
    println!("levels: {}", seen.iter().filter(|s| **s).count());
    println!("percent: {}", book.percent_read().map_err(str_of)?);
    Ok(())
}

fn str_of(e: crengine::Error) -> String {
    e.to_string()
}

/// Binary PGM, the same header the C test writes, so the two files can be
/// compared with cmp rather than with a picture viewer and an opinion.
fn write_pgm(path: &Path, pixels: &[u8], width: u32, height: u32) -> Result<(), String> {
    let file = File::create(path).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    let mut out = BufWriter::new(file);
    write!(out, "P5\n{width} {height}\n255\n")
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    out.write_all(pixels)
        .map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    out.flush()
        .map_err(|e| format!("cannot write {}: {e}", path.display()))
}
