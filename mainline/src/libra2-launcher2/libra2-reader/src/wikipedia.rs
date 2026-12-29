//! Wikipedia lookups: bounded fetches through the launcher's curl helper.
//! Only an explicit lookup sends the selected text to en.wikipedia.org.
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::os::unix::process::CommandExt;
use serde_json::Value;

pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_QUERY: usize = 512;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request { pub title: String, pub article: bool }
impl Request {
    pub fn new(text: &str, article: bool) -> Result<Self, String> {
        let text = if article { text } else {
            text.trim_matches(|c: char| c.is_whitespace() || matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | '"' | '“' | '”' | '‘' | '’'))
        };
        let title = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if title.is_empty() { return Err("Select a word or phrase first.".into()); }
        if title.len() > MAX_QUERY { return Err("Select a shorter phrase for Wikipedia.".into()); }
        Ok(Self { title, article })
    }
    pub fn url(&self) -> String {
        let path = if self.article { "w/rest.php/v1/page" } else { "api/rest_v1/page/summary" };
        format!("https://en.wikipedia.org/{path}/{}{}", encode(&self.title), if self.article { "/html" } else { "" })
    }
    fn key(&self) -> String { libra2_ui::sha256::hex(self.url().as_bytes()) }
}

pub fn encode(text: &str) -> String {
    let mut out = String::new();
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { out.push(b as char); }
        else { out.push_str(&format!("%{b:02X}")); }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer { pub title: String, pub text: String, pub article: bool }

pub fn parse(req: &Request, body: &[u8]) -> Result<Answer, String> {
    if body.len() > MAX_BYTES { return Err("This article is too large to load on the reader.".into()); }
    let source = std::str::from_utf8(body).map_err(|_| "Wikipedia returned unreadable text.")?;
    if req.article {
        if !source.contains("<html") && !source.contains("<body") && !source.contains("<section") {
            return Err("Wikipedia returned an unreadable article.".into());
        }
        let text = article_text(source);
        if text.trim().is_empty() { return Err("This article has no readable text.".into()); }
        return Ok(Answer { title: req.title.clone(), text, article: true });
    }
    let json: Value = serde_json::from_str(source).map_err(|_| "Wikipedia returned an unreadable answer.")?;
    let title = json["title"].as_str().unwrap_or(&req.title);
    let text = json["extract"].as_str().filter(|s| !s.trim().is_empty())
        .ok_or("No Wikipedia article was found for this phrase.")?;
    Ok(Answer { title: title.into(), text: text.into(), article: false })
}

/// Strip non-content sections before using the reader's existing tag scanner.
/// Inline tags are removed without adding spaces around links or emphasis.
/// Tags are scanned with quoted attributes respected; images and their markup
/// never reach the renderer. Numeric entities are decoded after stripping.
pub fn article_text(html: &str) -> String {
    let mut kept = String::new();
    let mut skip: Vec<String> = Vec::new();
    let mut at = 0;
    while at < html.len() {
        if html[at..].starts_with("<!--") {
            at = html[at + 4..].find("-->").map(|n| at + 4 + n + 3).unwrap_or(html.len());
            continue;
        }
        if html.as_bytes()[at] == b'<' {
            let mut quote = None;
            let mut end = at + 1;
            while end < html.len() {
                let b = html.as_bytes()[end];
                if let Some(q) = quote { if b == q { quote = None; } }
                else if b == b'\'' || b == b'"' { quote = Some(b); }
                else if b == b'>' { break; }
                end += 1;
            }
            if end == html.len() { break; }
            let tag = html[at + 1..end].trim();
            let closing = tag.starts_with('/');
            let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or("").to_ascii_lowercase();
            let hidden = matches!(name.as_str(), "head" | "script" | "style" | "figure" | "nav" | "sup" | "noscript");
            if closing {
                if skip.last() == Some(&name) { skip.pop(); }
            } else if hidden && !tag.ends_with('/') { skip.push(name.clone()); }
            if skip.is_empty() && matches!(name.as_str(), "p" | "div" | "section" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "ul" | "ol" | "blockquote" | "br" | "hr" | "tr" | "td" | "th") {
                // Pass a normalised tag to the existing scanner, so a quoted
                // '>' cannot be mistaken for the tag's end a second time.
                kept.push_str(&format!("<{}{name}>", if closing { "/" } else { "" }));
            }
            at = end + 1;
        } else {
            let c = html[at..].chars().next().unwrap();
            if skip.is_empty() { kept.push(c); }
            at += c.len_utf8();
        }
    }
    let stripped = crate::details::strip_markup(&kept);
    let mut out = String::new();
    let mut rest = stripped.as_str();
    while let Some(i) = rest.find("&#") {
        out.push_str(&rest[..i]); rest = &rest[i..];
        if let Some(end) = rest.find(';').filter(|e| *e < 12) {
            let digits = &rest[2..end];
            let n = if let Some(hex) = digits.strip_prefix('x').or_else(|| digits.strip_prefix('X')) {
                u32::from_str_radix(hex, 16).ok()
            } else { digits.parse().ok() };
            if let Some(c) = n.and_then(char::from_u32) {
                out.push(c); rest = &rest[end + 1..]; continue;
            }
        }
        out.push('&'); rest = &rest[1..];
    }
    out.push_str(rest);
    out
}

/// Wrap against the actual rendered text width, including spaces and shaping.
/// A long token is split only when it cannot fit on a line by itself.
pub fn wrap(text: &str, width: f32, mut measure: impl FnMut(&str) -> f32) -> Vec<String> {
    let mut out = Vec::new();
    for paragraph in text.split('\n').filter(|p| !p.trim().is_empty()) {
        if !out.is_empty() { out.push(String::new()); }
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if measure(&candidate) <= width { line = candidate; continue; }
            if !line.is_empty() { out.push(std::mem::take(&mut line)); }
            for c in word.chars() {
                let candidate = format!("{line}{c}");
                if !line.is_empty() && measure(&candidate) > width { out.push(std::mem::take(&mut line)); }
                line.push(c);
            }
        }
        if !line.is_empty() { out.push(line); }
    }
    out
}

