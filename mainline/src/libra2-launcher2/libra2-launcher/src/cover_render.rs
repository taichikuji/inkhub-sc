//! Cover artwork uses sixteen tones on every supported device.
pub use libra2_ui::cover_render::*;

/// Cache the image at the plate's physical inner size. Original artwork stays
/// untouched; layout and containment are part of the rendered cache identity.
pub fn image(
    path: &std::path::Path, width: f32, height: f32, contain: bool,
    cache: &mut crate::imgcache::Cache<slint::Image>,
) -> Option<slint::Image> {
    let scale = libra2_ui::platform::current().map_or(1.0, |p|
        libra2_ui::platform::ui_scale(p.display.width));
    let w = ((width - 2.0) * scale).round().max(1.0) as usize;
    let h = ((height - 2.0) * scale).round().max(1.0) as usize;
    let mut key = crate::imgcache::Key::of(path)?;
    key.path = path.with_extension(format!("pgm-{w}x{h}-{contain}-grey16-v1"));
    cache.get_or_insert(key, || {
        let source = libra2_ui::face::read_pgm(&std::fs::read(path).ok()?).ok()?;
        Some(libra2_ui::face::image(&fit(&source, w, h, contain)))
    })
}

fn fit(source: &libra2_ui::face::Grey, w: usize, h: usize, contain: bool) -> libra2_ui::face::Grey {
    let (dw, dh) = if contain {
        let fit = (w as f64 / source.w as f64).min(h as f64 / source.h as f64);
        ((source.w as f64 * fit).round().max(1.0) as usize,
         (source.h as f64 * fit).round().max(1.0) as usize)
    } else { (w, h) };
    let resized = libra2_ui::face::resample(source, dw, dh);
    let pixels = render(&resized.px, dw, dh, dw, dh);
    // Containment is resolved before Slint sees the image, so its scaling
    // cannot blend the dither back into intermediate grey values.
    let mut fitted = libra2_ui::face::Grey::paper(w, h);
    let (x, y) = ((w-dw)/2, (h-dh)/2);
    for row in 0..dh {
        fitted.px[(y+row)*w+x..(y+row)*w+x+dw]
            .copy_from_slice(&pixels[row*dw..(row+1)*dw]);
    }
    fitted
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn downsampled_covers_keep_mean_tone_and_containment() {
        // Bilinear decimation aliases this fine pattern to black. Area
        // filtering should retain its average even in a small Library plate.
        let source = libra2_ui::face::Grey { w: 768, h: 12,
            px: (0..768*12).map(|i| if i%3==1 {0} else {255}).collect() };
        let filled = fit(&source, 256, 4, false);
        assert!(filled.px.iter().all(|&v| v == 170));
        let contained = fit(&source, 256, 40, true);
        assert_eq!(contained.px.len(), 256*40);
        assert!(contained.px.iter().all(|v| v%17==0));
        assert!(contained.px[..18*256].iter().all(|&v| v==255));
        assert_eq!(&contained.px[18*256..22*256], filled.px.as_slice());
        assert_eq!(source.px[1], 0);
    }
}
