// The character sets the baked atlases and the Read view's advance tables are
// built from, in one file because two build scripts need them and they have to
// agree: `libra2-ui/build.rs` rasterises the serif atlas from `serif_chars`,
// and `libra2-notes/build.rs` measures the Read view's advances over
// `read_chars`, which is that set plus four. A character one had and the other
// did not would be a character the Read view laid out at the wrong width, or a
// blank gap on the glass.
//
// It is `include!`d rather than imported, because a build script cannot use a
// crate, which is `libra2-launcher/build.rs`'s reason for including
// `libra2-launcher/src/slintlit.rs` said again.

// Each is used by one of the two build scripts and not the other.

/// What the faces can set.
///
/// ASCII and Latin-1 for the same reason the terminal atlas takes them - a
/// character that can arrive and cannot be drawn is a hole on the glass - and
/// then seven more, because the strings here are not typed by us. A BOOK'S
/// TITLE AND AUTHOR go on the card of a book with no cover, and publishers set
/// them with curly quotes, en and em rules and an ellipsis far more often than
/// they set them with the typewriter forms.
#[allow(dead_code)]
fn serif_chars() -> Vec<char> {
    let mut v: Vec<char> = Vec::new();
    for c in 0x20u32..=0x7e {
        v.push(char::from_u32(c).unwrap());
    }
    for c in 0xa0u32..=0xff {
        v.push(char::from_u32(c).unwrap());
    }
    for c in [0x2013u32, 0x2014, 0x2018, 0x2019, 0x201c, 0x201d, 0x2026] {
        v.push(char::from_u32(c).unwrap());
    }
    v.sort_unstable();
    v.dedup();
    v
}

/// What the Read view can measure.
///
/// [`serif_chars`]'s set - ASCII, Latin-1 and the seven typographic marks a
/// publisher sets a title with - plus the four characters `ui/notes.slint`'s
/// glyph coverage block declares that live outside Latin-1. The two lists have
/// to agree: a character this table cannot measure is a character the Read
/// view lays out at the wrong width, and a character the coverage block does
/// not declare is a blank gap on the glass whatever its width.
#[allow(dead_code)]
fn read_chars() -> Vec<char> {
    let mut v = serif_chars();
    for c in [0x152u32, 0x153, 0x178, 0x20ac] {
        v.push(char::from_u32(c).unwrap());
    }
    v.sort_unstable();
    v.dedup();
    v
}
