//! Translate only the already verified HWCONFIG and NTX windows in RAM.
//! Each stock row is 100 consecutive [brightness A, B, current A, B] points.
#[path = "../../src/libra2-launcher2/libra2-ui/src/libra2_b.rs"]
mod libra2_b;

use std::io::{self, Write};

fn main() -> io::Result<()> {
    let hw = std::fs::read("/lib/firmware/b-hw")?;
    let fw = std::fs::read("/lib/firmware/b-catalogue")?;
    let mut head = vec![0; 1286 * 512];
    head[1024 * 512..1026 * 512].copy_from_slice(&hw);
    head[1030 * 512..].copy_from_slice(&fw);
    let table = libra2_b::Calibration::parse(&head)
        .ok_or_else(|| io::Error::other("NTX light calibration rejected"))?;
    eprintln!("Light calibration OK, {} rows, {} approximate centre matches",
              table.mainline_differences().0, table.centre_candidates());
    let mut out = io::stdout().lock();
    for warmth in 0..=100 {
        for percent in 1..=100 {
            let v = table.lookup(percent, warmth).unwrap();
            out.write_all(&[v.warm.brightness, v.cool.brightness,
                            v.warm.current.unwrap(), v.cool.current.unwrap()])?;
        }
    }
    out.flush()
}
