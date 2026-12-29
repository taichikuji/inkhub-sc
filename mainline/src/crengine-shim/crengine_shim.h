/*
 * crengine_shim.h - a flat C interface over crengine-ng's LVDocView.
 *
 * Part of libra2-linux. Copyright (C) 2026 Justinian Boghici.
 * SPDX-License-Identifier: GPL-2.0-or-later
 *
 * crengine-ng is GPL-2.0-or-later and so is this, and so is the launcher this
 * will eventually live beside.
 *
 * WHY THIS FILE EXISTS. Nobody has ever published a C wrapper or Rust bindings
 * for crengine, on either fork. The engine's own interface is C++ and its
 * strings, references and buffers are its own types. A Rust reader over it
 * needs a boundary that is plain C: opaque handle, integers, char buffers,
 * error codes, and nothing that can throw. This is that boundary, and round 2
 * builds the Rust crate on top of it.
 *
 * THE RULES THIS FILE KEEPS.
 *   - Nothing C++ appears here. No engine types, no exceptions, no generics
 *     (tests/89-crengine.sh asserts it).
 *   - Every function returns int, CRE_OK on success and a negative CRE_ERR_*
 *     otherwise. The only exceptions are cre_destroy, which cannot fail, and
 *     cre_last_error, which returns text.
 *   - No function throws. crengine_shim.cpp wraps every body in a catch-all
 *     and turns anything escaping into CRE_ERR_INTERNAL with a message.
 *   - Every string in or out is UTF-8. A string coming out is written into a
 *     caller buffer; if it does not fit, the call returns CRE_ERR_RANGE, writes
 *     nothing, and sets *needed to the byte count including the terminator.
 *
 * WHAT IS PROCESS GLOBAL, AND IT MATTERS. crengine keeps its font manager and
 * its hyphenation dictionaries in globals, not per view. cre_set_font_dir and
 * cre_set_data_dir therefore affect every open view in the process. They are
 * per-handle calls here because that is the shape a reader wants, but the
 * README beside this file says exactly what they touch.
 */

#ifndef LIBRA2_CRENGINE_SHIM_H
#define LIBRA2_CRENGINE_SHIM_H

#include <stddef.h>

