// Every double-quoted literal in a .slint source, with the line it is on.
//
// PLAIN COMMENTS RATHER THAN //! ONES, and that is build.rs's doing: an
// `include!` splices this file into the middle of another one, where an inner
// doc comment is not allowed to be. The header is the module's documentation
// either way.
//
// ONE WALKER, TWO READERS, and that is the whole reason this is a file of its
// own rather than four lines inside something.
//
// Round 7e's guard test walks these sources to keep a developer's vocabulary
// off the glass (DEVIATIONS 243). Round 9b's build script walks the same
// sources to generate the table of settings pages and rows that Search looks
// through, so that the table cannot drift away from the pages it names. Those
// two want exactly the same thing out of a .slint file, and a second copy of
// this loop would be a second set of bugs about where a string starts.
//
// build.rs cannot use the crate it is building, so it `include!`s this file.
// That is why there is nothing in here but one function and no `use` at all:
// anything else would have to compile in both places.
//
// Comments are stripped first, because the .slint files' own comments say
// "kernel" and "device tree" on purpose and that is exactly where they are
// supposed to be.

/// Every literal, as (line number counting from 1, contents).
///
/// Deliberately NOT restricted to `text:` and `label:`. Path commands, screen
/// names and font families are literals too, and a scan that tried to work out
/// which literals a reader sees would be a parser with its own bugs.
#[allow(dead_code)]
pub fn literals(src: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (n, raw) in src.lines().enumerate() {
        let line = match raw.find("//") {
            // Only when the // is not inside a string, which for these files
            // means: count the quotes before it.
            Some(i) if raw[..i].matches('"').count() % 2 == 0 => &raw[..i],
            _ => raw,
        };
        let mut rest = line;
        while let Some(a) = rest.find('"') {
            let after = &rest[a + 1..];
            let Some(b) = after.find('"') else { break };
            out.push((n + 1, after[..b].to_string()));
            rest = &after[b + 1..];
        }
    }
    out
}
