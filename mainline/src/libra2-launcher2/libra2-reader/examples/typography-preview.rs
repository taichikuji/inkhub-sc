//! Render the real reader root without the engine or the all-app preview.
//! Run on Max: cargo run --offline --locked -p libra2-reader
//! --example typography-preview -- /out/reader-typography
//! Append --landscape to check the wide surface too.
//!
//! Metadata stays in Rust so this probe cannot supply missing Slint literals.

use libra2_reader::{readerui::ReaderWindow, sheets, view};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, WindowAdapter};
use slint::ComponentHandle;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

const MARKS: [char; 6] = ['‘', '’', '“', '”', '—', '…'];

struct Host {
    window: Rc<MinimalSoftwareWindow>,
    start: Instant,
}

impl Platform for Host {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.start.elapsed()
    }

    fn cursor_flash_cycle(&self) -> Duration {
        Duration::ZERO
    }
}

fn render(
    window: &MinimalSoftwareWindow,
    win: &ReaderWindow,
    state: &view::View,
    pixels: &mut [Rgb565Pixel],
    w: usize,
) {
    view::publish(win, state);
    for _ in 0..2 {
        slint::platform::update_timers_and_animations();
        window.request_redraw();
        window.draw_if_needed(|renderer| {
            renderer.render(pixels, w);
        });
    }
}

// The actual TOC rows occupy 220 + row * 82 through the next rule. Count
// their text only, excluding the horizontal rules and scroll indicator.
fn row_ink(pixels: &[Rgb565Pixel], row: usize, w: usize) -> usize {
    let top = 220 + row * 82;
    (top + 2..top + 78)
        .flat_map(|y| (93..w - 146).map(move |x| y * w + x))
        .filter(|&i| (pixels[i].0 >> 5) & 63 < 54)
        .count()
}

fn write_bmp(path: &Path, pixels: &[Rgb565Pixel], w: usize, h: usize) -> std::io::Result<()> {
    // w * 3 is already aligned to a four-byte BMP row.
    let mut bytes = Vec::with_capacity(54 + w * h * 3);
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&((54 + w * h * 3) as u32).to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&54u32.to_le_bytes());
    bytes.extend_from_slice(&40u32.to_le_bytes());
    bytes.extend_from_slice(&(w as i32).to_le_bytes());
    bytes.extend_from_slice(&(h as i32).to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&24u16.to_le_bytes());
    bytes.extend_from_slice(&[0; 24]);
    for y in (0..h).rev() {
        for x in 0..w {
            let pixel = pixels[y * w + x].0;
            bytes.extend_from_slice(&[
                ((pixel & 31) * 255 / 31) as u8,
                (((pixel >> 5) & 63) * 255 / 63) as u8,
                (((pixel >> 11) & 31) * 255 / 31) as u8,
            ]);
        }
    }
    std::fs::write(path, bytes)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (w, h) = if std::env::args().any(|arg| arg == "--landscape") {
        (1680, 1264)
    } else {
        (1264, 1680)
    };
    let out = std::env::args().nth(1).unwrap_or_else(|| "/out/reader-typography".into());
    let out = Path::new(&out);
    std::fs::create_dir_all(out)?;
    let window = MinimalSoftwareWindow::new(RepaintBufferType::ReusedBuffer);
    slint::platform::set_platform(Box::new(Host { window: window.clone(), start: Instant::now() }))?;
    let win = ReaderWindow::new()?;
    window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
    win.show()?;

    let mut state = view::View::new(w, h);
    state.at.title = "Editor’s — ‘Note’ “Title”…".into();
    state.at.chapter = state.at.title.clone();
    state.at.page = 2;
    state.at.pages = 20;
    state.sheet = sheets::Sheet::Toc;
    state.toc = (1..=2)
        .map(|page| sheets::TocItem { title: "HH".into(), depth: 1, page, position: format!("/body/p[{page}]") })
        .collect();
    assert_eq!(state.toc_current(), Some(1));
    let mut pixels = vec![Rgb565Pixel(0xffff); w * h];
    render(&window, &win, &state, &mut pixels, w);
    let baseline = [row_ink(&pixels, 0, w), row_ink(&pixels, 1, w)];
    assert!(baseline.iter().all(|&ink| ink > 100), "TOC probe contains no text");

    // Compare each mark against HH in both the regular and current bold row.
    // A missing embedded glyph contributes no ink even if it has an advance.
    for mark in MARKS {
        for entry in &mut state.toc {
            entry.title = format!("H{mark}H");
        }
        render(&window, &win, &state, &mut pixels, w);
        for row in 0..2 {
            let ink = row_ink(&pixels, row, w);
            println!("U+{:04X}, {} serif: {} extra ink pixels", mark as u32, if row == 0 { "regular" } else { "bold" }, ink as i64 - baseline[row] as i64);
            assert!(ink > baseline[row] + 5, "U+{:04X} contributes no glyph ink in row {row}", mark as u32);
        }
    }
    for (i, entry) in state.toc.iter_mut().enumerate() {
        entry.title = format!("{}: Editor’s — ‘Note’ “Title”…", if i == 0 { "Regular" } else { "Current" });
    }
    render(&window, &win, &state, &mut pixels, w);
    let shot = out.join("reader-toc-typography.bmp");
    write_bmp(&shot, &pixels, w, h)?;
    println!("{}", shot.display());

    state.at.title = "Table of contents spacing".into();
    state.toc = (1..=4).map(|depth| sheets::TocItem {
        title: if depth == 4 {
            "An unusually long chapter title that should use the available row width before it is elided at the right edge of the list".into()
        } else { format!("Chapter at level {depth}") },
        depth, page: depth as usize, position: format!("/body/p[{depth}]")
    }).collect();
    render(&window, &win, &state, &mut pixels, w);
    for row in 0..3 {
        let top = 220 + row * 82;
        let left = (70..w - 146).find(|&x| (top + 2..top + 78)
            .any(|y| (pixels[y * w + x].0 >> 5) & 63 < 32)).expect("row has ink");
        let expected = 93 + row * 40;
        assert!((expected..expected + 5).contains(&left), "level {row}: text starts at {left}, expected {expected}");
        println!("level {row}: first ink at x={left}, row width {}", w - 239 - row * 40);
    }
    let shot = out.join("reader-toc-spacing.bmp");
    write_bmp(&shot, &pixels, w, h)?;
    println!("{}", shot.display());
    Ok(())
}
