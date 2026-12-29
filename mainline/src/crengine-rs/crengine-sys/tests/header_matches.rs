//! The header and the declarations cannot drift apart.
//!
//! `crengine_shim.h` is round 1's contract and this crate is round 2's copy of
//! it. A function added to the header and forgotten here would be invisible
//! forever; a function removed from the header and left here would link until
//! the day the shim is rebuilt and then not link at all, with a message about
//! a symbol rather than about a decision. So both files are read and compared,
//! in both directions, by name and by error code value.
//!
//! Both files are pulled in at compile time with `include_str!`, so this test
//! reads the real header in the repository rather than a copy of it, and the
//! crate does not build if the header has moved.
//!
//! There is no regex crate in this workspace and there is not going to be: the
//! whole point of having no dependencies is that `cargo test --offline` works
//! in a container with no registry mounted. The scanner below is twenty lines
//! and does the one job a regex would have done.

const HEADER: &str = include_str!("../../../crengine-shim/crengine_shim.h");
const DECLARATIONS: &str = include_str!("../src/ffi.rs");

/// Every function the header declares. Round 1 shipped 31 and its README says
/// so; a change to that number is a change to the contract and should be a
/// decision, not a surprise. Round 17c B1 made it 32: `cre_cover_image`, so
/// the sleep and powered-off faces can be the cover of the last book read.
/// Reader round 5 made it 34: `cre_set_font_weight` and `cre_set_font_gamma`,
/// which are the Aa panel's Advanced sheet, "the weight and sharpness of the
/// currently selected font face" in Kobo's own words. Reader round 6 made it
/// 35 with `cre_find`, the in-book search, and changed the arity of
/// `cre_set_font_face`, which now says whether the face is a choice or only a
/// fallback. Reader round 7 made it 38 with the selection's three:
/// `cre_word_at`, which is the engine's own point to node call and the thing
/// round 6 said a long press needed, `cre_select`, which is where a highlight
/// paints, and `cre_range_text`, which is what it quotes. Reader round 8 made
/// it 41 with the two Reading settings rows that need the engine:
/// `cre_get_description`, which is the details sheet's Synopsis tab, and
/// `cre_page_list_count` and `cre_page_list_entry`, which are the book's own
/// printed page boundaries and what `Show Adobe EPUB page numbers` counts.
/// Reader round 12 made it 43 with the two a tap on a link needs:
/// `cre_link_at`, which is the link under a point and every fact about it the
/// reader classifies on, and `cre_go_to_link`, which follows one that stays in
/// the book. Round 38 made it 45 with the document cache's two:
/// `cre_set_cache_dir`, which is where the engine keeps a parsed book and how
/// much of the disk it may have for them, and `cre_finish_cache`, which
/// finishes writing one book's entry and says whether this open read one.
/// TWO and not one, because the engine creates its cache file during the first
/// render and then postpones the body of the write to a destructor this reader
/// never runs: DEVIATIONS 447. Round 43 made it 46 with
/// `cre_page_sole_image`, which is the one question a reader has to ask before
/// it can draw a full page plate into a box the engine's pagination cannot
/// give it: is this page one picture and no words. Round 44 made it 47 with
/// `cre_inline_borders`, which is how many inline spans in a book carry a
/// border: a count, so that the price of the DOM walk behind it is a number
/// rather than a claim. Round 44b left the count and its number alone and took
/// away what round 44 did with it, which was to promote each of those spans to
/// an inline block; the engine draws their borders itself now. Round 58b made
/// it 49 with the node storage's two: `cre_set_storage_mb`, which is how much
/// of a document's nodes, styles and RENDER RECTS the engine keeps
/// uncompressed, and `cre_storage_traffic`, which is what it compressed, wrote,
/// read back and decompressed while doing so. The second is what tells a
/// relayout that is slow because the book is long from one that is slow because
/// its rects do not fit the first. It made it 50 with a third, `cre_render_phases`,
/// once the table said the storage was not the cost at all: a relayout is four
/// pieces of work and this is which of the four the seconds went to. Round 58c
/// made it 51 with `cre_set_document_cache`, which is whether the document a
/// view opens may have a cache file of its own: a reader that keeps a SECOND
/// layout of the book it is showing has two views over one EPUB, and the
/// engine's cache is keyed on the book and not on the page size, so the second
/// is given no cache file at all and parses instead.
// Subsequent layout/export functions brought this to 54; round 31 adds
// cre_fit_image for cached custom sleep artwork.
const EXPECTED_FUNCTIONS: usize = 55;

