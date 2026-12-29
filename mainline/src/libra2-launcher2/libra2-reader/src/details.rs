//! The details sheet's two tabs: the synopsis and the key-value list.
//!
//! Reader round 8, off `fb-113900` (the sheet, pixel exact, Synopsis tab) and
//! IMG_2515 (the same sheet on Details, a photograph). It is reached from the
//! overflow menu's `View Details` (IMG_2513).
//!
//! # What this file owns
//!
//! The WORDS and the LINES. The sheet draws a list of lines on a measured 45 px
//! pitch, exactly as the dictionary panel draws a list of lines on a 47 px one,
//! and for the same reason: this reader's own renderer bakes its glyphs at
//! compile time, so a paragraph handed to Slint as one wrapped Text cannot be
//! paged - nothing in Rust knows where the breaks fell. Wrapping here makes
//! the break a fact the tests can walk, the paging arithmetic
//! `sheets::page_slice`'s own, and the drawn pitch the frame's own 45.
//!
//! The cost is stated rather than hidden: the wrap is counted in CHARACTERS
//! and the face is proportional, so a line of narrow letters ends short of the
//! column and a line of wide ones can reach it. [`CHARS_PER_LINE`] is set
//! conservatively for that reason and the number is a guess, listed as one.
//!
//! # Why this file imports nothing at all
//!
//! `libra2-ui/src/zones.rs`'s reason: `libra2-reader/tests/reader-pure.rs` pulls it in on its
//! own, so the tag stripping, the wrap and every label below run under the
//! crate's ordinary `cargo test` with no engine and no panel.

/// The two tabs, in the order `fb-113900` draws them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Tab {
    #[default]
    Synopsis,
    Details,
}

impl Tab {
    pub const ALL: [Tab; 2] = [Tab::Synopsis, Tab::Details];

    pub fn label(self) -> &'static str {
        match self {
            Tab::Synopsis => "Synopsis",
            Tab::Details => "Details",
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Tab::Synopsis => "synopsis",
            Tab::Details => "details",
        }
    }

    pub fn parse(name: &str) -> Option<Tab> {
        Tab::ALL.iter().copied().find(|t| t.as_str() == name)
    }
}

/// How many characters of the reading face fit across the sheet's own column.
///
/// GUESSED, and deliberately short. The column is x 72 to 1191 (`fb-113900`),
/// which is 1119 px, and the body is set at 34 px where Noto Serif's average
/// lowercase advance is about 17 px: 65 characters would fill it. 58 leaves
/// about a tenth of the column spare, so a line of wide letters still ends
/// inside it. A line that would have fitted therefore sometimes wraps early,
/// which is a page with a short line in it rather than a page with a clipped
/// one.
pub const CHARS_PER_LINE: usize = 58;

/// The column that number was guessed for: x 72 to 1191 on `fb-113900`.
///
/// It is here so that a narrower column somewhere else can scale the guess
/// rather than make a second one. Reader round 12's card is the first to.
pub const COLUMN_PX: usize = 1119;

/// How many of those lines one page of the sheet shows.
///
/// The body runs from the tab rule at y 861 to the page row at 1568, and the
/// line pitch is 45 px (`fb-113900` has its lines at 895, 940, 985 and on), so
/// fifteen fit and fourteen are drawn: the fifteenth would sit on the page
/// row's own line.
pub const LINES_PER_PAGE: usize = 14;

/// Shared vertical geometry for the sheet and its pagination.
#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub tabs_y: usize,
    pub body_y: usize,
    pub footer_y: usize,
    pub lines: usize,
}

