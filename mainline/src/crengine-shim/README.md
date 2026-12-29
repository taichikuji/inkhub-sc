# crengine-shim

A flat `extern "C"` boundary over crengine-ng's `LVDocView`, so a Rust reader
can drive a C++ typesetting engine without carrying C++ across the wall.

Nobody has published one before. crates.io has no `crengine` crate and no C
wrapper exists for either fork; the only production bindings anywhere are
KOReader's Lua layer and CoolReader's Android JNI, both C++ against
`LVDocView`. Round 2 writes the Rust crate on top of this file.

Reader round 1. `docs/reader/round-1-engine.md` has the versions, the sizes and
the build options; `docs/plans/reader-round-1-engine.md` is the brief.

- `crengine_shim.h` the interface. No C++ in it, by rule, and
  `tests/89-crengine.sh` checks.
- `crengine_shim.cpp` the implementation. Every function body is wrapped so
  nothing throws across the boundary.
- `CMakeLists.txt` consumes the staging prefix that
  `scripts/in-container/build-crengine.sh` fills. That script also supplies
  `CRE_SHIM_ENGINE_SOURCE`, the pinned engine source, for its image decoder
  callback header. `cre_fit_image` validates PNG/JPEG headers and decoded
  rows before fitting them; unrecognised data must not become the engine’s
  dummy picture. `test/fit-images.py` checks the reader CLI’s PNG/PGM fitting
  and damaged-file rejection, with an optional JPEG fixture.
- `test/` the headless test, its book, and the script that zips the book.

## What each function wraps

| Shim | crengine-ng |
| --- | --- |
| `cre_engine_version` | `CRE_NG_VERSION` from `crengine-ng-config.h` |
| `cre_create` | `InitFontManager(empty, false)`. No `LVDocView` yet: see below |
| `cre_destroy` | `delete LVDocView`, then `HyphMan::uninit` and `ShutdownFontManager` when the last view goes |
| `cre_set_page_size` | `LVDocView::Resize` |
| `cre_set_dpi` | `gRenderDPI`, with `gRenderScaleFontWithDPI` off |
| `cre_set_font_dir` | `LVOpenDirectory` then `fontMan->RegisterFont` per face |
| `cre_set_data_dir` | `HyphMan::initDictionaries(dir + "hyph/")`, and the format's stylesheet is read from this directory at open |
| `cre_set_font_face` | `LVDocView::setDefaultFontFace`, plus one appended rule when the face is a choice |
| `cre_set_font_size` | `LVDocView::setFontSize`, with `setMinFontSize`/`setMaxFontSize` widened to the ask |
| `cre_set_line_spacing` | `LVDocView::setDefaultInterlineSpace` |
| `cre_set_margins` | `LVDocView::setPageMargins` |
| `cre_set_justify` | one appended `!important` rule on `LVDocView::setStyleSheet` |
| `cre_set_embedded_styles` | `ldomDocument::setDocFlag(DOC_FLAG_ENABLE_INTERNAL_STYLES)` |
| `cre_set_font_weight` | `LVRendSetBaseFontWeight`, then `requestRender` |
| `cre_set_font_gamma` | `LVFontManager::SetGamma`, then `clearImageCache` |
| `cre_set_hyphenation_language` | a walk of `HyphMan::getDictList()` matching the pattern file's own lang tag, then `HyphMan::activateDictionary` |
| `cre_open_file` | `new LVDocView(8, true)`, `LoadDocument`, then every setting, then `checkRender` |
| `cre_close` | `delete LVDocView` |
| `cre_page_count` | `LVDocView::getPageCount` |
| `cre_current_page` | `LVDocView::getCurPage` plus one |
| `cre_go_to_page` | `LVDocView::checkPos`, then `LVDocView::goToPage` |
| `cre_get_position` | `LVDocView::getBookmark()` then `ldomXPointer::toString()` |
| `cre_go_to_position` | `ldomDocument::createXPointer` then `LVDocView::goToBookmark` |
| `cre_position_page` | `LVDocView::getBookmarkPage` |
| `cre_position_text` | `ldomXPointer::getNode()`, up to the nearest element, then `ldomNode::getText` |
| `cre_find` | `ldomDocument::findText` over a rendered Y range, then `ldomWord::getStartXPointer` |
| `cre_percent_read` | `LVDocView::getPosPercent`, which is already hundredths |
| `cre_link_at` | `LVDocView::getNodeByPoint` with strict bounds, then `ldomXPointer::getHRef`, then `findAttrValueIndex` and `getNodeById` for the target and a walk up to the body |
| `cre_go_to_link` | Validates the rendered target, keeps `LVDocView::goLink` history, and follows only an href beginning with `#` |
| `cre_render_page` | `LVGrayDrawBuf` at 8 bpp, then `LVDocView::Draw` |
| `cre_cover_image` | `LVDocView::getBookCoverImageStream`, then `LVCreateStreamImageSource`, then `LVGrayDrawBuf::Draw(img, x, y, w, h)` |
| `cre_toc_count`, `cre_toc_entry` | `LVDocView::getFlatToc` into `LVPtrVector<LVTocItem>`, then `getLevel`, `getName`, `getPage`, `getPath` |
| `cre_get_title`, `cre_get_author`, `cre_get_language` | `LVDocView::getTitle`, `getAuthors`, `getLanguage` |
| `cre_last_error` | the shim's own, not the engine's: crengine logs through `CRLog` and returns booleans |

