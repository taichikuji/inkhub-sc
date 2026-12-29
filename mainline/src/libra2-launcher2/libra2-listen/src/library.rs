//! Library discovery and durable per-book state. No UI or Bluetooth calls.
use serde_json::{json, Value};
use std::{
    cmp::Ordering,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};
#[derive(Clone, Debug, PartialEq)]
pub struct Chapter {
    pub title: String,
    pub start: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub path: PathBuf,
    pub start: f64,
    pub duration: f64,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    pub id: String,
    pub title: String,
    pub author: String,
    pub tracks: Vec<Track>,
    pub chapters: Vec<Chapter>,
    /// Authored chapter markers or multiple tracks, not a synthetic seek span.
    pub chaptered: bool,
    pub duration: f64,
    pub podcast: bool,
    pub cover: Option<PathBuf>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Position {
    pub seconds: f64,
    pub speed: f64,
}
impl Default for Position {
    fn default() -> Self {
        Self {
            seconds: 0.,
            speed: 1.,
        }
    }
}
pub fn audio(path: &Path) -> bool {
    path.extension()
        .and_then(|x| x.to_str())
        .map(|x| {
            matches!(
                x.to_ascii_lowercase().as_str(),
                "m4b" | "m4a" | "mp3" | "opus" | "ogg"
            )
        })
        .unwrap_or(false)
}
pub fn id(s: &str) -> String {
    // Stable across app versions and Rust releases. This is an identifier, not a security digest.
    let h = s.bytes().fold(0xcbf29ce484222325u64, |h, b| {
        (h ^ b as u64).wrapping_mul(0x100000001b3)
    });
    format!("{h:016x}")
}
pub fn natural(a: &str, b: &str) -> Ordering {
    let (aa, bb) = (a.to_lowercase(), b.to_lowercase());
    let (mut a, mut b) = (aa.as_bytes(), bb.as_bytes());
    while !a.is_empty() && !b.is_empty() {
        if a[0].is_ascii_digit() && b[0].is_ascii_digit() {
            let na = a.iter().take_while(|x| x.is_ascii_digit()).count();
            let nb = b.iter().take_while(|x| x.is_ascii_digit()).count();
            let da = a[..na].iter().position(|x| *x != b'0').unwrap_or(na);
            let db = b[..nb].iter().position(|x| *x != b'0').unwrap_or(nb);
            let cmp = (na - da)
                .cmp(&(nb - db))
                .then_with(|| a[da..na].cmp(&b[db..nb]));
            if cmp != Ordering::Equal {
                return cmp;
            }
            a = &a[na..];
            b = &b[nb..];
        } else {
            let cmp = a[0].cmp(&b[0]);
            if cmp != Ordering::Equal {
                return cmp;
            }
            a = &a[1..];
            b = &b[1..];
        }
    }
    a.len().cmp(&b.len()).then_with(|| aa.cmp(&bb))
}
pub fn number(v: &Value) -> f64 {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
        .filter(|n| n.is_finite() && *n >= 0.)
        .unwrap_or(0.)
}
fn readable_tag(text: &str) -> String {
    // Some audiobook taggers store XML entities in otherwise plain tags.
    // Decode one layer only; preserve unknown entities and literal ampersands.
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let decoded = rest.find(';').filter(|end| *end <= 12).and_then(|end| {
            let entity = &rest[1..end];
            let ch = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                "nbsp" => Some(' '),
                _ => entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                    .and_then(|n| u32::from_str_radix(n, 16).ok())
                    .or_else(|| entity.strip_prefix('#').and_then(|n| n.parse().ok()))
                    .and_then(char::from_u32)
                    .filter(|c| !c.is_control()),
            }?;
            Some((end + 1, ch))
        });
        if let Some((used, ch)) = decoded {
            out.push(ch);
            rest = &rest[used..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}
fn tag(v: &Value, key: &str) -> String {
    readable_tag(
        v["format"]["tags"]
            .as_object()
            .and_then(|m| m.iter().find(|(k, _)| k.eq_ignore_ascii_case(key)))
            .and_then(|(_, v)| v.as_str())
            .unwrap_or(""),
    )
}
pub fn from_metadata(paths: Vec<(PathBuf, Value)>, podcast: bool) -> Option<Book> {
    let first = paths.first()?;
    let base = if paths.len() > 1 {
        first.0.parent()?
    } else {
        &first.0
    };
    let fallback = base.file_stem()?.to_string_lossy().to_string();
    let title = tag(&first.1, "album");
    let title = if title.is_empty() {
        tag(&first.1, "title")
    } else {
        title
    };
    let mut book = Book {
        id: id(&base.to_string_lossy()),
        title: if title.is_empty() { fallback } else { title },
        author: tag(&first.1, "artist"),
        tracks: vec![],
        chapters: vec![],
        chaptered: false,
        duration: 0.,
        podcast,
        cover: None,
    };
    for (path, v) in paths {
        let duration = number(&v["format"]["duration"]);
        if duration <= 0. {
            continue;
        }
        let begin = book.duration;
        let chapters = v["chapters"].as_array().map(Vec::as_slice).unwrap_or(&[]);
        if chapters.is_empty() {
            book.chapters.push(Chapter {
                title: if podcast {
                    "Episode".into()
                } else {
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into()
                },
                start: begin,
            });
        } else {
            for (i, ch) in chapters.iter().enumerate() {
                let start = number(&ch["start_time"]);
                if start < duration {
                    book.chaptered = true;
                    book.chapters.push(Chapter {
                        title: ch["tags"]["title"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .map(str::to_owned)
                            .unwrap_or_else(|| format!("Chapter {}", i + 1)),
                        start: begin + start,
                    });
                }
            }
        }
        book.tracks.push(Track {
            path,
            start: begin,
            duration,
        });
        book.duration += duration;
    }
    book.chapters.sort_by(|a, b| a.start.total_cmp(&b.start));
    book.chaptered |= book.tracks.len() > 1;
    if book.chapters.first().map(|c| c.start > 0.).unwrap_or(true) {
        book.chapters.insert(
            0,
            Chapter {
                title: "Beginning".into(),
                start: 0.,
            },
        );
    }
    (!book.tracks.is_empty()).then_some(book)
}
pub fn discover(root: &Path, probe: &Path, cache: &Path) -> (Vec<Book>, Vec<String>) {
    let mut books = vec![];
    let mut errors = vec![];
    fn visit(
        dir: &Path,
        podcast: bool,
        depth: u8,
        probe: &Path,
        books: &mut Vec<Book>,
        errors: &mut Vec<String>,
    ) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let mut files = vec![];
        for e in entries.flatten() {
            let path = e.path();
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() && depth < 3 {
                visit(
                    &path,
                    podcast || e.file_name() == "podcasts",
                    depth + 1,
                    probe,
                    books,
                    errors,
                )
            } else if kind.is_file() && audio(&path) {
                files.push(path)
            }
        }
        files.sort_by(|a, b| natural(&a.to_string_lossy(), &b.to_string_lossy()));
        let mut group = vec![];
        for path in files {
            let result = child(probe)
                .args([
                    "-v",
                    "error",
                    "-show_format",
                    "-show_chapters",
                    "-of",
                    "json",
                ])
                .arg(&path)
                .output();
            match result {
                Ok(out) if out.status.success() => {
                    match serde_json::from_slice::<Value>(&out.stdout) {
                        Ok(v) => {
                            if depth == 0 || podcast {
                                if let Some(mut book) =
                                    from_metadata(vec![(path.clone(), v)], podcast)
                                {
                                    if podcast {
                                        if let Some(meta) = fs::read(path.with_extension("json"))
                                            .ok()
                                            .and_then(|s| serde_json::from_slice::<Value>(&s).ok())
                                        {
                                            if let Some(t) = meta["title"].as_str() {
                                                book.title = t.into()
                                            }
                                            if let Some(a) = meta["author"].as_str() {
                                                book.author = a.into()
                                            }
                                        }
                                    }
                                    books.push(book)
                                }
                            } else {
                                group.push((path, v))
                            }
                        }
                        Err(e) => errors.push(format!("{}: {e}", path.display())),
                    }
                }
                Ok(out) => errors.push(format!(
                    "{}: {}",
                    path.display(),
                    String::from_utf8_lossy(&out.stderr).trim()
                )),
                Err(e) => {
                    errors.push(format!("Cannot read audio metadata: {e}"));
                    return;
                }
            }
        }
        if let Some(book) = from_metadata(group, podcast) {
            books.push(book)
        }
    }
    visit(root, false, 0, probe, &mut books, &mut errors);
    let _ = fs::create_dir_all(cache);
    for book in &mut books {
        let path = &book.tracks[0].path;
        let source = path
            .parent()
            .and_then(|dir| {
                ["cover.jpg", "cover.png", "folder.jpg"]
                    .iter()
                    .map(|n| dir.join(n))
                    .find(|p| p.is_file())
            })
            .unwrap_or_else(|| path.clone());
        let meta = fs::metadata(&source).ok();
        let signature = id(&format!(
            "{}:{:?}:{:?}",
            source.display(),
            meta.as_ref().map(|m| m.len()),
            meta.and_then(|m| m.modified().ok())
        ));
        let cover = cache.join(format!("{signature}.pgm"));
        let missing = cache.join(format!("{signature}.none"));
        if !cover.is_file() && !missing.is_file() {
            let tmp = cover.with_extension("part");
            let result = child(probe.with_file_name("ffmpeg"))
                .args(["-nostdin", "-v", "error", "-i"])
                .arg(&source)
                .args([
                    "-map",
                    "0:v:0",
                    "-frames:v",
                    "1",
                    "-vf",
                    "scale=320:420:force_original_aspect_ratio=decrease",
                    "-pix_fmt",
                    "gray",
                    "-c:v",
                    "pgm",
                    "-f",
                    "image2",
                    "-update",
                    "1",
                    "-y",
                ])
                .arg(&tmp)
                .output();
            if result.map(|r| r.status.success()).unwrap_or(false) && tmp.is_file() {
                let _ = fs::rename(&tmp, &cover);
            } else {
                let _ = fs::remove_file(tmp);
                let _ = fs::write(missing, "");
            }
        }
        if cover.is_file() {
            book.cover = Some(cover)
        }
    }
    books.sort_by(|a, b| natural(&a.title, &b.title));
    (books, errors)
}
pub fn locate(book: &Book, seconds: f64) -> (usize, f64) {
    let seconds = if seconds.is_finite() {
        seconds.clamp(0., book.duration)
    } else {
        0.
    };
    let i = book
        .tracks
        .iter()
        .rposition(|t| t.start <= seconds)
        .unwrap_or(0);
    (
        i,
        (seconds - book.tracks[i].start).min(book.tracks[i].duration),
    )
}
pub fn load(dir: &Path, book: &Book) -> Position {
    let v = fs::read(dir.join(format!("{}.json", book.id)))
        .ok()
        .and_then(|v| serde_json::from_slice::<Value>(&v).ok())
        .unwrap_or(Value::Null);
    let speed = number(&v["speed"]);
    Position {
        seconds: number(&v["seconds"]).min(book.duration),
        speed: if (0.75..=2.).contains(&speed) {
            speed
        } else {
            1.
        },
    }
}
pub fn atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("tmp-{}", std::process::id()));
    let mut f = fs::File::create(&tmp)?;
    f.write_all(data)?;
    f.sync_all()?;
    fs::rename(&tmp, path)?;
    if let Some(parent) = path.parent() {
        fs::File::open(parent)?.sync_all()?;
    }
    Ok(())
}
pub fn save(dir: &Path, book: &Book, position: &Position) -> io::Result<()> {
    atomic(&dir.join(format!("{}.json",book.id)),json!({"seconds":position.seconds.clamp(0.,book.duration),"speed":position.speed.clamp(0.75,2.)}).to_string().as_bytes())
}
pub fn time(seconds: f64) -> String {
    let t = seconds.max(0.) as u64;
    if t >= 3600 {
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn podcast_without_chapters_keeps_seek_span_but_not_a_filename_label() {
        let b = from_metadata(
            vec![(
                "42be21060b9b849b.mp3".into(),
                json!({"format":{"duration":"2245"}}),
            )],
            true,
        )
        .unwrap();
        assert!(!b.chaptered);
        assert_eq!(b.chapters.len(), 1);
        assert_eq!(b.chapters[0].title, "Episode");
        assert_eq!(locate(&b, 80.), (0, 80.));
        let authored = from_metadata(vec![("episode.mp3".into(),
            json!({"format":{"duration":"100"},"chapters":[{"start_time":"0","tags":{"title":"Introduction"}}]}))], true).unwrap();
        assert!(authored.chaptered);
        assert_eq!(authored.chapters[0].title, "Introduction");
        assert!(book().chaptered);
    }
    fn book() -> Book {
        from_metadata(
            vec![
                (
                    "/books/Book/2.mp3".into(),
                    json!({"format":{"duration":"30"}}),
                ),
                (
                    "/books/Book/10.mp3".into(),
                    json!({"format":{"duration":"40"}}),
                ),
            ],
            false,
        )
        .unwrap()
    }
    #[test]
    fn encoded_metadata_is_readable_without_double_decoding() {
        assert_eq!(
            readable_tag("Iliad &amp; Odyssey &#x2014; Homer"),
            "Iliad & Odyssey — Homer"
        );
        assert_eq!(
            readable_tag("A & B &unknown; &amp;amp;"),
            "A & B &unknown; &amp;"
        );
    }
    #[test]
    fn natural_tracks() {
        let mut s = vec!["Track 10", "Track 2", "Track 01"];
        s.sort_by(|a, b| natural(a, b));
        assert_eq!(s, vec!["Track 01", "Track 2", "Track 10"]);
        assert!(natural("999999999999999999999", "1000000000000000000000").is_lt());
    }
    #[test]
    fn track_boundary() {
        let b = book();
        assert_eq!(locate(&b, 29.), (0, 29.));
        assert_eq!(locate(&b, 30.), (1, 0.));
        assert_eq!(locate(&b, 900.), (1, 40.));
        assert_eq!(locate(&b, f64::NAN), (0, 0.));
    }
    #[test]
    fn chapters_have_global_offsets() {
        let b = book();
        assert_eq!(b.duration, 70.);
        assert_eq!(b.chapters[1].start, 30.);
    }
    #[test]
    fn embedded_chapters() {
        let b=from_metadata(vec![("a.m4b".into(),json!({"format":{"duration":"100"},"chapters":[{"start_time":"10","tags":{"title":"One"}},{"start_time":"120"}]}))],false).unwrap();
        assert_eq!(b.chapters.len(), 2);
        assert_eq!(b.chapters[0].start, 0.);
        assert_eq!(b.chapters[1].title, "One");
    }
    #[test]
    fn reject_invalid_duration() {
        assert!(from_metadata(
            vec![("a.m4b".into(), json!({"format":{"duration":"NaN"}}))],
            false
        )
        .is_none());
    }
    #[test]
    fn supported_formats() {
        for n in ["a.M4B", "a.m4a", "a.mp3", "a.opus", "a.ogg"] {
            assert!(audio(Path::new(n)))
        }
        assert!(!audio(Path::new("a.mp3.part")));
    }
    #[test]
    fn positions_round_trip() {
        let dir = std::env::temp_dir().join(format!("listen-state-{}", std::process::id()));
        let b = book();
        save(
            &dir,
            &b,
            &Position {
                seconds: 31.5,
                speed: 1.25,
            },
        )
        .unwrap();
        assert_eq!(
            load(&dir, &b),
            Position {
                seconds: 31.5,
                speed: 1.25
            }
        );
        fs::remove_dir_all(dir).unwrap();
    }
}

/// Helper processes must not survive the app and keep consuming battery after it closes.
pub fn child(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new(program);
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        let parent = std::process::id() as libc::pid_t;
        unsafe {
            cmd.pre_exec(move || {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) < 0 {
                    return Err(io::Error::last_os_error());
                }
                if libc::getppid() != parent {
                    libc::_exit(1);
                }
                Ok(())
            });
        }
    }
    cmd
}
