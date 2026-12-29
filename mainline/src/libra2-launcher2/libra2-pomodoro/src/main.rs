fn main() {
    if let Err(error) = libra2_pomodoro::run() {
        eprintln!("libra2-pomodoro: {error}");
        std::process::exit(1);
    }
}
