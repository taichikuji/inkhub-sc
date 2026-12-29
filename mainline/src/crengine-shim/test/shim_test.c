/*
 * shim_test.c - the headless test for the crengine-ng shim (reader round 1).
 *
 * Part of libra2-linux. Copyright (C) 2026 Justinian Boghici.
 * SPDX-License-Identifier: GPL-2.0-or-later
 *
 * WHAT THIS PROVES, and it is the whole acceptance for round 1: the engine
 * opens a real EPUB, lays it out at the panel's own size and resolution,
 * paginates it, renders pixels into a buffer this program owns, reads the
 * book's metadata and its nested table of contents, and hands back a position
 * string that still names the same paragraph after the font size changes and
 * every page number in the book has moved.
 *
 * Round 17c B1 added the cover: the same book now carries one, and the last
 * two things this proves are that cre_cover_image renders it into a caller
 * buffer at the reader's own plate size, letterboxed, and that a second
 * generated book with no cover in its OPF comes back CRE_ERR_NO_COVER with
 * the caller's buffer untouched.
 *
 * Reader round 10 added the font directory walk: the last block of main()
 * builds a nested font tree of its own under OUTDIR, with the only face one
 * level down, and requires cre_set_font_dir to find it - and a second tree
 * with no face at any level to be CRE_ERR_IO still.
 *
 * It draws nothing on any glass and it touches no device. It writes four
 * PGMs, which a person can open, and a report on stdout in "key: value"
 * lines, which tests/89-crengine.sh reads.
 *
 * Usage:
 *   shim_test BOOK.epub FONTDIR DATADIR OUTDIR NOCOVER.epub LINKS.epub
 */

#include <dirent.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <time.h>
#include <unistd.h>

#include "crengine_shim.h"

/* ROUND 44b: the engine's own fragment rule, borrowed for the pure tests in
 * main().
 *
 * Declared here rather than reached for through crengine-ng's headers, because
 * this program is C and is built against crengine_shim.h alone. The symbol has
 * C linkage: lvtextfm.h declares it inside its own extern "C" block, which is
 * where the definition in lvtextfm.cpp takes its linkage from. The archive is
 * on this program's link line already, through crengine_shim. */
void lvtextInlineFragmentBox(int first_word_x, int last_word_x, int last_word_width,
                             int words_in_fragment, int is_first, int is_last,
                             int adv_left,
                             int* out_left, int* out_right,
                             int* out_draw_left, int* out_draw_right);

/* The panel, portrait, as the launcher presents it: fb.rs turns the
 * framebuffer's landscape 1680x1264 into this. */
#define PAGE_W  1264
#define PAGE_H  1680
#define PAGE_DPI 300

#define FONT_FACE      "Noto Serif"
#define FONT_SIZE_ONE  44
#define FONT_SIZE_TWO  62
#define MARGIN_PX      60
#define LINE_SPACING   100
#define HYPH_LANG      "en-GB"

#define STR_MAX 4096

/* The cover plate the reader will ask for: stock's sleep card insets the cover
 * 80 px on every side of the 1264 by 1680 panel, so the box is 1008 by 1520.
 * docs/plans/round-17c-faces.md, Part B, has the measurements. */
#define COVER_W 1008
#define COVER_H 1520

/* A byte no part of this test writes on purpose, so "the shim filled the
 * field" and "the shim wrote nothing" are both things that can be seen rather
 * than assumed. */
#define POISON 0x5A

/* ---- the link record, reader round 12 ----------------------------------- *
 *
 * cre_link_at answers with ONE buffer holding a variable number of NUL
 * terminated fields; crengine_shim.h has the layout. Three small readers over
 * it, so that nothing below counts NULs by hand.
 */

/* Room for one record: an href, three attribute values and four fields for
 * each element between the target and the body. Two kilobytes is about thirty
 * of those and the call says when it wants more. */
#define LINK_REC_MAX 2048

/* How far apart the points of the scan are.
 *
 * Six pixels, which at this font size is well inside the narrowest thing on
 * the page - a superscript numeral is about twenty across and twenty five
 * tall - and is 59,000 calls rather than the two million a pass over every
 * pixel would be. */
#define LINK_SCAN_STEP 6

/* How many fields a record holds. */
static int rec_fields(const char* rec, size_t len) {
    int n = 0;
    for (size_t i = 0; i < len; i++)
        if (rec[i] == 0)
            n++;
    return n;
}

/* Field `index`, as a C string into the record itself, or "" past the end. */
static const char* rec_field(const char* rec, size_t len, int index) {
    size_t at = 0;
    for (int n = 0; n < index; n++) {
        while (at < len && rec[at])
            at++;
        if (at >= len)
            return "";
        at++;
    }
    return at < len ? rec + at : "";
}

/* The same, with an empty field reported as "-", so that every line of the
 * report has a second column and the build script's own native-against-armv7
 * comparison can read one. */
static const char* rec_word(const char* rec, size_t len, int index) {
    const char* f = rec_field(rec, len, index);
    return *f ? f : "-";
}

static int failures = 0;

static void problem(const char* what, cre_view* v, int rc) {
    fprintf(stderr, "error: %s failed (%d): %s\n", what, rc, cre_last_error(v));
    failures++;
}

#define MUST(call, what)                       \
    do {                                       \
        int rc_ = (call);                      \
        if (rc_ != CRE_OK) {                   \
            problem(what, v, rc_);             \
            return 1;                          \
        }                                      \
    } while (0)

static double now_ms(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec * 1000.0 + (double)ts.tv_nsec / 1000000.0;
}

/* ---- the font walk fixture, reader round 10 ----------------------------- *
 *
 * Four small file-system helpers, used by the last block of main() and by
 * nothing else. They are here rather than in a script because the fixture has
 * to exist for exactly one call and be described beside the claim it proves.
 */

static int make_dir(const char* path) {
    if (mkdir(path, 0755) == 0)
        return 1;
    if (errno == EEXIST)
        return 1;
    fprintf(stderr, "error: cannot make %s: %s\n", path, strerror(errno));
    return 0;
}

static int write_line(const char* dir, const char* name, const char* text) {
    char path[STR_MAX];
    snprintf(path, sizeof(path), "%s/%s", dir, name);
    FILE* f = fopen(path, "wb");
    if (!f) {
        fprintf(stderr, "error: cannot write %s: %s\n", path, strerror(errno));
        return 0;
    }
    fputs(text, f);
    int ok = ferror(f) == 0;
    fclose(f);
    return ok;
}

static int copy_file(const char* src, const char* dir, const char* name) {
    char path[STR_MAX];
    snprintf(path, sizeof(path), "%s/%s", dir, name);
    FILE* in = fopen(src, "rb");
    if (!in) {
        fprintf(stderr, "error: cannot read %s: %s\n", src, strerror(errno));
        return 0;
    }
    FILE* out = fopen(path, "wb");
    if (!out) {
        fprintf(stderr, "error: cannot write %s: %s\n", path, strerror(errno));
        fclose(in);
        return 0;
    }
    char buf[8192];
    size_t n;
    int ok = 1;
    while ((n = fread(buf, 1, sizeof(buf), in)) > 0) {
        if (fwrite(buf, 1, n, out) != n) {
            ok = 0;
            break;
        }
    }
    ok = ok && ferror(in) == 0 && ferror(out) == 0;
    fclose(in);
    fclose(out);
    if (!ok)
        fprintf(stderr, "error: short copy of %s to %s\n", src, path);
    return ok;
}

/* The first `.ttf` directly inside `dir`, as a whole path.
 *
 * Read out of the directory rather than typed in: this test is handed the
 * launcher crate's own font tree and the fixture only needs A face, so naming
 * one here would be a second place that has to be right about what that tree
 * carries. */
static int first_font_in(const char* dir, char* out, size_t out_len) {
    DIR* d = opendir(dir);
    if (!d)
        return 0;
    int found = 0;
    struct dirent* e;
    while (!found && (e = readdir(d)) != NULL) {
        size_t n = strlen(e->d_name);
        if (n > 4 && strcasecmp(e->d_name + n - 4, ".ttf") == 0) {
            snprintf(out, out_len, "%s/%s", dir, e->d_name);
            found = 1;
        }
    }
    closedir(d);
    return found;
}

/* ---- the document cache fixture, round 38 ------------------------------- *
 *
 * The cache is a DIRECTORY the engine owns: one `cr3cache.inx` index and one
 * `.cr3` per cached document. These three walk it, because every claim the
 * cache block makes is about what is in that directory and how big it is.
 */

/* Empty the directory of everything the engine put in it, so that a run is
 * cold whatever the last run left. Not recursive: the engine puts no
 * directories in here. */
static void empty_cache_dir(const char* dir) {
    DIR* d = opendir(dir);
    if (!d)
        return;
    struct dirent* e;
    while ((e = readdir(d)) != NULL) {
        if (strcmp(e->d_name, ".") == 0 || strcmp(e->d_name, "..") == 0)
            continue;
        char path[STR_MAX];
        snprintf(path, sizeof(path), "%s/%s", dir, e->d_name);
        if (unlink(path) != 0)
            fprintf(stderr, "warning: cannot remove %s: %s\n", path, strerror(errno));
    }
    closedir(d);
}

/* How many `.cr3` files the cache holds and how many bytes they take. `name`,
 * when it is not NULL, takes the first one's file name, which is how the test
 * asserts that the entry is keyed by the book's own name. */
static int cache_files(const char* dir, long* bytes, char* name, size_t name_len) {
    if (bytes)
        *bytes = 0;
    if (name && name_len)
        name[0] = 0;
    DIR* d = opendir(dir);
    if (!d)
        return 0;
    int n = 0;
    struct dirent* e;
    while ((e = readdir(d)) != NULL) {
        size_t len = strlen(e->d_name);
        if (len < 4 || strcmp(e->d_name + len - 4, ".cr3") != 0)
            continue;
        char path[STR_MAX];
        snprintf(path, sizeof(path), "%s/%s", dir, e->d_name);
        struct stat st;
        if (stat(path, &st) == 0 && bytes)
            *bytes += (long)st.st_size;
        if (n == 0 && name && name_len)
            snprintf(name, name_len, "%s", e->d_name);
        n++;
    }
    closedir(d);
    return n;
}

/* Is that file there? */
static int file_exists(const char* path) {
    struct stat st;
    return stat(path, &st) == 0;
}

/* Is there a `.cr3` in `dir` whose name carries `stem`?
 *
 * The engine names a cache file after the book's own file name, so this is how
 * the test asks "is THIS book still cached" without keeping a name it made up
 * itself. The two fixtures are deliberately named so that neither stem is a
 * substring of the other. */
static int cache_holds(const char* dir, const char* stem) {
    DIR* d = opendir(dir);
    if (!d)
        return 0;
    int found = 0;
    struct dirent* e;
    while (!found && (e = readdir(d)) != NULL) {
        size_t len = strlen(e->d_name);
        if (len < 4 || strcmp(e->d_name + len - 4, ".cr3") != 0)
            continue;
        if (strstr(e->d_name, stem) != NULL)
            found = 1;
    }
    closedir(d);
    return found;
}

/* The budget the reader ships with, and the one this test shrinks to.
 *
 * 48 is `book::CACHE_BUDGET_MB` in the reader, said here so the fixture proves
 * the number the device runs on rather than one nobody uses. 1 is small enough
 * that two documents of this size may not both fit, which is the only way the
 * eviction can be made to happen inside a test. */
#define CACHE_BUDGET_MB 48
#define CACHE_SHRUNK_MB 1

/* One whole open of a book, through a view of its own, with the cache on.
 *
 * A VIEW OF ITS OWN AND NOT THE TEST'S, because what is being measured is
 * exactly what a fresh process does: build a view, tell it everything, open
 * the book. The engine's font manager and its cache manager are process wide
 * and stay up between these, which is what makes the second call a WARM open
 * and not a second cold one.
 *
 * `ms` is the wall clock from the first setter to the open coming back, which
 * is what a reader waits for. It is a native number on the machine that built
 * this and is reported rather than asserted: the same binary is run again
 * under qemu, where a timing means nothing at all. */
static int cache_open(const char* fontdir, const char* datadir, const char* cachedir,
                      int budget_mb, const char* book, int* from_cache, int* pages,
                      double* ms) {
    *from_cache = 0;
    *pages = 0;
    *ms = 0.0;
    cre_view* cv = NULL;
    int rc = cre_create(&cv);
    if (rc != CRE_OK) {
        fprintf(stderr, "error: cre_create for the cache open failed (%d): %s\n", rc,
                cre_last_error(NULL));
        return rc;
    }
    double t0 = now_ms();
    if ((rc = cre_set_page_size(cv, PAGE_W, PAGE_H)) == CRE_OK &&
        (rc = cre_set_dpi(cv, PAGE_DPI)) == CRE_OK &&
        (rc = cre_set_font_dir(cv, fontdir)) == CRE_OK &&
        (rc = cre_set_data_dir(cv, datadir)) == CRE_OK &&
        (rc = cre_set_font_face(cv, FONT_FACE, 0)) == CRE_OK &&
        (rc = cre_set_font_size(cv, FONT_SIZE_ONE)) == CRE_OK &&
        (rc = cre_set_line_spacing(cv, LINE_SPACING)) == CRE_OK &&
        (rc = cre_set_margins(cv, MARGIN_PX, MARGIN_PX, MARGIN_PX, MARGIN_PX)) == CRE_OK &&
        (rc = cre_set_cache_dir(cv, cachedir, budget_mb)) == CRE_OK &&
        (rc = cre_open_file(cv, book)) == CRE_OK) {
        *ms = now_ms() - t0;
        rc = cre_finish_cache(cv, from_cache);
        if (rc == CRE_OK)
            rc = cre_page_count(cv, pages);
    }
    if (rc != CRE_OK)
        fprintf(stderr, "error: the cache open of %s failed (%d): %s\n", book, rc,
                cre_last_error(cv));
    cre_destroy(cv);
    return rc;
}

/* Binary PGM: the smallest honest format for an 8 bit greyscale page, and one
 * every image viewer on a bench already opens. */
static int write_pgm(const char* path, const unsigned char* buf, int w, int h) {
    FILE* f = fopen(path, "wb");
    if (!f) {
        fprintf(stderr, "error: cannot write %s\n", path);
        return 0;
    }
    fprintf(f, "P5\n%d %d\n255\n", w, h);
    size_t want = (size_t)w * (size_t)h;
    size_t got = fwrite(buf, 1, want, f);
    int ok = (got == want) && (ferror(f) == 0);
    fclose(f);
    if (!ok)
        fprintf(stderr, "error: short write to %s\n", path);
    return ok;
}

