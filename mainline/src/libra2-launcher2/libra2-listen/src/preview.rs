fn main() {
    libra2_listen::preview(std::path::Path::new(
        &std::env::args().nth(1).expect("output directory"),
    ))
    .unwrap();
}
