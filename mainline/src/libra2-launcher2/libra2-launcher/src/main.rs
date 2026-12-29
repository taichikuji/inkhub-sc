//! `libra2-launcher2`, the binary. Everything it does is in the crate's
//! library, so the harnesses in this workspace can drive the same
//! code the device runs rather than a second copy of it.

fn main() -> Result<(), String> {
    libra2_launcher::main()
}