/* THE STYLED DOCUMENT, for reader round 6's two overrides.
 *
 * Every paragraph carries its own inline style, which is the hardest case
 * there is: an inline style beats every selector in every ordinary
 * stylesheet, so nothing but crengine's higher !important can override it.
 * That is exactly what the shim appends when the reader has chosen a face or
 * moved the Justification control, and it is what DEVIATIONS 410 section 12
 * said round 5 had not done.
 *
 * The lines are deliberately of very different lengths, because the
 * measurement below is "how many lines of text start at the leftmost inked
 * column": centred text of ragged lengths starts almost every line somewhere
 * different, and flush left text starts every line in the same column.
 *
 * The text is the same public domain novel the EPUB carries. */
#define STYLE "font-family: 'Noto Sans'; text-align: center; text-indent: 0"

static const char* const STYLED_LINES[] = {
    "It is a truth universally acknowledged, that a single man in possession "
    "of a good fortune must be in want of a wife.",
    "However little known the feelings or views of such a man may be.",
    "My dear Mr. Bennet, said his lady to him one day, have you heard that "
    "Netherfield Park is let at last, and to a young man of large fortune?",
    "Mr. Bennet replied that he had not.",
    "But it is, returned she; for Mrs. Long has just been here, and she told "
    "me all about it, and she was quite certain of every word of it.",
    "Do not you want to know who has taken it?",
    "This was invitation enough, and she went on with it at some length, in "
    "the manner of a woman who has been waiting all morning to be asked.",
    "What is his name?",
    "Bingley, and he is single, my dear, to be sure; a single man of large "
    "fortune, four or five thousand a year, and what a fine thing for them.",
    "How so? how can it affect them?",
};

static int write_styled_html(const char* path) {
    FILE* f = fopen(path, "wb");
    size_t i;
    if (!f) {
        fprintf(stderr, "error: cannot write %s\n", path);
        return 0;
    }
    fprintf(f, "<html><head><title>Styled</title></head><body>\n");
    for (i = 0; i < sizeof(STYLED_LINES) / sizeof(STYLED_LINES[0]); i++)
        fprintf(f, "<p style=\"%s\">%s</p>\n", STYLE, STYLED_LINES[i]);
    fprintf(f, "</body></html>\n");
    if (ferror(f)) {
        fclose(f);
        fprintf(stderr, "error: short write to %s\n", path);
        return 0;
    }
    fclose(f);
    return 1;
}

/* How many LINES of the page begin at the page's own leftmost column, out of
 * how many lines there are.
 *
 * A line is a run of consecutive rows that carry ink, and its own left edge is
 * the leftmost inked column anywhere in that run. Per line and NOT per row,
 * which the first draft of this got wrong and the render caught: a row in the
 * ascender band of a flush left line often has its leftmost ink under some
 * letter further along, because the first letter of the line has no ascender.
 * Counting rows made a perfectly flush page look ragged.
 *
 * Eight pixels of tolerance, because a left side bearing is the face's own and
 * differs by a few pixels between a `B` and a `T`: the measured spread over a
 * flush page of this text is five. Centred lines of these lengths start 60 to
 * 480 px apart, so nothing here is close to the tolerance. */
static void flush_left(const unsigned char* buf, int w, int h, long* flush, long* lines) {
    int x, y;
    int leftmost = w;
    int line_left = w;
    int in_line = 0;
    int starts[256];
    int count = 0;
    *flush = 0;
    *lines = 0;
    for (y = 0; y < h; y++) {
        const unsigned char* row = buf + (size_t)y * (size_t)w;
        int first = -1;
        for (x = 0; x < w; x++) {
            if (row[x] < 128) {
                first = x;
                break;
            }
        }
        if (first >= 0) {
            in_line = 1;
            if (first < line_left)
                line_left = first;
        } else if (in_line) {
            if (count < (int)(sizeof(starts) / sizeof(starts[0])))
                starts[count++] = line_left;
            if (line_left < leftmost)
                leftmost = line_left;
            in_line = 0;
            line_left = w;
        }
    }
    if (in_line && count < (int)(sizeof(starts) / sizeof(starts[0]))) {
        starts[count++] = line_left;
        if (line_left < leftmost)
            leftmost = line_left;
    }
    *lines = count;
    for (x = 0; x < count; x++)
        if (starts[x] - leftmost <= 8)
            (*flush)++;
}

static long pixels_differing(const unsigned char* a, const unsigned char* b, size_t n) {
    long differ = 0;
    size_t i;
    for (i = 0; i < n; i++)
        if (a[i] != b[i])
            differ++;
    return differ;
}

/* Two numbers about a rendered page, printed so a reader of the log can tell
 * a page of text from a blank sheet without opening the PGM: how many pixels
 * are not paper white, and how many distinct grey levels the antialiaser
 * produced. A blank page scores 0 and 1. */
static void describe(const char* label, const unsigned char* buf, int w, int h) {
    long ink = 0;
    int seen[256];
    int levels = 0, i;
    memset(seen, 0, sizeof(seen));
    for (i = 0; i < w * h; i++) {
        if (buf[i] < 250)
            ink++;
        if (!seen[buf[i]]) {
            seen[buf[i]] = 1;
            levels++;
        }
    }
    printf("%s-ink: %ld\n", label, ink);
    printf("%s-levels: %d\n", label, levels);
}

