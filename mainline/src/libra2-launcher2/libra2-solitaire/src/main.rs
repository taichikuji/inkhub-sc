fn main() { if let Err(e) = libra2_solitaire::run() { eprintln!("Solitaire: {e}"); std::process::exit(1); } }