pub fn layout(height: usize) -> Layout {
    if height >= 1680 {
        return Layout { tabs_y: 787, body_y: 895, footer_y: 1570, lines: LINES_PER_PAGE };
    }
    let tabs_y = 550;
    let body_y = tabs_y + 108;
    let footer_y = height.saturating_sub(110);
    // Leave room for the text descenders and the 100 px paging target.
    let lines = (footer_y.saturating_sub(body_y + 70) / 45 + 1).min(LINES_PER_PAGE);
    Layout { tabs_y, body_y, footer_y, lines }
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn supported_orientations_keep_every_line_above_paging_controls() {
        for height in [1264, 1404, 1680, 1872] {
            let g = layout(height);
            assert!(g.tabs_y > 517, "cover must clear tabs");
            assert!(g.body_y + (g.lines - 1) * 45 + 30 <= g.footer_y - 40);
            assert!(g.footer_y + 60 <= height - 25);
            assert!(g.lines > 0);
        }
        assert_eq!(layout(1264).lines, 10);
        assert_eq!(layout(1404).lines, 13);
    }

    #[test]
    fn portrait_keeps_measured_geometry() {
        for height in [1680, 1872] {
            let g = layout(height);
            assert_eq!((g.tabs_y, g.body_y, g.footer_y, g.lines), (787, 895, 1570, 14));
        }
    }
}

/// One line of either tab, as the sheet draws it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Line {
    pub text: String,
    /// A run-on line of a wrapped paragraph, which the Details tab indents by
    /// nothing and the Synopsis tab does not distinguish at all. Kept because
    /// the tests read it and because a later round that wants a hanging indent
    /// has the fact already.
    pub wrapped: bool,
}

/// The facts the Details tab lists, in the order IMG_2515 lists them.
///
/// **ISBN is not here and that is a gap rather than an omission.** Stock's own
/// list opens with it, and crengine's document properties carry the title, the
/// authors, the language, the description, the keywords, the series and the
/// file's own name, path, size and format, and no identifier at all
/// (`lvdocprops.h`). Reading `dc:identifier` out of the OPF is one more shim
/// call and reader round 8's brief allows two; `docs/reader/round-8-settings.md`
/// records it as the one row of this list the sheet cannot fill.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Facts {
    /// The engine's own `getLanguage`, which is the OPF's `dc:language`.
    pub language: String,
    /// The book's file name and the directory it is in, both off the path the
    /// launcher opened rather than out of the engine: they are facts about
    /// this device's filesystem and the engine only knows what it was handed.
    pub file_name: String,
    pub path: String,
    /// The file's size in bytes, as `stat` gives it.
    pub bytes: u64,
    /// `EPUB`, `FB2`, `MOBI`: the extension, upper cased.
    pub format: String,
}

impl Facts {
    /// The list as the sheet draws it, one `Label: value` per entry, wrapped.
    ///
    /// An empty value gets no row at all, which is what keeps a book with no
    /// language out of a list with `Language:` and nothing after it.
    pub fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        for (label, value) in [
            ("Language", self.language.clone()),
            ("File Name", self.file_name.clone()),
            ("Path", self.path.clone()),
            ("File Size", file_size(self.bytes)),
            ("File Format", self.format.clone()),
        ] {
            if value.trim().is_empty() {
                continue;
            }
            out.extend(wrap(&format!("{label}: {value}"), CHARS_PER_LINE));
        }
        out
    }
}

/// `5.1 MB`, which is the shape IMG_2515 draws.
///
/// **Megabytes of 1,000,000 and not of 1,048,576**, which is the one decision
/// in this function: the frame reads `5.1 MB` and a book of 5,347,000 bytes is
/// 5.1 in the first and 5.0 in the second. Nothing in the survey settles which
/// stock uses; the decimal one is what a file manager on this machine prints
/// and what the number on the box of a card means, so it is what is used, and
/// `docs/reader/round-8-settings.md` says so.
pub fn file_size(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    if bytes < 1000 {
        return format!("{bytes} bytes");
    }
    if bytes < 1_000_000 {
        return format!("{}.{} KB", bytes / 1000, (bytes % 1000) / 100);
    }
    format!("{}.{} MB", bytes / 1_000_000, (bytes % 1_000_000) / 100_000)
}