pub struct Fetch {
    child: Option<Child>,
    request: Option<Request>,
    scratch: PathBuf,
    cache: PathBuf,
}
impl Fetch {
    pub fn new(cache: PathBuf) -> Self {
        Self { child: None, request: None, scratch: std::env::temp_dir().join(format!("libra2-wikipedia-{}", std::process::id())), cache }
    }
    pub fn busy(&self) -> bool { self.child.is_some() }
    pub fn cancel(&mut self) {
        if let Some(mut child) = self.child.take() {
            // The helper owns curl: terminate the whole private process group.
            unsafe { libc::kill(-(child.id() as i32), libc::SIGKILL); }
            let _ = child.wait();
        }
        self.request = None;
        let _ = fs::remove_dir_all(&self.scratch);
    }
    pub fn start(&mut self, req: Request) -> Result<Option<Answer>, String> {
        self.cancel();
        let cache = self.cache.join(req.key());
        if let Ok(bytes) = read_bounded(&cache) {
            if let Ok(answer) = parse(&req, &bytes) { return Ok(Some(answer)); }
        }
        fs::create_dir_all(&self.scratch).map_err(|_| "Cannot prepare a Wikipedia lookup.")?;
        let errors = fs::File::create(self.scratch.join("error")).map_err(|_| "Cannot prepare a Wikipedia lookup.")?;
        let root = std::env::var_os("INKHUB_REMARKABLE_ROOT")
            .map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/home/root/inkhub-dev"));
        let (helper, environment) = libra2_ui::platform::reader_network_helper(
            libra2_ui::platform::storage_policy().private_tree, &root);
        let mut command = Command::new(helper);
        command.envs(environment);
        command.args(["fetch", &req.url()]).arg(self.scratch.join("answer"))
            .env("LIBRA2_OPDS_FEED_MAX", MAX_BYTES.to_string())
            .env("LIBRA2_OPDS_FEED_TIMEOUT", "20")
            .env("LIBRA2_OPDS_CONNECT_TIMEOUT", "5")
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::from(errors));
        unsafe { command.pre_exec(|| { if libc::setpgid(0, 0) < 0 { return Err(std::io::Error::last_os_error()); } Ok(()) }); }
        self.child = Some(command.spawn().map_err(|_| "Wikipedia could not start its network helper.")?);
        self.request = Some(req);
        Ok(None)
    }
    pub fn poll(&mut self) -> Option<Result<Answer, String>> {
        let status = match self.child.as_mut()?.try_wait() {
            Ok(None) => return None,
            Ok(Some(status)) => status.success(),
            Err(_) => false,
        };
        self.child.take();
        let req = self.request.take()?;
        let result = if status {
            read_bounded(&self.scratch.join("answer")).map_err(|_| "Wikipedia's answer could not be read.".to_string()).and_then(|bytes| {
                let answer = parse(&req, &bytes)?;
                if fs::create_dir_all(&self.cache).is_ok() {
                    // A fixed cap of eight responses bounds the on-card cache.
                    let mut files: Vec<_> = fs::read_dir(&self.cache).into_iter().flatten().flatten()
                        .filter(|e| e.file_name().to_string_lossy().len() == 64).collect();
                    files.sort_by_key(|e| e.metadata().and_then(|m| m.modified()).ok());
                    let remove = files.len().saturating_sub(7);
                    for file in files.into_iter().take(remove) { let _ = fs::remove_file(file.path()); }
                    let dest = self.cache.join(req.key());
                    let tmp = dest.with_extension("part");
                    if fs::write(&tmp, bytes).is_ok() { let _ = fs::rename(tmp, dest); }
                }
                Ok(answer)
            })
        } else {
            let error = read_bounded(&self.scratch.join("error")).unwrap_or_default();
            let error = String::from_utf8_lossy(&error);
            Err(if error.contains("not on a network") {
                "Offline. Connect to Wi-Fi to look up Wikipedia."
            } else if error.contains("404") || error.contains("410") {
                "No Wikipedia article was found for this phrase."
            } else { "Wikipedia could not be reached. Check Wi-Fi and try again." }.into())
        };
        let _ = fs::remove_dir_all(&self.scratch);
        Some(result)
    }
}
impl Drop for Fetch { fn drop(&mut self) { self.cancel(); } }
fn read_bounded(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes)?;
    if bytes.len() > MAX_BYTES { return Err(std::io::Error::other("response too large")); }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn summary_and_missing_article() {
        let r = Request::new("Ada Lovelace", false).unwrap();
        let a = parse(&r, br#"{"title":"Ada Lovelace","extract":"An English mathematician."}"#).unwrap();
        assert_eq!(a.title, "Ada Lovelace");
        assert!(parse(&r, br#"{"type":"not_found"}"#).is_err());
        assert!(parse(&r, b"<html>error</html>").is_err());
    }
    #[test] fn selection_is_one_encoded_path_segment() {
        assert!(Request::new("  ", false).is_err());
        assert!(Request::new(&"a".repeat(MAX_QUERY + 1), false).is_err());
        assert_eq!(encode("A/B?é"), "A%2FB%3F%C3%A9");
        assert_eq!(Request::new("“person,”", false).unwrap().title, "person");
        assert!(Request::new("../x", true).unwrap().url().ends_with("..%2Fx/html"));
    }
    #[test] fn html_drops_non_article_content_and_decodes_entities() {
        let html = "<!DOCTYPE html><html><head><title>Hidden</title></head><body><p>A <b title='x > y'>word</b> &amp; &#x21A9;.</p><script>bad()</script><figure><img src='x'>caption</figure><p>Second.</p></body></html>";
        let text = article_text(html);
        assert!(text.contains("word")); assert!(text.contains('↩'));
        assert!(!text.contains("Hidden")); assert!(!text.contains("bad()")); assert!(!text.contains("caption"));
        assert!(!text.contains('<'));
        assert_eq!(article_text("<!DOCTYPE html><p>A <a href='x'>person</a>, <b>yes</b>.</p>"), "A person, yes.");
    }
    #[test] fn wrap_preserves_words_and_splits_long_tokens() {
        let lines = wrap("Wide word\nabcdefghijk", 5.0, |s| s.chars().count() as f32);
        assert!(lines.iter().all(|s| s.len() <= 5));
        assert_eq!(lines.concat(), "Widewordabcdefghijk");
    }
}

