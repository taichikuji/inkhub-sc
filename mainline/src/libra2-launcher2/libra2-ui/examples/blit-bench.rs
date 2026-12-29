//! CPU-only benchmark: writes ordinary RAM, never opens or updates the display.
use libra2_ui::{
    fb::{Framebuffer, Rotation},
    refresh::{Refresh, Region},
    twotone::Quantise,
};
use slint::platform::software_renderer::Rgb565Pixel;
use std::{hint::black_box, time::Instant};

fn main() {
    let mut seed = 42u32;
    let source: Vec<_> = (0..1680 * 1264)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            Rgb565Pixel((seed >> 13) as u16)
        })
        .collect();
    for bpp in [16, 32] {
        for rotation in [Rotation::Cw90, Rotation::Cw270] {
            let mut memory = vec![0u8; 1680 * 1264 * (bpp / 8) as usize];
            // SAFETY: memory remains allocated until after fb is dropped.
            let fb = unsafe { Framebuffer::over_slice(1680, 1264, bpp, rotation, &mut memory) };
            let refresh = Refresh {
                waveform: 0,
                mode: 0,
                region: Region::Painted,
            };
            for (name, rect) in [
                ("frame", (0, 0, 1264, 1680)),
                ("partial", (67, 113, 311, 197)),
            ] {
                let mut samples = Vec::new();
                for _ in 0..15 {
                    let start = Instant::now();
                    fb.paint(refresh, |p| {
                        p.rect_quantised(
                            black_box(&source),
                            1264,
                            rect.0,
                            rect.1,
                            rect.2,
                            rect.3,
                            Quantise::Off,
                        )
                    });
                    samples.push(start.elapsed().as_secs_f64() * 1000.0);
                    black_box(&memory);
                    fb.take_sent();
                }
                samples.sort_by(f64::total_cmp);
                let sum: u64 = memory.iter().map(|v| *v as u64).sum();
                println!(
                    "{bpp}bpp {rotation:?} {name}: median_ms={:.3} min_ms={:.3} checksum={sum}",
                    samples[7], samples[0]
                );
            }
        }
    }
}