/// The synopsis, as the sheet draws it.
///
/// The description an EPUB carries is `dc:description`, and publishers put
/// MARKUP in it: `fb-113900`'s own synopsis opens with a quotation, a
/// paragraph break and a review credit, which in the OPF is a run of `<p>` and
/// `<i>` elements. [`strip_markup`] turns it into paragraphs of plain text and
/// this wraps them.
pub fn synopsis(description: &str) -> Vec<Line> {
    let text = strip_markup(description);
    if text.trim().is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, para) in text.split("\n\n").enumerate() {
        if para.trim().is_empty() {
            continue;
        }
        if i > 0 && !out.is_empty() {
            // A blank line between paragraphs, which is what the frame draws:
            // its review credit and the paragraph under it are 90 px apart on
            // a 45 px pitch.
            out.push(Line { text: String::new(), wrapped: false });
        }
        out.extend(wrap(para.trim(), CHARS_PER_LINE));
    }
    out
}

/// What a book with no description gets.
///
/// OURS. Stock's own empty state for the Synopsis tab is not in the survey:
/// the one book the set was taken with has a synopsis and the frame shows it.
pub const NO_SYNOPSIS: &str = "This book carries no synopsis.";

/// Turn a run of XHTML into paragraphs of plain text.
///
/// A block tag becomes a paragraph break, an inline tag becomes nothing, the
/// five XML entities are resolved, and runs of whitespace collapse. It is a
/// stripper and not a parser: what arrives here is a metadata field that a
/// publisher wrote by hand, and the sheet draws lines of prose.
///
/// A `<` that is not a tag - `a < b` in a description, which happens - is kept
/// as a character, because a stripper that ate everything after a stray angle
/// bracket would silently lose the rest of the synopsis.
pub fn strip_markup(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<' {
            // A tag is `<`, an optional `/`, a letter, then anything up to the
            // first `>`. Anything else is a bare angle bracket.
            let mut j = i + 1;
            if j < bytes.len() && bytes[j] == b'/' {
                j += 1;
            }
            if j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                let mut end = j;
                while end < bytes.len() && bytes[end] != b'>' {
                    end += 1;
                }
                if end < bytes.len() {
                    let name: String = src[j..end]
                        .split(|c: char| c.is_whitespace() || c == '/')
                        .next()
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    if is_block(&name) {
                        out.push('\n');
                        out.push('\n');
                    } else {
                        out.push(' ');
                    }
                    i = end + 1;
                    continue;
                }
            }
            out.push('<');
            i += 1;
            continue;
        }
        if bytes[i] == b'&' {
            if let Some(end) = src[i..].find(';') {
                let entity = &src[i + 1..i + end];
                let resolved = match entity {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "nbsp" => Some(' '),
                    "mdash" => Some('\u{2014}'),
                    "ndash" => Some('\u{2013}'),
                    "hellip" => Some('\u{2026}'),
                    "rsquo" => Some('\u{2019}'),
                    "lsquo" => Some('\u{2018}'),
                    "ldquo" => Some('\u{201c}'),
                    "rdquo" => Some('\u{201d}'),
                    _ => None,
                };
                if let Some(ch) = resolved {
                    out.push(ch);
                    i += end + 1;
                    continue;
                }
            }
        }
        // Multi-byte characters copy whole: the index only ever advances past
        // an ASCII byte we matched, so this pushes the character at i.
        let ch = src[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }
    // Collapse whitespace, keeping paragraph breaks.
    let mut text = String::with_capacity(out.len());
    for (i, para) in out.split("\n\n").enumerate() {
        let para = para.split_whitespace().collect::<Vec<_>>().join(" ");
        if para.is_empty() {
            continue;
        }
        if i > 0 && !text.is_empty() {
            text.push_str("\n\n");
        }
        text.push_str(&para);
    }
    text
}

