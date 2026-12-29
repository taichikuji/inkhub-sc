//! `libra2-reader`, the binary. Everything it does is in the crate's library,
//! behind the `reader` feature with the engine, so the harnesses in this
//! workspace can drive the same code the device runs rather than a second copy
//! of it.

fn main() {
    libra2_reader::app::main()
}
