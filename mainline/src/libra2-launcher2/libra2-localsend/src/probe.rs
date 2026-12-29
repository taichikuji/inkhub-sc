fn main() {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("send") {
        libra2_localsend::network::bench_send(&args[2], std::path::Path::new(&args[3])).unwrap();
    } else {
        libra2_localsend::preview(std::path::Path::new(
            args.get(1).expect("preview output directory"),
        ))
        .unwrap();
    }
}