#ifdef __cplusplus
extern "C" {
#endif

/* ---- error codes ------------------------------------------------------- */

#define CRE_OK            0
#define CRE_ERR_ARG      -1 /* a null pointer, or a value out of range      */
#define CRE_ERR_STATE    -2 /* no document open, or one is already open     */
#define CRE_ERR_IO       -3 /* the file, font or data directory would not read */
#define CRE_ERR_FORMAT   -4 /* the engine refused the document              */
#define CRE_ERR_RANGE    -5 /* the caller buffer is too small; see *needed  */
#define CRE_ERR_NOTFOUND -6 /* no such page, entry, position or dictionary  */
#define CRE_ERR_INTERNAL -7 /* the engine threw or failed without saying why */
#define CRE_ERR_NO_COVER -8 /* the book carries no cover image; see cre_cover_image */
#define CRE_ERR_NOT_ONE_IMAGE -9 /* this page is not one image on its own; see cre_page_sole_image */

/* An opaque one document view. Created by cre_create, freed by cre_destroy. */
typedef struct cre_view cre_view;

/* ---- lifecycle --------------------------------------------------------- */

/* The engine version crengine-ng reports, for example "0.9.13". */
int cre_engine_version(char* buf, size_t len, size_t* needed);

/* Creates a view. The view has no document and no page size yet. */
int cre_create(cre_view** out);

/* Frees a view and any document in it. Passing NULL is allowed and does
 * nothing. Never fails. */
void cre_destroy(cre_view* v);

/* ---- geometry ---------------------------------------------------------- */

/* The page area in pixels. This is the whole render target: the shim asks the
 * engine for no header and no footer, so every pixel is page. */
int cre_set_page_size(cre_view* v, int width_px, int height_px);

/* The panel's dots per inch, which is what turns CSS lengths in mm, pt and in
 * into pixels. The Libra 2's panel is 300. */
int cre_set_dpi(cre_view* v, int dpi);

/* ---- where the engine reads from --------------------------------------- */

/* Registers every font file in this directory (.ttf, .ttc, .otf, .pfa, .pfb)
 * AND in every directory directly under it, one level and no deeper.
 *
 * Fontconfig is compiled out, so this is the only way fonts get in. The one
 * level is reader round 10's: the reading faces ship one directory per family
 * under /usr/share/fonts/reader/, so a reader hands over the root once rather
 * than calling this per family, and a caller that hands over a single family's
 * own directory gets exactly what it always got. Nothing two levels down is
 * opened, so a deep tree costs no more than a shallow one.
 *
 * Returns CRE_ERR_IO when neither the directory nor any directory directly
 * under it holds a font the engine will take.
 *
 * THE FALLBACK DIRECTORY (round 78). A directory directly under the root
 * named CRE_FALLBACK_DIR is registered like any other, and every face it
 * adds is then put on the engine's fallback chain: the faces consulted, in
 * order, for any glyph the body face lacks. Serif faces go first on the
 * chain, then the rest. A second call whose root has a fallback directory
 * of its own APPENDS to the chain. When registered, the shipped Gelasio
 * reading face is kept first to supply ordinary text characters such as
 * thirds and superscript/subscript digits that script and Math faces lack. */
int cre_set_font_dir(cre_view* v, const char* path);

#define CRE_FALLBACK_DIR "fallback"

/* The fallback chain the engine holds, semicolon separated and in the order
 * it is consulted; includes Gelasio when registered. Buffer rule
 * as cre_get_title. */
int cre_fallback_faces(cre_view* v, char* buf, size_t len, size_t* needed);

/* The engine's own data directory: the one holding the .css files and the
 * hyph/ subdirectory of .pattern files, as installed to share/crengine-ng.
 * Loads the hyphenation dictionary list and the stylesheet the open document's
 * format asks for. */
int cre_set_data_dir(cre_view* v, const char* path);

/* ---- typography --------------------------------------------------------- */

/* The face the book is set in, for example "Noto Serif".
 *
 * TWO CALLS IN ONE, and the second argument is which. With override_book 0 the
 * face is only what the document falls back to WHERE IT NAMES NONE: the book's
 * own font-family still wins everywhere it names one, which is what "Publisher
 * Default" means. With override_book 1 the face is the BODY face: one rule
 * appended to the base stylesheet at crengine's higher !important level,
 * `body, p { font-family: "<face>" !important; }`.
 *
 * ROUND 44 NARROWED WHAT 1 MEANS, and it is the ruling of 5 September 2026
 * rather than a tidy-up. The rule used to be `* { font-family: inherit
 * !important; }`, which is every element in the book. Stock's own capture of a
 * chapter opener (fb-120330) shows the other policy: the numeral is the book's
 * Bodoni Moda and the paragraph is stock's Georgia, so the device's face is the
 * body face and the publisher's faces stay on headings and on anything that
 * names its own family inside a paragraph. `body, p` is that policy, `p`'s
 * !important beats the book's own class rule on the paragraph, and 0 is still
 * the row that gives a reader the book's faces back everywhere.
 *
 * The flag is on this call rather than on its own because the two are one fact:
 * a face that is not the body face must not override, and a chooser that cannot
 * override is not a chooser. Reader round 6, DEVIATIONS 410 section 12. */
int cre_set_font_face(cre_view* v, const char* face, int override_book);

/* Font size in pixels. */
int cre_set_font_size(cre_view* v, int px);

/* Multiplier over computed line heights, including explicit publisher CSS.
 * 100 is neutral. This is not only a fallback for missing line-height. */
int cre_set_line_spacing(cre_view* v, int percent);

/* Page margins in pixels. */
int cre_set_margins(cre_view* v, int left, int top, int right, int bottom);

/* 1 justifies body text, 0 sets it flush left, and ANY NEGATIVE VALUE puts the
 * book's own alignment back.
 *
 * Three states and not two, because the reader's own control has three. 1 and
 * 0 OVERRIDE the book, the way stock's Left and Justified cells do, through
 * a base-body rule and an !important override on eligible prose p/li.
 * Heading/header/table content and EPUB verse/poetry/bridgeheads retain
 * their publisher alignment. Negative
 * appends no rule at all, so the format's own stylesheet and the book's CSS
 * decide, which is stock's `Off` and the state a fresh view is already in.
 * Reader round 6: without the third value a reader who chose Left could never
 * get back to the publisher's. */
int cre_set_justify(cre_view* v, int on);

/* 1 lets the document's own CSS apply, 0 ignores it. */
int cre_set_embedded_styles(cre_view* v, int on);

/* The base weight every glyph's weight is shifted by, 1 to 999. 400 is the
 * engine's own and is what a view that has never been told this has, so
 * cre_set_font_weight(v, 400) and never calling it are the same page.
 *
 * PROCESS WIDE, and it has to be said here because the rest of this header is
 * per view: crengine keeps the base weight in one static in its renderer
 * (LVRendSetBaseFontWeight), so a second view would share it. This shim is
 * built for one view at a time and the reader opens one. */
int cre_set_font_weight(cre_view* v, int weight);

/* Glyph gamma in HUNDREDTHS, 30 to 400, where 100 is 1.00 and no correction.
 * Under 100 raises the coverage of every glyph pixel and the page reads
 * darker; over 100 lowers it and the page reads lighter. The engine snaps the
 * value to the nearest of its own 48 gamma levels, so a value between two of
 * them is not refused, it is rounded.
 *
 * Hundredths rather than a double because no floating point crosses this
 * boundary anywhere else, and PROCESS WIDE for cre_set_font_weight's reason:
 * the gamma lives on the font manager, which is one per process. */
int cre_set_font_gamma(cre_view* v, int hundredths);

/* A BCP 47 style tag, for example "en-GB", "en-US", "fr", or one of the three
 * built in names "@none", "@algorithm", "@softhyphens". Matching is on the
 * lang tag the pattern file declares, longest first, so "en-GB" takes
 * hyph-en-gb.pattern and "en" takes whichever English one comes first.
 * Returns CRE_ERR_NOTFOUND when nothing matches; the caller decides whether
 * that is fatal. */
int cre_set_hyphenation_language(cre_view* v, const char* lang_tag);

/* ---- the document cache (round 38) --------------------------------------- */

/* Where the engine keeps the parsed DOM and the rendered layout between opens,
 * and how much of the disk it may have for them.
 *
 * Without this the engine parses and lays out the whole book on every open,
 * which is what a cold open costs. With it, the second open of a book the
 * engine has already seen reads a serialised document out of `path` instead:
 * one file per book, named from the book's own file name, the CRC32 of its
 * bytes and the engine's persistence flags, so a book that is replaced on the
 * card by a different edition of the same name cannot be read out of the old
 * one's cache.
 *
 * PROCESS WIDE, exactly as cre_set_font_dir and cre_set_data_dir are, because
 * crengine keeps the cache manager in one static (ldomDocCache). It is a per
 * handle call here for those two calls' reason, which is the shape a reader
 * wants. Call it BEFORE cre_open_file: an open decides whether to look in the
 * cache as it builds the document, so a cache turned on afterwards would take
 * effect on the next open and not on this one.
 *
 * `megabytes` is the budget and the engine's own eviction is what keeps to it:
 * the cache directory carries an index of what is in it, most recently used
 * first, and every open drops the entries past the budget from the far end of
 * that list. So a budget is a bound on the directory and never a bound on
 * which books may be opened. It must be at least 1.
 *
 * The directory is created if it is not there. Returns CRE_ERR_IO when it
 * cannot be created or its index cannot be written, which is not fatal to
 * anything: a caller that gets it is a caller whose opens are all cold.
 *
 * A second call with the same path and the same budget costs nothing. A call
 * with a different one throws the old manager away and starts again, which
 * does NOT delete the old directory's files. */
int cre_set_cache_dir(cre_view* v, const char* path, int megabytes);

/* Finish this document's cache entry, and say whether this open read one.
 *
 * TWO HALVES OF ONE QUESTION, and one call because a caller asks both at the
 * same moment: the first frame is on the glass, and now is when the write can
 * be afforded and when the log wants to say which kind of open this was.
 *
 * The engine writes a cache file DURING the first render, but only creates it
 * there: it gives itself a tenth of a second and postpones the body of the
 * write, and the only thing that finishes it on its own is the document's
 * destructor. A reader that re-executes itself for another book never runs
 * that destructor, so without this call the second open of a book would find
 * a cache file with nothing in it and parse the book again. This call is the
 * write, with no time limit.
 *
 * `opened_from_cache` may be NULL. It is 1 when THIS open read the document
 * out of the cache rather than parsing it, and 0 when it parsed. A book under
 * the engine's own 30,000 byte floor is never cached and always answers 0.
 *
 * CRE_ERR_STATE with no document open. CRE_ERR_IO when the write failed,
 * which leaves the document open and correct and only costs the next open its
 * speed. */
int cre_finish_cache(cre_view* v, int* opened_from_cache);

/* Whether the document this view opens may have a cache file of its own
 * (round 58c).
 *
 * WHY A CALLER WOULD TURN IT OFF, and it is the only reason there is. The
 * engine's document cache is keyed on the book's file name, the CRC32 of its
 * bytes and the persistence flags, so TWO documents of ONE book map to ONE
 * cache file. A reader that keeps a SECOND layout of the book it is showing,
 * so a turn of the device is a page render and not a two second reflow, has
 * exactly that: two views over one EPUB, laid out for two page sizes. Sharing
 * one cache file between them would let one document's render rects be read
 * back as the other's, which is the wrong words on the page and not a slow
 * open.
 *
 * So the second view is told 0. The engine then refuses that document a cache
 * file in both of the two places one is ever made, which leaves it with none
 * for its whole life: it neither reads nor writes a byte of any cache file,
 * it keeps every chunk of its own node data in RAM, and it PARSES its book
 * rather than reading a serialised one. On this project's device that is
 * about four seconds against about half a second, and it is the price of the
 * second layout being provably its own.
 *
 * 1 is the default and is every view before this round.
 *
 * Read when the DOCUMENT IS BUILT, so call it before cre_open_file. A call
 * afterwards takes effect on the next open and never halfway through a
 * document. */
int cre_set_document_cache(cre_view* v, int allowed);

/* ---- the node storage, and what it swaps (round 58b) --------------------- */

/* How much of a document's node data the engine keeps uncompressed, in
 * megabytes.
 *
 * WHAT IT DECIDES. The engine holds a document's text, its elements, their
 * styles and their RENDER RECTS in four chunked stores, and the four share one
 * budget: 25, 45, 45 and 10 percent of it. Everything past the budget is
 * compressed with zlib and, once a cache file exists, written out to it and
 * read back on demand. The budget is a compile time constant upstream
 * (DOC_BUFFER_SIZE, 10 MB) and is a setting in this build.
 *
 * WHY A READER WOULD MOVE IT. A relayout rewrites every element's render rect.
 * On a book whose rects do not fit the budget, the render therefore spends its
 * time compressing chunks, writing them, reading them back and decompressing
 * them, rather than formatting text. cre_storage_traffic() below is how a
 * caller sees which of the two it is paying for.
 *
 * PROCESS WIDE, and read when a DOCUMENT IS CONSTRUCTED. Call it before
 * cre_open_file; a change made afterwards takes effect on the next open and
 * never halfway through a document. 0 asks for the build's own default back.
 * Anything outside 1 MB to 2 GB is refused with CRE_ERR_ARG and the setting in
 * force stands. */
int cre_set_storage_mb(cre_view* v, int megabytes);

/* What the node storage has compressed, written, read back and decompressed.
 *
 * The counters are process wide and count every document this process has
 * open. `reset` puts every one of them back to zero AFTER `out` has been
 * filled, so a caller can bracket a render with one call before and one after.
 * `out` may be NULL, which makes this a reset and nothing else.
 *
 * The microseconds are the time inside the engine's own write and read calls,
 * which is the compressor plus the cache file. Subtracting them from a
 * render's wall clock leaves the formatter's own share of it, which is the
 * split round 58b needed and could not get any other way. */
typedef struct cre_traffic
{
    unsigned long long writes;      /* chunks compressed and written */
    unsigned long long write_bytes; /* uncompressed bytes handed to the compressor */
    unsigned long long write_us;    /* microseconds spent in those writes */
    unsigned long long reads;       /* chunks read back */
    unsigned long long read_bytes;  /* uncompressed bytes those reads produced */
    unsigned long long read_us;     /* microseconds spent in those reads */
} cre_traffic;

int cre_storage_traffic(cre_view* v, cre_traffic* out, int reset);

/* Where a full render's own time went.
 *
 * A relayout is one call to the engine's ldomDocument::render(), and that is
 * FOUR pieces of work, only the third of which is what a reader would call
 * laying the book out:
 *
 *   styles       every node's style computed again, which is dropStyles, two
 *                garbage collections of the font and style caches, the
 *                stylesheet applied, and initNodeStyleRecursive over the whole
 *                document. It runs on EVERY change of the render context, the
 *                page size included.
 *   rend_method  every node's render method decided again.
 *   format       renderBlockElement, where lines are broken and the text is
 *                laid out.
 *   pages        the page list finalised and serialised.
 *
 * The counters are process wide and count every document this process has
 * open. `reset` puts them back to zero AFTER `out` has been filled, so a
 * caller can bracket a relayout with one call before and one after. `out` may
 * be NULL, which makes this a reset and nothing else.
 *
 * WHY IT IS HERE. Round 58b measured a relayout of a 3,600 page book at two
 * and a half seconds with no cache traffic at all in it, which said the
 * formatter was the whole cost and said nothing about which part of it. There
 * is no timer in any of the four and the engine's log says nothing, so this is
 * the only way to ask. */
typedef struct cre_phases
{
    unsigned long long renders;        /* full renders counted */
    unsigned long long styles_us;      /* dropStyles, gc, initNodeStyleRecursive */
    unsigned long long rend_method_us; /* initNodeRendMethodRecursive */
    unsigned long long format_us;      /* renderBlockElement */
    unsigned long long pages_us;       /* Finalize and the page list */
} cre_phases;

int cre_render_phases(cre_view* v, cre_phases* out, int reset);

/* ---- the document ------------------------------------------------------- */

/* Opens a book. The page size must be set first. Every typography setting
 * made before this call is applied to the document as it is rendered. */
int cre_open_file(cre_view* v, const char* path);

/* Closes the document. A view with no document is left alone. */
int cre_close(cre_view* v);

/* Pages in the current layout. Changing the font size changes this. */
int cre_page_count(cre_view* v, int* out);

/* The current page, 1 based. */
int cre_current_page(cre_view* v, int* out);

/* Turns to a page, 1 based. CRE_ERR_NOTFOUND if there is no such page.
 *
 * The turn lands whether or not anything has been rendered yet, which is a
 * promise this had to be fixed to keep: see the checkPos() in the body and
 * DEVIATIONS 394. */
int cre_go_to_page(cre_view* v, int page);

/* The engine's own xpointer for the top of the current page: a path into the
 * document tree, which is why it survives a font size change when a page
 * number does not. */
int cre_get_position(cre_view* v, char* buf, size_t len, size_t* needed);
/* Actual DOM/XPointer version of the loaded document, not a build default. */
int cre_position_version(cre_view* v, int* out);

/* Turns to the page carrying that xpointer. An unrendered target returns
 * CRE_ERR_NOTFOUND without moving the view. Empty inline anchors can resolve
 * to adjacent text within their visible block. */
int cre_go_to_position(cre_view* v, const char* pos);

/* The page an xpointer falls on in the current layout, 1 based, without
 * moving the view. An unrendered target returns CRE_ERR_NOTFOUND. */
int cre_position_page(cre_view* v, const char* pos, int* out);

/* Document order, including positions on the same line; does not move the view. */
/* Fit a PNG/JPEG onto a white 8-bit grayscale canvas without opening a book.
 * buf holds at least width*height bytes; dimensions are 1..4096. Inputs over
 * 20 million pixels and invalid/incomplete decodes return CRE_ERR_FORMAT. */
int cre_fit_image(cre_view* v, const char* path, unsigned char* buf, size_t len, int width, int height);
int cre_compare_positions(cre_view* v, const char* a, const char* b, int* out);

/* The text of the paragraph an xpointer names. This is how a caller checks
 * that a saved position still means the same words after a reflow, and how a
 * bookmark list shows what was bookmarked. */
int cre_position_text(cre_view* v, const char* pos, char* buf, size_t len, size_t* needed);

/* The next place in the book whose text matches needle, as an xpointer.
 *
 * from_position is where to start: NULL or "" means the beginning of the book
 * when forward is 1 and the end of it when forward is 0. Pass the position a
 * previous call handed back to get the one after it, which is how a caller
 * gathers a list of results with no second entry point.
 *
 * Matching is CASE INSENSITIVE and there is no switch: nothing in stock's own
 * search sheet offers one.
 *
 * Returns CRE_ERR_NOTFOUND when there is no match, or no further match, which
 * is an ordinary answer and not a failure. The view does not move: this
 * reports a place, and cre_go_to_position is what goes there.
 *
 * The engine searches in RENDERED coordinates, so the document has to be laid
 * out, which it is by the time a caller has a page on the glass. A search
 * across a whole book is one pass and the calls are cheap after the first,
 * because each starts where the last one stopped. Reader round 6. */
int cre_find(cre_view* v, const char* needle, const char* from_position,
             int forward, char* pos, size_t len, size_t* needed);

/* How far through the book, in hundredths of a percent: 0 to 10000. */
int cre_percent_read(cre_view* v, int* out);

/* ---- selection ----------------------------------------------------------- */

/* The word under a point on the page that is showing, as the two positions
 * that bound it and the text between them.
 *
 * x and y are in the page's own pixels, which is the buffer cre_render_page
 * draws into: the same coordinates a finger arrives in once the caller has
 * turned it onto the surface. The engine maps the point to a node
 * (LVDocView::getNodeByPoint, with strict bounds so a point in a margin
 * belongs to nothing) and then to the word around it
 * (ldomXRange::getWordRange).
 *
 * Returns CRE_ERR_NOTFOUND when the point is not on a word: a margin, the gap
 * between two lines, an image, a page of nothing. That is an ordinary answer
 * to a finger and not a failure.
 *
 * Three buffers, all three wanted, each with its own *needed under the
 * header's ordinary rule. As with cre_toc_entry a short buffer sets every
 * *needed and returns CRE_ERR_RANGE, so one second call with three bigger
 * buffers is always enough. Reader round 7. */
int cre_word_at(cre_view* v, int x, int y,
                char* start, size_t start_len, size_t* start_needed,
                char* end, size_t end_len, size_t* end_needed,
                char* text, size_t text_len, size_t* text_needed);

/* The rectangles a range covers on the page that is showing.
 *
 * One rectangle per line the range crosses (ldomXRange::getSegmentRects),
 * converted from the document's own coordinates to the page's with
 * LVDocView::docToWindowPoint, so what comes back is where the ink is in the
 * buffer cre_render_page draws. A rectangle on another page is dropped rather
 * than clamped: a highlight that starts on this page and ends on the next
 * covers only what is on this one, which is what a caller drawing a wash
 * needs.
 *
 * rects takes four ints per rectangle - x, y, width, height - so it must hold
 * 4 * max_rects of them. *count comes back as the number written. When the
 * range covers more than max_rects the call returns CRE_ERR_RANGE, writes
 * nothing, and sets *count to the number there are.
 *
 * A range that covers nothing on this page is CRE_OK with *count 0, which is
 * an ordinary answer: the reader has turned past their own highlight.
 * Reader round 7. */
int cre_select(cre_view* v, const char* start, const char* end,
               int* rects, int max_rects, int* count);

/* The text between two positions, which is what a highlight quotes.
 *
 * Whole and not per page: the passage a record carries is the passage, and a
 * reader who highlighted across a page break wrote down both halves of it.
 * Reader round 7. */
int cre_range_text(cre_view* v, const char* start, const char* end,
                   char* buf, size_t len, size_t* needed);

/* ---- links and footnotes (reader round 12) ------------------------------- */

/* The link under a point on the page that is showing, as ONE RECORD of NUL
 * separated fields.
 *
 * x and y are the page's own pixels, exactly as cre_word_at takes them. The
 * engine maps the point to a node with strict bounds and walks up to the
 * nearest <a> (LVDocView::getNodeByPoint, then ldomXPointer::getHRef), so a
 * point in a margin, between two lines or on a word that is not a link is
 * CRE_ERR_NOTFOUND, which is an ordinary answer to a finger.
 *
 * WHY ONE BUFFER AND NOT SEVEN. What a caller has to decide - internal or
 * external, footnote or plain link, which element to render as the note - is
 * a decision about words in attributes, and it belongs in the reader where it
 * can be read and tested. So this call reports FACTS and interprets none of
 * them, and the facts are a variable number of strings: the chain above the
 * target is as long as the document nests. Seven out parameters could not
 * carry it and a fixed depth would be a cap on somebody's book.
 *
 * THE RECORD, in order, every field NUL terminated and every one written even
 * when it is empty:
 *
 *   1  href       the <a>'s own href, as the document has it. In an EPUB the
 *                 loader has already rewritten every in-book link to
 *                 "#<fragment>_ <id>" (ldomDocumentFragmentWriter::convertHref),
 *                 so a leading '#' IS the mark of a link inside this book and
 *                 a scheme like https:// is one that leaves it.
 *   2  role       the <a>'s own type attribute in any namespace, which is
 *                 where epub:type="noteref" arrives: the XML parser splits the
 *                 prefix off, so the attribute is "type" in namespace "epub"
 *                 and LXML_NS_ANY finds it. A plain HTML type="" would be read
 *                 here too, and saying so is cheaper than filtering it.
 *   3  sup        "1" when the <a> is inside a <sup>, or has one inside it,
 *                 and "0" otherwise. The computed vertical-align is NOT
 *                 consulted: a superscript set in CSS alone reads as "0".
 *
 * then, when the href names a place in this document and that place resolves,
 * FOUR fields for the target and four more for each of its ancestors, from the
 * target outwards, stopping below the enclosing <body>:
 *
 *   4  position   the element's xpointer, which cre_position_text renders and
 *                 cre_go_to_position goes to
 *   5  tag        its element name, lower case as the document has it
 *   6  role       its own type attribute in any namespace, or empty
 *   7  class      its own class attribute, or empty
 *
 * A record therefore has 3 + 4n fields. An external link, and an internal one
 * whose id is not in this document, both have n = 0.
 *
 * *needed is the WHOLE record in bytes, terminators included, under the
 * header's ordinary rule: a short buffer writes nothing and says how much it
 * wanted. Reader round 12. */
int cre_link_at(cre_view* v, int x, int y, char* buf, size_t len, size_t* needed);

/* Follows a link INSIDE this book, which is what LVDocView::goLink does with
 * an href that begins with a '#': it looks the id up in the document's own
 * attribute value table and turns to the page carrying it.
 *
 * An href that does not begin with a '#' is refused with CRE_ERR_ARG rather
 * than passed on, and that is deliberate. goLink's other two branches leave
 * this book: one hands a fully qualified URL to a callback this shim does not
 * install, and the other CLOSES THE DOCUMENT and loads another file out of the
 * container. Neither is a thing a tap on a page should be able to do by
 * accident, and this device has no browser to hand a URL to.
 *
 * CRE_ERR_NOTFOUND when the id is not in the document. Reader round 12. */
int cre_go_to_link(cre_view* v, const char* href);

/* ---- rendering ---------------------------------------------------------- */

/* Renders the current page into a caller supplied 8 bit greyscale buffer.
 * 0 is black and 255 is white, which is the panel's own sense.
 *
 * width and height must equal the page size set by cre_set_page_size. pitch is
 * the byte stride between rows and must be at least width. When pitch equals
 * width the engine draws straight into the caller buffer with no copy at all;
 * any other pitch costs one extra buffer and a row by row copy, so a caller
 * that can choose should choose width.
 *
 * len must be at least pitch * height. */
int cre_render_page(cre_view* v, unsigned char* buf, size_t len,
                    int width, int height, int pitch);

/* Renders the open book's cover image into a caller supplied 8 bit greyscale
 * buffer, scaled to fit a width by height field with its aspect ratio kept.
 *
 * The field is FILLED, not left as it was found: the whole width by height
 * area is set to paper white first and the cover is drawn centred in it, so a
 * caller can blit the field whole and get a letterboxed plate, and no byte of
 * the buffer is left holding whatever it held before. The drawn size comes
 * back in *out_width and *out_height, which is how a caller that wants the
 * picture rather than the plate knows where it is; either may be NULL.
 *
 * The scale is the larger of the two that fit, so the cover touches the field
 * on the limiting axis and is padded on the other. A cover smaller than the
 * field is enlarged, which is what the engine's own cover drawing does.
 *
 * pitch is the byte stride between rows and must be at least width; len must
 * be at least pitch * height. As with cre_render_page, a pitch equal to the
 * width is drawn straight into the caller's memory with no copy.
 *
 * Returns CRE_ERR_NO_COVER when the book names no cover image, which is not a
 * failure: most plain EPUBs have none. CRE_ERR_FORMAT when it names one the
 * engine will not decode. */
int cre_cover_image(cre_view* v, unsigned char* buf, size_t len,
                    int width, int height, int pitch,
                    int* out_width, int* out_height);

/* Renders THE PAGE THAT IS SHOWING, when that page is one image and no text,
 * into a caller supplied 8 bit greyscale field. The field, the fitting, the
 * centring, the paper white fill, the pitch rule and the two out parameters
 * are all exactly cre_cover_image's, so a caller that can blit one can blit
 * the other.
 *
 * WHAT COUNTS AS ONE IMAGE AND NO TEXT. The page's own document range
 * (LVDocView::getPageDocumentRange) is walked once. A text fragment with any
 * character in it that is not whitespace makes the page a text page. An
 * element named img or image is an image, which is the test
 * LVDocView::getPageImageCount already makes. The page qualifies when there is
 * no text and exactly one image, and the image drawn is that element's own
 * (ldomNode::getObjectImageSource), not the book's cover: a full page plate or
 * a map in the middle of a book is the same case as a cover page and is drawn
 * the same way.
 *
 * The page must be the one the view is on. There is no page argument, for the
 * reason cre_render_page has none: the caller positions the view and then
 * draws, and a query that took a page number would either move the view under
 * the caller or answer about a page the caller is not looking at.
 *
 * Returns CRE_ERR_NOT_ONE_IMAGE when the page carries text, or no image, or
 * more than one. That is an ANSWER and not a failure: most pages of most books
 * are text. CRE_ERR_FORMAT when the one image on the page will not decode. */
int cre_page_sole_image(cre_view* v, unsigned char* buf, size_t len,
                        int width, int height, int pitch,
                        int* out_width, int* out_height);

/* WHERE EVERY PICTURE ON THE PAGE THAT IS SHOWING LANDED, as rectangles in the
 * rendered page's own coordinates (round 64).
 *
 * out receives x, y, width, height for each, four ints a rectangle, up to max
 * of them; *count comes back with how many were written. A page with no
 * picture on it is CRE_OK with *count == 0, which is an answer and not a
 * failure: most pages of most books are text.
 *
 * WHY A CALLER WANTS THIS. The panel this shim was written for drives sixteen
 * levels of grey and a book's body is drawn in eight, which is what its own
 * survey of the stock reader measured. Eight is right for antialiased type and
 * wrong for a photograph: a continuous tone in eight levels is posterised. So
 * the caller needs to know which pixels of the page are photograph, and only
 * the engine knows, because only the engine laid the page out.
 *
 * HOW THE RECTANGLE IS FOUND, and it is the engine's own arithmetic rather
 * than this file's. An img element inside a paragraph has no render rect of its
 * own - crengine gives render rects to blocks and final blocks, and an inline
 * image lives in the formatted text - so ldomNode::getAbsRect answers the
 * paragraph's origin with no size. ldomXPointer::getRect does know: it looks
 * the node up in its final block's LFormattedText and, for a word flagged
 * LTEXT_WORD_IS_OBJECT, hands back the line's y and height and the word's own
 * x and width, which is the picture's box. LVDocView::docToWindowPoint then
 * takes the two corners from document coordinates to the page's, with
 * fitToPage so that a picture crossing a page break is clipped to the page
 * rather than dropped.
 *
 * A rectangle that comes back empty, or wholly outside the page, is not
 * written: the caller is given only rectangles it can safely paint in.
 *
 * The page must be the one the view is on, for cre_page_sole_image's reason. */
int cre_page_image_rects(cre_view* v, int* out, int max, int* count);

/* How many inline elements in the current book carry a border (round 44b), and
 * 0 for a book with none.
 *
 * A COUNT AND NOTHING ELSE, and it changed hands between two rounds. Round 44
 * found that the engine drew no inline border at all - `DrawBorder` in
 * lvrend.cpp is reached only from the block and final-block arms of the draw,
 * and an inline element has no render box for it to be called with - and gave
 * every such span `display: inline-block` instead. An inline block wraps its
 * own text, so a span wider than the line had its words broken mid-word, which
 * is not what CSS says and not what stock does.
 *
 * Round 44b took the promotion out and taught the engine to draw the border
 * under each line fragment, and to give the element's horizontal padding its
 * space on the line: `mainline/src/crengine-shim/patches`, applied to the
 * pinned crengine-ng checkout by the build. Nothing is written to the book and
 * nothing is paginated twice.
 *
 * What is left here is the walk's price as a number rather than a claim, and
 * the one line the log and the headless test read to say a book has such a
 * span at all. 0 with no document open. */
int cre_inline_borders(cre_view* v, int* out);

/* ---- table of contents --------------------------------------------------- */

/* Entries in the flattened table of contents. 0 when the book has none. */
int cre_toc_count(cre_view* v, int* out);

/* One entry, by index, 0 based. Every out parameter may be NULL if the caller
 * does not want it. depth is 1 for a top level entry. page is 1 based in the
 * current layout, or zero when the target has no rendered location. Empty
 * hidden anchors use adjacent text within the same visible block. pos is
 * that resolved xpointer, or the original target when unavailable.
 *
 * When either buffer is too small the call returns CRE_ERR_RANGE and sets the
 * matching *_needed. */
int cre_toc_entry(cre_view* v, int index,
                  int* depth,
                  char* title, size_t title_len, size_t* title_needed,
                  int* page,
                  char* pos, size_t pos_len, size_t* pos_needed);

/* ---- the book's own page list -------------------------------------------- */

/* Reader round 8. A book can carry a PAGE LIST of its own: the printed
 * edition's page boundaries, which EPUB 3 writes as a `page-list` navigation
 * and EPUB 2 as an Adobe `page-map`. It is what stock's Reading settings row
 * `Show Adobe EPUB page numbers` counts, and it is a different thing from the
 * engine's own pagination: its entries do not move when the type does, and its
 * labels are STRINGS, because a front matter page is `iii` and an appendix
 * page can be `A-3`.
 *
 * 0 when the book has none, which is most books. */
int cre_page_list_count(cre_view* v, int* out);

/* One entry, by index, 0 based, in document order. Every out parameter may be
 * NULL. label is the printed page's own name, page is where it falls in the
 * CURRENT layout (1 based), and pos is its xpointer.
 *
 * When either buffer is too small the call returns CRE_ERR_RANGE and sets the
 * matching *_needed. cre_toc_entry's own shape and its own rules. */
int cre_page_list_entry(cre_view* v, int index,
                        char* label, size_t label_len, size_t* label_needed,
                        int* page,
                        char* pos, size_t pos_len, size_t* pos_needed);

/* ---- metadata ------------------------------------------------------------ */

int cre_get_title(cre_view* v, char* buf, size_t len, size_t* needed);
int cre_get_author(cre_view* v, char* buf, size_t len, size_t* needed);
int cre_get_language(cre_view* v, char* buf, size_t len, size_t* needed);

/* The book's own blurb: the OPF's `dc:description`, which is what the details
 * sheet's Synopsis tab draws (reader round 8). It arrives as the publisher
 * wrote it, MARKUP AND ALL - a run of `<p>` and `<i>` is ordinary in that
 * field - because stripping it is a decision about what a sheet draws and this
 * boundary carries what the book says. src/reader/details.rs does the
 * stripping. Empty for a book that carries none, which is not an error. */
int cre_get_description(cre_view* v, char* buf, size_t len, size_t* needed);

/* ---- errors --------------------------------------------------------------- */

/* The last error on this view, as UTF-8 text, never NULL. Pass NULL to read
 * the error left by a call that had no view to put it on, cre_create's own
 * failure among them. The pointer stays valid until the next failing call on
 * the same view. */
const char* cre_last_error(const cre_view* v);

#ifdef __cplusplus
}
#endif

#endif /* LIBRA2_CRENGINE_SHIM_H */