`cre_cover_image` is round 17c's addition, and the engine call it wraps is
not the obvious one. `LVDocView::getCoverPageImage()` is protected, so nothing
outside the class can call it at all, and it looks only for FB2's in-document
`FictionBook/description/title-info/coverpage/image`, which no EPUB has.
`getBookCoverImageStream()` is public and finds both: the EPUB and PDB route
through `DOC_PROP_COVER_FILE`, which `epubfmt.cpp` fills from the OPF's cover
metadata, and the FB2 element as well. The draw is one call, because
`LVGrayDrawBuf::Draw(LVImageSourceRef, ...)` scales during decoding and at 8
bits per pixel writes `rgbToGray` of each pixel straight into the row, so
there is no intermediate colour buffer. The field is filled with paper white
and the cover centred in it, so a caller can blit the whole field and get a
letterboxed plate.

Two of these are not in the round 1 brief's list and were added because the
headless test's own acceptance needs them, and because any reader needs them
the moment it has bookmarks: `cre_position_page`, which says what page a saved
position falls on without moving the view, and `cre_position_text`, which says
what paragraph it names. Together they are how the test proves a position
string survives a font size change: the same string, re-resolved after every
page boundary in the book has moved, still names the same words.

## The two overrides, which are one appended stylesheet

Reader round 6. `cre_set_font_face` with `override_book` set and
`cre_set_justify` called at all each append one rule to the base stylesheet,
and both carry `!important`. That is not decoration: `lxmlDocBase::setStyleSheet`
parses whatever `LVDocView` hands it with `higher_importance = true` and the
document's own CSS with `false`, and `css_style_rec_t::Apply` takes a
declaration whose two importance bits are `0x3` over anything already there and
refuses to let a later `0x1` replace it. So a rule appended here beats a book's
own rule and a book's own `!important`, and nothing else in the engine can. It
is the same mechanism KOReader's style tweaks use over the same engine.

Round 5 appended `body { text-align: ... }` with no importance and it did not
work: `text-align` is inherited, and a book's own `p { text-align: center }` is
a rule ON the paragraph, which beats anything the paragraph merely inherits.
DEVIATIONS 410 section 12 named both gaps and this is the fix.

