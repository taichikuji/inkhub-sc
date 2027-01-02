//! Decode a verified head locally or just its signed HWCONFIG and NTX windows in RAM.
#[path = "../mainline/src/libra2-launcher2/libra2-ui/src/libra2_b.rs"]
mod libra2_b;

use std::io::{self, Read};

fn main() -> io::Result<()> {
    let mut prefix = vec![0; 1286 * 512];
    let mut input = io::stdin().lock();
    let windows = std::env::args().nth(1).as_deref() == Some("--windows");
    if windows {
        input.read_exact(&mut prefix[1024 * 512..1026 * 512])?;
        input.read_exact(&mut prefix[1030 * 512..])?;
        if input.read(&mut [0])? != 0 || prefix[1024 * 512 + 61] != 2 {
            return Err(io::Error::other("Expected B dual-colour windows"));
        }
    } else {
        input.read_exact(&mut prefix)?;
    }
    let table = libra2_b::Calibration::parse(&prefix)
        .ok_or_else(|| io::Error::other("unrecognized E70K10B light calibration"))?;
    let (rows, current, cutoff) = table.mainline_differences();
    // Reference only. Never substitute this unit's selectors for NTX data.
    let cold = table.lookup(20, 0).unwrap();
    let matches =
        cold.codes() == (0, 149) && cold.warm.current == Some(3) && cold.cool.current == Some(2);
    if windows {
        if rows != 11 || table.raw_color(100) != Some(0) || !matches {
            return Err(io::Error::other("Nickel 20% cold reference mismatch"));
        }
        let first = table.lookup(24, 0).unwrap();
        if first.codes() == (0, 0) {
            return Err(io::Error::other("Empty NTX cold start point"));
        }
        println!("NTX warm row 0. First nonzero bank at 24% cold: {}",
            if first.warm.brightness != 0 { "A" } else { "B" });
        println!("Nickel 20% cold codes and both selectors match NTX. Light blocked.");
        return Ok(());
    }
    println!(
        "{rows} rows. Bank samples differing from fixed current: {current}, below cutoff: {cutoff}"
    );
    println!(
        "Nickel 20% cold reference: codes and selectors match={matches} (no electrical clearance)"
    );
    // Emit no firmware, hardware IDs or per-unit current selectors.
    for warmth in [0, 100] {
        for percent in [0, 20, 50, 100] {
            let pair = table.lookup(percent, warmth).unwrap().codes();
            println!("{percent}% warmth {warmth}% warm/cool {pair:?}");
        }
    }
    println!(
        "Both approximate centre observations match {} colour row(s).",
        table.centre_candidates()
    );
    Ok(())
}
