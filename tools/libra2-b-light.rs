//! Read only the catalogue window of a local verified stock head.
#[path = "../mainline/src/libra2-launcher2/libra2-ui/src/libra2_b.rs"]
mod libra2_b;

use std::io::{self, Read};

fn main() -> io::Result<()> {
    let mut prefix = vec![0; 1286 * 512];
    io::stdin().read_exact(&mut prefix)?;
    let table = libra2_b::Calibration::parse(&prefix)
        .ok_or_else(|| io::Error::other("unrecognized E70K10B light calibration"))?;
    let (rows, current, cutoff) = table.mainline_differences();
    println!(
        "{rows} rows. Bank samples differing from fixed current: {current}, below cutoff: {cutoff}"
    );
    // Reference only. Never substitute this unit's selectors for NTX data.
    let cold = table.lookup(20, 0).unwrap();
    let matches =
        cold.codes() == (0, 149) && cold.warm.current == Some(3) && cold.cool.current == Some(2);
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
