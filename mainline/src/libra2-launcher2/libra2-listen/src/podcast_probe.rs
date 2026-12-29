//! Bench the actual discovery/transfer code without changing subscriptions.
use libra2_listen::podcasts::{self, Discovery};
fn main() {
    let query = std::env::args().nth(1).expect("podcast name or link");
    let state = std::env::temp_dir().join(format!("listen-probe-{}", std::process::id()));
    let result = podcasts::discover(&query, &state);
    let _ = std::fs::remove_dir_all(state);
    match result {
        Ok(Discovery::Feed(feed)) => println!(
            "Feed: {} | {} episodes | {}",
            feed.title,
            feed.episodes.len(),
            feed.url
        ),
        Ok(Discovery::Shows(shows)) => {
            println!("{} shows", shows.len());
            for show in shows {
                println!("{} | {} | {}", show.title, show.publisher, show.feed_url);
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