The font rule is `* { font-family: inherit !important; }` rather than the
family's own name, so every element takes its parent's face and the whole tree
falls back to the root's, which is what `setDefaultFontFace` already set.
Naming the family here would put the same string in two places. The alignment
rule is `body, p, li` and not `*`, which is a judgement: no frame in the survey
shows stock's Left cell over a book with a centred heading, so `body, p, li`
moves the running text and leaves a centred chapter title centred.

**Neither rule exists unless the reader asked for it.** A face that is only a
fallback appends nothing and an untouched Justification appends nothing, which
is the whole of the override policy in `src/reader/typography.rs`: what nobody
has touched, the publisher keeps.

`cre_find` is round 6's other addition. It reports a place and does not go
there, it is case insensitive because stock's search sheet offers no switch,
and it takes the position it last handed back so that a caller gathers a whole
list of results by calling it again. It searches in rendered Y, which is the
only coordinate `ldomDocument::findText` takes, and it steps past the origin
with `ldomXPointerEx::compare` rather than by nudging the Y, so two matches on
one rendered line are two results.

`cre_set_font_weight` and `cre_set_font_gamma` are reader round 5's two, and
they are the pair behind the Aa panel's Advanced sheet: Kobo's own sentence
there says it adjusts "the weight and sharpness of the currently selected font
face", and those are exactly crengine's base weight and its glyph gamma.
Weight goes through `LVRendSetBaseFontWeight`, which shifts every element's
computed `font-weight` by the difference from 400 and which `lvdocview.cpp`
also reads when it picks the default font, so a change asks for a whole render.
Gamma goes through the font manager, which snaps the value to the nearest of
its own 48 levels and clears the glyph cache itself; the layout does not move,
so only the rendered pages are thrown away. **Both are process wide**, because
crengine keeps the base weight in one static in `lvrend.cpp` and the gamma on
the one font manager. They take a per-view handle for the reason the font
directory does: it is the shape a caller wants to write against.

## Three decisions worth knowing before reading the code

**No `LVDocView` exists until a document is opened.** Its constructor calls
`fontMan->GetFont()` and, unless told otherwise, builds a welcome document,
neither of which is wanted before a font directory has been named. So every
setter records its value on the handle, and `cre_open_file` applies the whole
set at once. A setter called after the open reaches the live view instead.
That is why the order of the setters does not matter.

**Some of this is process wide, and the header says so.** crengine keeps the
font manager and the hyphenation dictionary list in globals. `cre_set_font_dir`
and `cre_set_data_dir` therefore affect every view in the process. They are
per-handle calls because that is the shape a reader wants to write against, not
because the engine has per-view state to match.

**8 bits per pixel is a choice with a payoff.** `LVGrayDrawBuf`'s row stride
at 8 bpp is exactly its pixel width, and its constructor takes an external
buffer. So when the caller's pitch equals the page width, the engine draws
straight into the caller's memory and nothing is copied at all. Any other pitch
costs one page-sized buffer and a row by row copy, and `cre_render_page` says
which it did by taking the pitch as an argument rather than assuming.

## The selection, which is three calls and one coordinate system

Reader round 7. `cre_word_at` is `LVDocView::getNodeByPoint` with strict
bounds, then `ldomXRange::getWordRange`: a point in the page's own pixels to
the word around it, or `CRE_ERR_NOTFOUND` when the point is on paper. Strict
bounds is what makes a press in the margin nothing at all: without it
crengine's `elementFromPoint` hands back the nearest node on the line and a
reader who pressed the paper would get the last word of it.

`cre_select` is `ldomXRange::getSegmentRects`, which is one rectangle per line
the range crosses. **The rectangles come out in DOCUMENT coordinates and go
back in the PAGE's**, through `LVDocView::docToWindowPoint`, and the bottom
right corner is converted with its `isRectBottom` flag set: a rect's bottom y
is the y just outside it, and the engine reads that as the next page unless it
is told. A rectangle on another page is dropped rather than clamped, which is
what makes a highlight over a page break paint only the half that is showing.