/// Which tags end a paragraph.
///
/// The list is short on purpose: what a `dc:description` carries is prose,
/// and a tag this list has never heard of becomes a space rather than a break,
/// which is the safer of the two mistakes.
fn is_block(name: &str) -> bool {
    matches!(
        name,
        "p" | "div" | "br" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "blockquote" | "tr"
    )
}

/// Greedy word wrap at `width` characters.
///
/// A word longer than the line is broken rather than left to run off the
/// column, which is what a path or a file name in the Details tab is: IMG_2515
/// has one that wraps in the middle of a directory name.
pub fn wrap(text: &str, width: usize) -> Vec<Line> {
    let width = width.max(1);
    let mut out: Vec<Line> = Vec::new();
    let mut line = String::new();
    let mut wrapped = false;
    for word in text.split_whitespace() {
        let mut word: &str = word;
        // A word that cannot fit on a line of its own is cut into pieces that
        // can, before the ordinary fitting below sees it.
        while word.chars().count() > width {
            if !line.is_empty() {
                out.push(Line { text: std::mem::take(&mut line), wrapped });
                wrapped = true;
            }
            let cut = word
                .char_indices()
                .nth(width)
                .map(|(i, _)| i)
                .unwrap_or(word.len());
            out.push(Line { text: word[..cut].to_string(), wrapped });
            wrapped = true;
            word = &word[cut..];
        }
        let need = if line.is_empty() { word.chars().count() } else { line.chars().count() + 1 + word.chars().count() };
        if need > width && !line.is_empty() {
            out.push(Line { text: std::mem::take(&mut line), wrapped });
            wrapped = true;
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        out.push(Line { text: line, wrapped });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_tabs_round_trip_through_the_name_the_window_takes() {
        for t in Tab::ALL {
            assert_eq!(Tab::parse(t.as_str()), Some(t));
        }
        assert_eq!(Tab::default(), Tab::Synopsis, "which is the tab fb-113900 opens on");
        assert_eq!(Tab::Synopsis.label(), "Synopsis");
        assert_eq!(Tab::Details.label(), "Details");
        assert_eq!(Tab::parse("awards"), None);
    }

    /// IMG_2515's own list, reproduced from the facts this reader can know.
    #[test]
    fn the_details_tab_is_img_2515s_own_rows() {
        let f = Facts {
            language: "English".to_string(),
            file_name: "01. REGIME CHANGE by Maggie Haberman and Jonathan Swan.epub".to_string(),
            path: "/mnt/onboard/EPUB/The New York Times Best Sellers - August 23, 2026/Non-Fiction"
                .to_string(),
            bytes: 5_100_000,
            format: "EPUB".to_string(),
        };
        let lines = f.lines();
        let joined: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
        assert_eq!(joined[0], "Language: English");
        assert!(joined[1].starts_with("File Name: 01. REGIME CHANGE by Maggie"));
        // The file name and the path are both longer than the column, so both
        // wrap, which is what the photograph shows.
        assert!(lines.iter().any(|l| l.wrapped));
        assert!(joined.iter().any(|l| l.starts_with("Path: /mnt/onboard/EPUB")));
        assert_eq!(joined[joined.len() - 2], "File Size: 5.1 MB");
        assert_eq!(joined[joined.len() - 1], "File Format: EPUB");

        // A book whose language the OPF does not name gets no Language row
        // rather than a row with nothing after it.
        let bare = Facts { language: String::new(), ..f };
        assert!(!bare.lines().iter().any(|l| l.text.starts_with("Language")));
    }

    #[test]
    fn a_file_size_is_the_shape_the_photograph_draws() {
        assert_eq!(file_size(5_100_000), "5.1 MB");
        assert_eq!(file_size(5_347_000), "5.3 MB");
        assert_eq!(file_size(999_999), "999.9 KB");
        assert_eq!(file_size(1_000_000), "1.0 MB");
        assert_eq!(file_size(12_500), "12.5 KB");
        assert_eq!(file_size(999), "999 bytes");
        assert_eq!(file_size(0), "", "and a file that could not be measured says nothing");
    }

    #[test]
    fn markup_in_a_description_becomes_paragraphs_of_prose() {
        let src = "<p><i>&quot;Riveting and richly textured...&quot;</i> What the authors add \
                   is the vivid detail.</p><p>A riveting, intimate account.</p>";
        let text = strip_markup(src);
        // `&quot;` is the straight quote, which is what the entity means and
        // what a publisher writing it gets.
        assert!(text.starts_with("\"Riveting"), "{text}");
        assert!(text.contains("\n\n"), "the two paragraphs are two");
        assert!(!text.contains('<'), "{text}");
        // A quotation mark entity resolves and the inline italic leaves
        // nothing behind but a space, which the collapse then eats.
        assert!(!text.contains("  "), "{text}");

        // A break tag is a paragraph and an unknown tag is a space.
        assert_eq!(strip_markup("one<br/>two"), "one\n\ntwo");
        assert_eq!(strip_markup("one<span class='x'>two</span>"), "one two");
        // A bare angle bracket is a character and does not eat the rest.
        assert_eq!(strip_markup("a < b and c > d"), "a < b and c > d");
        // An entity this build does not know is left alone rather than lost.
        assert_eq!(strip_markup("A&frac12;B"), "A&frac12;B");
        // And the five XML ones all resolve.
        assert_eq!(strip_markup("&amp;&lt;&gt;&apos;"), "&<>'");
        // Non-ASCII survives the walk byte for byte.
        assert_eq!(strip_markup("caf\u{e9} <i>noir</i>"), "caf\u{e9} noir");
    }

    #[test]
    fn the_synopsis_wraps_into_lines_with_a_blank_one_between_paragraphs() {
        let src = "<p>One two three four five six seven eight nine ten eleven twelve thirteen \
                   fourteen fifteen sixteen.</p><p>Second paragraph.</p>";
        let lines = synopsis(src);
        assert!(lines.len() >= 3);
        assert!(lines.iter().all(|l| l.text.chars().count() <= CHARS_PER_LINE));
        // Exactly one blank line, and it is between the two paragraphs.
        let blanks: Vec<usize> =
            lines.iter().enumerate().filter(|(_, l)| l.text.is_empty()).map(|(i, _)| i).collect();
        assert_eq!(blanks.len(), 1);
        assert_eq!(lines[blanks[0] + 1].text, "Second paragraph.");
        // A book with no description at all gets no lines, and the sheet says
        // its own sentence instead.
        assert!(synopsis("").is_empty());
        assert!(synopsis("<p></p>").is_empty());
        assert!(!NO_SYNOPSIS.is_empty());
    }

    #[test]
    fn the_wrap_breaks_on_words_and_cuts_a_word_that_cannot_fit() {
        let lines = wrap("a bb ccc dddd", 6);
        assert_eq!(lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), vec!["a bb", "ccc", "dddd"]);
        assert!(!lines[0].wrapped);
        assert!(lines[1].wrapped, "every line after the first is a run-on");

        // A path with no spaces in it, which is the Details tab's own case.
        let long = wrap("/mnt/onboard/EPUB/AVeryLongDirectoryNameIndeed/Non-Fiction", 20);
        assert!(long.len() >= 3);
        assert!(long.iter().all(|l| l.text.chars().count() <= 20));
        assert_eq!(
            long.iter().map(|l| l.text.clone()).collect::<String>(),
            "/mnt/onboard/EPUB/AVeryLongDirectoryNameIndeed/Non-Fiction"
        );

        // A width of nothing does not divide by it or loop forever.
        assert_eq!(wrap("ab", 0).len(), 2);
        assert!(wrap("   ", 10).is_empty());
    }
}
