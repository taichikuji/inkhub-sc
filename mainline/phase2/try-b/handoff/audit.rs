//! E70K10B signed RAM windows only. No device access or raw table output.
#[path = "../../../src/libra2-launcher2/libra2-ui/src/libra2_b.rs"]
mod libra2_b;

use libra2_b::{Calibration, Light};
use std::io::{self, Read};

fn main() -> io::Result<()> {
    let mut head = vec![0; 1286 * 512];
    let mut input = io::stdin().lock();
    input.read_exact(&mut head[1024 * 512..1026 * 512])?;
    input.read_exact(&mut head[1030 * 512..])?;
    if input.read(&mut [0])? != 0 || head[1024 * 512 + 61] != 2 {
        return Err(io::Error::other("Expected B dual-colour windows"));
    }
    let table =
        Calibration::parse(&head).ok_or_else(|| io::Error::other("Calibration rejected"))?;
    let (rows, different, _) = table.mainline_differences();
    if rows != 11 {
        return Err(io::Error::other("Expected 11 verified colour rows"));
    }
    // Visit each physical row once, then verify every rounded UI position.
    let (mut a_first, mut b_first, mut low, mut zero_selector) = (0, 0, 0, 0);
    for warmth in 0..=100 {
        if table.lookup(0, warmth) != Some(Light::default()) {
            return Err(io::Error::other("Off mapping failed"));
        }
        for brightness in 1..=100 {
            let point = table.lookup(brightness, warmth).unwrap();
            let nearest = (warmth + 5) / 10 * 10;
            if table.lookup(brightness, nearest) != Some(point) {
                return Err(io::Error::other("Non-stock warmth mapping"));
            }
            if warmth != nearest {
                continue;
            }
            for bank in [point.warm, point.cool] {
                if (1..=3).contains(&bank.brightness) {
                    low += 1;
                }
                if bank.current == Some(0) {
                    zero_selector += 1;
                }
            }
            if point.warm.brightness != 0 {
                a_first += 1;
            } else if point.cool.brightness != 0 {
                b_first += 1;
            }
        }
    }
    println!(
        "Light mapping: 10201 pairs, {rows} rows, {} approximate centre matches",
        table.centre_candidates()
    );
    println!(
        "First nonzero code: A={a_first} B={b_first} neither={}",
        1100 - a_first - b_first
    );
    println!("Bank samples: below minimum (1..3)={low} zero selector={zero_selector} differing from fixed current={different}");
    // Mimitchi's B-only case: regmap skips an unchanged I_A after chip_init.
    let cold = table.lookup(20, 0).unwrap();
    println!(
        "20% cold: I_A update after init={}",
        cold.warm.current != Some(0)
    );
    Ok(())
}