`cre_range_text` is `getRangeText`, whole and not per page, because the passage
a highlight quotes is the passage.

All three sort the two positions they are given (`ldomXPointerEx::compare`), so
a caller dragging a selection's start past its end never has to think about it.

## The links, which are one record and one refusal

Reader round 12. `cre_link_at` is the selection's own point-to-node call
answering a different question: `getNodeByPoint` with strict bounds, then
`ldomXPointer::getHRef`, which walks up to the nearest `<a>` and hands back
both its href and the element itself.

**It reports facts and interprets none of them**, because what makes a link a
footnote is a convention about markup - `epub:type="noteref"`,
`class="footnotes"`, an `<aside>`, a `<sup>` - and conventions belong where a
test can walk them. So the reader decides
(`src/reader/links.rs` in the launcher's crate) and this call hands over what
it needs: the href, the `<a>`'s own `type` attribute in any namespace, whether
there is a `<sup>` about, and then the target and each of its ancestors up to
the body as an xpointer, an element name, a `type` and a `class`.

**One buffer of NUL separated fields, and not seven out parameters**, because
the chain is as long as the document nests and a fixed depth would be a cap on
somebody's book. The header has the layout, field by field.

**An EPUB's own links are all `#` links by the time the engine has them.**
`ldomDocumentFragmentWriter::convertHref` rewrites every in-book href into
`#<fragment>_ <id>` while the book is loaded, so a leading `#` IS the mark of a
link that stays in the book and a scheme is the mark of one that leaves. That
is why `cre_go_to_link` refuses anything that does not begin with a `#`: of
`goLink`'s three branches, one hands a URL to a callback this shim does not
install and the other CLOSES THE DOCUMENT and loads another file out of the
container, and neither is a thing a tap on a page should be able to do.

**The attribute lookup is `findAttrValueIndex` and not `getAttrValueIndex`.**
The second one ADDS the string to the document's own attribute value table, so
asking about an id no book has would grow that table by one entry per tap.

## Deliberately not here yet

These are later rounds, and none of them is missing by accident:

- **The engine's own selection state.** `LVDocView::selectRange` and
  `updateSelections`, which make the ENGINE draw the reversed block. Reader
  round 7 asks it where a selection is (`cre_select`) and paints the block and
  the wash itself, on the 8 bit page, because what stock draws is measured to
  the level and the engine's own drawing is not that. `cre_find` and the
  selection's three are here, so searching and resolving a finger to a word
  are not on this list any more.
- **Images at size.** The cover is here (`cre_cover_image`); an image
  somewhere in the middle of a page at a size the caller names is not.
- **A generated cover** for a book that has none: `drawCoverTo` and
  `LVDrawBookCover` set the title and author into the plate themselves. The
  reader draws that itself, in its own serif, rather than take the engine's
  Times New Roman.
- **Footnotes on the page.** crengine has real machinery for this
  (`LVFootNote`, `LVPageFootNoteInfo`) and it is one of the reasons the engine
  was chosen; exposing it needs the reading view to exist first.
- **The engine's own link cursor.** `selectFirstPageLink` and
  `selectPageLink`, which move a selection from link to link for a device with
  arrow keys. This one has a touchscreen, and round 12's `cre_link_at` asks
  about the link under a finger instead.
- **The page header and footer.** The shim asks the engine for none:
  `setPageHeaderInfo(0)`. The reader draws its own chrome in Slint, at Nickel
  parity, which is the whole argument for option (c).
- **Two page spreads.** `setVisiblePageCount(2)`. Not on this panel.
- **Reading statistics, bookmarks storage, navigation history.** Application
  state, not engine state.

Internal links use the same visible-anchor resolution as contents entries and
restored positions. An empty hidden pagebreak marker resolves within its visible
paragraph. A target in a hidden section returns `CRE_ERR_NOTFOUND` without moving
the reader. The anchor regression checks links at three page widths.
