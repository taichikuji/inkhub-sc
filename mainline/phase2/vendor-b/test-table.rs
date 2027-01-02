// Feed the ARM vendor replay the same synthetic catalogue and the Rust results.
#[path = "../../src/libra2-launcher2/libra2-ui/src/libra2_b.rs"]
mod libra2_b;

use std::io::{self, Read, Write};

fn main() -> io::Result<()> {
    let mut head = vec![0; 1286 * 512];
    let mut input = io::stdin().lock();
    input.read_exact(&mut head[1024 * 512..1026 * 512])?;
    let fw = &mut head[1030 * 512..];
    input.read_exact(fw)?;
    // Populate otherwise empty fixture entries with asymmetric bank values.
    for (r, row) in fw[180..].chunks_exact_mut(844).take(11).enumerate() {
        for p in 0..100 {
            if row[36 + p] == 0 && row[236 + p] == 0 {
                row[36 + p] = (4 + p + 11 * r) as u8;
                row[236 + p] = (245 - p - 9 * r) as u8;
                row[136 + p] = if p % 2 == 0 { 255 } else { (1 + r) as u8 };
            }
        }
    }
    let mut out = io::stdout().lock();
    out.write_all(&fw[108..124])?;
    out.write_all(&fw[180..180 + 11 * 844])?;
    let table = libra2_b::Calibration::parse(&head).unwrap();
    for warmth in 0..=100 {
        out.write_all(&[table.raw_color(warmth).unwrap() as u8])?;
        for percent in 1..=100 {
            let pair = table.lookup(percent, warmth).unwrap();
            out.write_all(&[
                pair.warm.brightness,
                pair.cool.brightness,
                pair.warm.current.unwrap(),
                pair.cool.current.unwrap(),
            ])?;
        }
    }
    Ok(())
}