/// Presentation state owns measured lines so idle passes do no layout work.
pub struct Page {
    pub title: String,
    pub text: String,
    pub article: bool,
    pub ready: bool,
    pub loading: bool,
    pub lines: Vec<String>,
    pub page: usize,
    pub width: usize,
    pub height: usize,
}
impl Page {
    pub fn loading(title: String, article: bool) -> Self {
        Self { title, article, text: "Loading Wikipedia…".into(), ready: false, loading: true,
            lines: vec![], page: 0, width: 0, height: 0 }
    }
    pub fn finish(&mut self, result: Result<Answer, String>) {
        self.loading = false;
        match result {
            Ok(answer) => { self.title = answer.title; self.text = answer.text; self.article = answer.article; self.ready = true; }
            Err(error) => { self.text = error; self.ready = false; }
        }
        self.width = 0;
        self.page = 0;
    }
    pub fn per_page(&self) -> usize { ((if self.article { self.height } else { 840.min(self.height) }).saturating_sub(278) / 47).saturating_sub(1).max(1) }
    pub fn pages(&self) -> usize { self.lines.len().div_ceil(self.per_page()).max(1) }
    pub fn step(&mut self, by: i32) -> bool {
        let want = crate::sheets::step_page(self.page, self.pages(), by);
        let changed = want != self.page; self.page = want; changed
    }
}

#[cfg(test)]
mod fixture_tests {
    use super::*;
    const SUMMARY: &[u8] = include_bytes!("../fixtures/wikipedia/dictionary-summary.json");
    const ARTICLE: &[u8] = include_bytes!("../fixtures/wikipedia/dictionary-article.html");
    #[test] fn saved_responses_parse_without_network() {
        let summary = parse(&Request::new("Dictionary", false).unwrap(), SUMMARY).unwrap();
        assert_eq!(summary.title, "Dictionary");
        assert!(summary.text.contains("lexemes"));
        let article = parse(&Request::new("Dictionary", true).unwrap(), ARTICLE).unwrap();
        assert!(article.text.contains("lexemes"));
        assert!(article.text.len() > summary.text.len());
        assert!(!article.text.contains("<img"));
        assert!(!article.text.contains("mw-parser-output"));
        assert!(!article.text.contains("<!doctype"));
        assert!(parse(&Request::new("Dictionary", true).unwrap(), b"{error: true}").is_err());
    }
    #[test] fn cached_lookup_needs_no_helper_or_network() {
        let dir = std::env::temp_dir().join(format!("wiki-cache-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let req = Request::new("Dictionary", false).unwrap();
        fs::write(dir.join(req.key()), SUMMARY).unwrap();
        let mut fetch = Fetch::new(dir.clone());
        let answer = fetch.start(req).unwrap().unwrap();
        assert_eq!(answer.title,"Dictionary");
        assert!(!fetch.busy());
        fs::remove_dir_all(dir).unwrap();
    }
}
