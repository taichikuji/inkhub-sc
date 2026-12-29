//! RSS is parsed as XML, downloaded through the system's TLS-verified curl.
use crate::library::{atomic, id};
use serde_json::{json, Value};
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
#[derive(Clone, Debug, PartialEq)]
pub struct Episode {
    pub title: String,
    pub url: String,
    pub key: String,
    pub extension: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Feed {
    pub title: String,
    pub url: String,
    pub episodes: Vec<Episode>,
}
const FEED_LIMIT: u64 = 16 * 1024 * 1024;
pub fn web_url(value: &str) -> bool {
    value
        .split_once("://")
        .map(|(_, rest)| !rest.starts_with('/'))
        .unwrap_or(false)
        && !value.chars().any(|c| c.is_control() || c.is_whitespace())
        && url::Url::parse(value)
            .map(|u| {
                matches!(u.scheme(), "http" | "https")
                    && u.host_str().is_some()
                    && u.username().is_empty()
                    && u.password().is_none()
            })
            .unwrap_or(false)
}
pub fn parse(xml: &str, url: &str) -> Result<Feed, String> {
    if xml.len() as u64 > FEED_LIMIT {
        return Err(
            "This podcast feed is too large (over 16 MB). Try its recent-episodes feed.".into(),
        );
    }
    let doc =
        roxmltree::Document::parse(xml).map_err(|e| { eprintln!("Listen: podcast XML: {e}"); "This address did not return a readable podcast feed. Search by show name or try its RSS link.".to_string() })?;
    let channel = doc
        .descendants()
        .find(|n| n.has_tag_name("channel"))
        .ok_or("This is not a podcast feed. Search by show name, or paste an Apple Podcasts, Spotify show or RSS link.")?;
    let title = channel
        .children()
        .find(|n| n.has_tag_name("title"))
        .and_then(|n| n.text())
        .unwrap_or("Podcast")
        .trim()
        .to_string();
    let mut episodes = vec![];
    for item in channel
        .children()
        .filter(|n| n.has_tag_name("item"))
        .take(500)
    {
        let Some(enclosure) = item.children().find(|n| n.has_tag_name("enclosure")) else {
            continue;
        };
        let Some(link) = enclosure.attribute("url").filter(|u| web_url(u)) else {
            continue;
        };
        let mime = enclosure
            .attribute("type")
            .unwrap_or("")
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let ext = match mime.as_str() {
            "audio/mpeg" => "mp3",
            "audio/mp4" | "audio/x-m4a" => "m4a",
            "audio/ogg" | "application/ogg" => "ogg",
            "audio/opus" => "opus",
            _ => link
                .split(['?', '#'])
                .next()
                .unwrap_or("")
                .rsplit('.')
                .next()
                .unwrap_or(""),
        };
        let ext = ext.to_ascii_lowercase();
        if !matches!(ext.as_str(), "mp3" | "m4a" | "m4b" | "ogg" | "opus") {
            continue;
        }
        let title = item
            .children()
            .find(|n| n.has_tag_name("title"))
            .and_then(|n| n.text())
            .unwrap_or("Episode")
            .trim()
            .to_string();
        let guid = item
            .children()
            .find(|n| n.has_tag_name("guid"))
            .and_then(|n| n.text())
            .unwrap_or(link);
        let key = id(&format!("{url}\n{guid}"));
        if !episodes.iter().any(|e: &Episode| e.key == key) {
            episodes.push(Episode {
                title,
                url: link.into(),
                key,
                extension: ext.into(),
            });
        }
    }
    if episodes.is_empty() {
        return Err("This feed has no downloadable audio episodes. It may require a subscription or contain only video.".into());
    }
    Ok(Feed {
        title,
        url: url.into(),
        episodes,
    })
}
fn transfer_error(code: i32, http: u16) -> String {
    match (code, http) {
        (_, 404 | 410) => "This podcast address no longer exists. Search by the show’s name.",
        (_, 401 | 403) => "This source requires access permission. Try its public feed or your personal subscriber RSS link.",
        (_, 429) => "This source is receiving too many requests. Wait a moment and try again.",
        (60 | 77, _) => "A secure connection could not be verified. Check the device date and install the latest system update.",
        (5 | 6 | 7, _) => "Cannot reach the podcast source. Check Wi-Fi, then try again.",
        (28, _) => "The podcast source took too long to respond. Check Wi-Fi and try again.",
        (63, _) => "This download is too large for Listen.",
        _ => "The podcast source could not complete the download. Try again shortly.",
    }.into()
}
fn curl(url: &str, output: &Path, limit: u64, seconds: u64) -> Result<String, String> {
    if !web_url(url) {
        return Err("Use a podcast name or an http:// or https:// link.".into());
    }
    let roots = libra2_ui::platform::storage::AppRoots::from_env();
    let bundle = roots.ca_bundle(std::path::Path::new("/etc/ssl/certs/ca-certificates.crt"));
    let mut command = crate::library::child("curl");
    // Buildroot's mbedTLS curl has no default CA path. Also pass this for
    // HTTP links: their redirects may be HTTPS. Never disable verification.
    if bundle.is_file() {
        command.arg("--cacert").arg(&bundle);
    } else if cfg!(target_arch = "arm") || roots.ca_bundle.is_some() {
        return Err(
            "The device’s trusted certificates are missing. Install the latest system update."
                .into(),
        );
    }
    // The shipped curl 8.15 / mbedTLS 3.6.4 stalls in TLS 1.3 with
    // Apple and Megaphone. TLS 1.2 remains certificate-verified. Remove
    // this device-only compatibility cap after a rootfs TLS upgrade.
    if cfg!(target_arch = "arm") {
        command.args(["--tlsv1.2", "--tls-max", "1.2"]);
    }
    let result = command
        .args([
            "--fail",
            "--location",
            "--silent",
            "--show-error",
            "--compressed",
            "--proto",
            "=http,https",
            "--proto-redir",
            "=http,https",
            "--retry",
            "2",
            "--retry-delay",
            "1",
            "--retry-max-time",
            "120",
            "--retry-connrefused",
            "--max-redirs",
            "8",
            "--connect-timeout",
            "15",
            "--speed-limit",
            "100",
            "--speed-time",
            "30",
            "--user-agent",
            "InkHub-Listen/1.0",
            "--max-time",
        ])
        .arg(seconds.to_string())
        .arg("--max-filesize")
        .arg(limit.to_string())
        .arg("--output")
        .arg(output)
        .args([
            "--write-out",
            "%{http_code}\n%{url_effective}",
            "--url",
            url,
        ])
        .output()
        .map_err(|_| {
            "The download service is unavailable. Install the latest system update.".to_string()
        })?;
    let status = String::from_utf8_lossy(&result.stdout);
    let mut lines = status.lines();
    let http = lines.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    if !result.status.success() {
        return Err(transfer_error(result.status.code().unwrap_or(-1), http));
    }
    // The size guard also applies after decompression.
    if fs::metadata(output).map_err(|e| e.to_string())?.len() > limit {
        return Err(transfer_error(63, http));
    }
    Ok(lines
        .next()
        .filter(|s| web_url(s))
        .unwrap_or(url)
        .to_string())
}
fn document(url: &str, state: &Path, limit: u64) -> Result<(String, String), String> {
    fs::create_dir_all(state).map_err(|e| e.to_string())?;
    static NEXT_FETCH: AtomicU64 = AtomicU64::new(0);
    let tmp = state.join(format!(
        "fetch-{}-{}.part",
        std::process::id(),
        NEXT_FETCH.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let effective = curl(url, &tmp, limit, 120)?;
        let text = fs::read_to_string(&tmp)
            .map_err(|_| "This address did not return readable podcast information.".to_string())?;
        Ok((text, effective))
    })();
    let _ = fs::remove_file(tmp);
    result
}
pub fn fetch(url: &str, state: &Path) -> Result<Feed, String> {
    let (text, effective) = document(url, state, FEED_LIMIT)?;
    parse(&text, &effective)
}
#[derive(Clone, Debug, PartialEq)]
pub struct Show {
    pub title: String,
    pub publisher: String,
    pub feed_url: String,
}
#[derive(Debug)]
pub enum Discovery {
    Feed(Feed),
    Shows(Vec<Show>),
}
pub fn directory_results(text: &str) -> Result<Vec<Show>, String> {
    let data: Value = serde_json::from_str(text).map_err(|_| {
        "Podcast search is temporarily unavailable. Try again or use an RSS link.".to_string()
    })?;
    let rows = data["results"]
        .as_array()
        .ok_or("Podcast search returned an unreadable result. Try again shortly.")?;
    let mut shows: Vec<Show> = vec![];
    for r in rows.iter().take(50) {
        let Some(feed) = r["feedUrl"].as_str().filter(|s| web_url(s)) else {
            continue;
        };
        if shows.iter().any(|s| s.feed_url == feed) {
            continue;
        }
        shows.push(Show {
            title: r["collectionName"]
                .as_str()
                .or_else(|| r["trackName"].as_str())
                .unwrap_or("Podcast")
                .into(),
            publisher: r["artistName"].as_str().unwrap_or("").into(),
            feed_url: feed.into(),
        });
    }
    Ok(shows)
}
fn directory(endpoint: &str, key: &str, value: &str, state: &Path) -> Result<Vec<Show>, String> {
    let mut url = url::Url::parse(&format!("https://itunes.apple.com/{endpoint}")).unwrap();
    url.query_pairs_mut()
        .append_pair("media", "podcast")
        .append_pair("entity", "podcast")
        .append_pair("limit", "25")
        .append_pair(key, value);
    let (text, _) = document(url.as_str(), state, 2 * 1024 * 1024)?;
    directory_results(&text)
}
pub fn search(term: &str, state: &Path) -> Result<Vec<Show>, String> {
    directory("search", "term", term, state)
}
fn apple_id(url: &url::Url) -> Option<String> {
    if !matches!(
        url.host_str(),
        Some("podcasts.apple.com" | "itunes.apple.com")
    ) {
        return None;
    }
    url.path_segments()?.find_map(|part| {
        part.strip_prefix("id")
            .filter(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
            .map(str::to_string)
    })
}
// Spotify oEmbed can describe the latest episode even for a /show/ URL.
// Read the show page's explicit title, never guess the show from that episode.
fn spotify_show_title(html: &str) -> Option<String> {
    for tail in html.split("<meta").skip(1).take(256) {
        if !tail.starts_with(char::is_whitespace) {
            continue;
        }
        let mut quote = None;
        let end = tail.char_indices().find_map(|(i, c)| {
            if let Some(q) = quote {
                if c == q {
                    quote = None;
                }
            } else if c == '\'' || c == '"' {
                quote = Some(c);
            } else if c == '>' {
                return Some(i);
            }
            None
        });
        let Some(end) = end else {
            continue;
        };
        let tag = format!("<meta{}/>", tail[..end].trim_end().trim_end_matches('/'));
        let Ok(doc) = roxmltree::Document::parse(&tag) else {
            continue;
        };
        let node = doc.root_element();
        if node.attribute("property") == Some("og:title") {
            return node
                .attribute("content")
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(str::to_string);
        }
    }
    None
}
pub fn discover(input: &str, state: &Path) -> Result<Discovery, String> {
    let input = input.trim();
    if input.is_empty() {
        return Err("Type a podcast name or paste a show link.".into());
    }
    if input.len() > 4096 {
        return Err("That name or link is too long.".into());
    }
    let normalized = if !input.contains("://")
        && !input.contains(char::is_whitespace)
        && input.split('/').next().unwrap_or("").contains('.')
    {
        format!("https://{input}")
    } else {
        input.to_string()
    };
    if !normalized.contains("://") {
        return search(input, state).map(Discovery::Shows);
    }
    if !web_url(&normalized) {
        return Err("Use a podcast name or an http:// or https:// link.".into());
    }
    let mut parsed = url::Url::parse(&normalized).unwrap();
    if matches!(
        parsed.host_str(),
        Some("spotify.link" | "spoti.fi" | "itun.es")
    ) {
        let (_, effective) = document(parsed.as_str(), state, 2 * 1024 * 1024)?;
        parsed = url::Url::parse(&effective)
            .map_err(|_| "This sharing link could not be opened.".to_string())?;
    }
    if let Some(id) = apple_id(&parsed) {
        return directory("lookup", "id", &id, state).map(Discovery::Shows);
    }
    if parsed.host_str() == Some("open.spotify.com") {
        if !parsed
            .path_segments()
            .map(|mut s| s.any(|p| p == "show"))
            .unwrap_or(false)
        {
            return Err("Paste the Spotify show link, rather than an individual episode, or search by the podcast’s name.".into());
        }
        let (text, _) = document(parsed.as_str(), state, 2 * 1024 * 1024)?;
        let title = spotify_show_title(&text)
            .ok_or("This Spotify show could not be identified. Search by its name.")?;
        let shows = search(&title, state)?;
        let exact: Vec<_> = shows
            .iter()
            .filter(|s| s.title.trim().eq_ignore_ascii_case(title.trim()))
            .cloned()
            .collect();
        return Ok(Discovery::Shows(if exact.is_empty() {
            shows
        } else {
            exact
        }));
    }
    fetch(parsed.as_str(), state).map(Discovery::Feed)
}
pub fn destination(root: &Path, feed: &Feed, episode: &Episode) -> PathBuf {
    root.join("podcasts")
        .join(id(&feed.url))
        .join(format!("{}.{}", episode.key, episode.extension))
}
pub fn download(root: &Path, feed: &Feed, episode: &Episode) -> Result<(), String> {
    let dest = destination(root, feed, episode);
    let parent = dest.parent().unwrap();
    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    if dest.is_file() {
        return Ok(());
    }
    let tmp = dest.with_extension("part");
    let result = (|| {
        curl(&episode.url, &tmp, 1024 * 1024 * 1024, 3600)?;
        let file = fs::File::open(&tmp).map_err(|e| e.to_string())?;
        if file.metadata().map_err(|e| e.to_string())?.len() == 0 {
            return Err("The episode download is empty".into());
        }
        file.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
        atomic(
            &dest.with_extension("json"),
            json!({"title":episode.title,"author":feed.title})
                .to_string()
                .as_bytes(),
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}
pub fn store(state: &Path, feeds: &[Feed]) -> io::Result<()> {
    let data:Vec<Value>=feeds.iter().map(|f|json!({"title":f.title,"url":f.url,"episodes":f.episodes.iter().map(|e|json!({"title":e.title,"url":e.url,"key":e.key,"extension":e.extension})).collect::<Vec<_>>()})).collect();
    atomic(
        &state.join("podcasts.json"),
        json!(data).to_string().as_bytes(),
    )
}
pub fn load(state: &Path) -> Vec<Feed> {
    let v = fs::read(state.join("podcasts.json"))
        .ok()
        .and_then(|v| serde_json::from_slice::<Value>(&v).ok())
        .unwrap_or(Value::Null);
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| {
            let url = v["url"].as_str()?.to_string();
            if !web_url(&url) {
                return None;
            }
            let episodes = v["episodes"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|e| {
                    let url = e["url"].as_str()?.to_string();
                    let key = e["key"].as_str()?.to_string();
                    let extension = e["extension"].as_str()?.to_string();
                    if !web_url(&url)
                        || key.len() != 16
                        || !key.chars().all(|c| c.is_ascii_hexdigit())
                        || !matches!(extension.as_str(), "mp3" | "m4b" | "m4a" | "ogg" | "opus")
                    {
                        return None;
                    }
                    Some(Episode {
                        title: e["title"].as_str()?.into(),
                        url,
                        key,
                        extension,
                    })
                })
                .collect();
            Some(Feed {
                title: v["title"].as_str()?.into(),
                url,
                episodes,
            })
        })
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn feed_and_episode_download_round_trip() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
            time::{Duration, Instant},
        };
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", server.local_addr().unwrap());
        let xml = format!("<rss><channel><title>Test &amp; feed</title><item><title>Episode one</title><guid>one</guid><enclosure url=\"{url}/episode.mp3\" type=\"audio/mpeg\"/></item></channel></rss>");
        server.set_nonblocking(true).unwrap();
        let thread = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut served = 0;
            while served < 2 && Instant::now() < deadline {
                match server.accept() {
                    Ok((mut stream, _)) => {
                        stream
                            .set_read_timeout(Some(Duration::from_secs(2)))
                            .unwrap();
                        let mut request = [0; 4096];
                        let n = stream.read(&mut request).unwrap();
                        let request = String::from_utf8_lossy(&request[..n]);
                        let body = if request.starts_with("GET /feed ") {
                            xml.as_bytes()
                        } else {
                            b"ID3-test-enclosure"
                        };
                        write!(
                            stream,
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                        .unwrap();
                        stream.write_all(body).unwrap();
                        served += 1;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(10))
                    }
                    Err(e) => panic!("{e}"),
                }
            }
            assert_eq!(served, 2);
        });
        let root = std::env::temp_dir().join(format!("listen-download-{}", std::process::id()));
        let feed = fetch(&format!("{url}/feed"), &root).unwrap();
        download(&root, &feed, &feed.episodes[0]).unwrap();
        let path = destination(&root, &feed, &feed.episodes[0]);
        assert_eq!(fs::read(&path).unwrap(), b"ID3-test-enclosure");
        assert!(!path.with_extension("part").exists());
        let tags: Value =
            serde_json::from_slice(&fs::read(path.with_extension("json")).unwrap()).unwrap();
        assert_eq!(tags["author"], "Test & feed");
        store(&root, &[feed.clone()]).unwrap();
        assert_eq!(load(&root), vec![feed]);
        thread.join().unwrap();
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn rss_entities_enclosures_and_duplicates() {
        let f=parse(r#"<rss><channel><title>A &amp; B</title><item><title><![CDATA[Part <one>]]></title><guid>x</guid><enclosure url="https://a.test/audio?id=1&amp;t=2" type="audio/mpeg"/></item><item><guid>x</guid><enclosure url="https://a.test/a.mp3"/></item><item><enclosure url="file:///etc/passwd" type="audio/mpeg"/></item></channel></rss>"#,"https://a.test/rss").unwrap();
        assert_eq!(f.title, "A & B");
        assert_eq!(f.episodes.len(), 1);
        assert_eq!(f.episodes[0].title, "Part <one>");
        assert!(f.episodes[0].url.ends_with("id=1&t=2"));
    }
    #[test]
    fn reject_local_protocols() {
        for u in [
            "file:///tmp/a",
            "ftp://host/a",
            "https:///a",
            "https://a\nx",
        ] {
            assert!(!web_url(u))
        }
        assert!(web_url("https://example.com/feed"));
    }
    #[test]
    fn rejects_entities() {
        assert!(parse(r#"<!DOCTYPE rss [<!ENTITY x SYSTEM "file:///etc/passwd">]><rss><channel><title>&x;</title></channel></rss>"#,"https://a.test").is_err());
    }
    #[test]
    fn directory_ignores_non_public_feeds_and_duplicates() {
        let shows = directory_results(
            r#"{"results":[
            {"collectionName":"A & B","artistName":"BBC","feedUrl":"https://example.org/rss"},
            {"collectionName":"Duplicate","feedUrl":"https://example.org/rss"},
            {"collectionName":"Exclusive"},
            {"feedUrl":"file:///private"},
            {"trackName":"Second","feedUrl":"https://other.org/feed"}
        ]}"#,
        )
        .unwrap();
        assert_eq!(shows.len(), 2);
        assert_eq!(shows[0].publisher, "BBC");
        assert_eq!(shows[1].title, "Second");
        assert!(directory_results("<html>upstream failure</html>").is_err());
    }
    #[test]
    fn spotify_uses_the_show_title_not_latest_episode() {
        let html = r#"<html><head><meta charset="utf-8"><meta content="The Vergecast" property="og:title"/></head><body><script>{"title":"The tech that made a 2-hour marathon possible"}</script></body></html>"#;
        assert_eq!(spotify_show_title(html).as_deref(), Some("The Vergecast"));
        assert_eq!(
            spotify_show_title("<meta property='og:title' content='A &amp; B > C'>").as_deref(),
            Some("A & B > C")
        );
        assert!(spotify_show_title("<html>Sign in</html>").is_none());
    }
    #[test]
    fn apple_links_are_host_checked() {
        for link in [
            "https://podcasts.apple.com/gb/podcast/the-vergecast/id430333725?i=1",
            "https://itunes.apple.com/podcast/id430333725",
        ] {
            assert_eq!(
                apple_id(&url::Url::parse(link).unwrap()).as_deref(),
                Some("430333725")
            );
        }
        for link in [
            "https://podcasts.apple.com.fake.org/id430333725",
            "https://example.org/id430333725",
            "https://podcasts.apple.com/idbad",
            "https://podcasts.apple.com/id",
        ] {
            assert!(apple_id(&url::Url::parse(link).unwrap()).is_none());
        }
        assert!(!web_url("https://username:password@example.org/rss"));
    }
    #[test]
    fn actionable_errors_and_audio_mime_parameters() {
        assert!(transfer_error(60, 0).contains("verified"));
        assert!(transfer_error(22, 404).contains("no longer exists"));
        assert!(transfer_error(28, 0).contains("Wi-Fi"));
        assert!(
            parse("<html><title>Website</title></html>", "https://example.org")
                .unwrap_err()
                .contains("Search by show name")
        );
        assert!(parse("<rss><channel/></rss>", "https://example.org")
            .unwrap_err()
            .contains("no downloadable audio"));
        let feed = parse(r#"<rss><channel><item><enclosure url="https://example.org/audio" type="Audio/MPEG; charset=binary"/></item></channel></rss>"#, "https://example.org/rss").unwrap();
        assert_eq!(feed.episodes[0].extension, "mp3");
        assert!(parse(
            &" ".repeat(FEED_LIMIT as usize + 1),
            "https://example.org/rss"
        )
        .unwrap_err()
        .contains("too large"));
    }
    #[test]
    fn paths_ignore_remote_titles() {
        let f = Feed {
            url: "https://a.test/rss".into(),
            title: "../../escape".into(),
            episodes: vec![],
        };
        let e = Episode {
            title: "../../escape".into(),
            url: "https://a.test/x.mp3".into(),
            key: id("x"),
            extension: "mp3".into(),
        };
        assert!(destination(Path::new("/books"), &f, &e).starts_with("/books/podcasts"));
    }
}
