fn main() { if let Err(e) = libra2_minesweeper::run() { eprintln!("Minesweeper: {e}"); std::process::exit(1); } }