/// Drop every comment, so prose that mentions a function cannot be mistaken
/// for a declaration of one and a doc comment cannot hide a missing
/// declaration. Handles `/* */` and `//`, which is all either file uses, and
/// neither file contains a string literal with a comment opener in it.
fn strip_comments(src: &str) -> String {
    let bytes = src.as_bytes();
    // Bytes rather than chars: a comment opener and closer are ASCII and UTF-8
    // is self synchronising, so copying the bytes between them cannot split a
    // character, and a header with an accented name in it stays readable.
    let mut out: Vec<u8> = Vec::with_capacity(src.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            out.push(b' ');
        } else if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).expect("stripping ASCII comments cannot break UTF-8")
}

/// Every `cre_*` name that is followed by an open bracket, which is what tells
/// a call or a declaration apart from a mention of a type such as `cre_view`.
fn function_names(src: &str) -> Vec<String> {
    let text = strip_comments(src);
    let bytes = text.as_bytes();
    let mut names: Vec<String> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let starts_word = i == 0 || !is_word(bytes[i - 1]);
        if starts_word && text[i..].starts_with("cre_") {
            let mut end = i;
            while end < bytes.len() && is_word(bytes[end]) {
                end += 1;
            }
            let mut after = end;
            while after < bytes.len() && (bytes[after] as char).is_whitespace() {
                after += 1;
            }
            if after < bytes.len() && bytes[after] == b'(' {
                let name = text[i..end].to_string();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            i = end;
        } else {
            i += 1;
        }
    }
    names.sort();
    names
}

fn is_word(b: u8) -> bool {
    b == b'_' || b.is_ascii_alphanumeric()
}

#[test]
fn every_header_function_is_declared_and_the_other_way_round() {
    let in_header = function_names(HEADER);
    let in_sys = function_names(DECLARATIONS);

    let missing: Vec<&String> = in_header.iter().filter(|n| !in_sys.contains(n)).collect();
    assert!(
        missing.is_empty(),
        "crengine_shim.h declares {missing:?}, and src/ffi.rs does not"
    );

    let extra: Vec<&String> = in_sys.iter().filter(|n| !in_header.contains(n)).collect();
    assert!(
        extra.is_empty(),
        "src/ffi.rs declares {extra:?}, and crengine_shim.h does not"
    );

    assert_eq!(
        in_header.len(),
        EXPECTED_FUNCTIONS,
        "the header now has {} functions, not the {EXPECTED_FUNCTIONS} this crate was written \
         against. That is a change to round 1's contract: read it, then update this number and \
         src/ffi.rs together.",
        in_header.len()
    );
}

/// The error codes, by value. A header that renumbered `CRE_ERR_RANGE` while
/// this crate kept the old number would turn a short buffer into some other
/// kind of failure, quietly, and the two-pass string reads in `crengine`
/// depend on that one code exactly.
#[test]
fn every_error_code_has_the_same_value_on_both_sides() {
    let header = strip_comments(HEADER);
    let sys = strip_comments(DECLARATIONS);

    let mut checked = 0;
    for line in header.lines() {
        let mut words = line.split_whitespace();
        if words.next() != Some("#define") {
            continue;
        }
        let (name, value) = match (words.next(), words.next()) {
            (Some(n), Some(v)) if n == "CRE_OK" || n.starts_with("CRE_ERR_") => (n, v),
            _ => continue,
        };
        let wanted = format!("pub const {name}: c_int = {value};");
        assert!(
            sys.contains(&wanted),
            "the header says {name} is {value}, and src/ffi.rs does not say \"{wanted}\""
        );
        checked += 1;
    }
    assert!(
        checked >= 8,
        "only {checked} CRE_ codes were found in the header, which cannot be right"
    );
}