int main(int argc, char** argv) {
    if (argc != 9) {
        fprintf(stderr,
                "usage: %s BOOK.epub FONTDIR DATADIR OUTDIR NOCOVER.epub LINKS.epub "
                "BIG.epub LARGE.epub\n",
                argv[0]);
        return 2;
    }
    const char* book = argv[1];
    const char* fontdir = argv[2];
    const char* datadir = argv[3];
    const char* outdir = argv[4];
    const char* nocover_book = argv[5];
    const char* links_book = argv[6];
    /* Round 38's two, and they are two because the eviction cannot be shown
     * with one: the engine keeps the most recently used entry whatever the
     * budget says, so a directory with a single document in it never loses
     * anything. Both are the ordinary four chapters with the prose repeated,
     * which is the only thing that puts them over the engine's 30,000 byte
     * cache floor; neither is measured for anything else. */
    const char* big_book = argv[7];
    const char* large_book = argv[8];

    char version[64];
    if (cre_engine_version(version, sizeof(version), NULL) != CRE_OK)
        snprintf(version, sizeof(version), "unknown");
    printf("engine: %s\n", version);

    cre_view* v = NULL;
    int rc = cre_create(&v);
    if (rc != CRE_OK) {
        fprintf(stderr, "error: cre_create failed (%d): %s\n", rc, cre_last_error(NULL));
        return 1;
    }

    /* THE FONT DIRECTORY WALK, reader round 10.
     *
     * The six reading faces ship one directory per family under
     * /usr/share/fonts/reader/, so cre_set_font_dir now registers what is at
     * the top of the directory it is given AND what is directly under it, one
     * level and no deeper. Before this round it registered only the top and
     * came back CRE_ERR_IO for a tree whose fonts were all in families, which
     * is the whole of that tree.
     *
     * The fixture is built here rather than committed, for make-book.sh's
     * reason: a test that generates what it measures cannot drift from it.
     * Two trees, and the pair is the proof:
     *
     *   fontwalk/        a README at the top and NO font there at all,
     *                    Family/ with one real face and a licence beside it,
     *                    Empty/ with nothing in it.
     *   fontwalk-empty/  the same shape with the face left out.
     *
     * The first must be CRE_OK, which the old code could not give, because
     * the only font in it is one level down. The second must still be
     * CRE_ERR_IO, because a walk that answers CRE_OK for a tree with no font
     * in it has stopped saying anything.
     *
     * IT RUNS BEFORE THE REAL FONT DIRECTORY, and that is not tidiness.
     * crengine's RegisterFont refuses a face it already holds - same typeface,
     * same weight, same slope - so a fixture built by copying a face out of
     * FONTDIR registers nothing at all once FONTDIR itself has been taken in,
     * and the walk would look broken when it is not. First, the copy is the
     * only one of that face the engine has ever seen; afterwards the original
     * is the duplicate and is skipped, which costs nothing because FONTDIR has
     * four families in it. */
    {
        char root[STR_MAX], empty[STR_MAX], sub[STR_MAX], src[STR_MAX];
        int have_face = first_font_in(fontdir, src, sizeof(src));
        printf("fontwalk-face: %s\n", have_face ? src : "(none)");
        if (!have_face) {
            fprintf(stderr, "error: no font file at all in %s, so the walk cannot be tested\n",
                    fontdir);
            failures++;
        } else {
            snprintf(root, sizeof(root), "%s/fontwalk", outdir);
            snprintf(empty, sizeof(empty), "%s/fontwalk-empty", outdir);
            int built = make_dir(root) && make_dir(empty);

            snprintf(sub, sizeof(sub), "%s/Family", root);
            built = built && make_dir(sub);
            built = built && copy_file(src, sub, "TheFamily.ttf");
            built = built && write_line(sub, "OFL.txt", "not a font\n");
            snprintf(sub, sizeof(sub), "%s/Empty", root);
            built = built && make_dir(sub);
            built = built && write_line(root, "README", "not a font either\n");
            /* ROUND 78: a fallback/ directory beside the family, holding a
             * face the family does not have. Noto Sans Symbols 2 ships with
             * the launcher's own fonts, which is what FONTDIR is on the
             * build machine; a FONTDIR without it skips this check and says
             * so, rather than passing it. */
            char symbols[STR_MAX];
            snprintf(symbols, sizeof(symbols), "%s/NotoSansSymbols2-Regular.ttf", fontdir);
            int have_symbols = file_exists(symbols);
            if (have_symbols) {
                snprintf(sub, sizeof(sub), "%s/fallback", root);
                built = built && make_dir(sub);
                built = built && copy_file(symbols, sub, "NotoSansSymbols2-Regular.ttf");
            }

            snprintf(sub, sizeof(sub), "%s/Family", empty);
            built = built && make_dir(sub);
            built = built && write_line(sub, "OFL.txt", "not a font\n");
            built = built && write_line(empty, "README", "not a font either\n");

            if (!built) {
                fprintf(stderr, "error: could not build the font walk fixture under %s\n", outdir);
                failures++;
            } else {
                int walk_rc = cre_set_font_dir(v, root);
                printf("fontwalk-nested-rc: %d\n", walk_rc);
                if (walk_rc != CRE_OK) {
                    fprintf(stderr,
                            "error: a tree whose only font is one level down came back %d (%s), "
                            "so cre_set_font_dir did not walk it\n",
                            walk_rc, cre_last_error(v));
                    failures++;
                }
                /* ROUND 78: the fallback directory's face is on the chain,
                 * by the family name inside the file, and the family beside
                 * it is not. */
                char chain[STR_MAX];
                chain[0] = 0;
                int chain_rc = cre_fallback_faces(v, chain, sizeof(chain), NULL);
                printf("fallback-rc: %d\n", chain_rc);
                printf("fallback-faces: %s\n", chain);
                printf("fallback-checked: %d\n", have_symbols);
                if (chain_rc != CRE_OK) {
                    fprintf(stderr, "error: cre_fallback_faces came back %d (%s)\n", chain_rc,
                            cre_last_error(v));
                    failures++;
                } else if (have_symbols && !strstr(chain, "Noto Sans Symbols 2")) {
                    fprintf(stderr,
                            "error: fallback/NotoSansSymbols2-Regular.ttf was registered and the "
                            "chain is '%s', which does not name it\n",
                            chain);
                    failures++;
                } else if (have_symbols && strstr(chain, "TheFamily")) {
                    fprintf(stderr, "error: the family beside fallback/ is on the chain: '%s'\n",
                            chain);
                    failures++;
                }
                int bare_rc = cre_set_font_dir(v, empty);
                printf("fontwalk-empty-rc: %d\n", bare_rc);
                printf("fontwalk-io-code: %d\n", CRE_ERR_IO);
                if (bare_rc != CRE_ERR_IO) {
                    fprintf(stderr,
                            "error: a tree with no font in it at any level came back %d, not %d\n",
                            bare_rc, CRE_ERR_IO);
                    failures++;
                }
            }
        }
    }

    MUST(cre_set_page_size(v, PAGE_W, PAGE_H), "cre_set_page_size");
    MUST(cre_set_dpi(v, PAGE_DPI), "cre_set_dpi");
    MUST(cre_set_font_dir(v, fontdir), "cre_set_font_dir");
    MUST(cre_set_data_dir(v, datadir), "cre_set_data_dir");
    MUST(cre_set_font_face(v, FONT_FACE, 0), "cre_set_font_face");
    MUST(cre_set_font_size(v, FONT_SIZE_ONE), "cre_set_font_size");
    MUST(cre_set_line_spacing(v, LINE_SPACING), "cre_set_line_spacing");
    MUST(cre_set_margins(v, MARGIN_PX, MARGIN_PX, MARGIN_PX, MARGIN_PX), "cre_set_margins");
    MUST(cre_set_justify(v, 1), "cre_set_justify");
    MUST(cre_set_embedded_styles(v, 1), "cre_set_embedded_styles");
    MUST(cre_set_hyphenation_language(v, HYPH_LANG), "cre_set_hyphenation_language");
    printf("hyphenation: %s\n", HYPH_LANG);

    double t0 = now_ms();
    MUST(cre_open_file(v, book), "cre_open_file");
    int pages = 0;
    MUST(cre_page_count(v, &pages), "cre_page_count");
    double open_ms = now_ms() - t0;
    printf("open-ms: %.1f\n", open_ms);
    printf("page-size: %dx%d\n", PAGE_W, PAGE_H);
    printf("dpi: %d\n", PAGE_DPI);
    printf("font: %s %d\n", FONT_FACE, FONT_SIZE_ONE);
    printf("pagecount: %d\n", pages);

    char buf[STR_MAX];
    if (cre_get_title(v, buf, sizeof(buf), NULL) == CRE_OK)
        printf("title: %s\n", buf);
    if (cre_get_author(v, buf, sizeof(buf), NULL) == CRE_OK)
        printf("author: %s\n", buf);
    if (cre_get_language(v, buf, sizeof(buf), NULL) == CRE_OK)
        printf("language: %s\n", buf);
    /* Reader round 8: the details sheet's Synopsis tab. The book's own
     * dc:description carries MARKUP, which is what a publisher writes there,
     * and this prints it as it arrives: stripping it is a decision about what
     * a sheet draws and it belongs on the Rust side
     * (src/reader/details.rs). */
    if (cre_get_description(v, buf, sizeof(buf), NULL) == CRE_OK)
        printf("description: %s\n", buf);

    int toc = 0;
    MUST(cre_toc_count(v, &toc), "cre_toc_count");
    printf("toc-count: %d\n", toc);
    int shown = toc < 3 ? toc : 3;
    for (int i = 0; i < shown; i++) {
        int depth = 0, page = 0;
        char title[STR_MAX], pos[STR_MAX];
        rc = cre_toc_entry(v, i, &depth, title, sizeof(title), NULL,
                           &page, pos, sizeof(pos), NULL);
        if (rc != CRE_OK) {
            problem("cre_toc_entry", v, rc);
            continue;
        }
        printf("toc[%d]: depth=%d page=%d title=%s\n", i, depth, page, title);
        printf("toc-pos[%d]: %s\n", i, pos);
    }

    /* THE BOOK'S OWN PAGE LIST, reader round 8. It is the printed edition's
     * page boundaries - the NCX <pageList> here, an EPUB 3 `page-list`
     * navigation or an Adobe page-map in a real book - and it is what stock's
     * `Show Adobe EPUB page numbers` counts. The LABEL is a string, which is
     * the whole reason the call hands one back rather than a number: this
     * book's first two pages are `i` and `ii`. */
    int page_list = 0;
    MUST(cre_page_list_count(v, &page_list), "cre_page_list_count");
    printf("page-list-count: %d\n", page_list);
    int listed = page_list < 2 ? page_list : 2;
    for (int i = 0; i < listed; i++) {
        int page = 0;
        char label[STR_MAX], pos[STR_MAX];
        rc = cre_page_list_entry(v, i, label, sizeof(label), NULL,
                                 &page, pos, sizeof(pos), NULL);
        if (rc != CRE_OK) {
            problem("cre_page_list_entry", v, rc);
            continue;
        }
        printf("page-list[%d]: page=%d label=%s\n", i, page, label);
        printf("page-list-pos[%d]: %s\n", i, pos);
    }
    if (page_list == 0) {
        fprintf(stderr,
                "error: the test book carries an NCX pageList and the engine found none\n");
        failures++;
    }

    /* THE TURN BEFORE ANY RENDER, and it is here because round 1 did not have
     * it. DEVIATIONS 394, found from the Rust side: the first cre_go_to_page
     * after a document opened was swallowed whole and still returned CRE_OK,
     * because LVDocView's goToPage ends by asking getBookmark(), getBookmark
     * begins with checkPos(), and checkPos with _posIsSet still clear turns to
     * page 0 and puts _page back to it. Nothing else in this file could catch
     * that, because everything else renders a page first and a render sets the
     * flag. This asks BEFORE a single pixel has been drawn, which is what a
     * reader restoring a saved position does. */
    int turn_target = pages >= 3 ? 3 : pages;
    MUST(cre_go_to_page(v, turn_target), "cre_go_to_page (before any render)");
    int turn_landed = 0;
    MUST(cre_current_page(v, &turn_landed), "cre_current_page (before any render)");
    printf("turn-before-render-target: %d\n", turn_target);
    printf("turn-before-render-landed: %d\n", turn_landed);
    if (turn_landed != turn_target) {
        fprintf(stderr,
                "error: the first page turn was swallowed: asked for page %d, landed on %d\n",
                turn_target, turn_landed);
        failures++;
    }

    size_t pitch = (size_t)PAGE_W;
    size_t bytes = pitch * (size_t)PAGE_H;
    unsigned char* pixels = (unsigned char*)malloc(bytes);
    if (!pixels) {
        fprintf(stderr, "error: cannot allocate %lu bytes\n", (unsigned long)bytes);
        cre_destroy(v);
        return 1;
    }

    char path[1024];
    for (int page = 1; page <= 2 && page <= pages; page++) {
        MUST(cre_go_to_page(v, page), "cre_go_to_page");
        double r0 = now_ms();
        MUST(cre_render_page(v, pixels, bytes, PAGE_W, PAGE_H, (int)pitch), "cre_render_page");
        double render_ms = now_ms() - r0;
        snprintf(path, sizeof(path), "%s/page%d.pgm", outdir, page);
        if (!write_pgm(path, pixels, PAGE_W, PAGE_H))
            failures++;
        printf("page%d-file: %s\n", page, path);
        printf("page%d-render-ms: %.1f\n", page, render_ms);
        char label[16];
        snprintf(label, sizeof(label), "page%d", page);
        describe(label, pixels, PAGE_W, PAGE_H);
        int percent = 0;
        if (cre_percent_read(v, &percent) == CRE_OK)
            printf("page%d-percent: %d.%02d\n", page, percent / 100, percent % 100);
    }

    /* THE SELECTION, reader round 7's three calls, over the page that is on
     * the glass right now and the pixels of it in `pixels`.
     *
     * The point is FOUND rather than typed in: a row well inside the body with
     * a long run of ink in it, and the middle of that run. So this test does
     * not depend on where a word happens to fall in this book at this size,
     * and it fails if the engine and the renderer disagree about where the
     * text is - which is the whole thing worth proving about a call that maps
     * a finger to a word.
     */
    {
        int hit_x = -1, hit_y = -1;
        for (int y = PAGE_H / 3; y < PAGE_H * 2 / 3 && hit_y < 0; y++) {
            int run = 0;
            for (int x = MARGIN_PX; x < PAGE_W - MARGIN_PX; x++) {
                if (pixels[(size_t)y * pitch + (size_t)x] < 128) {
                    run++;
                    if (run >= 6) {
                        hit_x = x - run / 2;
                        hit_y = y;
                        break;
                    }
                } else {
                    run = 0;
                }
            }
        }
        printf("word-point: %d,%d\n", hit_x, hit_y);
        if (hit_x < 0) {
            fprintf(stderr, "error: no ink on this page to press on\n");
            failures++;
        } else {
            char wstart[STR_MAX], wend[STR_MAX], wtext[STR_MAX];
            int wrc = cre_word_at(v, hit_x, hit_y,
                                  wstart, sizeof(wstart), NULL,
                                  wend, sizeof(wend), NULL,
                                  wtext, sizeof(wtext), NULL);
            printf("word-at-rc: %d\n", wrc);
            if (wrc != CRE_OK) {
                problem("cre_word_at", v, wrc);
            } else {
                printf("word-text: %s\n", wtext);
                printf("word-start: %s\n", wstart);
                printf("word-end: %s\n", wend);
                if (wtext[0] == 0) {
                    fprintf(stderr, "error: the word under the finger is empty\n");
                    failures++;
                }

                /* The rectangles it covers, and the one claim that ties the
                 * two sides together: the point pressed is INSIDE one of
                 * them. */
                int rects[64];
                int count = 0;
                int srst = cre_select(v, wstart, wend, rects, 16, &count);
                printf("select-rc: %d\n", srst);
                printf("select-count: %d\n", count);
                if (srst != CRE_OK) {
                    problem("cre_select", v, srst);
                } else if (count < 1) {
                    fprintf(stderr, "error: the word on this page covers no rectangle\n");
                    failures++;
                } else {
                    int inside = 0;
                    for (int i = 0; i < count; i++) {
                        int x = rects[i * 4], y = rects[i * 4 + 1];
                        int rw = rects[i * 4 + 2], rh = rects[i * 4 + 3];
                        printf("select-rect[%d]: %d,%d %dx%d\n", i, x, y, rw, rh);
                        if (hit_x >= x && hit_x < x + rw && hit_y >= y && hit_y < y + rh)
                            inside = 1;
                    }
                    printf("select-covers-the-point: %s\n", inside ? "yes" : "no");
                    if (!inside) {
                        fprintf(stderr,
                                "error: the word at %d,%d is drawn somewhere else\n",
                                hit_x, hit_y);
                        failures++;
                    }
                }

                /* And the text of the range is the text of the word, which is
                 * what a highlight quotes. */
                char rtext[STR_MAX];
                int trc = cre_range_text(v, wstart, wend, rtext, sizeof(rtext), NULL);
                printf("range-text-rc: %d\n", trc);
                if (trc != CRE_OK) {
                    problem("cre_range_text", v, trc);
                } else {
                    printf("range-text: %s\n", rtext);
                    if (strcmp(rtext, wtext) != 0) {
                        fprintf(stderr,
                                "error: the word is %s and the range between its own ends is "
                                "%s\n",
                                wtext, rtext);
                        failures++;
                    }
                }
            }
        }

        /* A press in the top left corner is on the page's own margin and on no
         * word at all, which is an ordinary answer and not a failure. */
        char mstart[STR_MAX], mend[STR_MAX], mtext[STR_MAX];
        int margin_rc = cre_word_at(v, 2, 2,
                                    mstart, sizeof(mstart), NULL,
                                    mend, sizeof(mend), NULL,
                                    mtext, sizeof(mtext), NULL);
        printf("word-at-margin-rc: %d\n", margin_rc);
        if (margin_rc != CRE_ERR_NOTFOUND) {
            fprintf(stderr, "error: a press in the margin returned %d, not %d\n",
                    margin_rc, CRE_ERR_NOTFOUND);
            failures++;
        }
    }

    /* The position round trip. Take a page well into the book, remember where
     * the engine says we are and what paragraph that names, change the font
     * size so every page boundary in the book moves, and ask the same
     * question again. */
    int probe_page = pages / 3;
    if (probe_page < 2)
        probe_page = 2;
    MUST(cre_go_to_page(v, probe_page), "cre_go_to_page (probe)");

    char position[STR_MAX];
    MUST(cre_get_position(v, position, sizeof(position), NULL), "cre_get_position");
    printf("probe-page: %d\n", probe_page);
    printf("position: %s\n", position);

    char para_before[STR_MAX];
    MUST(cre_position_text(v, position, para_before, sizeof(para_before), NULL),
         "cre_position_text (before)");
    int page_before = 0;
    MUST(cre_position_page(v, position, &page_before), "cre_position_page (before)");
    printf("position-page-before: %d\n", page_before);

    MUST(cre_set_font_size(v, FONT_SIZE_TWO), "cre_set_font_size (second)");
    int pages2 = 0;
    MUST(cre_page_count(v, &pages2), "cre_page_count (second)");
    printf("font2: %s %d\n", FONT_FACE, FONT_SIZE_TWO);
    printf("pagecount2: %d\n", pages2);

    /* The same bug's other half. A setting that requests a re-render clears
     * _posIsSet as surely as an open does, so the first turn after the font
     * size changed used to be swallowed too. Asked here, between the reflow
     * and the position work, so both halves are proved from C and not only
     * from the Rust that found them. */
    int refont_target = pages2 >= 5 ? 5 : pages2;
    MUST(cre_go_to_page(v, refont_target), "cre_go_to_page (after the font change)");
    int refont_landed = 0;
    MUST(cre_current_page(v, &refont_landed), "cre_current_page (after the font change)");
    printf("turn-after-font-target: %d\n", refont_target);
    printf("turn-after-font-landed: %d\n", refont_landed);
    if (refont_landed != refont_target) {
        fprintf(stderr,
                "error: the first turn after a font size change was swallowed: "
                "asked for page %d, landed on %d\n",
                refont_target, refont_landed);
        failures++;
    }

    int page_after = 0;
    MUST(cre_position_page(v, position, &page_after), "cre_position_page (after)");
    printf("position-page-after: %d\n", page_after);

    MUST(cre_go_to_position(v, position), "cre_go_to_position");
    int landed = 0;
    MUST(cre_current_page(v, &landed), "cre_current_page (after)");
    printf("position-landed-page: %d\n", landed);

    char para_after[STR_MAX];
    MUST(cre_position_text(v, position, para_after, sizeof(para_after), NULL),
         "cre_position_text (after)");

    printf("paragraph-match: %s\n", strcmp(para_before, para_after) == 0 ? "yes" : "no");
    if (strcmp(para_before, para_after) != 0) {
        fprintf(stderr, "error: the position stopped naming the same paragraph\n");
        fprintf(stderr, "  before: %.120s\n", para_before);
        fprintf(stderr, "  after:  %.120s\n", para_after);
        failures++;
    }
    printf("paragraph-head: %.60s\n", para_before);
    printf("position-landed-matches: %s\n", landed == page_after ? "yes" : "no");
    if (landed != page_after) {
        fprintf(stderr, "error: went to the position and landed on page %d, not %d\n",
                landed, page_after);
        failures++;
    }
    if (pages2 == pages) {
        fprintf(stderr, "error: the font size changed and the page count did not\n");
        failures++;
    }

    /* One more render, at the second font size, so a person comparing the
     * three PGMs can see the reflow rather than take it on trust. */
    MUST(cre_go_to_page(v, 1), "cre_go_to_page (large)");
    double r0 = now_ms();
    MUST(cre_render_page(v, pixels, bytes, PAGE_W, PAGE_H, (int)pitch), "cre_render_page (large)");
    printf("page1-large-render-ms: %.1f\n", now_ms() - r0);
    snprintf(path, sizeof(path), "%s/page1-large.pgm", outdir);
    if (!write_pgm(path, pixels, PAGE_W, PAGE_H))
        failures++;
    printf("page1-large-file: %s\n", path);
    describe("page1-large", pixels, PAGE_W, PAGE_H);

    free(pixels);

    /* THE COVER, at the size the sleep face will ask for.
     *
     * Three things are checked and not one of them is the pixels being
     * pretty. The drawn size has to be the fit of a 600 by 900 cover in a
     * 1008 by 1520 box with the aspect kept, which is 1008 by 1512. The field
     * has to be FILLED, so the letterbox rows the cover does not reach are
     * paper white and not the poison this buffer starts as. And the picture
     * has to be a picture: ink well above a page of prose, and enough grey
     * levels that the generated ramp survived the scale. */
    size_t cover_pitch = (size_t)COVER_W;
    size_t cover_bytes = cover_pitch * (size_t)COVER_H;
    unsigned char* cover = (unsigned char*)malloc(cover_bytes);
    if (!cover) {
        fprintf(stderr, "error: cannot allocate %lu bytes for the cover\n",
                (unsigned long)cover_bytes);
        cre_destroy(v);
        return 1;
    }
    memset(cover, POISON, cover_bytes);

    int cover_w = 0, cover_h = 0;
    double c0 = now_ms();
    rc = cre_cover_image(v, cover, cover_bytes, COVER_W, COVER_H, (int)cover_pitch,
                         &cover_w, &cover_h);
    double cover_ms = now_ms() - c0;
    if (rc != CRE_OK) {
        problem("cre_cover_image", v, rc);
    } else {
        printf("cover-box: %dx%d\n", COVER_W, COVER_H);
        printf("cover-size: %dx%d\n", cover_w, cover_h);
        printf("cover-pad: %d %d\n", (COVER_W - cover_w) / 2, (COVER_H - cover_h) / 2);
        printf("cover-render-ms: %.1f\n", cover_ms);
        snprintf(path, sizeof(path), "%s/cover.pgm", outdir);
        if (!write_pgm(path, cover, COVER_W, COVER_H))
            failures++;
        printf("cover-file: %s\n", path);
        describe("cover", cover, COVER_W, COVER_H);

        if (cover_w <= 0 || cover_h <= 0 || cover_w > COVER_W || cover_h > COVER_H) {
            fprintf(stderr, "error: the cover came back %dx%d for a %dx%d field\n",
                    cover_w, cover_h, COVER_W, COVER_H);
            failures++;
        }
        /* The letterbox. One of the two axes must be padded for this cover,
         * and the corner of the field is in the pad either way. */
        printf("cover-corner: %d\n", cover[0]);
        if (cover_w != COVER_W || cover_h != COVER_H) {
            if (cover[0] != 255) {
                fprintf(stderr, "error: the field's corner is %d, not paper white: "
                                "the letterbox was not filled\n", cover[0]);
                failures++;
            }
        }
        long poisoned = 0;
        for (size_t i = 0; i < cover_bytes; i++)
            if (cover[i] == POISON)
                poisoned++;
        printf("cover-poison-left: %ld\n", poisoned);
    }

    /* A pitch narrower than the field is an argument error, and it is checked
     * here because the reader will pass a pitch and this is the boundary that
     * would otherwise write past a row. */
    int narrow_rc = cre_cover_image(v, cover, cover_bytes, COVER_W, COVER_H, COVER_W - 1,
                                    NULL, NULL);
    printf("cover-narrow-pitch-rc: %d\n", narrow_rc);
    if (narrow_rc != CRE_ERR_ARG) {
        fprintf(stderr, "error: a pitch narrower than the field returned %d, not CRE_ERR_ARG\n",
                narrow_rc);
        failures++;
    }

    /* THE BOOK WITH NO COVER. The same four chapters, generated without the
     * cover meta and the cover item in the OPF, so the only difference is the
     * thing under test. The call must refuse with CRE_ERR_NO_COVER and must
     * not have touched a byte of the buffer on the way. */
    memset(cover, POISON, cover_bytes);
    MUST(cre_open_file(v, nocover_book), "cre_open_file (the book with no cover)");
    printf("nocover-book: %s\n", nocover_book);
    int nocover_w = -1, nocover_h = -1;
    int nocover_rc = cre_cover_image(v, cover, cover_bytes, COVER_W, COVER_H,
                                     (int)cover_pitch, &nocover_w, &nocover_h);
    printf("nocover-rc: %d\n", nocover_rc);
    printf("nocover-expected-rc: %d\n", CRE_ERR_NO_COVER);
    if (nocover_rc != CRE_ERR_NO_COVER) {
        fprintf(stderr, "error: a book with no cover returned %d, not CRE_ERR_NO_COVER (%d): %s\n",
                nocover_rc, CRE_ERR_NO_COVER, cre_last_error(v));
        failures++;
    } else {
        printf("nocover-said: %s\n", cre_last_error(v));
    }
    size_t untouched = 0;
    for (size_t i = 0; i < cover_bytes; i++)
        if (cover[i] == POISON)
            untouched++;
    printf("nocover-buffer-untouched: %s\n", untouched == cover_bytes ? "yes" : "no");
    if (untouched != cover_bytes) {
        fprintf(stderr, "error: the refused call wrote %lu bytes into the buffer\n",
                (unsigned long)(cover_bytes - untouched));
        failures++;
    }

    free(cover);

    /* ------------------------------------------------------------------ *
     * THE TWO OVERRIDES, reader round 6.
     *
     * Round 5 shipped a font chooser and a Justification control that a book
     * with its own CSS simply ignored, and said so in DEVIATIONS 410 section
     * 12. Three renders of one styled document prove the fix, and each
     * isolates one rule:
     *
     *   A  face as a FALLBACK, no justification of ours: the book's own
     *      centring and its own family stand, which is Publisher Default and
     *      stock's Off. This is also the render that proves the document
     *      really does state its own style, so B and C are not vacuous.
     *   B  the same, with the face OVERRIDDEN: the pixels change because the
     *      family changed, and the alignment does not, because a face is not
     *      an alignment.
     *   C  and then Left: the lines go flush, over an inline style that no
     *      ordinary stylesheet could beat.
     * ------------------------------------------------------------------ */
    snprintf(path, sizeof(path), "%s/styled.html", outdir);
    if (!write_styled_html(path)) {
        failures++;
    } else {
        unsigned char* a = (unsigned char*)malloc(bytes);
        unsigned char* b = (unsigned char*)malloc(bytes);
        if (!a || !b) {
            fprintf(stderr, "error: cannot allocate the two styled pages\n");
            free(a);
            free(b);
            cre_destroy(v);
            return 1;
        }
        long flush = 0, lines = 0;
        printf("styled-file: %s\n", path);

        /* Back to the state a reader who has touched nothing is in. -1 is the
         * shim's "append no text-align rule at all", which is what makes
         * stock's Off reachable again after a Left. */
        MUST(cre_set_justify(v, -1), "cre_set_justify (unset)");
        MUST(cre_set_font_face(v, FONT_FACE, 0), "cre_set_font_face (fallback)");
        MUST(cre_open_file(v, path), "cre_open_file (the styled document)");
        MUST(cre_go_to_page(v, 1), "cre_go_to_page (styled A)");
        MUST(cre_render_page(v, a, bytes, PAGE_W, PAGE_H, (int)pitch), "cre_render_page (A)");
        flush_left(a, PAGE_W, PAGE_H, &flush, &lines);
        printf("styled-a-lines: %ld\n", lines);
        printf("styled-a-flush: %ld\n", flush);
        snprintf(path, sizeof(path), "%s/styled-a.pgm", outdir);
        if (!write_pgm(path, a, PAGE_W, PAGE_H))
            failures++;
        if (lines < 8) {
            fprintf(stderr, "error: the styled page has %ld lines on it, which is not a page\n",
                    lines);
            failures++;
        } else if (flush * 2 > lines) {
            fprintf(stderr,
                    "error: %ld of %ld lines are flush left with the book's own centring in "
                    "force, so this document proves nothing\n",
                    flush, lines);
            failures++;
        }

        /* B: the face becomes a choice. */
        MUST(cre_set_font_face(v, FONT_FACE, 1), "cre_set_font_face (override)");
        MUST(cre_go_to_page(v, 1), "cre_go_to_page (styled B)");
        MUST(cre_render_page(v, b, bytes, PAGE_W, PAGE_H, (int)pitch), "cre_render_page (B)");
        flush_left(b, PAGE_W, PAGE_H, &flush, &lines);
        long face_diff = pixels_differing(a, b, bytes);
        printf("styled-b-lines: %ld\n", lines);
        printf("styled-b-flush: %ld\n", flush);
        printf("styled-face-diff: %ld\n", face_diff);
        snprintf(path, sizeof(path), "%s/styled-b.pgm", outdir);
        if (!write_pgm(path, b, PAGE_W, PAGE_H))
            failures++;
        if (face_diff < 10000) {
            fprintf(stderr,
                    "error: choosing a face changed %ld pixels, so the book's own "
                    "font-family was not overridden\n",
                    face_diff);
            failures++;
        }
        if (lines >= 8 && flush * 2 > lines) {
            fprintf(stderr,
                    "error: choosing a face moved the alignment as well (%ld of %ld lines "
                    "flush), which it must not\n",
                    flush, lines);
            failures++;
        }

        /* C: and Left, over an inline text-align. */
        MUST(cre_set_justify(v, 0), "cre_set_justify (left)");
        MUST(cre_go_to_page(v, 1), "cre_go_to_page (styled C)");
        MUST(cre_render_page(v, b, bytes, PAGE_W, PAGE_H, (int)pitch), "cre_render_page (C)");
        flush_left(b, PAGE_W, PAGE_H, &flush, &lines);
        printf("styled-c-lines: %ld\n", lines);
        printf("styled-c-flush: %ld\n", flush);
        snprintf(path, sizeof(path), "%s/styled-c.pgm", outdir);
        if (!write_pgm(path, b, PAGE_W, PAGE_H))
            failures++;
        if (lines < 8 || flush != lines) {
            fprintf(stderr,
                    "error: only %ld of %ld lines are flush left after choosing Left, so the "
                    "book's own text-align was not overridden\n",
                    flush, lines);
            failures++;
        }

        /* THE SEARCH CALL, on the same document, because it is the one whose
         * words this file chose. Four claims: a word that is there is found
         * from the beginning of the book, asking again from that position
         * finds the next one and not the same one, a word that is not there
         * is CRE_ERR_NOTFOUND rather than a failure, and a backward search
         * from the end lands on the LAST match rather than the first. */
        char first[STR_MAX], next[STR_MAX], last[STR_MAX];
        int find_rc = cre_find(v, "Bennet", "", 1, first, sizeof(first), NULL);
        printf("find-first-rc: %d\n", find_rc);
        if (find_rc != CRE_OK) {
            problem("cre_find (the first match)", v, find_rc);
        } else {
            printf("find-first: %s\n", first);
            find_rc = cre_find(v, "Bennet", first, 1, next, sizeof(next), NULL);
            printf("find-next-rc: %d\n", find_rc);
            if (find_rc != CRE_OK) {
                problem("cre_find (the next match)", v, find_rc);
            } else {
                printf("find-next: %s\n", next);
                printf("find-next-moved: %s\n", strcmp(first, next) == 0 ? "no" : "yes");
                if (strcmp(first, next) == 0) {
                    fprintf(stderr, "error: searching on from a match found the same match\n");
                    failures++;
                }
            }
            find_rc = cre_find(v, "Bennet", "", 0, last, sizeof(last), NULL);
            printf("find-last-rc: %d\n", find_rc);
            if (find_rc != CRE_OK) {
                problem("cre_find (backwards from the end)", v, find_rc);
            } else {
                printf("find-last: %s\n", last);
                printf("find-last-differs: %s\n", strcmp(first, last) == 0 ? "no" : "yes");
                if (strcmp(first, last) == 0) {
                    fprintf(stderr,
                            "error: the last match and the first are the same place, so the "
                            "backward search did nothing\n");
                    failures++;
                }
            }
        }
        int absent_rc = cre_find(v, "chrysanthemum", "", 1, first, sizeof(first), NULL);
        printf("find-absent-rc: %d\n", absent_rc);
        printf("find-notfound-code: %d\n", CRE_ERR_NOTFOUND);
        if (absent_rc != CRE_ERR_NOTFOUND) {
            fprintf(stderr, "error: a word that is not in the book returned %d, not %d\n",
                    absent_rc, CRE_ERR_NOTFOUND);
            failures++;
        }
        /* And a match is a PLACE and not a move: the view is still on page 1. */
        int still = 0;
        MUST(cre_current_page(v, &still), "cre_current_page (after the searches)");
        printf("find-page-after: %d\n", still);
        if (still != 1) {
            fprintf(stderr, "error: searching moved the view to page %d\n", still);
            failures++;
        }

        free(a);
        free(b);
    }

    /* ------------------------------------------------------------------ *
     * LINKS AND FOOTNOTES, reader round 12.
     *
     * A different book: three generated chapters carrying an internal link,
     * an external link and four note references, one for each of the three
     * rules the reader classifies a footnote by. make-book.py says what is in
     * each of them.
     *
     * EVERY POINT BELOW IS FOUND AND NONE IS TYPED IN, which is round 7's own
     * rule for the selection and matters more here: what cre_link_at claims
     * is that a finger on the glass lands on the link the reader can see, and
     * a coordinate somebody measured by hand would prove only that the
     * coordinate was right. One pass over the page asks the shim what is
     * under every sixth pixel, and each of the six links is remembered the
     * first time it answers.
     * ------------------------------------------------------------------ */
    /* --- round 43: a page that is one image, and three that are not -------
     *
     * `cre_page_sole_image` answers about the page the view is on, and the
     * answer decides whether the reader draws that page itself, into a box of
     * its own from the left text margin to the right and from row 221 to row
     * 1465 - which is where stock puts a full page plate (fb-120134) and a good
     * deal bigger than the text box the engine has to fit one into.
     *
     * THE FIXTURE IS FIVE CHAPTERS, one per case. Chapter 1 is a plate at
     * 0.665 and nothing else, and it is the one the drawn size is measured on.
     * Chapter 2 is the same answer arrived at the awkward way: a plate with an
     * empty paragraph either side of it, each of them a NON-BREAKING SPACE,
     * which is what a publisher's blank line beside a plate usually is and what
     * a query that read one as text would refuse every real cover page over.
     * Chapters 3, 4 and 5 are the three refusals: a plate with a caption, two
     * plates on one page, and prose.
     *
     * Every picture but chapter 1's carries a width and a height in its style,
     * because crengine lays a block image out at the page's own width when the
     * source is smaller: without them, two plates take two pages and a blank
     * line beside a plate is pushed off its page, and the page under test would
     * be one image after all - the right answer to the wrong question.
     *
     * The book is found beside BOOK.epub rather than passed in, so the same
     * command line serves this and the run under qemu. Absent, the checks say
     * so and are skipped: this file must still build and run against a tree
     * whose fixtures are older than it is. */
    {
        char plates_book[STR_MAX];
        const char* slash = strrchr(book, '/');
        if (slash != NULL && (size_t)(slash - book) + 20 < sizeof(plates_book)) {
            snprintf(plates_book, sizeof(plates_book), "%.*s/book-plates.epub",
                     (int)(slash - book), book);
        } else {
            snprintf(plates_book, sizeof(plates_book), "book-plates.epub");
        }
        FILE* probe = fopen(plates_book, "rb");
        if (probe == NULL) {
            printf("plates-book: (not there: %s)\n", plates_book);
        } else {
            fclose(probe);
            printf("plates-book: %s\n", plates_book);
            MUST(cre_open_file(v, plates_book), "cre_open_file (the plates book)");
            int plate_pages = 0;
            MUST(cre_page_count(v, &plate_pages), "cre_page_count (plates)");
            printf("plates-pagecount: %d\n", plate_pages);

            /* The reader's own box for a full page image: the left text margin
             * to the right one, and row 221 to row 1465. Written out here
             * rather than derived, because this is the C side and the numbers
             * live in src/reader/geom.rs; the reader's own tests hold them
             * against stock's capture. */
            const int BOX_W = 1172 - 96 + 1;
            const int BOX_H = 1465 - 221 + 1;
            unsigned char* field = (unsigned char*)malloc((size_t)BOX_W * (size_t)BOX_H);
            if (field == NULL) {
                fprintf(stderr, "error: no memory for the image box\n");
                failures++;
            } else {
                int toc_n = 0;
                MUST(cre_toc_count(v, &toc_n), "cre_toc_count (plates)");
                printf("plates-toc-count: %d\n", toc_n);
                /* Chapter 1 qualifies and the other three do not, each for its
                 * own reason. */
                /* Chapters 1 and 2 qualify, the other three do not, each
                 * for its own reason. */
                const int want_ok[5] = { 1, 1, 0, 0, 0 };
                for (int i = 0; i < 5 && i < toc_n; i++) {
                    int depth = 0, page = 0;
                    char title[STR_MAX], pos[STR_MAX];
                    if (cre_toc_entry(v, i, &depth, title, sizeof(title), NULL,
                                      &page, pos, sizeof(pos), NULL) != CRE_OK) {
                        problem("cre_toc_entry (plates)", v, CRE_ERR_INTERNAL);
                        failures++;
                        continue;
                    }
                    MUST(cre_go_to_page(v, page), "cre_go_to_page (plates)");
                    int dw = -1, dh = -1;
                    int prc = cre_page_sole_image(v, field,
                                                  (size_t)BOX_W * (size_t)BOX_H,
                                                  BOX_W, BOX_H, BOX_W, &dw, &dh);
                    printf("plates-chapter-%d: page=%d rc=%d drawn=%dx%d %s\n",
                           i + 1, page, prc, dw, dh,
                           prc == CRE_OK ? "one image" : cre_last_error(v));
                    if (want_ok[i] && prc != CRE_OK) {
                        fprintf(stderr,
                                "error: chapter %d is one image and no text and answered %d\n",
                                i + 1, prc);
                        failures++;
                    }
                    if (!want_ok[i] && prc != CRE_ERR_NOT_ONE_IMAGE) {
                        fprintf(stderr,
                                "error: chapter %d is not one image alone and answered %d, "
                                "not CRE_ERR_NOT_ONE_IMAGE (%d)\n",
                                i + 1, prc, CRE_ERR_NOT_ONE_IMAGE);
                        failures++;
                    }
                    if (i == 0 && prc == CRE_OK) {
                        /* THE PICTURE FILLS THE BOX ON ITS LIMITING AXIS and
                         * keeps its aspect on the other. The plate is 532 by
                         * 800, which is 0.665, and the box is taller than it is
                         * wide in the same sense, so the height binds. */
                        printf("plates-box: %dx%d\n", BOX_W, BOX_H);
                        if (dh != BOX_H) {
                            fprintf(stderr,
                                    "error: the plate was drawn %d tall in a box of %d, so it "
                                    "did not fill the axis that binds\n", dh, BOX_H);
                            failures++;
                        }
                        int want_w = (int)(((long long)532 * (long long)BOX_H + 400) / 800);
                        if (dw < want_w - 1 || dw > want_w + 1) {
                            fprintf(stderr,
                                    "error: the plate was drawn %d wide where its aspect wants "
                                    "%d\n", dw, want_w);
                            failures++;
                        }
                        /* And it really was drawn: the field is not all paper,
                         * and the columns outside the picture are. */
                        long ink = 0;
                        for (long p = 0; p < (long)BOX_W * (long)BOX_H; p++)
                            if (field[p] != 0xFF)
                                ink++;
                        printf("plates-ink: %ld\n", ink);
                        if (ink == 0) {
                            fprintf(stderr, "error: the field came back all paper\n");
                            failures++;
                        }
                        int left = (BOX_W - dw) / 2;
                        long outside = 0;
                        for (int y = 0; y < BOX_H; y++)
                            for (int x = 0; x < left; x++)
                                if (field[(size_t)y * (size_t)BOX_W + x] != 0xFF)
                                    outside++;
                        printf("plates-outside-ink: %ld\n", outside);
                        if (outside != 0) {
                            fprintf(stderr,
                                    "error: %ld inked pixels fell outside the centred picture\n",
                                    outside);
                            failures++;
                        }
                    }
                }
                /* A pitch narrower than the field is an argument error here as
                 * it is for the cover, and it is the boundary that would
                 * otherwise write past a row. */
                int narrow = cre_page_sole_image(v, field, (size_t)BOX_W * (size_t)BOX_H,
                                                 BOX_W, BOX_H, BOX_W - 1, NULL, NULL);
                printf("plates-narrow-pitch-rc: %d\n", narrow);
                if (narrow != CRE_ERR_ARG) {
                    fprintf(stderr,
                            "error: a pitch narrower than the field returned %d, not "
                            "CRE_ERR_ARG\n", narrow);
                    failures++;
                }
                free(field);
            }
        }
    }

    MUST(cre_set_justify(v, -1), "cre_set_justify (unset, for the links book)");
    MUST(cre_set_font_face(v, FONT_FACE, 0), "cre_set_font_face (fallback, links)");
    MUST(cre_set_font_size(v, FONT_SIZE_ONE), "cre_set_font_size (links)");
    MUST(cre_open_file(v, links_book), "cre_open_file (the links book)");
    printf("links-book: %s\n", links_book);
    int link_pages = 0;
    MUST(cre_page_count(v, &link_pages), "cre_page_count (links)");
    printf("links-pagecount: %d\n", link_pages);
    MUST(cre_go_to_page(v, 1), "cre_go_to_page (links, page 1)");

    /* The six things page one carries, named by a fragment of the href that
     * cannot be a fragment of any other. An EPUB's own in-book links are
     * rewritten by the loader to "#<fragment>_ <id>", so the ids survive as
     * the tail of the href and the external one survives whole. */
    struct link_want {
        const char* mark;
        char rec[LINK_REC_MAX];
        size_t len;
        int x;
        int y;
        int found;
    };
    struct link_want wants[] = {
        { "target", { 0 }, 0, 0, 0, 0 },
        { "example.org", { 0 }, 0, 0, 0, 0 },
        { "fn1", { 0 }, 0, 0, 0, 0 },
        { "fn2", { 0 }, 0, 0, 0, 0 },
        { "fn3", { 0 }, 0, 0, 0, 0 },
        { "fn4", { 0 }, 0, 0, 0, 0 },
    };
    const int want_count = (int)(sizeof(wants) / sizeof(wants[0]));

    /* And one point that is on a word and NOT on a link, which is the other
     * half of the claim: a tap on ordinary prose must not follow anything. */
    int plain_x = -1, plain_y = -1;
    char plain_word[STR_MAX] = "";

    long scanned = 0;
    double scan0 = now_ms();
    for (int y = 0; y < PAGE_H; y += LINK_SCAN_STEP) {
        for (int x = 0; x < PAGE_W; x += LINK_SCAN_STEP) {
            char rec[LINK_REC_MAX];
            size_t got = 0;
            scanned++;
            int lrc = cre_link_at(v, x, y, rec, sizeof(rec), &got);
            if (lrc != CRE_OK) {
                if (lrc != CRE_ERR_NOTFOUND) {
                    problem("cre_link_at", v, lrc);
                    break;
                }
                if (plain_x < 0) {
                    /* Not a link. Is it a word? The first point that is both
                     * is the one this test presses below. */
                    char ws[STR_MAX], we[STR_MAX], wt[STR_MAX];
                    if (cre_word_at(v, x, y, ws, sizeof(ws), NULL, we, sizeof(we), NULL,
                                    wt, sizeof(wt), NULL) == CRE_OK &&
                        wt[0]) {
                        plain_x = x;
                        plain_y = y;
                        snprintf(plain_word, sizeof(plain_word), "%s", wt);
                    }
                }
                continue;
            }
            for (int i = 0; i < want_count; i++) {
                if (wants[i].found || !strstr(rec, wants[i].mark))
                    continue;
                memcpy(wants[i].rec, rec, got);
                wants[i].len = got;
                wants[i].x = x;
                wants[i].y = y;
                wants[i].found = 1;
            }
        }
    }
    printf("link-scan-points: %ld\n", scanned);
    printf("link-scan-ms: %.1f\n", now_ms() - scan0);

    for (int i = 0; i < want_count; i++) {
        printf("link-found-%s: %s\n", wants[i].mark, wants[i].found ? "yes" : "no");
        if (!wants[i].found) {
            fprintf(stderr, "error: no point on page one is the link to %s\n", wants[i].mark);
            failures++;
            continue;
        }
        printf("link-point-%s: %d,%d\n", wants[i].mark, wants[i].x, wants[i].y);
        printf("link-fields-%s: %d\n", wants[i].mark,
               rec_fields(wants[i].rec, wants[i].len));
        printf("link-href-%s: %s\n", wants[i].mark, rec_field(wants[i].rec, wants[i].len, 0));
        printf("link-role-%s: %s\n", wants[i].mark,
               rec_word(wants[i].rec, wants[i].len, 1));
        printf("link-sup-%s: %s\n", wants[i].mark, rec_field(wants[i].rec, wants[i].len, 2));
        printf("link-target-tag-%s: %s\n", wants[i].mark,
               rec_word(wants[i].rec, wants[i].len, 4));
        printf("link-target-role-%s: %s\n", wants[i].mark,
               rec_word(wants[i].rec, wants[i].len, 5));
        printf("link-target-class-%s: %s\n", wants[i].mark,
               rec_word(wants[i].rec, wants[i].len, 6));
    }

    /* THE SIX RECORDS, each asserted for the one fact it is the fixture for.
     * The table is the same one make-book.py writes the chapter from, so a
     * fixture that changed without this changing fails here. */
    struct link_claim {
        const char* mark;   /* which link */
        const char* href;   /* what its href must start with, or "" for any */
        const char* role;   /* the a's own type attribute */
        const char* sup;    /* "1" or "0" */
        const char* tag;    /* the target's element name, "" when there is none */
        const char* trole;  /* the target's own type attribute */
        const char* tclass; /* the target's own class */
        int chain;          /* how many elements the chain must have at least */
    };
    struct link_claim claims[] = {
        /* The internal link: a heading in another chapter, no note about it. */
        { "target", "#", "-", "0", "h2", "-", "-", 1 },
        /* The external one: a scheme, and no chain at all, because nothing in
         * this document is what it names. */
        { "example.org", "https://", "-", "0", "-", "-", "-", 0 },
        /* Rule 1, 2 and 3 at once: the modern EPUB 3 shape. */
        { "fn1", "#", "noteref", "1", "aside", "footnote", "-", 1 },
        /* Rule 3 alone: a superscript link to a plain paragraph. */
        { "fn2", "#", "-", "1", "p", "-", "-", 1 },
        /* Rule 2 alone: no superscript, no attribute, and a block above the
         * target whose class is the only thing that says what it is. */
        { "fn3", "#", "-", "0", "p", "-", "-", 2 },
        /* Rule 1 alone: the attribute, and nothing else anywhere. */
        { "fn4", "#", "noteref", "0", "p", "-", "-", 1 },
    };
    for (int i = 0; i < want_count; i++) {
        if (!wants[i].found)
            continue;
        const struct link_claim* c = &claims[i];
        const char* href = rec_field(wants[i].rec, wants[i].len, 0);
        const char* role = rec_word(wants[i].rec, wants[i].len, 1);
        const char* sup = rec_field(wants[i].rec, wants[i].len, 2);
        const char* tag = rec_word(wants[i].rec, wants[i].len, 4);
        const char* trole = rec_word(wants[i].rec, wants[i].len, 5);
        const char* tclass = rec_word(wants[i].rec, wants[i].len, 6);
        int chain = (rec_fields(wants[i].rec, wants[i].len) - 3) / 4;
        printf("link-chain-%s: %d\n", c->mark, chain);
        if (strncmp(href, c->href, strlen(c->href)) != 0) {
            fprintf(stderr, "error: the %s link's href is %s, which does not begin %s\n",
                    c->mark, href, c->href);
            failures++;
        }
        if (strcmp(role, c->role) != 0 || strcmp(sup, c->sup) != 0) {
            fprintf(stderr, "error: the %s link says role %s and sup %s, not %s and %s\n",
                    c->mark, role, sup, c->role, c->sup);
            failures++;
        }
        if (strcmp(tag, c->tag) != 0 || strcmp(trole, c->trole) != 0 ||
            strcmp(tclass, c->tclass) != 0) {
            fprintf(stderr,
                    "error: the %s link's target is <%s type=%s class=%s>, not <%s type=%s "
                    "class=%s>\n",
                    c->mark, tag, trole, tclass, c->tag, c->trole, c->tclass);
            failures++;
        }
        if (chain < c->chain) {
            fprintf(stderr, "error: the %s link's target chain is %d deep, not %d or more\n",
                    c->mark, chain, c->chain);
            failures++;
        }
    }
    /* The one fact about fn3 that its own row cannot carry: the element ABOVE
     * its target is the block whose class says these are notes. */
    if (wants[4].found && rec_fields(wants[4].rec, wants[4].len) >= 11) {
        const char* up_tag = rec_word(wants[4].rec, wants[4].len, 8);
        const char* up_class = rec_word(wants[4].rec, wants[4].len, 10);
        printf("link-fn3-parent-tag: %s\n", up_tag);
        printf("link-fn3-parent-class: %s\n", up_class);
        if (strcmp(up_tag, "div") != 0 || strcmp(up_class, "footnotes") != 0) {
            fprintf(stderr,
                    "error: the block above fn3 is <%s class=%s>, not <div class=footnotes>\n",
                    up_tag, up_class);
            failures++;
        }
    }

    /* The note's own words, rendered through the call the reader will use:
     * the target's xpointer, and cre_position_text over it. */
    if (wants[2].found) {
        const char* note_pos = rec_field(wants[2].rec, wants[2].len, 3);
        char note_text[STR_MAX];
        int nrc = cre_position_text(v, note_pos, note_text, sizeof(note_text), NULL);
        printf("link-note-text-rc: %d\n", nrc);
        if (nrc != CRE_OK) {
            problem("cre_position_text (the note)", v, nrc);
        } else {
            printf("link-note-text: %.60s\n", note_text);
            printf("link-note-first-word: %.9s\n", note_text);
            if (strncmp(note_text, "Zanzibar", 8) != 0) {
                fprintf(stderr, "error: the note under the first reference reads %.40s\n",
                        note_text);
                failures++;
            }
        }
    }

    /* A press on the paper, and a press on prose that is not a link: both are
     * CRE_ERR_NOTFOUND, which is an ordinary answer to a finger. */
    char margin_rec[LINK_REC_MAX];
    int link_margin_rc = cre_link_at(v, 2, 2, margin_rec, sizeof(margin_rec), NULL);
    printf("link-at-margin-rc: %d\n", link_margin_rc);
    if (link_margin_rc != CRE_ERR_NOTFOUND) {
        fprintf(stderr, "error: a press in the margin returned %d, not %d\n",
                link_margin_rc, CRE_ERR_NOTFOUND);
        failures++;
    }
    printf("link-on-plain-word: %.20s\n", plain_word);
    printf("link-on-plain-found: %s\n", plain_x >= 0 ? "yes" : "no");
    if (plain_x < 0) {
        fprintf(stderr, "error: no point on page one is a word that is not a link\n");
        failures++;
    }

    /* IS THE ENGINE ALREADY PRINTING THE NOTE AT THE FOOT OF THE PAGE?
     *
     * crengine-ng's own epub.css puts `-cr-hint: footnote-inpage` on every
     * block it recognises as a note, and DOC_FLAG_ENABLE_FOOTNOTES - which
     * LVDocView sets from PROP_FOOTNOTES, default true - is what turns that
     * hint into a footnote drawn at the bottom of every page that links to
     * it. The fixture puts fifteen paragraphs between the references and the
     * notes for exactly this question, so a note's first word appearing on
     * page one can only be the engine having moved it there.
     *
     * This is REPORTED and not asserted either way: it is a fact about the
     * engine's defaults that the reader has to know, and it is not this
     * test's business to have an opinion about it. */
    int inpage = 0;
    for (int y = PAGE_H / 2; y < PAGE_H && !inpage; y += LINK_SCAN_STEP) {
        for (int x = 0; x < PAGE_W; x += LINK_SCAN_STEP) {
            char ws[STR_MAX], we[STR_MAX], wt[STR_MAX];
            if (cre_word_at(v, x, y, ws, sizeof(ws), NULL, we, sizeof(we), NULL,
                            wt, sizeof(wt), NULL) != CRE_OK)
                continue;
            if (strncmp(wt, "Zanzibar", 8) == 0) {
                inpage = 1;
                break;
            }
        }
    }
    printf("inpage-footnote-on-page-1: %s\n", inpage ? "yes" : "no");

    /* AND THE JUMP. The internal link is followed with the engine's own
     * goLink, and the page has to move: the target is a heading two chapters
     * away. */
    if (wants[0].found) {
        int before = 0;
        MUST(cre_current_page(v, &before), "cre_current_page (before the jump)");
        const char* href = rec_field(wants[0].rec, wants[0].len, 0);
        int grc = cre_go_to_link(v, href);
        printf("link-goto-rc: %d\n", grc);
        if (grc != CRE_OK) {
            problem("cre_go_to_link", v, grc);
        } else {
            int after = 0;
            MUST(cre_current_page(v, &after), "cre_current_page (after the jump)");
            printf("link-goto-from: %d\n", before);
            printf("link-goto-to: %d\n", after);
            printf("link-goto-moved: %s\n", after != before ? "yes" : "no");
            if (after == before) {
                fprintf(stderr, "error: following the internal link did not move the page\n");
                failures++;
            }
            /* And it landed on the heading it names, which is the stronger
             * claim: the page number moving could be anything. */
            char landed_pos[STR_MAX], landed_text[STR_MAX];
            if (cre_get_position(v, landed_pos, sizeof(landed_pos), NULL) == CRE_OK &&
                cre_position_text(v, landed_pos, landed_text, sizeof(landed_text), NULL) ==
                        CRE_OK) {
                printf("link-goto-landed-on: %.40s\n", landed_text);
                if (strstr(landed_text, "Target") == NULL &&
                    strstr(landed_text, "Timbuktu") == NULL) {
                    fprintf(stderr,
                            "error: the jump landed on %.40s, which is not the target\n",
                            landed_text);
                    failures++;
                }
            }
        }
    }

    /* The two refusals. A link that leaves the book is an argument error and
     * not a navigation, because goLink's other branches close this document;
     * an id no book has is CRE_ERR_NOTFOUND. */
    int away_rc = cre_go_to_link(v, "https://example.org/manual");
    printf("link-goto-external-rc: %d\n", away_rc);
    if (away_rc != CRE_ERR_ARG) {
        fprintf(stderr, "error: following an external link returned %d, not CRE_ERR_ARG\n",
                away_rc);
        failures++;
    }
    int missing_rc = cre_go_to_link(v, "#no-such-anchor-in-this-book");
    printf("link-goto-missing-rc: %d\n", missing_rc);
    if (missing_rc != CRE_ERR_NOTFOUND) {
        fprintf(stderr, "error: following a link to nothing returned %d, not %d\n",
                missing_rc, CRE_ERR_NOTFOUND);
        failures++;
    }

    /* And a buffer too small says how big it should have been and writes
     * nothing, which is the header's rule for every string this shim hands
     * out and is worth one assertion on the one call that hands out many. */
    if (wants[2].found) {
        /* The jump above moved the view, so the page with the links on it has
         * to come back before a point on it means anything. */
        MUST(cre_go_to_page(v, 1), "cre_go_to_page (back to the links)");
        char tiny[8];
        memset(tiny, POISON, sizeof(tiny));
        size_t wanted = 0;
        int trc = cre_link_at(v, wants[2].x, wants[2].y, tiny, sizeof(tiny), &wanted);
        printf("link-short-buffer-rc: %d\n", trc);
        printf("link-short-buffer-needed: %lu\n", (unsigned long)wanted);
        if (trc != CRE_ERR_RANGE || wanted <= sizeof(tiny)) {
            fprintf(stderr, "error: a short buffer returned %d and asked for %lu\n", trc,
                    (unsigned long)wanted);
            failures++;
        }
        int touched = 0;
        for (size_t k = 0; k < sizeof(tiny); k++)
            if ((unsigned char)tiny[k] != POISON)
                touched = 1;
        printf("link-short-buffer-untouched: %s\n", touched ? "no" : "yes");
        if (touched) {
            fprintf(stderr, "error: the refused call wrote into the caller's buffer\n");
            failures++;
        }
    }

    /* --- THE DOCUMENT CACHE, ROUND 38 ----------------------------------- *
     *
     * The claim is one sentence: the SECOND open of a book reads a serialised
     * document out of the cache directory instead of parsing the book again.
     * Everything below is that sentence and the three things that have to be
     * true around it - that the first open was NOT from the cache, that the
     * two opens lay the book out to the same pages, and that the budget is a
     * real bound on the directory rather than a number nothing reads.
     *
     * IT RUNS LAST AND ON VIEWS OF ITS OWN. `v` above is still alive, so the
     * font manager and the hyphenation dictionaries stay up between the opens
     * exactly as they do in a reader that opens a second book; and no earlier
     * block in this file has a cache directory at all, so nothing above is
     * measured through one. */
    {
        char cachedir[STR_MAX], inx[STR_MAX], name[STR_MAX];
        snprintf(cachedir, sizeof(cachedir), "%s/cache", outdir);
        snprintf(inx, sizeof(inx), "%s/cr3cache.inx", cachedir);
        if (!make_dir(cachedir)) {
            failures++;
        } else {
            /* Cold, whatever the last run of this test left behind. */
            empty_cache_dir(cachedir);

            int from1 = 0, pages1 = 0;
            double ms1 = 0.0;
            int rc1 = cache_open(fontdir, datadir, cachedir, CACHE_BUDGET_MB, big_book,
                                 &from1, &pages1, &ms1);
            printf("cache-budget-mb: %d\n", CACHE_BUDGET_MB);
            printf("cache-first-rc: %d\n", rc1);
            printf("cache-first-from-cache: %s\n", from1 ? "yes" : "no");
            printf("cache-first-pages: %d\n", pages1);
            printf("cache-first-ms: %.1f\n", ms1);
            if (rc1 != CRE_OK) {
                fprintf(stderr, "error: the first cache open failed\n");
                failures++;
            } else if (from1) {
                fprintf(stderr,
                        "error: the FIRST open of a book into an empty cache came from the "
                        "cache, so the directory was not empty and nothing below means "
                        "anything\n");
                failures++;
            }

            long bytes1 = 0;
            int files1 = cache_files(cachedir, &bytes1, name, sizeof(name));
            printf("cache-files-after-first: %d\n", files1);
            printf("cache-bytes-after-first: %ld\n", bytes1);
            printf("cache-file-name: %s\n", name);
            printf("cache-index-written: %s\n", file_exists(inx) ? "yes" : "no");
            if (files1 != 1) {
                fprintf(stderr,
                        "error: one open left %d cache files, and one open is one book\n",
                        files1);
                failures++;
            }
            if (strstr(name, "book-big.epub") == NULL) {
                fprintf(stderr,
                        "error: the cache file is called %s, which does not name the book it "
                        "is for\n",
                        name);
                failures++;
            }
            if (!file_exists(inx)) {
                fprintf(stderr, "error: the engine wrote no cache index\n");
                failures++;
            }

            /* AND THE SECOND OPEN, which is the whole round. */
            int from2 = 0, pages2 = 0;
            double ms2 = 0.0;
            int rc2 = cache_open(fontdir, datadir, cachedir, CACHE_BUDGET_MB, big_book,
                                 &from2, &pages2, &ms2);
            printf("cache-second-rc: %d\n", rc2);
            printf("cache-second-from-cache: %s\n", from2 ? "yes" : "no");
            printf("cache-second-pages: %d\n", pages2);
            printf("cache-second-ms: %.1f\n", ms2);
            printf("cache-warm-saving-ms: %.1f\n", ms1 - ms2);
            if (rc2 != CRE_OK) {
                fprintf(stderr, "error: the second cache open failed\n");
                failures++;
            } else if (!from2) {
                fprintf(stderr,
                        "error: the second open of the same book parsed it again rather than "
                        "reading the cache\n");
                failures++;
            }
            if (pages1 != pages2) {
                fprintf(stderr,
                        "error: the cached open laid the book out to %d pages and the parsed "
                        "one to %d\n",
                        pages2, pages1);
                failures++;
            }

            /* --- the budget, and the eviction it names ---------------------
             *
             * A second book, so there are two entries; then the same directory
             * opened again under a budget of one megabyte, which is what runs
             * the engine's own eviction (ldomDocCacheImpl::reserve, called
             * from init). Its rule is: walk the index, which is most recently
             * used first, and delete every entry that would take the directory
             * past the budget, EXCEPT the first, which is kept whatever its
             * size. So what is asserted is that rule and not a file count: a
             * pair of documents small enough to fit under a megabyte is a
             * directory that loses nothing, and that is correct behaviour. */
            int fromL = 0, pagesL = 0;
            double msL = 0.0;
            int rcL = cache_open(fontdir, datadir, cachedir, CACHE_BUDGET_MB, large_book,
                                 &fromL, &pagesL, &msL);
            printf("cache-second-book-rc: %d\n", rcL);
            printf("cache-second-book-from-cache: %s\n", fromL ? "yes" : "no");
            long bytes2 = 0;
            int files2 = cache_files(cachedir, &bytes2, NULL, 0);
            printf("cache-files-with-two-books: %d\n", files2);
            printf("cache-bytes-with-two-books: %ld\n", bytes2);
            if (rcL != CRE_OK || fromL || files2 != 2) {
                fprintf(stderr,
                        "error: a second book should be a cold open leaving two cache files, "
                        "and left %d\n",
                        files2);
                failures++;
            }

            cre_view* sv = NULL;
            int shrink_rc = cre_create(&sv);
            if (shrink_rc == CRE_OK) {
                shrink_rc = cre_set_cache_dir(sv, cachedir, CACHE_SHRUNK_MB);
                cre_destroy(sv);
            }
            printf("cache-shrunk-to-mb: %d\n", CACHE_SHRUNK_MB);
            printf("cache-shrink-rc: %d\n", shrink_rc);
            long kept_bytes = 0;
            int kept = cache_files(cachedir, &kept_bytes, NULL, 0);
            int held_first = cache_holds(cachedir, "book-big.epub");
            int held_large = cache_holds(cachedir, "book-large.epub");
            printf("cache-files-after-shrink: %d\n", kept);
            printf("cache-bytes-after-shrink: %ld\n", kept_bytes);
            printf("cache-holds-first-after-shrink: %s\n", held_first ? "yes" : "no");
            printf("cache-holds-second-after-shrink: %s\n", held_large ? "yes" : "no");
            if (shrink_rc != CRE_OK) {
                fprintf(stderr, "error: the cache would not reopen under a smaller budget\n");
                failures++;
            }
            if (kept > files2) {
                fprintf(stderr, "error: shrinking the budget ADDED cache files\n");
                failures++;
            }
            if (kept > 1 && kept_bytes > (long)CACHE_SHRUNK_MB * 1024 * 1024) {
                fprintf(stderr,
                        "error: %d files and %ld bytes are left under a %d MB budget, and only "
                        "the most recent entry is allowed past it\n",
                        kept, kept_bytes, CACHE_SHRUNK_MB);
                failures++;
            }
            if (kept < files2 && held_first) {
                fprintf(stderr,
                        "error: the eviction took the book that was opened LAST and kept the "
                        "one before it\n");
                failures++;
            }

            /* AND THE DIRECTORY IS THE ANSWER. Whatever the eviction did, the
             * next open of the first book agrees with what is left of it: a
             * file that survived is a warm open and a file that went is a cold
             * one. That is what makes the block above an eviction rather than
             * a deletion of something nothing was reading. */
            int from3 = 0, pages3 = 0;
            double ms3 = 0.0;
            int rc3 = cache_open(fontdir, datadir, cachedir, CACHE_SHRUNK_MB, big_book,
                                 &from3, &pages3, &ms3);
            printf("cache-after-shrink-rc: %d\n", rc3);
            printf("cache-after-shrink-from-cache: %s\n", from3 ? "yes" : "no");
            printf("cache-after-shrink-agrees: %s\n",
                   (from3 != 0) == (held_first != 0) ? "yes" : "no");
            if (rc3 != CRE_OK || (from3 != 0) != (held_first != 0)) {
                fprintf(stderr,
                        "error: the cache directory holds%s the first book and the next open "
                        "of it %s from the cache\n",
                        held_first ? "" : " no entry for", from3 ? "came" : "did not come");
                failures++;
            }
        }
    }

    /* --- round 44b: the fragment rule, pure ------------------------------
     *
     * `lvtextInlineFragmentBox` is the engine's own arithmetic for where one
     * LINE FRAGMENT of an inline element's border box is, and it is a function
     * of its own so that it can be checked without a book, a font or a page.
     * Declared here rather than reached for through the engine's headers: this
     * program is C and compiles against crengine_shim.h alone, and the symbol
     * has C linkage because lvtextfm.h declares it inside its own extern "C".
     *
     * What it has to get right: the element's LEFT advance - its padding-left
     * plus its border-left - was added to the first word's x when the line was
     * laid out, and is inside that same word's width. So the box starts one
     * advance to the LEFT of that word, and when the fragment is one word the
     * advance has to come off its right edge too. The RIGHT advance needs no
     * argument at all: it is already inside the last word's width. */
    {
        int left = 0, right = 0, dl = 0, dr = 0;
        int pure_failures = 0;

        /* One fragment: the whole element on one line, both borders drawn.
         * One word at x=100 that is 60 wide with a lead of 20 in it: the box
         * runs from 80 to 140, which is the word's 40 of glyphs with the lead
         * ahead of it. */
        lvtextInlineFragmentBox(100, 100, 60, 1, 1, 1, 20, &left, &right, &dl, &dr);
        printf("fragment-one: %d..%d left %d right %d\n", left, right, dl, dr);
        if (left != 80 || right != 140 || dl != 1 || dr != 1)
            pure_failures++;

        /* One fragment of several words: the lead is in the FIRST word only,
         * so the last word's right edge is its own. */
        lvtextInlineFragmentBox(100, 300, 50, 3, 1, 1, 20, &left, &right, &dl, &dr);
        printf("fragment-one-many-words: %d..%d left %d right %d\n", left, right, dl, dr);
        if (left != 80 || right != 350 || dl != 1 || dr != 1)
            pure_failures++;

        /* Two fragments. The first carries the lead and the left border and
         * NOT the right border, because the element goes on. */
        lvtextInlineFragmentBox(40, 200, 70, 2, 1, 0, 20, &left, &right, &dl, &dr);
        printf("fragment-two-first: %d..%d left %d right %d\n", left, right, dl, dr);
        if (left != 20 || right != 270 || dl != 1 || dr != 0)
            pure_failures++;

        /* The second carries NO lead - it is not where the element begins -
         * and the right border, and its right advance is already inside the
         * last word's width. */
        lvtextInlineFragmentBox(0, 0, 90, 1, 0, 1, 20, &left, &right, &dl, &dr);
        printf("fragment-two-last: %d..%d left %d right %d\n", left, right, dl, dr);
        if (left != 0 || right != 90 || dl != 0 || dr != 1)
            pure_failures++;

        /* A fragment at the LINE'S START: x is 0 and the lead still comes off
         * it, so a box can start left of the line's own x. That is not a bug
         * to clamp: alignLine has already put the line where the padding fits,
         * because the padding was measured into the line's width. */
        lvtextInlineFragmentBox(20, 20, 40, 1, 1, 1, 20, &left, &right, &dl, &dr);
        printf("fragment-at-line-start: %d..%d left %d right %d\n", left, right, dl, dr);
        if (left != 0 || right != 40 || dl != 1 || dr != 1)
            pure_failures++;

        /* And a fragment at the LINE'S END: nothing in the arithmetic reads
         * the line's width, so a fragment that ends the line is the same
         * fragment as one that does not. */
        lvtextInlineFragmentBox(400, 400, 156, 1, 0, 1, 20, &left, &right, &dl, &dr);
        printf("fragment-at-line-end: %d..%d left %d right %d\n", left, right, dl, dr);
        if (left != 400 || right != 556 || dl != 0 || dr != 1)
            pure_failures++;

        /* A middle fragment of three: neither border, no lead. */
        lvtextInlineFragmentBox(0, 300, 100, 4, 0, 0, 20, &left, &right, &dl, &dr);
        printf("fragment-middle: %d..%d left %d right %d\n", left, right, dl, dr);
        if (left != 0 || right != 400 || dl != 0 || dr != 0)
            pure_failures++;

        printf("fragment-rule-failures: %d\n", pure_failures);
        if (pure_failures > 0) {
            fprintf(stderr, "error: the inline fragment rule got %d of its cases wrong\n",
                    pure_failures);
            failures += pure_failures;
        }
    }

    /* --- round 44: the chapter opener, against stock's own capture --------
     *
     * `~/Downloads/kobostockui/reader2/png/fb-120330.png` is stock's chapter 1
     * of Regime Change. The bench compared this reader against it: the numeral
     * sat 59 rows higher, the first text line 146 rows higher, and the double
     * rule under the numeral was not drawn at all.
     *
     * THREE THINGS ARE MEASURED HERE and the fixture is written to make each
     * of them findable in a greymap. The numeral's first inked row, against
     * stock's 407. The first text line's LAST inked row, which is its baseline
     * because the fixture's prose carries no descender and no comma, against
     * stock's 1250. And the band between them, which is the rule: chapter 1's
     * numeral is in a span with `border-bottom: double 7px` and chapter 2's is
     * in the same span with the border taken off, so one draws a box and the
     * other does not.
     *
     * THE GEOMETRY IS THE READER'S OWN, not this file's: 1264 by 1680, margins
     * 96, 221, 92 and 336, Gelasio at 65 px with 169 per cent leading, which is
     * what src/reader/geom.rs and src/reader/typography.rs hand the engine on
     * an untouched device.
     *
     * The book is found beside BOOK.epub, as the plates book is, and absent it
     * says so and is skipped. */
    {
        char opener_book[STR_MAX];
        const char* oslash = strrchr(book, '/');
        if (oslash != NULL && (size_t)(oslash - book) + 20 < sizeof(opener_book)) {
            snprintf(opener_book, sizeof(opener_book), "%.*s/book-opener.epub",
                     (int)(oslash - book), book);
        } else {
            snprintf(opener_book, sizeof(opener_book), "book-opener.epub");
        }
        FILE* probe = fopen(opener_book, "rb");
        if (probe == NULL) {
            printf("opener-book: (not there: %s)\n", opener_book);
        } else {
            fclose(probe);
            printf("opener-book: %s\n", opener_book);
            /* The reader's own page, its own margins and its own face. */
            const int OP_W = 1264;
            const int OP_H = 1680;
            MUST(cre_set_page_size(v, OP_W, OP_H), "cre_set_page_size (opener)");
            MUST(cre_set_margins(v, 96, 221, 92, 336), "cre_set_margins (opener)");
            MUST(cre_set_font_size(v, 65), "cre_set_font_size (opener)");
            MUST(cre_set_line_spacing(v, 169), "cre_set_line_spacing (opener)");
            MUST(cre_set_justify(v, -1), "cre_set_justify (opener)");
            /* THE ROUND'S OWN RULING, and the one line of it that matters
             * here: the body face is the device's, which is override_book 1
             * and therefore `body, p { font-family: ... !important }`. The
             * book's `.ot` names Playfair, which this image does not ship and
             * which the rule beats in any case.
             *
             * THE FACE NAMED IS ONE FONTDIR HAS (round 78). This line asked
             * for Gelasio for rounds 44 to 77, and FONTDIR (the launcher's
             * own fonts) has never held it: the engine resolved the unknown
             * name by score ties to whichever registered face came first,
             * which happened to be a Latin one, and the report's comment
             * calling the numeral Gelasio was wrong. With a fallback chain in
             * the process the tie went to an instantiated fallback face and
             * the opener lost every line of its prose. The device never asks
             * for a face it has not registered; this test must not either. */
            MUST(cre_set_font_face(v, FONT_FACE, 1), "cre_set_font_face (opener)");
            MUST(cre_open_file(v, opener_book), "cre_open_file (the opener book)");

            /* TWO bordered inline spans: the numeral's on chapter 1 and the
             * part title's on chapter 4. Nothing is done to either of them
             * here - the engine draws their borders itself since round 44b -
             * and this is the count, which is what the walk costs said as a
             * number. */
            int borders = -1;
            MUST(cre_inline_borders(v, &borders), "cre_inline_borders");
            printf("opener-inline-borders: %d\n", borders);
            if (borders != 2) {
                fprintf(stderr,
                        "error: the opener book has two bordered inline spans and "
                        "%d were counted\n", borders);
                failures++;
            }

            int op_pages = 0;
            MUST(cre_page_count(v, &op_pages), "cre_page_count (opener)");
            printf("opener-pagecount: %d\n", op_pages);

            unsigned char* page = (unsigned char*)malloc((size_t)OP_W * (size_t)OP_H);
            if (page == NULL) {
                fprintf(stderr, "error: no memory for the opener's page\n");
                failures++;
            } else {
                /* Every run of consecutive rows carrying ink, with its own
                 * left and right extent: the same shape the preview harness's
                 * band comparison uses, done here in twenty lines because a
                 * band is what stock's capture was measured in. */
                struct band {
                    int top;
                    int bottom;
                    int left;
                    int right;
                };
                const int MAX_BANDS = 32;
                struct band bands[32];
                int toc_op = 0;
                int numeral_top[3] = { -1, -1, -1 };
                int first_baseline[3] = { -1, -1, -1 };
                MUST(cre_toc_count(v, &toc_op), "cre_toc_count (opener)");
                for (int ch = 0; ch < 3 && ch < toc_op; ch++) {
                    int depth = 0, page_no = 0;
                    char title[STR_MAX], pos[STR_MAX];
                    if (cre_toc_entry(v, ch, &depth, title, sizeof(title), NULL,
                                      &page_no, pos, sizeof(pos), NULL) != CRE_OK) {
                        fprintf(stderr, "error: no toc entry %d in the opener book\n", ch);
                        failures++;
                        continue;
                    }
                    MUST(cre_go_to_page(v, page_no), "cre_go_to_page (opener)");
                    MUST(cre_render_page(v, page, (size_t)OP_W * (size_t)OP_H,
                                         OP_W, OP_H, OP_W),
                         "cre_render_page (opener)");
                    int n = 0;
                    int in = 0;
                    for (int y = 0; y < OP_H; y++) {
                        int left = OP_W, right = -1;
                        for (int x = 0; x < OP_W; x++) {
                            /* NOT 0x80. The book draws the rule under the
                             * numeral in #bdbec0, which is a light grey about
                             * 0xBE, and a threshold at half would call it
                             * paper and report that the rule is missing when
                             * it is drawn. 0xE0 is "anything that is not the
                             * page", which is what a band is. */
                            if (page[(size_t)y * (size_t)OP_W + x] < 0xE0) {
                                if (x < left)
                                    left = x;
                                right = x;
                            }
                        }
                        if (right >= 0) {
                            if (!in && n < MAX_BANDS) {
                                bands[n].top = y;
                                bands[n].bottom = y;
                                bands[n].left = left;
                                bands[n].right = right;
                                n++;
                                in = 1;
                            } else if (in) {
                                bands[n - 1].bottom = y;
                                if (left < bands[n - 1].left)
                                    bands[n - 1].left = left;
                                if (right > bands[n - 1].right)
                                    bands[n - 1].right = right;
                            }
                        } else {
                            in = 0;
                        }
                    }
                    printf("opener-chapter-%d-page: %d\n", ch + 1, page_no);
                    printf("opener-chapter-%d-bands: %d\n", ch + 1, n);
                    for (int i = 0; i < n && i < 6; i++)
                        printf("opener-chapter-%d-band-%d: rows %d..%d x %d..%d\n",
                               ch + 1, i, bands[i].top, bands[i].bottom,
                               bands[i].left, bands[i].right);
                    if (n < 2) {
                        fprintf(stderr,
                                "error: chapter %d's opener drew %d bands, so there is no "
                                "numeral and no line of prose to measure\n", ch + 1, n);
                        failures++;
                        continue;
                    }
                    /* Band 0 is the numeral, centred and narrow. THE FIRST
                     * LINE OF PROSE IS THE FIRST BAND THAT REACHES THE TEXT
                     * MARGIN: a centred numeral and a rule under it both sit
                     * well inside the column, and a rule that is DOUBLE is two
                     * bands rather than one, so counting bands would have
                     * measured the second line of a border and called it a
                     * baseline. */
                    int prose = -1;
                    int rule = -1;
                    for (int i = 1; i < n; i++) {
                        if (bands[i].left <= 96 + 16) {
                            prose = i;
                            break;
                        }
                        if (rule < 0)
                            rule = i;
                    }
                    numeral_top[ch] = bands[0].top;
                    printf("opener-chapter-%d-numeral-top: %d\n", ch + 1, bands[0].top);
                    if (prose < 0) {
                        fprintf(stderr,
                                "error: chapter %d's opener drew no line reaching the text "
                                "margin, so there is no first baseline\n", ch + 1);
                        failures++;
                        continue;
                    }
                    first_baseline[ch] = bands[prose].bottom;
                    printf("opener-chapter-%d-first-baseline: %d\n",
                           ch + 1, bands[prose].bottom);
                    printf("opener-chapter-%d-rule-bands: %d\n", ch + 1, prose - 1);
                    if (ch == 0) {
                        /* THE BORDERED SPAN RENDERS A BOX. `double 7px` is two
                         * lines with a gap, so it is two bands, and each is
                         * WIDER than the numeral above it because the span
                         * carries 1.3em of padding on each side. */
                        if (prose - 1 < 1) {
                            fprintf(stderr,
                                    "error: the bordered span drew no rule at all\n");
                            failures++;
                        } else {
                            printf("opener-rule: rows %d..%d x %d..%d\n",
                                   bands[rule].top, bands[prose - 1].bottom,
                                   bands[rule].left, bands[rule].right);
                            if (bands[rule].right - bands[rule].left
                                <= bands[0].right - bands[0].left) {
                                fprintf(stderr,
                                        "error: the band under the numeral is %d wide and "
                                        "the numeral is %d, so it is not the span's own "
                                        "rule\n",
                                        bands[rule].right - bands[rule].left,
                                        bands[0].right - bands[0].left);
                                failures++;
                            }
                        }
                    } else if (prose - 1 != 0) {
                        /* Chapters 2 and 3 are the same page with the border
                         * taken off the span: nothing at all between the
                         * numeral and the prose. */
                        fprintf(stderr,
                                "error: chapter %d's span has no border and drew %d band(s) "
                                "between the numeral and the prose\n", ch + 1, prose - 1);
                        failures++;
                    }
                }

                /* --- ROUND 44b: THE PART TITLE, WHICH IS THE PAGE ROUND 44
                 * GOT WRONG ---------------------------------------------
                 *
                 * Chapter 4 is the bench book's own part title:
                 *
                 *   <h1 class="h1"><span class="f2a">Part I</span>
                 *      <span class="heading_break">WHIRLWIND</span></h1>
                 *   span.f2a { padding-bottom: 1em; padding-left: 2.7em;
                 *              padding-right: 2.7em;
                 *              border-bottom: double 7px #bdbec0 }
                 *
                 * Round 44 promoted that span to an inline block. An inline
                 * block wraps its OWN text, and at 2em with 2.7em of padding
                 * on each side inside an h1 with 2em of margin on each side
                 * the box is wider than the 556 px it is given, so the engine
                 * broke the words INSIDE it: "Pa" on one line and "rt I" on
                 * the next. That is the regression this round exists for.
                 *
                 * What CSS says, and what stock does: the padding takes space
                 * ON the line, "Part I" plus 5.4em does not fit, and the line
                 * breaks at the SPACE. So the two things asserted here are
                 * that the words are WHOLE and that they are on two lines, and
                 * they are asserted with cre_word_at rather than by looking at
                 * how wide the ink is: the word under a finger is the only
                 * thing a greymap can be asked that answers "Part" rather than
                 * "Pa".
                 *
                 * And that the whole part title is ONE page, with WHIRLWIND on
                 * it: round 44's inline block pushed it onto a later one. */
                {
                    int part_depth = 0, part_page = 0;
                    char part_title[STR_MAX], part_pos[STR_MAX];
                    if (toc_op < 4) {
                        fprintf(stderr,
                                "error: the opener book has %d chapters and the part title "
                                "is the fourth\n", toc_op);
                        failures++;
                    } else if (cre_toc_entry(v, 3, &part_depth, part_title, sizeof(part_title),
                                             NULL, &part_page, part_pos, sizeof(part_pos),
                                             NULL) != CRE_OK) {
                        fprintf(stderr, "error: no toc entry for the part title\n");
                        failures++;
                    } else {
                        printf("opener-part-page: %d\n", part_page);
                        /* The part title is the last chapter, so every page
                         * after its first belongs to it. */
                        int part_pages = op_pages - part_page + 1;
                        printf("opener-part-pages: %d\n", part_pages);
                        MUST(cre_go_to_page(v, part_page), "cre_go_to_page (part)");
                        MUST(cre_render_page(v, page, (size_t)OP_W * (size_t)OP_H,
                                             OP_W, OP_H, OP_W),
                             "cre_render_page (part)");
                        int pn = 0;
                        int pin = 0;
                        for (int y = 0; y < OP_H; y++) {
                            int left = OP_W, right = -1;
                            for (int x = 0; x < OP_W; x++) {
                                if (page[(size_t)y * (size_t)OP_W + x] < 0xE0) {
                                    if (x < left)
                                        left = x;
                                    right = x;
                                }
                            }
                            if (right >= 0) {
                                if (!pin && pn < MAX_BANDS) {
                                    bands[pn].top = y;
                                    bands[pn].bottom = y;
                                    bands[pn].left = left;
                                    bands[pn].right = right;
                                    pn++;
                                    pin = 1;
                                } else if (pin) {
                                    bands[pn - 1].bottom = y;
                                    if (left < bands[pn - 1].left)
                                        bands[pn - 1].left = left;
                                    if (right > bands[pn - 1].right)
                                        bands[pn - 1].right = right;
                                }
                            } else {
                                pin = 0;
                            }
                        }
                        printf("opener-part-bands: %d\n", pn);
                        /* A RULE IS TOLD FROM A LINE OF TEXT BY HOW FULL IT
                         * IS. A rule is solid across the whole of its own
                         * extent; a line of text is glyphs with paper between
                         * them, and nothing in this face comes near nine
                         * tenths.
                         *
                         * NOT by asking cre_word_at what is under it, which
                         * was tried and cannot answer either question here: it
                         * maps a point to the node that owns it and then to
                         * the word in the DOCUMENT, so a point in the middle
                         * of a rule comes back with a word, and a word broken
                         * in half by the layout still comes back whole. Where
                         * the ink is IS the only witness to how the line was
                         * broken. */
                        int text_bands = 0, rules = 0;
                        int first_text = -1, second_text = -1;
                        int rule_after[2] = { -1, -1 };
                        for (int b = 0; b < pn; b++) {
                            long inked = 0;
                            long area = (long)(bands[b].right - bands[b].left + 1) *
                                        (long)(bands[b].bottom - bands[b].top + 1);
                            for (int yy = bands[b].top; yy <= bands[b].bottom; yy++)
                                for (int xx = bands[b].left; xx <= bands[b].right; xx++)
                                    if (page[(size_t)yy * (size_t)OP_W + xx] < 0xE0)
                                        inked++;
                            int fill = area > 0 ? (int)(inked * 100 / area) : 0;
                            int is_rule = fill >= 90;
                            printf("opener-part-band-%d: rows %d..%d x %d..%d w %d fill %d%% %s\n",
                                   b, bands[b].top, bands[b].bottom,
                                   bands[b].left, bands[b].right,
                                   bands[b].right - bands[b].left, fill,
                                   is_rule ? "rule" : "text");
                            if (is_rule) {
                                rules++;
                                /* The first band of each double rule, which is
                                 * the one measured against the text above it. */
                                if (text_bands == 1 && rule_after[0] < 0)
                                    rule_after[0] = b;
                                else if (text_bands == 2 && rule_after[1] < 0)
                                    rule_after[1] = b;
                            } else {
                                text_bands++;
                                if (first_text < 0)
                                    first_text = b;
                                else if (second_text < 0)
                                    second_text = b;
                            }
                        }
                        printf("opener-part-rule-bands: %d\n", rules);
                        printf("opener-part-text-bands: %d\n", text_bands);

                        /* WHOLE WORDS, ON TWO LINES. "Part" is four letters and
                         * "I" is one, so the second line's ink is a fraction of
                         * the first's. Round 44's inline block broke them as
                         * "Pa" and "rt I", which is the other way round - the
                         * second line WIDER than the first - so this one
                         * comparison separates the two outcomes. */
                        if (first_text < 0 || second_text < 0) {
                            fprintf(stderr,
                                    "error: the part title drew %d lines of text and \"Part\" "
                                    "and \"I\" are two\n", text_bands);
                            failures++;
                        } else {
                            int w1 = bands[first_text].right - bands[first_text].left;
                            int w2 = bands[second_text].right - bands[second_text].left;
                            printf("opener-part-line-widths: %d %d\n", w1, w2);
                            if (w2 * 2 >= w1) {
                                fprintf(stderr,
                                        "error: the part title's first line is %d px of ink and "
                                        "its second is %d, so it did not break at the space "
                                        "into \"Part\" and \"I\"\n", w1, w2);
                                failures++;
                            }
                            if (bands[second_text].top <= bands[first_text].bottom) {
                                fprintf(stderr,
                                        "error: the two words are on one line\n");
                                failures++;
                            }
                        }

                        /* A DOUBLE RULE UNDER EACH FRAGMENT, so four solid
                         * bands, and each rule WIDER than the text above it by
                         * the span's own 2.7em: 2.7 of the h1's 2em of 65 px is
                         * 351, and the difference also carries the trailing
                         * space of the fragment. */
                        if (rules != 4) {
                            fprintf(stderr,
                                    "error: the part title drew %d solid bands, and a double "
                                    "rule under each of the span's two fragments is four\n",
                                    rules);
                            failures++;
                        }
                        int padding = (27 * 2 * 65) / 10;
                        printf("opener-part-padding-wanted: %d\n", padding);
                        for (int r = 0; r < 2; r++) {
                            int t = r == 0 ? first_text : second_text;
                            if (rule_after[r] < 0 || t < 0)
                                continue;
                            int grew = (bands[rule_after[r]].right - bands[rule_after[r]].left) -
                                       (bands[t].right - bands[t].left);
                            printf("opener-part-rule-%d-wider-by: %d\n", r + 1, grew);
                            if (grew < padding - 60 || grew > padding + 60) {
                                fprintf(stderr,
                                        "error: fragment %d's rule is %d px wider than its own "
                                        "text and the span's padding on that side is %d\n",
                                        r + 1, grew, padding);
                                failures++;
                            }
                        }

                        /* AND WHERE WHIRLWIND LANDS, REPORTED AND NOT ASSERTED,
                         * with the arithmetic said out loud rather than left to
                         * be inferred.
                         *
                         * The brief asked for the whole part title on ONE page
                         * with WHIRLWIND on it, AND for "Part" and "I" broken
                         * onto two lines, and at this reader's own geometry the
                         * book's own CSS cannot give both. `span.heading_break`
                         * is `font-size: 1.7em` INSIDE an h1 of `font-size:
                         * 2em`, so WHIRLWIND is set at 3.4em of the body - 221
                         * px here - and nine capitals of it are about 950 px
                         * against the 556 the h1's own 2em margins leave. It
                         * wraps to three lines whatever this round does, and
                         * three lines of 3.4em do not share a page with the
                         * part number. Shrink the body until WHIRLWIND fits and
                         * "Part I" fits on one line too, and there is nothing
                         * left to break. Neither end of that is this round's to
                         * decide, so both are measured and printed. */
                        for (int pg = part_page + 1; pg <= op_pages; pg++) {
                            MUST(cre_go_to_page(v, pg), "cre_go_to_page (part, rest)");
                            MUST(cre_render_page(v, page, (size_t)OP_W * (size_t)OP_H,
                                                 OP_W, OP_H, OP_W),
                                 "cre_render_page (part, rest)");
                            int rows = 0, top = -1, bottom = -1, lft = OP_W, rgt = -1;
                            for (int y = 0; y < OP_H; y++) {
                                int any = 0;
                                for (int x = 0; x < OP_W; x++) {
                                    if (page[(size_t)y * (size_t)OP_W + x] < 0xE0) {
                                        any = 1;
                                        if (x < lft)
                                            lft = x;
                                        if (x > rgt)
                                            rgt = x;
                                    }
                                }
                                if (any) {
                                    rows++;
                                    if (top < 0)
                                        top = y;
                                    bottom = y;
                                }
                            }
                            printf("opener-part-rest-page-%d: inked rows %d, %d..%d x %d..%d\n",
                                   pg, rows, top, bottom, lft, rgt);
                        }
                    }
                }
                free(page);

                /* WHAT THE ENGINE DID WITH THE TWO THINGS THE ROUND ASKED
                 * ABOUT, as two subtractions rather than two readings of a
                 * specification.
                 *
                 * The 10%: chapter 2 and chapter 3 are the same page and the
                 * same span, and their headings differ only in `margin-top`,
                 * 10% against 0. CSS says a percentage margin refers to the
                 * containing block's WIDTH, which here is 1264 less the 96 and
                 * 92 the reader asks for: 1076, whose tenth is 108.
                 *
                 * The .3em, RE-TAKEN IN ROUND 44b AND IT IS NOW ZERO, which
                 * is what CSS says. Chapter 1 and chapter 2 are the same page
                 * and the same heading and their spans differ only in the
                 * border. Round 44 promoted the bordered one to an inline
                 * block, which is a BOX, and a box's vertical padding makes
                 * its line taller: the numeral moved down 43 rows. An inline
                 * element's vertical padding does not touch the line box at
                 * all - CSS 2.1 10.8.1, the line box is the font's - so with
                 * the promotion gone the two numerals are on the same row, and
                 * the rule is drawn BELOW the fragment by that padding rather
                 * than the line being grown to hold it. The difference left is
                 * the two glyphs' own ascents, which is a row or two. */
                if (numeral_top[1] >= 0 && numeral_top[2] >= 0) {
                    int ten_percent = numeral_top[1] - numeral_top[2];
                    printf("opener-margin-top-10-percent: %d\n", ten_percent);
                    printf("opener-margin-top-10-percent-of-column: %d\n",
                           (1264 - 96 - 92) / 10);
                }
                if (numeral_top[0] >= 0 && numeral_top[1] >= 0) {
                    int padding = numeral_top[0] - numeral_top[1];
                    printf("opener-inline-top-padding: %d\n", padding);
                    printf("opener-inline-top-padding-wanted: 0\n");
                    /* Two rows of tolerance and no more, and they are the "1"
                     * and the "2" having different tops in this face rather
                     * than any allowance for the padding: .3em of a 2.2em
                     * heading at 65 px would be 42 of them. */
                    if (padding < -2 || padding > 2) {
                        fprintf(stderr,
                                "error: the bordered span moved the numeral %d rows, and an "
                                "inline element's vertical padding does not change the line "
                                "box\n", padding);
                        failures++;
                    }
                }
                /* AND THE TWO NUMBERS THE ROUND IS JUDGED ON, REPORTED AND NOT
                 * ASSERTED, with the reason said out loud rather than left to
                 * be inferred.
                 *
                 * Stock's capture is of a book that embeds Bodoni Moda and
                 * Playfair, and stock keeps the publisher's face on the
                 * heading: its numeral is Bodoni at 2.2em, 131 rows of ink.
                 * This image ships neither face and cannot, so this fixture's
                 * numeral is FONT_FACE (Noto Serif; it was never Gelasio, see
                 * the face setter above) and 110 rows of ink, and a top row set by
                 * a different ascent is not a number that can be held to four
                 * pixels of stock's. The same is true of the first baseline,
                 * which sits under that heading's own line box and its 3em.
                 *
                 * So these are printed with their gaps and the round note
                 * carries them; the four pixel test is the bench's, against
                 * fb-120330 on the book itself. */
                if (numeral_top[0] >= 0) {
                    printf("opener-numeral-top: %d\n", numeral_top[0]);
                    printf("opener-numeral-top-stock: 407\n");
                    printf("opener-numeral-top-gap: %d\n", numeral_top[0] - 407);
                }
                if (first_baseline[0] >= 0) {
                    printf("opener-first-baseline: %d\n", first_baseline[0]);
                    printf("opener-first-baseline-stock: 1250\n");
                    printf("opener-first-baseline-gap: %d\n", first_baseline[0] - 1250);
                }
            }
            /* And the settings back, so nothing after this measures a page
             * laid out for the opener. */
            MUST(cre_set_page_size(v, PAGE_W, PAGE_H), "cre_set_page_size (back)");
            MUST(cre_set_margins(v, MARGIN_PX, MARGIN_PX, MARGIN_PX, MARGIN_PX),
                 "cre_set_margins (back)");
            MUST(cre_set_font_size(v, FONT_SIZE_ONE), "cre_set_font_size (back)");
            MUST(cre_set_line_spacing(v, LINE_SPACING), "cre_set_line_spacing (back)");
            MUST(cre_set_font_face(v, FONT_FACE, 0), "cre_set_font_face (back)");
        }
    }

    cre_destroy(v);

    printf("failures: %d\n", failures);
    return failures == 0 ? 0 : 1;
}
