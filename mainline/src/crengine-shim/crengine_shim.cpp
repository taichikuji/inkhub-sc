/*
 * crengine_shim.cpp - the flat C interface over crengine-ng's LVDocView.
 *
 * Part of libra2-linux. Copyright (C) 2026 Justinian Boghici.
 * SPDX-License-Identifier: GPL-2.0-or-later
 *
 * Read crengine_shim.h first: it states the contract. This file keeps it.
 *
 * THREE THINGS THAT DECIDE THE SHAPE OF THIS FILE.
 *
 * 1. The engine's font manager and its hyphenation dictionary list are process
 *    globals, one set for the whole program. So cre_set_font_dir and
 *    cre_set_data_dir touch globals, guarded here so a second call with the
 *    same path costs nothing, and the font manager is brought up on the first
 *    cre_create and taken down when the last view goes.
 *
 * 2. LVDocView's constructor calls fontMan->GetFont() and, unless told not to,
 *    builds a welcome document. Neither is wanted before a font directory has
 *    been named, so no LVDocView exists until cre_open_file. Everything set
 *    before then is remembered on the handle and applied to the view as it is
 *    built; everything set after is applied to the live view and re-rendered.
 *    That is why every setter works in either order.
 *
 * 3. Nothing may cross the boundary as an exception, so every function body is
 *    wrapped. crengine's own hard failures go through crFatalError rather than
 *    throwing, which this cannot catch and does not pretend to.
 */

#include <ldomdoccache.h>
#include <ldomdocument.h>
#include <ldomnode.h>
#include <ldomnodecallback.h>
#include <ldomword.h>
#include <ldomxpointer.h>
#include <ldomxpointerex.h>
#include <ldomxrange.h>
#include <lvdocview.h>
#include <lvdocviewprops.h>
#include <lvfntman.h>
#include <lvgraydrawbuf.h>
#include <lvcolordrawbuf.h>
#include <memory>
#include <chrono>
#include "jpeg_scaled.h"
#include <lvimagesource.h>
#include <lvimg.h>
#include <lvimg/lvimagedecodercallback.h>
#include <lvdrawbuf/lvimagescaleddrawcallback.h>
#include <vector>
#include <lvarray.h>
#include <lvptrvec.h>
#include <lvrend.h>
#include <lvcontaineriteminfo.h>
#include <lvstreamutils.h>
#include <lvtinynodecollection.h>
#include <lvpagemap.h>
#include <lvtocitem.h>
#include <crhyphman.h>
/* fb2def.h is what names the elements and attributes by symbol: el_body,
 * el_sup, attr_type, attr_class. Reader round 12's link walk asks about all
 * four, and the header is not pulled in by any of the others above. */
#include <fb2def.h>
#include <crlog.h>
#include <crengine-ng-config.h>

#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <string>

#include "crengine_shim.h"

#define CRE_ERR_TEXT_MAX 512

/* ------------------------------------------------------------------------ *
 * the handle
 * ------------------------------------------------------------------------ */

struct cre_view
{
    LVDocView* doc;
    LVPtrVector<LVTocItem, false> toc_snapshot;
    bool toc_snapshot_ready = false;

    int width;
    int height;
    int dpi;

    lString8 font_face;
    /* Reader round 6: whether that face is a CHOICE or only a fallback.
     * 0 means the face is what the book falls back to where it names none,
     * which is what Publisher Default is; 1 means the reader picked it and it
     * beats the book's own font-family. See build_stylesheet. */
    int face_override;
    int font_size;
    int line_spacing;
    int margin_left;
    int margin_top;
    int margin_right;
    int margin_bottom;
    int justify;
    int embedded_styles;
    /* Reader round 5's two, and both are -1 until they are asked for, because
     * -1 is what "the reader has never touched this control" means all the way
     * up to the Aa panel: an untouched control leaves the engine at its own
     * value rather than at ours. */
    int font_weight;
    int font_gamma;
    lString32 hyph_lang;
    lString32 data_dir;
    lString8 base_css;
    /* Round 44b: how many inline elements in this book carry a border, so the
     * price of the walk is a number a caller can read rather than a claim in a
     * comment. Round 44 promoted each of them to an inline block and this
     * counts them; the engine itself draws them now. */
    int inline_borders;
    /* Round 58c: whether the document this view opens may have a cache file of
     * its own. 1 for every view but the second one over a book that is already
     * open. See cre_set_document_cache in the header. */
    int doc_cache_allowed;

    char err[CRE_ERR_TEXT_MAX];
};

/* ------------------------------------------------------------------------ *
 * process wide state
 * ------------------------------------------------------------------------ */

static int g_views = 0;
static lString32 g_font_dir;
static lString32 g_hyph_dir;
/* Round 38's two, and they are here with the font directory for the same
 * reason: ldomDocCache is one static in the engine, so the directory and the
 * budget are the process's and not the view's. They are kept so that a second
 * call with the same pair costs nothing, which matters because the reader
 * makes the call on every start and a re-init would throw away the index the
 * engine has just read. A budget of 0 means the cache has never been turned
 * on in this process. */
static lString32 g_cache_dir;
static int g_cache_mb = 0;
static char g_err[CRE_ERR_TEXT_MAX] = "";

static int record(cre_view* v, int code, const char* fmt, ...) {
    char* dst = v ? v->err : g_err;
    va_list ap;
    va_start(ap, fmt);
    vsnprintf(dst, CRE_ERR_TEXT_MAX, fmt, ap);
    va_end(ap);
    return code;
}

static void clear_error(cre_view* v) {
    if (v)
        v->err[0] = 0;
    else
        g_err[0] = 0;
}

/* Copies a UTF-8 string out to a caller buffer under the header's rule: on a
 * short buffer write nothing, say how much was needed, and return
 * CRE_ERR_RANGE. */
static int put_str(cre_view* v, const lString8& s, char* buf, size_t len, size_t* needed) {
    size_t want = (size_t)s.length() + 1;
    if (needed)
        *needed = want;
    if (!buf)
        return record(v, CRE_ERR_ARG, "no output buffer given");
    if (len < want)
        return record(v, CRE_ERR_RANGE, "buffer is %lu bytes, %lu are needed",
                      (unsigned long)len, (unsigned long)want);
    memcpy(buf, s.c_str(), want);
    return CRE_OK;
}

static int put_str32(cre_view* v, const lString32& s, char* buf, size_t len, size_t* needed) {
    return put_str(v, UnicodeToUtf8(s), buf, len, needed);
}

/* ------------------------------------------------------------------------ *
 * settings, applied to a live view
 * ------------------------------------------------------------------------ */

/* The format stylesheet supplies defaults; publisher CSS remains authoritative
 * until a user explicitly chooses an override. Nickel parity is not policy.
 *
 * A named user-selected face appends a body/paragraph font-family rule.
 * An untouched control or Publisher Default uses setDefaultFontFace only as
 * fallback and appends nothing. Explicit alignment changes apply to ordinary
 * prose, excluding headers, tables and verse through :-libra-prose.
 *
 * crengine's higher_importance user sheet makes these explicit !important
 * choices win over publisher declarations. It must never be used merely to
 * reproduce the typography of another reading system. */
static lString8 build_stylesheet(cre_view* v) {
    // Keep the root's ordinary pagination default explicit. Besides being a
    // no-op default, this versions the stylesheet/cache for the engine's new
    // pre-cascade semantic-list pagination defaults (patch 0036).
    lString8 css("html { page-break-inside: auto; }\n");
    css << v->base_css;
    if (v->face_override && !v->font_face.empty()) {
        /* A family name goes into a CSS string, so the two characters a CSS
         * string cannot carry raw are dropped rather than escaped: a font
         * family with a quote or a backslash in its name does not exist, and a
         * stylesheet that would not parse is worse than a name a character
         * short. */
        lString8 name;
        for (int i = 0; i < v->font_face.length(); i++) {
            char c = v->font_face[i];
            if (c != '"' && c != '\\')
                name << c;
        }
        css << "\nbody, p { font-family: \"" << name << "\" !important; }\n";
    }
    if (v->justify >= 0)
        css << (v->justify
                    ? "\nbody, p:-libra-prose, li:-libra-prose { text-align: justify !important; }\n"
                    : "\nbody, p:-libra-prose, li:-libra-prose { text-align: left !important; }\n");
    return css;
}

/* Does this style carry a border on any side?
 *
 * The style AND the width, because either alone is not a border: crengine
 * leaves `border-style` at none and every `border-width` unspecified on a
 * fresh style, and a declaration that sets only one of the two draws nothing.
 */
static bool has_border(const css_style_ref_t& style) {
    const css_border_style_type_t sides[4] = {
        style->border_style_top,
        style->border_style_right,
        style->border_style_bottom,
        style->border_style_left,
    };
    for (int i = 0; i < 4; i++) {
        if (sides[i] == css_border_none)
            continue;
        const css_length_t& w = style->border_width[i];
        if (w.type != css_val_unspecified && w.value > 0)
            return true;
    }
    return false;
}

/* ROUND 44b: HOW MANY INLINE SPANS IN THIS BOOK CARRY A BORDER.
 *
 * A COUNT AND NOTHING ELSE. Round 44 walked the DOM here and wrote
 * `display: inline-block` onto every such span, because the engine drew no
 * inline border at all. An inline block wraps its OWN text, so a span wider
 * than the line - the part title of Regime Change is `Part I` at 2em with
 * 2.7em of padding each side inside an h1 with 2em margins, which does not fit
 * the 556 px it is given - had its WORDS broken, mid-word: "Pa" on one line and
 * "rt I" on the next. That was the regression, and the promotion is gone.
 *
 * The engine draws inline borders now, and lays inline padding out on the line
 * the way CSS says: `mainline/src/crengine-shim/patches`, applied to the pinned
 * crengine-ng checkout by scripts/in-container/build-crengine.sh. So nothing
 * here has to change a book's styles, and no book gets a second pagination.
 *
 * The count stays because it is the one number that says which books this
 * costs anything at all: `cre_inline_borders` reports it and the log line and
 * the headless test read it. One walk of the DOM per open, no writes, no
 * re-style. */
static int count_inline_borders(ldomNode* node) {
    if (node == NULL || !node->isElement())
        return 0;
    int found = 0;
    css_style_ref_t style = node->getStyle();
    if (!style.isNull() && style->display == css_d_inline && has_border(style))
        found++;
    int n = node->getChildCount();
    for (int i = 0; i < n; i++)
        found += count_inline_borders(node->getChildNode(i));
    return found;
}

static void apply_settings(cre_view* v) {
    LVDocView* d = v->doc;
    if (!d)
        return;
    d->setViewMode(DVM_PAGES, 1);
    /* No header and no footer. The page area is the whole buffer: the reader
     * draws its own chrome in Slint, which is the point of option (c). */
    d->setPageHeaderInfo(0);
    d->setShowCover(false);
    if (!v->font_face.empty())
        d->setDefaultFontFace(v->font_face);
    if (v->font_size > 0)
        d->setFontSize(v->font_size);
    if (v->line_spacing > 0)
        d->setDefaultInterlineSpace(v->line_spacing);
    if (v->margin_left >= 0) {
        lvRect m(v->margin_left, v->margin_top, v->margin_right, v->margin_bottom);
        d->setPageMargins(m);
    }
    d->setStyleSheet(build_stylesheet(v));
    /* The two process-wide ones. They are applied here as well as in their own
     * setters because a caller may set them before any document exists, and
     * because the font manager is torn down with the last view, so a second
     * run in the same process starts from the engine's own again. */
    if (v->font_weight > 0)
        LVRendSetBaseFontWeight(v->font_weight);
    if (v->font_gamma > 0 && fontMan)
        fontMan->SetGamma((double)v->font_gamma / 100.0);
    if (d->getDocument() && v->embedded_styles >= 0)
        d->getDocument()->setDocFlag(DOC_FLAG_ENABLE_INTERNAL_STYLES,
                                     v->embedded_styles != 0);
    /* ROUND 57: IN-PAGE FOOTNOTES OFF, AND IT IS A POLICY RATHER THAN A
     * SETTING.
     *
     * crengine-ng's own epub.css marks a note block `-cr-hint: footnote-inpage`
     * and DOC_FLAG_ENABLE_FOOTNOTES, whose default is ON, turns that hint into
     * a hairline and a copy of the note drawn at the foot of every page that
     * links to it. Round 12 measured the fixture whose notes are a page away
     * from their references and found nothing moved (`inpage-footnote-on-page-1:
     * no`), which is true of that fixture and not of the construct: a book that
     * puts `<aside epub:type="footnote">` straight after the paragraph, which is
     * what EPUB 3 asks a publisher to do, has the note on the same page as its
     * reference and the engine draws it TWICE - once where the book put it and
     * once under the rule. Measured on the round's own fixture, chapter 6.
     *
     * Stock draws neither the rule nor the second copy: a Kobo page is the
     * book's own flow, and a note is read by tapping its marker, which is
     * round 11's card and is unaffected by this flag. So the reader turns the
     * hint off for every book and the note is drawn exactly where its publisher
     * put it.
     *
     * It is not a `cre_set_*` because there is nothing for a reader to choose:
     * an in-page footnote is not a control stock has. */
    if (d->getDocument())
        d->getDocument()->setDocFlag(DOC_FLAG_ENABLE_FOOTNOTES, false);
    if (v->width > 0 && v->height > 0)
        d->Resize(v->width, v->height);
    d->requestRender();
}

/* ------------------------------------------------------------------------ *
 * lifecycle
 * ------------------------------------------------------------------------ */

int cre_engine_version(char* buf, size_t len, size_t* needed) {
    clear_error(NULL);
    return put_str(NULL, lString8(CRE_NG_VERSION), buf, len, needed);
}

int cre_create(cre_view** out) {
    clear_error(NULL);
    if (!out)
        return record(NULL, CRE_ERR_ARG, "cre_create needs somewhere to put the view");
    *out = NULL;
    try {
        /* No system font enumeration: Fontconfig is compiled out and the
         * device has no font database to enumerate anyway. */
        if (!InitFontManager(lString8::empty_str, false))
            return record(NULL, CRE_ERR_INTERNAL, "the font manager would not start");

        cre_view* v = new cre_view();
        v->doc = NULL;
        v->width = 0;
        v->height = 0;
        v->dpi = 0;
        v->face_override = 0;
        v->font_size = 0;
        v->line_spacing = 0;
        v->margin_left = -1;
        v->margin_top = -1;
        v->margin_right = -1;
        v->margin_bottom = -1;
        v->justify = -1;
        v->embedded_styles = -1;
        v->font_weight = -1;
        v->font_gamma = -1;
        v->inline_borders = 0;
        v->doc_cache_allowed = 1;
        v->err[0] = 0;
        g_views++;
        *out = v;
        return CRE_OK;
    } catch (...) {
        return record(NULL, CRE_ERR_INTERNAL, "cre_create threw");
    }
}

void cre_destroy(cre_view* v) {
    if (!v)
        return;
    try {
        delete v->doc;
        delete v;
        if (--g_views == 0) {
            HyphMan::uninit();
            ShutdownFontManager();
            /* AFTER the document above, and the order is load bearing:
             * ~ldomDocument flushes whatever is still unwritten of its cache
             * file, and a cache manager closed first would have nowhere to
             * flush it to. */
            ldomDocCache::close();
            g_font_dir.clear();
            g_hyph_dir.clear();
            g_cache_dir.clear();
            g_cache_mb = 0;
        }
    } catch (...) {
        /* Nothing useful to say and nowhere to say it: the handle is gone. */
    }
}

/* ------------------------------------------------------------------------ *
 * geometry
 * ------------------------------------------------------------------------ */

int cre_set_page_size(cre_view* v, int width_px, int height_px) {
    if (!v)
        return record(NULL, CRE_ERR_ARG, "no view");
    clear_error(v);
    if (width_px <= 0 || height_px <= 0)
        return record(v, CRE_ERR_ARG, "page size %dx%d is not a page", width_px, height_px);
    try {
        v->width = width_px;
        v->height = height_px;
        if (v->doc)
            v->doc->Resize(width_px, height_px);
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_page_size threw");
    }
}

int cre_set_dpi(cre_view* v, int dpi) {
    if (!v)
        return record(NULL, CRE_ERR_ARG, "no view");
    clear_error(v);
    if (dpi <= 0)
        return record(v, CRE_ERR_ARG, "dpi %d is not a dpi", dpi);
    try {
        v->dpi = dpi;
        /* gRenderDPI is what turns CSS mm, pt and in into pixels. Font sizes
         * stay in pixels and are NOT scaled by it: the reader asks for the
         * size it wants, in the units the panel has. */
        gRenderDPI = dpi;
        gRenderScaleFontWithDPI = false;
        if (v->doc)
            v->doc->requestRender();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_dpi threw");
    }
}

/* ------------------------------------------------------------------------ *
 * where the engine reads from
 * ------------------------------------------------------------------------ */

static bool has_font_suffix(lString32 name) {
    name.lowercase();
    return name.endsWith(".ttf") || name.endsWith(".ttc") || name.endsWith(".otf") ||
           name.endsWith(".pfa") || name.endsWith(".pfb");
}

/* Register every font file directly inside one directory, and say how many
 * took. `base` must already end in a separator.
 *
 * ONE LEVEL AND NOT A RECURSION, which is reader round 10's whole change here.
 * The six reading faces ship one directory per family under
 * /usr/share/fonts/reader/, so the reader hands over the root and this walks
 * the families under it. A full recursion was not wanted: a font tree with a
 * deep directory in it - KOReader's, which this reader also reads - would then
 * register hundreds of faces the Aa panel cannot name, and the cost of that is
 * paid at every open. */
static int register_fonts_in(lString32 base, LVContainerRef c) {
    int loaded = 0;
    for (int i = 0; i < c->GetObjectCount(); i++) {
        const LVContainerItemInfo* item = c->GetObjectInfo(i);
        if (item->IsContainer())
            continue;
        if (!has_font_suffix(item->GetName()))
            continue;
        lString8 full = UnicodeToLocal(base + item->GetName());
        if (fontMan->RegisterFont(full))
            loaded++;
    }
    return loaded;
}

/* THE CHOSEN FACE WINS THE TIES (round 78).
 *
 * A book whose CSS names a face this device does not carry is resolved by
 * score: the typeface component is nought for every candidate, FreeType
 * cannot tell a family so that component ties too, and the engine then
 * prefers whichever font is already instantiated at that size. Before the
 * fallback chain existed the only instance at body size was the body face,
 * so the tie went the right way by luck. With a chain, a Hebrew or Symbols
 * face instantiated for one missing glyph is a candidate at that size, and
 * a face with no Latin in it winning "BodoniModa-SemiB" draws nothing: the
 * headless test's opener book lost every line of prose that way.
 *
 * This is what crengine's preferred-font bias is for, and what KOReader
 * sets from its side. The score is bias + size*100 + weight*5 + italic*5 +
 * features*1000 + family*100 + typeface*1000, each component at most 256:
 * 30000 beats any family or instance advantage and loses to a real typeface
 * match (256000), so a face the book does have is still the book's. */
static const int PREFERRED_FACE_BIAS = 30000;

static void prefer_face(const lString8& face) {
    if (face.empty())
        return;
    /* A face that is not registered biases nothing, and clearing the
     * others' bias for it would leave every tie to chance again; the last
     * registered face that was asked for keeps the bias instead. The reader
     * only ever asks for a face it has walked (libra2-reader/src/fonts.rs),
     * so on the device this branch is the guard and not the path. */
    fontMan->SetAsPreferredFontWithBias(face, PREFERRED_FACE_BIAS, false);
}

static bool face_in(const lString32Collection& list, const lString32& face) {
    for (int i = 0; i < list.length(); i++)
        if (list[i] == face)
            return true;
    return false;
}

/* Put every face registered since `before` on the engine's fallback chain,
 * serif faces first, after whatever the chain already holds (round 78).
 *
 * SERIF FIRST because five of the six reading faces are serifs and the chain
 * is consulted in order: a Hebrew word in a Literata paragraph should come
 * out of Noto Serif Hebrew rather than Noto Sans Hebrew. The one sans body
 * face (Cabin) pays a little, and a per-body ordering would mean rebuilding
 * the chain on every face change for a distinction most readers will not
 * see. */
static void chain_fallback(const lString32Collection& before) {
    lString32Collection after;
    fontMan->getFaceList(after);
    lString8 chain = fontMan->GetFallbackFontFaces();
    for (int pass = 0; pass < 2; pass++) {
        for (int i = 0; i < after.length(); i++) {
            const lString32& face = after[i];
            if (face_in(before, face))
                continue;
            bool serif = face.pos(lString32("Serif"), 0) >= 0;
            if ((pass == 0) != serif)
                continue;
            if (!chain.empty())
                chain << ";";
            chain << UnicodeToUtf8(face);
        }
    }
    if (chain.empty())
        return;
    fontMan->SetFallbackFontFaces(chain);
}

/* Script and Math faces do not cover ordinary text's whole character set.
 * The owner's Georgia collection lacks thirds, superscript five and subscript
 * one; the shipped Gelasio carries them. Keep that registered reading serif
 * at the front of the glyph fallback chain, without changing the body face.
 * Do not register another font or guess a family that is absent. */
static void ensure_text_fallback() {
    lString32Collection faces;
    fontMan->getFaceList(faces);
    if (!face_in(faces, lString32("Gelasio")))
        return;
    std::string previous = fontMan->GetFallbackFontFaces().c_str();
    std::string chain = "Gelasio";
    size_t at = 0;
    while (at < previous.size()) {
        size_t end = previous.find(';', at);
        if (end == std::string::npos)
            end = previous.size();
        std::string face = previous.substr(at, end - at);
        size_t first = face.find_first_not_of(" \t");
        size_t last = face.find_last_not_of(" \t");
        if (first != std::string::npos) {
            face = face.substr(first, last - first + 1);
            if (face != "Gelasio")
                chain += "; " + face;
        }
        at = end + 1;
    }
    if (chain != previous)
        fontMan->SetFallbackFontFaces(lString8(chain.c_str()));
}

int cre_fallback_faces(cre_view* v, char* buf, size_t len, size_t* needed) {
    if (!v)
        return record(NULL, CRE_ERR_ARG, "no view");
    clear_error(v);
    try {
        return put_str(v, fontMan->GetFallbackFontFaces(), buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_fallback_faces threw");
    }
}

int cre_set_font_dir(cre_view* v, const char* path) {
    if (!v)
        return record(NULL, CRE_ERR_ARG, "no view");
    clear_error(v);
    if (!path || !*path)
        return record(v, CRE_ERR_ARG, "no font directory given");
    try {
        lString32 dir = Utf8ToUnicode(lString8(path));
        if (dir == g_font_dir)
            return CRE_OK;
        if (!LVDirectoryExists(dir))
            return record(v, CRE_ERR_IO, "no such font directory: %s", path);

        LVContainerRef c = LVOpenDirectory(dir.c_str());
        if (c.isNull())
            return record(v, CRE_ERR_IO, "could not read the font directory: %s", path);

        lString32 base = dir;
        if (!base.empty() && base[base.length() - 1] != PATH_SEPARATOR_CHAR)
            base << PATH_SEPARATOR_CHAR;

        int loaded = register_fonts_in(base, c);

        /* AND ONE LEVEL DOWN. The immediate subdirectories are walked in the
         * order the container hands them over, each one's own files
         * registered, and nothing below them is opened at all. A subdirectory
         * that will not open is skipped rather than fatal: one unreadable
         * family must not cost a reader the other five, and the count below is
         * what says whether anything at all was found. */
        for (int i = 0; i < c->GetObjectCount(); i++) {
            const LVContainerItemInfo* item = c->GetObjectInfo(i);
            if (!item->IsContainer())
                continue;
            lString32 sub = base + item->GetName();
            LVContainerRef sc = LVOpenDirectory(sub.c_str());
            if (sc.isNull())
                continue;
            sub << PATH_SEPARATOR_CHAR;
            bool is_fallback = item->GetName() == lString32(CRE_FALLBACK_DIR);
            /* THE FALLBACK DIRECTORY (round 78): what it adds to the face
             * list is what goes on the chain. The list is compared before
             * and after rather than read off the file names, because the
             * engine names a face by the family inside the file. */
            lString32Collection before;
            if (is_fallback)
                fontMan->getFaceList(before);
            loaded += register_fonts_in(sub, sc);
            if (is_fallback)
                chain_fallback(before);
        }

        if (loaded == 0)
            return record(v, CRE_ERR_IO,
                          "no usable font in %s or in any directory directly under it", path);
        ensure_text_fallback();
        /* A face chosen before this directory arrived keeps its bias over
         * what the directory added. */
        prefer_face(v->font_face);
        g_font_dir = dir;
        if (v->doc)
            v->doc->requestRender();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_font_dir threw");
    }
}

int cre_set_data_dir(cre_view* v, const char* path) {
    if (!v)
        return record(NULL, CRE_ERR_ARG, "no view");
    clear_error(v);
    if (!path || !*path)
        return record(v, CRE_ERR_ARG, "no data directory given");
    try {
        lString32 dir = Utf8ToUnicode(lString8(path));
        if (!LVDirectoryExists(dir))
            return record(v, CRE_ERR_IO, "no such data directory: %s", path);
        if (!dir.empty() && dir[dir.length() - 1] != PATH_SEPARATOR_CHAR)
            dir << PATH_SEPARATOR_CHAR;

        /* HyphDictionaryList::open only treats the argument as a directory
         * when it ends with a separator, so the trailing one above is load
         * bearing rather than tidy. */
        lString32 hyph = dir;
        hyph << "hyph";
        hyph << PATH_SEPARATOR_CHAR;
        if (!LVDirectoryExists(hyph))
            return record(v, CRE_ERR_IO, "the data directory has no hyph/: %s", path);
        if (hyph != g_hyph_dir) {
            if (!HyphMan::initDictionaries(hyph))
                return record(v, CRE_ERR_IO, "no hyphenation dictionary read from %s",
                              UnicodeToUtf8(hyph).c_str());
            g_hyph_dir = hyph;
        }
        v->data_dir = dir;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_data_dir threw");
    }
}

/* ------------------------------------------------------------------------ *
 * typography
 * ------------------------------------------------------------------------ */

#define SETTER_PROLOGUE(v)                             \
    if (!(v))                                          \
        return record(NULL, CRE_ERR_ARG, "no view");   \
    clear_error(v);                                    \
    (v)->toc_snapshot.clear();                         \
    (v)->toc_snapshot_ready = false

int cre_set_font_face(cre_view* v, const char* face, int override_book) {
    SETTER_PROLOGUE(v);
    if (!face || !*face)
        return record(v, CRE_ERR_ARG, "no font face given");
    try {
        v->font_face = lString8(face);
        v->face_override = override_book ? 1 : 0;
        prefer_face(v->font_face);
        if (v->doc) {
            v->doc->setDefaultFontFace(v->font_face);
            /* The override is a stylesheet rule, so the sheet goes in again
             * whenever the face or the flag moves. setStyleSheet on the same
             * text is cheap: lxmlDocBase compares the hash and says nothing
             * when it did not change. */
            v->doc->setStyleSheet(build_stylesheet(v));
            v->doc->requestRender();
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_font_face threw");
    }
}

int cre_set_font_size(cre_view* v, int px) {
    SETTER_PROLOGUE(v);
    if (px <= 0)
        return record(v, CRE_ERR_ARG, "font size %d is not a size", px);
    try {
        v->font_size = px;
        if (v->doc) {
            /* The engine clamps to its own min and max, so widen them to the
             * caller's ask rather than let a size be silently ignored. */
            v->doc->setMinFontSize(px < 6 ? px : 6);
            v->doc->setMaxFontSize(px > 72 ? px : 72);
            v->doc->setFontSize(px);
            v->doc->requestRender();
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_font_size threw");
    }
}

int cre_set_line_spacing(cre_view* v, int percent) {
    SETTER_PROLOGUE(v);
    if (percent <= 0)
        return record(v, CRE_ERR_ARG, "line spacing %d%% is not a spacing", percent);
    try {
        v->line_spacing = percent;
        if (v->doc) {
            v->doc->setDefaultInterlineSpace(percent);
            v->doc->requestRender();
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_line_spacing threw");
    }
}

int cre_set_margins(cre_view* v, int left, int top, int right, int bottom) {
    SETTER_PROLOGUE(v);
    if (left < 0 || top < 0 || right < 0 || bottom < 0)
        return record(v, CRE_ERR_ARG, "a margin cannot be negative (%d %d %d %d)",
                      left, top, right, bottom);
    try {
        v->margin_left = left;
        v->margin_top = top;
        v->margin_right = right;
        v->margin_bottom = bottom;
        if (v->doc) {
            lvRect m(left, top, right, bottom);
            v->doc->setPageMargins(m);
            v->doc->requestRender();
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_margins threw");
    }
}

int cre_set_justify(cre_view* v, int on) {
    SETTER_PROLOGUE(v);
    try {
        /* NEGATIVE IS THE WAY BACK, and reader round 6 added it because there
         * was not one. The field has always been a tri-state and -1 has
         * always meant "append no rule", but only cre_create could set it, so
         * a reader who chose Left and then chose Off got Left for the rest of
         * the book. Now that the rule really does override, that gap is
         * visible, so the setter takes the third state too. */
        v->justify = on < 0 ? -1 : (on ? 1 : 0);
        if (v->doc) {
            v->doc->setStyleSheet(build_stylesheet(v));
            v->doc->requestRender();
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_justify threw");
    }
}

int cre_set_embedded_styles(cre_view* v, int on) {
    SETTER_PROLOGUE(v);
    try {
        v->embedded_styles = on ? 1 : 0;
        if (v->doc && v->doc->getDocument()) {
            v->doc->getDocument()->setDocFlag(DOC_FLAG_ENABLE_INTERNAL_STYLES, on != 0);
            v->doc->requestRender();
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_embedded_styles threw");
    }
}

int cre_set_font_weight(cre_view* v, int weight) {
    SETTER_PROLOGUE(v);
    if (weight < 1 || weight > 999)
        return record(v, CRE_ERR_ARG, "base weight %d is outside 1 to 999", weight);
    try {
        v->font_weight = weight;
        LVRendSetBaseFontWeight(weight);
        if (v->doc) {
            /* The default font itself is picked at the base weight
             * (lvdocview.cpp asks LVRendGetBaseFontWeight for it), so the
             * whole layout has to be asked for again rather than repainted. */
            v->doc->requestRender();
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_font_weight threw");
    }
}

int cre_set_font_gamma(cre_view* v, int hundredths) {
    SETTER_PROLOGUE(v);
    if (hundredths < 30 || hundredths > 400)
        return record(v, CRE_ERR_ARG, "gamma %d hundredths is outside 30 to 400",
                      hundredths);
    if (!fontMan)
        return record(v, CRE_ERR_STATE, "no font manager: call cre_create first");
    try {
        v->font_gamma = hundredths;
        /* SetGamma snaps to the nearest of the engine's 48 levels and clears
         * the glyph cache itself when the level really moved. */
        fontMan->SetGamma((double)hundredths / 100.0);
        if (v->doc) {
            /* Gamma changes the glyph bitmaps and not the metrics, so the
             * layout stands and only the drawn page has to go. clearImageCache
             * is what throws the rendered pages away. */
            v->doc->clearImageCache();
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_font_gamma threw");
    }
}

int cre_set_hyphenation_language(cre_view* v, const char* lang_tag) {
    SETTER_PROLOGUE(v);
    if (!lang_tag || !*lang_tag)
        return record(v, CRE_ERR_ARG, "no language tag given");
    try {
        HyphDictionaryList* list = HyphMan::getDictList();
        if (!list)
            return record(v, CRE_ERR_STATE,
                          "no hyphenation dictionaries: call cre_set_data_dir first");

        lString32 want = Utf8ToUnicode(lString8(lang_tag));

        /* Exact lang tag first, then the primary subtag, then the three built
         * in ids. Longest match first so "en-GB" never silently becomes
         * hyph-en-us.pattern. */
        for (int pass = 0; pass < 2; pass++) {
            for (int i = 0; i < list->length(); i++) {
                HyphDictionary* d = list->get(i);
                if (!d)
                    continue;
                lString8 tag = UnicodeToUtf8(d->getLangTag());
                lString8 ask = UnicodeToUtf8(want);
                bool hit;
                if (pass == 0) {
                    hit = strcasecmp(tag.c_str(), ask.c_str()) == 0;
                } else {
                    const char* dash = strchr(ask.c_str(), '-');
                    size_t n = dash ? (size_t)(dash - ask.c_str()) : (size_t)ask.length();
                    hit = n > 0 && strncasecmp(tag.c_str(), ask.c_str(), n) == 0 &&
                          (tag.length() == (int)n || tag[(int)n] == '-');
                }
                if (hit) {
                    if (!HyphMan::activateDictionary(d->getId()))
                        return record(v, CRE_ERR_INTERNAL,
                                      "the dictionary for %s would not activate", lang_tag);
                    v->hyph_lang = want;
                    if (v->doc)
                        v->doc->requestRender();
                    return CRE_OK;
                }
            }
        }
        return record(v, CRE_ERR_NOTFOUND, "no hyphenation dictionary for %s", lang_tag);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_hyphenation_language threw");
    }
}

/* ------------------------------------------------------------------------ *
 * the document
 * ------------------------------------------------------------------------ */

/* The engine ships one stylesheet per format in its data directory and picks
 * none of them itself: that choice belongs to whoever embeds it. Extension is
 * the honest way to make it here, because the choice has to be made before the
 * document is parsed. */
static const char* css_for_path(const char* path) {
    const char* dot = strrchr(path, '.');
    if (!dot)
        return "htm.css";
    if (!strcasecmp(dot, ".epub"))
        return "epub.css";
    if (!strcasecmp(dot, ".fb2") || !strcasecmp(dot, ".fb2z") || !strcasecmp(dot, ".zip"))
        return "fb2.css";
    if (!strcasecmp(dot, ".fb3"))
        return "fb3.css";
    if (!strcasecmp(dot, ".txt"))
        return "txt.css";
    if (!strcasecmp(dot, ".rtf"))
        return "rtf.css";
    if (!strcasecmp(dot, ".doc"))
        return "doc.css";
    if (!strcasecmp(dot, ".docx"))
        return "docx.css";
    if (!strcasecmp(dot, ".chm"))
        return "chm.css";
    if (!strcasecmp(dot, ".md"))
        return "markdown.css";
    return "htm.css";
}

static bool read_whole_file(const lString8& path, lString8& out) {
    FILE* f = fopen(path.c_str(), "rb");
    if (!f)
        return false;
    char chunk[8192];
    size_t got;
    out.clear();
    while ((got = fread(chunk, 1, sizeof(chunk), f)) > 0)
        out.append(chunk, (int)got);
    bool ok = ferror(f) == 0 && out.length() > 0;
    fclose(f);
    return ok;
}

/* ------------------------------------------------------------------------ *
 * the document cache (round 38)
 * ------------------------------------------------------------------------ */

/* The smallest book the engine will ever write a cache file for, in bytes.
 *
 * IT IS THE ENGINE'S OWN NUMBER AND NOT A CHOICE MADE HERE.
 * LVDocView::swapToCache refuses a document whose file is under 30,000 bytes
 * whatever it is asked, and there is no property that moves that floor. So a
 * caller that asked for anything smaller would be told one thing and given
 * another.
 *
 * It is named here because the engine has a SECOND and much higher floor that
 * IS a property: PROP_MIN_FILE_SIZE_TO_CACHE, which decides whether the render
 * bothers to start a cache file at all, and whose default is a megabyte. A
 * megabyte is most of a library: an ordinary novel as an EPUB is two to six
 * hundred kilobytes, so with the default nearly every book on a card would go
 * on parsing itself on every open while the cache directory stayed empty. The
 * shim therefore lowers the property to the hard floor, so the engine's two
 * floors agree and "cached" means the same thing whichever of them answers. */
#define CRE_CACHE_MIN_FILE_BYTES 30000

int cre_set_cache_dir(cre_view* v, const char* path, int megabytes) {
    SETTER_PROLOGUE(v);
    if (!path || !*path)
        return record(v, CRE_ERR_ARG, "no cache directory given");
    if (megabytes < 1)
        return record(v, CRE_ERR_ARG, "a cache budget of %d MB is not a budget", megabytes);
    try {
        lString32 dir = Utf8ToUnicode(lString8(path));
        if (!dir.empty() && dir[dir.length() - 1] != PATH_SEPARATOR_CHAR)
            dir << PATH_SEPARATOR_CHAR;
        /* Already this, and already open. ldomDocCache::init deletes the
         * manager it has and builds another, which re-reads the index and
         * re-runs the eviction, so saying nothing here is a saving and not
         * only tidiness. */
        if (dir == g_cache_dir && megabytes == g_cache_mb && ldomDocCache::enabled())
            return CRE_OK;
        lvsize_t budget = (lvsize_t)megabytes * 1024 * 1024;
        if (!ldomDocCache::init(dir, budget))
            return record(v, CRE_ERR_IO,
                          "the engine would not open a document cache in %s: the directory "
                          "could not be made, or its index could not be written",
                          path);
        g_cache_dir = dir;
        g_cache_mb = megabytes;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_cache_dir threw");
    }
}

int cre_finish_cache(cre_view* v, int* opened_from_cache) {
    SETTER_PROLOGUE(v);
    if (!v->doc)
        return record(v, CRE_ERR_STATE, "no document is open");
    try {
        ldomDocument* d = v->doc->getDocument();
        if (opened_from_cache)
            *opened_from_cache = (d && d->isOpenFromCache()) ? 1 : 0;
        if (!ldomDocCache::enabled())
            return CRE_OK;
        /* The bool form is swapToCache with no time limit: it creates the
         * cache file if the render only postponed it, and writes the body of
         * it either way. A book under the engine's floor is CR_DONE with
         * nothing written, which is a true answer and not a failure. */
        if (!v->doc->swapToCache())
            return record(v, CRE_ERR_IO,
                          "the engine could not finish writing this book's cache file in %s",
                          UnicodeToUtf8(g_cache_dir).c_str());
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_finish_cache threw");
    }
}

int cre_set_document_cache(cre_view* v, int allowed) {
    SETTER_PROLOGUE(v);
    /* ON THE HANDLE AND NOT ON THE VIEW, which is this file's first decision
     * (see the head of the file): the document is built inside LoadDocument
     * and this decides how, so it has to be in place before cre_open_file
     * makes the LVDocView. A view with a book already open keeps the answer it
     * was opened with, and the next open takes the new one. */
    v->doc_cache_allowed = allowed ? 1 : 0;
    return CRE_OK;
}

/* ------------------------------------------------------------------------ *
 * the node storage, and what it swaps (round 58b)
 * ------------------------------------------------------------------------ */

/* The engine's own bounds on the storage budget, said here in megabytes so the
 * caller's argument can be checked before it is multiplied out. The floor is
 * one megabyte, which is the smallest budget that leaves each of the four
 * shares room for a chunk; the ceiling is the point at which the engine's own
 * sums over the budget overflow a signed 32 bit integer, and the engine
 * refuses to COMPILE with a constant at or above it. */
#define CRE_STORAGE_MB_MIN 1
#define CRE_STORAGE_MB_MAX 2047

int cre_set_storage_mb(cre_view* v, int megabytes) {
    SETTER_PROLOGUE(v);
    if (megabytes < CRE_STORAGE_MB_MIN || megabytes > CRE_STORAGE_MB_MAX)
        return record(v, CRE_ERR_ARG,
                      "a node storage budget of %d MB is outside the engine's own %d to %d",
                      megabytes, CRE_STORAGE_MB_MIN, CRE_STORAGE_MB_MAX);
    try {
        setNodeStorageSize((lUInt32)megabytes * 1024u * 1024u);
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_set_storage_mb threw");
    }
}

int cre_storage_traffic(cre_view* v, cre_traffic* out, int reset) {
    SETTER_PROLOGUE(v);
    try {
        if (out) {
            NodeStorageTraffic t;
            getNodeStorageTraffic(&t);
            out->writes = (unsigned long long)t.writes;
            out->write_bytes = (unsigned long long)t.write_bytes;
            out->write_us = (unsigned long long)t.write_us;
            out->reads = (unsigned long long)t.reads;
            out->read_bytes = (unsigned long long)t.read_bytes;
            out->read_us = (unsigned long long)t.read_us;
        }
        if (reset)
            resetNodeStorageTraffic();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_storage_traffic threw");
    }
}

int cre_render_phases(cre_view* v, cre_phases* out, int reset) {
    SETTER_PROLOGUE(v);
    try {
        if (out) {
            RenderPhases p;
            getRenderPhases(&p);
            out->renders = (unsigned long long)p.renders;
            out->styles_us = (unsigned long long)p.styles_us;
            out->rend_method_us = (unsigned long long)p.rend_method_us;
            out->format_us = (unsigned long long)p.format_us;
            out->pages_us = (unsigned long long)p.pages_us;
        }
        if (reset)
            resetRenderPhases();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_render_phases threw");
    }
}

int cre_open_file(cre_view* v, const char* path) {
    SETTER_PROLOGUE(v);
    if (!path || !*path)
        return record(v, CRE_ERR_ARG, "no path given");
    if (v->width <= 0 || v->height <= 0)
        return record(v, CRE_ERR_STATE, "set the page size before opening a book");
    try {
        lString32 file = Utf8ToUnicode(lString8(path));
        if (!LVFileExists(file))
            return record(v, CRE_ERR_IO, "no such file: %s", path);

        v->base_css.clear();
        if (!v->data_dir.empty()) {
            const char* name = css_for_path(path);
            lString8 css_path = UnicodeToLocal(v->data_dir) + name;
            if (!read_whole_file(css_path, v->base_css))
                return record(v, CRE_ERR_IO, "could not read %s", css_path.c_str());
        }

        delete v->doc;
        v->doc = NULL;

        /* 8 bits per pixel, which is the panel's own depth and the only
         * LVGrayDrawBuf width that needs no unpacking on the way out. */
        LVDocView* d = new LVDocView(8, true);
        v->doc = d;

        /* THE CACHE FLOOR, BEFORE THE LOAD, and it has to be: the render the
         * load ends in is what decides whether to start a cache file, and it
         * reads this property to decide. See CRE_CACHE_MIN_FILE_BYTES for why
         * the engine's own default of a megabyte is the wrong number for a
         * card of novels. It is set whether or not a cache directory has been
         * named, because with no directory nothing is written either way and a
         * conditional here would be a second thing to keep in step. */
        d->setMinFileSizeToCache(CRE_CACHE_MIN_FILE_BYTES);

        /* ROUND 58c: AND WHETHER THIS DOCUMENT MAY HAVE A CACHE FILE AT ALL,
         * which is read when the document is built a few lines below. A second
         * view over a book another view already has open is told no, because
         * the two would share one cache file. See cre_set_document_cache. */
        d->setDocumentCacheAllowed(v->doc_cache_allowed != 0);

        /* Nothing is configured before the load: with noDefaultDocument the
         * view has no document yet, and every setter that matters reaches
         * through to one. apply_settings() below does the whole set in one
         * place, in the order the engine wants, and is the same call every
         * later change goes through. */
        const auto load_start = std::chrono::steady_clock::now();
        resetRenderPhases();
        if (!d->LoadDocument(UnicodeToLocal(file).c_str())) {
            delete v->doc;
            v->doc = NULL;
            return record(v, CRE_ERR_FORMAT, "the engine would not open %s", path);
        }

        const auto loaded = std::chrono::steady_clock::now();
        apply_settings(v);
        const auto configured = std::chrono::steady_clock::now();
        d->checkRender();
        const auto rendered = std::chrono::steady_clock::now();

        /* ROUND 44b: how many inline spans carry a border, now that the styles
         * exist.
         *
         * AFTER the first render and not before it: the answer is read from the
         * COMPUTED style, and there is none until the styles have been
         * initialised. Nothing is written and nothing is re-rendered - the
         * engine draws these borders itself - so every book pays one walk of
         * the DOM and no pagination at all. */
        {
            ldomDocument* dom = d->getDocument();
            v->inline_borders = dom ? count_inline_borders(dom->getRootNode()) : 0;
        }
        const auto finished = std::chrono::steady_clock::now();
        RenderPhases phases;
        getRenderPhases(&phases);
        auto ms = [](std::chrono::steady_clock::duration elapsed) {
            return (long long)std::chrono::duration_cast<std::chrono::milliseconds>(elapsed).count();
        };
        fprintf(stderr, "crengine: open stages: load=%lldms settings=%lldms render=%lldms borders=%lldms renders=%llu styles=%lluus methods=%lluus format=%lluus pages=%lluus\n",
                ms(loaded - load_start), ms(configured - loaded), ms(rendered - configured),
                ms(finished - rendered), (unsigned long long)phases.renders,
                (unsigned long long)phases.styles_us, (unsigned long long)phases.rend_method_us,
                (unsigned long long)phases.format_us, (unsigned long long)phases.pages_us);

        return CRE_OK;
    } catch (...) {
        delete v->doc;
        v->doc = NULL;
        return record(v, CRE_ERR_INTERNAL, "cre_open_file threw");
    }
}

int cre_close(cre_view* v) {
    SETTER_PROLOGUE(v);
    try {
        delete v->doc;
        v->doc = NULL;
        return CRE_OK;
    } catch (...) {
        v->doc = NULL;
        return record(v, CRE_ERR_INTERNAL, "cre_close threw");
    }
}

#define NEED_DOC(v)                                                         \
    if (!(v)->doc)                                                          \
    return record(v, CRE_ERR_STATE, "no document is open")

int cre_page_count(cre_view* v, int* out) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out)
        return record(v, CRE_ERR_ARG, "no output given");
    try {
        v->doc->checkRender();
        *out = v->doc->getPageCount();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_page_count threw");
    }
}

int cre_current_page(cre_view* v, int* out) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out)
        return record(v, CRE_ERR_ARG, "no output given");
    try {
        v->doc->checkRender();
        *out = v->doc->getCurPage() + 1;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_current_page threw");
    }
}

int cre_go_to_page(cre_view* v, int page) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        v->doc->checkRender();
        /* THE LINE THAT MAKES THE FIRST TURN LAND, and it is one line for a
         * bug that swallowed a whole page turn (DEVIATIONS 394, found while
         * round 2 wrote the Rust over this file).
         *
         * LVDocView keeps a flag, _posIsSet, that every render clears.
         * goToPage() ends by asking getBookmark() for the new position, and
         * getBookmark() begins with checkPos(), which, with that flag still
         * clear and no bookmark yet, turns to page 0 and puts _page back to
         * it. So the turn below would be undone by the call that reports it,
         * and the function would still return CRE_OK. It happened after an
         * open and after any setting that requests a re-render, a font size
         * change among them, because those are the two things that leave the
         * flag clear.
         *
         * checkPos() here settles the view first, so the goToPage() below is
         * the last word on where we are. It costs no layout work: with the
         * flag already set it returns immediately, and it is the same call
         * cre_go_to_position already makes for the same reason.
         *
         * Round 1's C test never saw this because it rendered a page before
         * it turned one. It turns one first now (shim_test.c, "the turn
         * before any render"), and the crate's
         * the_first_page_turn_lands_with_nothing_rendered_first is the other
         * witness. */
        v->doc->checkPos();
        int count = v->doc->getPageCount();
        if (page < 1 || page > count)
            return record(v, CRE_ERR_NOTFOUND, "page %d of %d", page, count);
        v->doc->goToPage(page - 1);
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_go_to_page threw");
    }
}

int cre_position_version(cre_view* v, int* out) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out) return record(v, CRE_ERR_ARG, "position version needs an output");
    try {
        *out = v->doc->getDocument()->getDOMVersionRequested();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_position_version threw");
    }
}

int cre_get_position(cre_view* v, char* buf, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        v->doc->checkRender();
        ldomXPointer p = v->doc->getBookmark();
        if (p.isNull())
            return record(v, CRE_ERR_NOTFOUND, "the engine has no position for this page");
        return put_str32(v, p.toString(), buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_get_position threw");
    }
}

// An empty, hidden pagebreak span can be a valid EPUB navigation anchor.
// LVDocView maps its missing render rectangle to page zero, which makes a
// later chapter appear to start on the cover. Use nearby text in the same
// visible block. Never jump across a block or revive a hidden section.
static bool rendered_position(ldomXPointer& pos) {
    if (pos.isNull())
        return false;
    if (pos.toPoint().y >= 0)
        return true;
    ldomNode* node = pos.getNode();
    if (!node->isElement() || node->getChildCount() != 0)
        return false;
    ldomXPointerEx next(pos);
    ldomNode* block = next.getThisBlockNode();
    if (!block || !ldomXPointerEx(block, 0).isVisible())
        return false;
    if (next.nextVisibleText(true) && next.toPoint().y >= 0) {
        pos = next;
        return true;
    }
    ldomXPointerEx prev(pos);
    if (prev.prevVisibleText(true)) {
        prev.setOffset(prev.getNode()->getText().length());
        if (prev.toPoint().y >= 0) {
            pos = prev;
            return true;
        }
    }
    return false;
}

static int resolve(cre_view* v, const char* pos, ldomXPointer& out) {
    if (!pos || !*pos)
        return record(v, CRE_ERR_ARG, "no position given");
    ldomDocument* doc = v->doc->getDocument();
    if (!doc)
        return record(v, CRE_ERR_STATE, "no document is open");
    out = doc->createXPointer(Utf8ToUnicode(lString8(pos)));
    if (out.isNull())
        return record(v, CRE_ERR_NOTFOUND, "that position is not in this document: %s", pos);
    return CRE_OK;
}

int cre_go_to_position(cre_view* v, const char* pos) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        v->doc->checkRender();
        ldomXPointer p;
        int rc = resolve(v, pos, p);
        if (rc != CRE_OK)
            return rc;
        if (!rendered_position(p))
            return record(v, CRE_ERR_NOTFOUND, "that position has no rendered location");
        v->doc->goToBookmark(p);
        v->doc->checkPos();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_go_to_position threw");
    }
}

int cre_position_page(cre_view* v, const char* pos, int* out) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out)
        return record(v, CRE_ERR_ARG, "no output given");
    try {
        v->doc->checkRender();
        ldomXPointer p;
        int rc = resolve(v, pos, p);
        if (rc != CRE_OK)
            return rc;
        if (!rendered_position(p))
            return record(v, CRE_ERR_NOTFOUND, "that position has no rendered location");
        *out = v->doc->getBookmarkPage(p) + 1;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_position_page threw");
    }
}

// Validate while feeding the engine's existing scaler. Nothing publishes the
// output until decoding completes successfully; corrupt input needs no second
// decode and never becomes a cached image.
class FitImageValidator : public LVImageDecoderCallback {
    LVImageDecoderCallback& draw;
    std::vector<bool> seen;
public:
    bool failed = false;
    bool ended = false;
    int rows = 0;
    FitImageValidator(LVImageDecoderCallback& target, int height) : draw(target), seen(height, false) {}
    void OnStartDecode(LVImageSource* image) override { draw.OnStartDecode(image); }
    bool OnLineDecoded(LVImageSource* image, int y, lUInt32* data) override {
        if (!data || y < 0 || static_cast<size_t>(y) >= seen.size()) { failed = true; return false; }
        if (!seen[y]) { seen[y] = true; ++rows; }
        return draw.OnLineDecoded(image, y, data);
    }
    void OnEndDecode(LVImageSource* image, bool errors) override {
        failed = failed || errors;
        ended = true;
        draw.OnEndDecode(image, errors);
    }
};

int cre_fit_image(cre_view* v, const char* path, unsigned char* buf, size_t len, int width, int height) {
    SETTER_PROLOGUE(v);
    if (!path || !buf || width < 1 || height < 1 || width > 4096 || height > 4096 || len < (size_t)width * height)
        return record(v, CRE_ERR_ARG, "invalid image output");
    try {
        LVStreamRef stream = LVOpenFileStream(Utf8ToUnicode(lString8(path)).c_str(), LVOM_READ);
        if (stream.isNull()) return record(v, CRE_ERR_FORMAT, "cannot open image");
        unsigned char signature[8];
        lvsize_t read = 0;
        if (stream->Read(signature, sizeof(signature), &read) != LVERR_OK || read != sizeof(signature))
            return record(v, CRE_ERR_FORMAT, "incomplete image header");
        const unsigned char png[] = {137,80,78,71,13,10,26,10};
        if (memcmp(signature, png, 8) != 0 && !(signature[0] == 0xFF && signature[1] == 0xD8 && signature[2] == 0xFF))
            return record(v, CRE_ERR_FORMAT, "unsupported image format");
        stream->SetPos(0);
        LVImageSourceRef img = LVCreateStreamImageSource(stream);
        if (img.isNull()) return record(v, CRE_ERR_FORMAT, "cannot decode image");
        int sw = img->GetWidth(), sh = img->GetHeight();
        if (sw < 1 || sh < 1 || (uint64_t)sw * sh > 20000000)
            return record(v, CRE_ERR_FORMAT, "image exceeds 20 megapixels");
        double scale = std::min((double)width/sw, (double)height/sh);
        int dw = std::max(1, (int)(sw*scale)), dh = std::max(1, (int)(sh*scale));
        LVGrayDrawBuf target(width, height, 8, buf);
        target.Clear(0xFFFFFF); target.setSmoothScalingImages(true);
        // Only JPEG can shrink during decompression. The intermediate is bounded
        // and the final scaler/greyscale conversion remains the engine's own.
        int jw = 0, jh = 0, orientation = 1;
        std::unique_ptr<unsigned char, decltype(&free)> jpeg_pixels(nullptr, &free);
        std::unique_ptr<LVColorDrawBuf> jpeg_buffer;
        if (signature[0] == 0xFF && signature[1] == 0xD8) {
            jpeg_pixels.reset(inkhub_jpeg_scaled(path, width, height, &jw, &jh, &orientation));
            if (jw < 0) return record(v, CRE_ERR_FORMAT, "invalid JPEG data");
            if (jpeg_pixels) {
                if (orientation >= 5) {
                    std::swap(sw, sh);
                    scale = std::min((double)width/sw, (double)height/sh);
                    dw = std::max(1, (int)(sw*scale)); dh = std::max(1, (int)(sh*scale));
                }
                jpeg_buffer.reset(new LVColorDrawBuf(jw, jh, jpeg_pixels.get(), 32));
                img = LVCreateDrawBufImageSource(jpeg_buffer.get(), false);
                sh = jh;
            }
        }
        LVImageScaledDrawCallback draw(&target, img, (width-dw)/2, (height-dh)/2, dw, dh,
                                      false, false, true);
        FitImageValidator validation(draw, sh);
        if (!img->Decode(&validation) || validation.failed || !validation.ended || validation.rows != sh)
            return record(v, CRE_ERR_FORMAT, "incomplete image data");
        return CRE_OK;
    } catch (...) { return record(v, CRE_ERR_INTERNAL, "image decoding failed"); }
}

int cre_compare_positions(cre_view* v, const char* a, const char* b, int* out) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out) return record(v, CRE_ERR_ARG, "no output given");
    try {
        ldomXPointer pa, pb;
        int rc = resolve(v, a, pa);
        if (rc != CRE_OK) return rc;
        rc = resolve(v, b, pb);
        if (rc != CRE_OK) return rc;
        ldomXPointerEx ea(pa), eb(pb);
        *out = ea.compare(eb);
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_compare_positions threw");
    }
}

int cre_position_text(cre_view* v, const char* pos, char* buf, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        v->doc->checkRender();
        ldomXPointer p;
        int rc = resolve(v, pos, p);
        if (rc != CRE_OK)
            return rc;
        ldomNode* node = p.getNode();
        if (!node)
            return record(v, CRE_ERR_NOTFOUND, "that position names no node");
        /* Walk up to the nearest element: a text node is a fragment of a
         * paragraph, and the paragraph is what a reader means by a position. */
        while (node && node->isText())
            node = node->getParentNode();
        if (!node)
            return record(v, CRE_ERR_NOTFOUND, "that position has no element above it");
        return put_str32(v, node->getText(' '), buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_position_text threw");
    }
}

/* How many matches one findText call is asked for. See cre_find. */
#define CRE_FIND_BATCH 32

int cre_find(cre_view* v, const char* needle, const char* from_position,
             int forward, char* pos, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!needle || !*needle)
        return record(v, CRE_ERR_ARG, "no search text given");
    try {
        v->doc->checkRender();
        ldomDocument* doc = v->doc->getDocument();
        if (!doc)
            return record(v, CRE_ERR_STATE, "no document is open");

        lString32 pattern = Utf8ToUnicode(lString8(needle));
        int height = doc->getFullHeight();

        /* WHERE TO START. An absent from_position means the beginning of the
         * book going forwards and the end of it going backwards, which is
         * what a fresh search wants; a position means "the next one after
         * this", which is what walking the results wants. */
        bool have_origin = from_position && *from_position;
        ldomXPointerEx origin;
        int y = forward ? 0 : height;
        if (have_origin) {
            ldomXPointer p;
            int rc = resolve(v, from_position, p);
            if (rc != CRE_OK)
                return rc;
            origin = ldomXPointerEx(p);
            int at = p.toPoint().y;
            /* A position in a margin or an empty element has no point of its
             * own. Searching the whole book is the honest answer to that,
             * rather than silently starting somewhere else. */
            if (at >= 0)
                y = at;
        }

        /* findText works in RENDERED Y, which is the only coordinate the
         * engine's own search takes, and it reads maxY <= 0 as "to the foot
         * of the book". The range therefore INCLUDES the line the origin is
         * on, and the compare below is what steps past the origin itself: a
         * second match on the same line as the first would otherwise be
         * skipped, because a line is many characters and one y. */
        int min_y = forward ? y : 0;
        int max_y = forward ? 0 : (y > 0 ? y : 1);

        LVArray<ldomWord> words;
        /* Case insensitive, always. Nothing in stock's search sheet offers a
         * case switch, and a reader typing a word in the middle of a sentence
         * is not asking about its capital letter. */
        if (!doc->findText(pattern, true, !forward, min_y, max_y, words,
                           CRE_FIND_BATCH, -1) ||
            words.length() == 0)
            return record(v, CRE_ERR_NOTFOUND, "nothing in this book matches %s", needle);

        for (int i = 0; i < words.length(); i++) {
            ldomXPointer at = words[i].getStartXPointer();
            if (at.isNull())
                continue;
            if (have_origin) {
                /* ldomXPointerEx::compare is DOCUMENT order, which is what
                 * "the next one" means: two matches on one rendered line have
                 * the same y and are still ordered here. */
                ldomXPointerEx candidate(at);
                int c = candidate.compare(origin);
                if (forward ? c <= 0 : c >= 0)
                    continue;
            }
            return put_str32(v, at.toString(), pos, len, needed);
        }
        /* Every match the batch carried was at or before the origin, which
         * can only happen when more than CRE_FIND_BATCH of them share the
         * origin's own rendered line. Reported as no match rather than
         * pretended otherwise. */
        return record(v, CRE_ERR_NOTFOUND, "no further match for %s", needle);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_find threw");
    }
}

/* ------------------------------------------------------------------------ *
 * selection (reader round 7)
 * ------------------------------------------------------------------------ */

/* Both ends of a range, resolved and ordered.
 *
 * ORDERED, because a caller can hand them over either way round: dragging the
 * start handle past the end is an ordinary thing a finger does, and a range
 * whose start is after its end has no rectangles at all. Sorting here means
 * the reader never has to think about it and cre_select and cre_range_text
 * cannot disagree about which end is which. */
static int resolve_range(cre_view* v, const char* start, const char* end, ldomXRange& out) {
    ldomXPointer a, b;
    int rc = resolve(v, start, a);
    if (rc != CRE_OK)
        return rc;
    rc = resolve(v, end, b);
    if (rc != CRE_OK)
        return rc;
    ldomXPointerEx ea(a);
    ldomXPointerEx eb(b);
    if (ea.compare(eb) > 0)
        out = ldomXRange(eb, ea);
    else
        out = ldomXRange(ea, eb);
    return CRE_OK;
}

int cre_word_at(cre_view* v, int x, int y,
                char* start, size_t start_len, size_t* start_needed,
                char* end, size_t end_len, size_t* end_needed,
                char* text, size_t text_len, size_t* text_needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!start || !end || !text)
        return record(v, CRE_ERR_ARG, "cre_word_at wants all three buffers");
    try {
        v->doc->checkRender();
        /* STRICT BOUNDS, which is the difference between a word under the
         * finger and the nearest word to a finger in the margin. crengine's
         * own elementFromPoint will happily hand back the last node on the
         * line for a point past the end of it; with strictBounds the point
         * has to be inside the node's own box. A reader who presses the
         * paper gets nothing, which is what stock does. */
        ldomXPointer p = v->doc->getNodeByPoint(lvPoint(x, y), true);
        if (p.isNull())
            return record(v, CRE_ERR_NOTFOUND, "nothing is under %d,%d on this page", x, y);
        ldomNode* node = p.getNode();
        if (!node || !node->isText())
            return record(v, CRE_ERR_NOTFOUND, "what is under %d,%d is not text", x, y);
        ldomXRange range;
        if (!ldomXRange::getWordRange(range, p))
            return record(v, CRE_ERR_NOTFOUND, "no word around %d,%d", x, y);
        lString32 word = range.getRangeText();
        if (word.empty())
            return record(v, CRE_ERR_NOTFOUND, "the word around %d,%d is empty", x, y);

        /* All three, and the last failure wins, exactly as cre_toc_entry does
         * it: every *needed is set whether or not its buffer fitted, so one
         * second call with three bigger buffers always succeeds. */
        int rc = CRE_OK;
        int r = put_str32(v, range.getStart().toString(), start, start_len, start_needed);
        if (r != CRE_OK)
            rc = r;
        r = put_str32(v, range.getEnd().toString(), end, end_len, end_needed);
        if (r != CRE_OK)
            rc = r;
        r = put_str32(v, word, text, text_len, text_needed);
        if (r != CRE_OK)
            rc = r;
        return rc;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_word_at threw");
    }
}

int cre_select(cre_view* v, const char* start, const char* end,
               int* rects, int max_rects, int* count) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!count)
        return record(v, CRE_ERR_ARG, "no count given");
    if (max_rects < 0)
        return record(v, CRE_ERR_ARG, "max_rects is %d", max_rects);
    if (max_rects > 0 && !rects)
        return record(v, CRE_ERR_ARG, "room for %d rectangles and no buffer", max_rects);
    try {
        v->doc->checkRender();
        ldomXRange range;
        int rc = resolve_range(v, start, end, range);
        if (rc != CRE_OK)
            return rc;

        LVArray<lvRect> segments;
        range.getSegmentRects(segments);

        /* Document coordinates to the page's own. docToWindowPoint says false
         * for a point that is not on the page showing, which is how a
         * highlight that runs over a page break covers only its own half.
         * The bottom right corner is converted with isRectBottom, because a
         * rect's bottom y is the y just outside it and the engine reads that
         * as the next page without being told. */
        int written = 0;
        int on_page = 0;
        for (int i = 0; i < segments.length(); i++) {
            lvRect r = segments[i];
            lvPoint tl(r.left, r.top);
            lvPoint br(r.right, r.bottom);
            if (!v->doc->docToWindowPoint(tl, false, false))
                continue;
            if (!v->doc->docToWindowPoint(br, true, false))
                continue;
            int w = br.x - tl.x;
            int h = br.y - tl.y;
            if (w <= 0 || h <= 0)
                continue;
            on_page++;
            if (on_page <= max_rects) {
                rects[written * 4 + 0] = tl.x;
                rects[written * 4 + 1] = tl.y;
                rects[written * 4 + 2] = w;
                rects[written * 4 + 3] = h;
                written++;
            }
        }
        if (on_page > max_rects) {
            *count = on_page;
            return record(v, CRE_ERR_RANGE, "room for %d rectangles, %d are needed",
                          max_rects, on_page);
        }
        *count = written;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_select threw");
    }
}

int cre_range_text(cre_view* v, const char* start, const char* end,
                   char* buf, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        v->doc->checkRender();
        ldomXRange range;
        int rc = resolve_range(v, start, end, range);
        if (rc != CRE_OK)
            return rc;
        return put_str32(v, range.getRangeText(), buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_range_text threw");
    }
}

/* ------------------------------------------------------------------------ *
 * links and footnotes (reader round 12)
 * ------------------------------------------------------------------------ */

/* The record cre_link_at writes: fields with their NULs already in them.
 *
 * It cannot be built with put_str, because that one takes the string's C
 * length and this one is a string with NUL bytes inside it on purpose. Every
 * other rule is put_str's: a short buffer writes nothing and says how much it
 * wanted. */
static int put_record(cre_view* v, const lString8& s, char* buf, size_t len, size_t* needed) {
    size_t want = (size_t)s.length();
    if (needed)
        *needed = want;
    if (!buf)
        return record(v, CRE_ERR_ARG, "no output buffer given");
    if (len < want)
        return record(v, CRE_ERR_RANGE, "buffer is %lu bytes, %lu are needed",
                      (unsigned long)len, (unsigned long)want);
    memcpy(buf, s.c_str(), want);
    return CRE_OK;
}

static void field(lString8& rec, const lString32& s) {
    lString8 utf8 = UnicodeToUtf8(s);
    rec.append(utf8.c_str(), utf8.length());
    rec.append(1, (lChar8)0);
}

static void field8(lString8& rec, const char* s) {
    rec.append(s);
    rec.append(1, (lChar8)0);
}

/* Is there a <sup> around this <a>, or inside it?
 *
 * BOTH WAYS ROUND, because both are written: <sup><a>1</a></sup> is the
 * commoner one and <a><sup>1</sup></a> is what a publisher writes when the
 * whole reference including the brackets is to be superscript. The walk up
 * stops at the enclosing <body> so that a document which wraps everything in
 * something odd cannot make the whole book superscript. */
static bool has_sup(ldomNode* a) {
    for (ldomNode* n = a; n; n = n->getParentNode()) {
        if (!n->isElement())
            continue;
        lUInt16 id = n->getNodeId();
        if (id == el_body || id == el_DocFragment)
            break;
        if (id == el_sup)
            return true;
    }
    /* And one level of children, which is where the number usually sits: the
     * whole subtree is not walked, because a <a> that contains a paragraph
     * with a superscript in it is not a superscript link. */
    if (a && a->isElement()) {
        for (int i = 0; i < a->getChildCount(); i++) {
            ldomNode* c = a->getChildNode(i);
            if (c && c->isElement() && c->getNodeId() == el_sup)
                return true;
        }
    }
    return false;
}

int cre_link_at(cre_view* v, int x, int y, char* buf, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        v->doc->checkRender();
        /* STRICT BOUNDS, cre_word_at's own reason: a finger in the margin of a
         * line whose last word is a link must not follow that link. */
        ldomXPointer p = v->doc->getNodeByPoint(lvPoint(x, y), true);
        if (p.isNull())
            return record(v, CRE_ERR_NOTFOUND, "nothing is under %d,%d on this page", x, y);
        ldomXPointer at_a;
        lString32 href = p.getHRef(at_a);
        if (href.empty() || at_a.isNull())
            return record(v, CRE_ERR_NOTFOUND, "what is under %d,%d is not a link", x, y);
        ldomNode* a = at_a.getNode();
        if (!a)
            return record(v, CRE_ERR_NOTFOUND, "the link under %d,%d has no element", x, y);

        lString8 rec;
        field(rec, href);
        field(rec, a->getAttributeValue(LXML_NS_ANY, attr_type));
        field8(rec, has_sup(a) ? "1" : "0");

        /* THE TARGET CHAIN, and only for a link that names a place in this
         * document. An EPUB's own links all do by the time the loader has
         * rewritten them; a fully qualified URL never does. */
        if (href.length() > 1 && href[0] == '#') {
            ldomDocument* doc = v->doc->getDocument();
            if (doc) {
                lString32 id = href.substr(1);
                /* findAttrValueIndex and NOT getAttrValueIndex: the second one
                 * ADDS the string to the document's own value table, so asking
                 * about an id no book has would grow the table by one entry per
                 * tap. */
                lUInt32 value = doc->findAttrValueIndex(id.c_str());
                ldomNode* target = value == 0xFFFFFFFFu ? NULL : doc->getNodeById(value);
                for (ldomNode* n = target; n; n = n->getParentNode()) {
                    if (!n->isElement())
                        continue;
                    lUInt16 nid = n->getNodeId();
                    if (nid == el_body || nid == el_DocFragment)
                        break;
                    field(rec, ldomXPointer(n, 0).toString());
                    field(rec, n->getNodeName());
                    field(rec, n->getAttributeValue(LXML_NS_ANY, attr_type));
                    field(rec, n->getAttributeValue(LXML_NS_ANY, attr_class));
                }
            }
        }
        return put_record(v, rec, buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_link_at threw");
    }
}

int cre_go_to_link(cre_view* v, const char* href) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!href || !*href)
        return record(v, CRE_ERR_ARG, "no link given");
    if (href[0] != '#' || !href[1])
        return record(v, CRE_ERR_ARG,
                      "%s does not name a place in this book, so it is not followed here",
                      href);
    try {
        v->doc->checkRender();
        const lString32 link = Utf8ToUnicode(lString8(href));
        ldomDocument* doc = v->doc->getDocument();
        ldomNode* node = doc->getNodeById(doc->getAttrValueIndex(link.substr(1).c_str()));
        ldomXPointer target(node, 0);
        if (!node || !rendered_position(target))
            return record(v, CRE_ERR_NOTFOUND, "this book has no rendered location at %s", href);
        // Keep goLink's navigation history, then apply the same visible
        // anchor used by contents and restored positions before any drawing.
        if (!v->doc->goLink(link, false))
            return record(v, CRE_ERR_NOTFOUND, "this book has nothing at %s", href);
        v->doc->goToBookmark(target);
        v->doc->checkPos();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_go_to_link threw");
    }
}

int cre_percent_read(cre_view* v, int* out) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out)
        return record(v, CRE_ERR_ARG, "no output given");
    try {
        v->doc->checkRender();
        *out = v->doc->getPosPercent();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_percent_read threw");
    }
}

/* ------------------------------------------------------------------------ *
 * rendering
 * ------------------------------------------------------------------------ */

int cre_render_page(cre_view* v, unsigned char* buf, size_t len,
                    int width, int height, int pitch) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!buf)
        return record(v, CRE_ERR_ARG, "no buffer given");
    if (width != v->width || height != v->height)
        return record(v, CRE_ERR_ARG,
                      "buffer is %dx%d, the page size is %dx%d",
                      width, height, v->width, v->height);
    if (pitch < width)
        return record(v, CRE_ERR_ARG, "pitch %d is narrower than the page (%d)", pitch, width);
    if (len < (size_t)pitch * (size_t)height)
        return record(v, CRE_ERR_ARG, "buffer is %lu bytes, %lu are needed",
                      (unsigned long)len, (unsigned long)pitch * (unsigned long)height);
    try {
        v->doc->checkRender();
        if (pitch == width) {
            /* LVGrayDrawBuf's row stride at 8 bpp is exactly its width, so
             * when the caller's pitch is the width the engine can draw into
             * the caller's memory and nothing is copied at all. */
            LVGrayDrawBuf target(width, height, 8, buf);
            target.Clear(0xFFFFFF);
            v->doc->Draw(target, false);
        } else {
            LVGrayDrawBuf target(width, height, 8);
            target.Clear(0xFFFFFF);
            v->doc->Draw(target, false);
            for (int y = 0; y < height; y++)
                memcpy(buf + (size_t)y * (size_t)pitch, target.GetScanLine(y), (size_t)width);
        }
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_render_page threw");
    }
}

/* The cover, as pixels.
 *
 * WHICH ENGINE CALL, AND WHY NOT THE OBVIOUS ONE. LVDocView has two ways to
 * the cover and only one of them is reachable, or right.
 * LVDocView::getCoverPageImage() is protected, so nothing outside the class
 * can call it, and it looks only for FB2's in-document
 * FictionBook/description/title-info/coverpage/image, which no EPUB has.
 * LVDocView::getBookCoverImageStream() is public and covers both: the EPUB
 * (and PDB) route through DOC_PROP_COVER_FILE, which epubfmt.cpp fills from
 * the OPF's cover metadata, and the FB2 element as well. So this wraps the
 * stream call and turns the stream into an image source with
 * LVCreateStreamImageSource, which is the same function epubfmt.cpp used to
 * check the cover decodes before recording it. DEVIATIONS 406.
 *
 * The draw is one call. LVGrayDrawBuf::Draw(LVImageSourceRef, x, y, w, h)
 * scales during decoding through LVImageScaledDrawCallback, which at 8 bits
 * per pixel writes rgbToGray of each pixel straight into the row, so there is
 * no intermediate colour buffer and no second pass. Smooth scaling is asked
 * for: a cover is a photograph, and this is a downscale of one, where the
 * default nearest neighbour map is visibly wrong on a 300 dpi panel. */
int cre_cover_image(cre_view* v, unsigned char* buf, size_t len,
                    int width, int height, int pitch,
                    int* out_width, int* out_height) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!buf)
        return record(v, CRE_ERR_ARG, "no buffer given");
    if (width <= 0 || height <= 0)
        return record(v, CRE_ERR_ARG, "the field is %dx%d and both sides must be positive",
                      width, height);
    if (pitch < width)
        return record(v, CRE_ERR_ARG, "pitch %d is narrower than the field (%d)", pitch, width);
    if (len < (size_t)pitch * (size_t)height)
        return record(v, CRE_ERR_ARG, "buffer is %lu bytes, %lu are needed",
                      (unsigned long)len, (unsigned long)pitch * (unsigned long)height);
    try {
        LVStreamRef stream = v->doc->getBookCoverImageStream();
        if (stream.isNull())
            return record(v, CRE_ERR_NO_COVER, "this book names no cover image");
        LVImageSourceRef img = LVCreateStreamImageSource(stream);
        if (img.isNull())
            return record(v, CRE_ERR_FORMAT,
                          "the book names a cover image the engine would not decode");
        int src_w = img->GetWidth();
        int src_h = img->GetHeight();
        if (src_w <= 0 || src_h <= 0)
            return record(v, CRE_ERR_FORMAT, "the cover image says it is %dx%d", src_w, src_h);

        /* Fit, aspect kept, in 64 bit integers so a large cover cannot
         * overflow the comparison. The cross products say which axis binds:
         * src_w/src_h against width/height, multiplied out. */
        int dst_w, dst_h;
        if ((long long)src_w * (long long)height <= (long long)src_h * (long long)width) {
            dst_h = height;
            dst_w = (int)(((long long)src_w * (long long)height + src_h / 2) / src_h);
        } else {
            dst_w = width;
            dst_h = (int)(((long long)src_h * (long long)width + src_w / 2) / src_w);
        }
        if (dst_w < 1)
            dst_w = 1;
        if (dst_h < 1)
            dst_h = 1;
        if (dst_w > width)
            dst_w = width;
        if (dst_h > height)
            dst_h = height;

        int at_x = (width - dst_w) / 2;
        int at_y = (height - dst_h) / 2;

        if (pitch == width) {
            /* As cre_render_page: at 8 bpp the row stride is the width, so the
             * engine draws into the caller's own memory. */
            LVGrayDrawBuf target(width, height, 8, buf);
            target.Clear(0xFFFFFF);
            target.setSmoothScalingImages(true);
            target.Draw(img, at_x, at_y, dst_w, dst_h, true);
        } else {
            LVGrayDrawBuf target(width, height, 8);
            target.Clear(0xFFFFFF);
            target.setSmoothScalingImages(true);
            target.Draw(img, at_x, at_y, dst_w, dst_h, true);
            for (int y = 0; y < height; y++)
                memcpy(buf + (size_t)y * (size_t)pitch, target.GetScanLine(y), (size_t)width);
        }

        if (out_width)
            *out_width = dst_w;
        if (out_height)
            *out_height = dst_h;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_cover_image threw");
    }
}

/* Every img or image element in a subtree, in document order.
 *
 * WHY THIS EXISTS AT ALL, and it is a fact about the engine rather than a
 * taste. `ldomXRange::forEach` walks `while (start < end)`, so a node sitting
 * exactly AT the range's end pointer is never visited. A page's end pointer is
 * `createXPointer(..., PT_DIR_SCAN_BACKWARD_LOGICAL_LAST)`, which is the last
 * thing ON that page, and when that last thing is an element with no text in
 * it - a picture - the walk misses it. Text is unaffected: a text node's end
 * pointer carries an offset past its characters, so the fragment is inside the
 * comparison.
 *
 * Measured, not deduced: a page with two pictures side by side and nothing else
 * came back as one picture, and `LVDocView::getPageImageCount`, which is the
 * engine's own count over the same walk, would have said one too. Reading that
 * as "one image" would have drawn the first of the two over the whole page.
 *
 * So the node at the end pointer is looked at as well. ITSELF AND NOT ITS
 * SUBTREE: a page that ends inside a container would otherwise drag in every
 * picture on every page after this one, which the first draft of this did - the
 * cover page of the fixture came back carrying two images, and the second was
 * three pages further on. An image already counted is recognised by its data
 * index rather than by its source. */
static void collect_image(ldomNode* node, LVArray<lUInt32>& seen,
                          LVImageSourceRef& first) {
    if (node == NULL || !node->isElement())
        return;
    lString32 name = node->getNodeName();
    if (name != "img" && name != "image")
        return;
    lUInt32 index = node->getDataIndex();
    for (int i = 0; i < seen.length(); i++)
        if (seen[i] == index)
            return;
    seen.add(index);
    if (seen.length() == 1)
        first = node->getObjectImageSource();
}

/* A page that is one image and no text, as pixels.
 *
 * WHY THE PAGE'S OWN RANGE AND NOT THE PAGE'S DRAW. The engine has already
 * laid this page out and drawn the image inside the text box it was given; a
 * caller that wants the picture bigger than that box cannot ask the engine for
 * it without repaginating the whole book, because there is one page box and it
 * is what the pagination was computed from. So the question asked here is a
 * question about the DOCUMENT rather than about the render: what is on this
 * page, and is it one picture.
 *
 * The walk is LVDocView::getPageImageCount's, widened by one test. That
 * function builds an ldomNodeCallback over getPageDocumentRange and counts
 * elements named img or image; this one counts them, keeps the first one's
 * image source, and also looks at every text fragment for a character that is
 * not whitespace. A caption under a plate, a page number typeset into the
 * flow, a stray word: any of them makes this an ordinary page and the engine's
 * own render stands.
 *
 * NON-BREAKING SPACE IS WHITESPACE HERE and so is the zero width space. A
 * publisher's empty paragraph between two plates is very often one of those
 * rather than nothing at all, and reading it as text would refuse the very
 * pages this exists for.
 *
 * The fit, the centring, the white fill and the draw are cre_cover_image's,
 * line for line and deliberately: the two calls hand back the same shape of
 * field, so the caller has one blit and not two. */
int cre_page_sole_image(cre_view* v, unsigned char* buf, size_t len,
                        int width, int height, int pitch,
                        int* out_width, int* out_height) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!buf)
        return record(v, CRE_ERR_ARG, "no buffer given");
    if (width <= 0 || height <= 0)
        return record(v, CRE_ERR_ARG, "the field is %dx%d and both sides must be positive",
                      width, height);
    if (pitch < width)
        return record(v, CRE_ERR_ARG, "pitch %d is narrower than the field (%d)", pitch, width);
    if (len < (size_t)pitch * (size_t)height)
        return record(v, CRE_ERR_ARG, "buffer is %lu bytes, %lu are needed",
                      (unsigned long)len, (unsigned long)pitch * (unsigned long)height);
    try {
        v->doc->checkRender();
        LVRef<ldomXRange> range = v->doc->getPageDocumentRange(-1);
        if (range.isNull())
            return record(v, CRE_ERR_NOT_ONE_IMAGE, "this page has no document range");

        class SoleImage: public ldomNodeCallback
        {
        public:
            LVArray<lUInt32> seen;
            bool text;
            LVImageSourceRef image;
            SoleImage()
                    : text(false) { }
            virtual void onText(ldomXRange* fragment) {
                if (text || fragment == NULL)
                    return;
                lString32 s = fragment->getRangeText();
                for (int i = 0; i < s.length(); i++) {
                    lChar32 c = s[i];
                    /* Whitespace, and the two invisible characters a
                     * publisher's empty paragraph is usually made of. */
                    if (c == ' ' || c == '\t' || c == '\r' || c == '\n' || c == 0x00A0 ||
                        c == 0x200B || c == 0xFEFF)
                        continue;
                    text = true;
                    return;
                }
            }
            virtual bool onElement(ldomXPointerEx* ptr) {
                if (ptr == NULL)
                    return true;
                ldomNode* node = ptr->getNode();
                if (node == NULL)
                    return true;
                collect_image(node, seen, image);
                return true;
            }
        };
        SoleImage found;
        range->forEach(&found);
        /* And the node the walk cannot reach, which is the one AT the range's
         * own end pointer. Itself and not its subtree: the end pointer of a
         * page whose last thing is a picture is that picture, and the end
         * pointer of a page that ends inside a container is that container,
         * whose subtree runs on into the pages after this one. See
         * collect_image. */
        collect_image(range->getEnd().getNode(), found.seen, found.image);
        if (found.text)
            return record(v, CRE_ERR_NOT_ONE_IMAGE, "this page carries text");
        if (found.seen.length() != 1)
            return record(v, CRE_ERR_NOT_ONE_IMAGE, "this page carries %d images",
                          found.seen.length());
        if (found.image.isNull())
            return record(v, CRE_ERR_FORMAT,
                          "the one image on this page is one the engine would not decode");

        int src_w = found.image->GetWidth();
        int src_h = found.image->GetHeight();
        if (src_w <= 0 || src_h <= 0)
            return record(v, CRE_ERR_FORMAT, "the image on this page says it is %dx%d",
                          src_w, src_h);

        int dst_w, dst_h;
        if ((long long)src_w * (long long)height <= (long long)src_h * (long long)width) {
            dst_h = height;
            dst_w = (int)(((long long)src_w * (long long)height + src_h / 2) / src_h);
        } else {
            dst_w = width;
            dst_h = (int)(((long long)src_h * (long long)width + src_w / 2) / src_w);
        }
        if (dst_w < 1)
            dst_w = 1;
        if (dst_h < 1)
            dst_h = 1;
        if (dst_w > width)
            dst_w = width;
        if (dst_h > height)
            dst_h = height;

        int at_x = (width - dst_w) / 2;
        int at_y = (height - dst_h) / 2;

        if (pitch == width) {
            LVGrayDrawBuf target(width, height, 8, buf);
            target.Clear(0xFFFFFF);
            target.setSmoothScalingImages(true);
            target.Draw(found.image, at_x, at_y, dst_w, dst_h, true);
        } else {
            LVGrayDrawBuf target(width, height, 8);
            target.Clear(0xFFFFFF);
            target.setSmoothScalingImages(true);
            target.Draw(found.image, at_x, at_y, dst_w, dst_h, true);
            for (int y = 0; y < height; y++)
                memcpy(buf + (size_t)y * (size_t)pitch, target.GetScanLine(y), (size_t)width);
        }

        if (out_width)
            *out_width = dst_w;
        if (out_height)
            *out_height = dst_h;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_page_sole_image threw");
    }
}

/* Every img or image element in a subtree, in document order, as NODES.
 *
 * collect_image's sibling, and the difference is what it keeps: that one keeps
 * the first picture's decoded image source, because its caller draws one
 * picture over the whole page; this one keeps every node, because its caller
 * wants to know where each of them landed. The dedup by data index and the
 * reason the node AT the range's end pointer has to be looked at separately
 * are both collect_image's and are documented there. */
static void collect_image_node(ldomNode* node, LVArray<lUInt32>& seen,
                               LVArray<ldomNode*>& nodes) {
    if (node == NULL || !node->isElement())
        return;
    lString32 name = node->getNodeName();
    if (name != "img" && name != "image")
        return;
    lUInt32 index = node->getDataIndex();
    for (int i = 0; i < seen.length(); i++)
        if (seen[i] == index)
            return;
    seen.add(index);
    nodes.add(node);
}

int cre_page_image_rects(cre_view* v, int* out, int max, int* count) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out || !count)
        return record(v, CRE_ERR_ARG, "no output given");
    if (max < 0)
        return record(v, CRE_ERR_ARG, "a room of %d rectangles is not a room", max);
    *count = 0;
    if (max == 0)
        return CRE_OK;
    try {
        v->doc->checkRender();
        LVRef<ldomXRange> range = v->doc->getPageDocumentRange(-1);
        if (range.isNull())
            return CRE_OK; /* no range is no picture, which is an answer */

        class Pictures: public ldomNodeCallback
        {
        public:
            LVArray<lUInt32> seen;
            LVArray<ldomNode*> nodes;
            virtual void onText(ldomXRange*) { }
            virtual bool onElement(ldomXPointerEx* ptr) {
                if (ptr == NULL)
                    return true;
                collect_image_node(ptr->getNode(), seen, nodes);
                return true;
            }
        };
        Pictures found;
        range->forEach(&found);
        collect_image_node(range->getEnd().getNode(), found.seen, found.nodes);

        int written = 0;
        for (int i = 0; i < found.nodes.length() && written < max; i++) {
            ldomNode* node = found.nodes[i];
            if (node == NULL)
                continue;
            /* THE ENGINE'S OWN ARITHMETIC. See the header: an inline image has
             * no render rect, and this is the call that knows where the
             * formatter put it. extended = true so the width of the object is
             * the picture's width and not one pixel. */
            ldomXPointer ptr(node, 0);
            lvRect doc_rect;
            if (!ptr.getRect(doc_rect, true))
                continue;
            if (doc_rect.width() <= 0 || doc_rect.height() <= 0)
                continue;
            lvPoint top_left(doc_rect.left, doc_rect.top);
            lvPoint bottom_right(doc_rect.right, doc_rect.bottom);
            if (!v->doc->docToWindowPoint(top_left, false, true))
                continue;
            if (!v->doc->docToWindowPoint(bottom_right, true, true))
                continue;
            int x = top_left.x;
            int y = top_left.y;
            int w = bottom_right.x - top_left.x;
            int h = bottom_right.y - top_left.y;
            if (w <= 0 || h <= 0)
                continue;
            /* Clipped to the page, because fitToPage moves a corner to the
             * page's own edge and a caller must never be handed a rectangle
             * that runs off the buffer it is about to paint. */
            int page_w = v->doc->GetWidth();
            int page_h = v->doc->GetHeight();
            if (x < 0) {
                w += x;
                x = 0;
            }
            if (y < 0) {
                h += y;
                y = 0;
            }
            if (x >= page_w || y >= page_h)
                continue;
            if (x + w > page_w)
                w = page_w - x;
            if (y + h > page_h)
                h = page_h - y;
            if (w <= 0 || h <= 0)
                continue;
            out[written * 4 + 0] = x;
            out[written * 4 + 1] = y;
            out[written * 4 + 2] = w;
            out[written * 4 + 3] = h;
            written++;
        }
        *count = written;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_page_image_rects threw");
    }
}

int cre_inline_borders(cre_view* v, int* out) {
    SETTER_PROLOGUE(v);
    if (!out)
        return record(v, CRE_ERR_ARG, "no output given");
    *out = v->doc ? v->inline_borders : 0;
    return CRE_OK;
}

/* ------------------------------------------------------------------------ *
 * table of contents
 * ------------------------------------------------------------------------ */

int cre_toc_count(cre_view* v, int* out) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out)
        return record(v, CRE_ERR_ARG, "no output given");
    try {
        v->doc->checkRender();
        v->doc->getFlatToc(v->toc_snapshot);
        v->toc_snapshot_ready = true;
        *out = v->toc_snapshot.length();
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_toc_count threw");
    }
}

int cre_toc_entry(cre_view* v, int index,
                  int* depth,
                  char* title, size_t title_len, size_t* title_needed,
                  int* page,
                  char* pos, size_t pos_len, size_t* pos_needed) {
    if (!v) return record(NULL, CRE_ERR_ARG, "no view");
    clear_error(v);
    NEED_DOC(v);
    try {
        v->doc->checkRender();
        // A count/entry enumeration shares one flattening. Other document
        // operations invalidate it, including typography and document changes.
        if (!v->toc_snapshot_ready) {
            v->doc->getFlatToc(v->toc_snapshot);
            v->toc_snapshot_ready = true;
        }
        const LVPtrVector<LVTocItem, false>& items = v->toc_snapshot;
        if (index < 0 || index >= items.length())
            return record(v, CRE_ERR_NOTFOUND, "toc entry %d of %d", index, items.length());
        LVTocItem* it = items[index];
        ldomXPointer target = it->getXPointer();
        const bool located = rendered_position(target);
        if (depth)
            *depth = it->getLevel();
        if (page)
            *page = located ? v->doc->getBookmarkPage(target) + 1 : 0;
        int rc = CRE_OK;
        if (title || title_needed) {
            int r = put_str32(v, it->getName(), title, title_len, title_needed);
            if (r != CRE_OK)
                rc = r;
        }
        if (pos || pos_needed) {
            int r = put_str32(v, located ? target.toString() : it->getPath(), pos, pos_len, pos_needed);
            if (r != CRE_OK)
                rc = r;
        }
        return rc;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_toc_entry threw");
    }
}

/* ------------------------------------------------------------------------ *
 * the book's own page list
 * ------------------------------------------------------------------------ */

/* getPageMap() is LVDocView's, and it hands back the container the document
 * built when it parsed the book's `page-list` navigation (EPUB 3) or its
 * `page-map` (EPUB 2). It is NULL for a document that has neither and empty
 * for one whose list did not resolve, and both of those are "this book has no
 * page list" rather than a failure.
 *
 * updatePageMapInfo fills in each item's own page number in the CURRENT
 * layout, which is the only part of the entry that moves when the type does,
 * and it is called under checkRender for the reason every other call in this
 * file is: an item's page is meaningless before the document has been laid
 * out. */
static LVPageMap* page_map_of(cre_view* v) {
    v->doc->checkRender();
    LVPageMap* map = v->doc->getPageMap();
    if (!map)
        return NULL;
    if (!map->hasValidPageInfo())
        v->doc->updatePageMapInfo(map);
    return map;
}

int cre_page_list_count(cre_view* v, int* out) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    if (!out)
        return record(v, CRE_ERR_ARG, "no output given");
    try {
        LVPageMap* map = page_map_of(v);
        *out = map ? map->getChildCount() : 0;
        return CRE_OK;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_page_list_count threw");
    }
}

int cre_page_list_entry(cre_view* v, int index,
                        char* label, size_t label_len, size_t* label_needed,
                        int* page,
                        char* pos, size_t pos_len, size_t* pos_needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        LVPageMap* map = page_map_of(v);
        int count = map ? map->getChildCount() : 0;
        if (index < 0 || index >= count)
            return record(v, CRE_ERR_NOTFOUND, "page list entry %d of %d", index, count);
        LVPageMapItem* it = map->getChild(index);
        if (page)
            *page = it->getPage() + 1;
        int rc = CRE_OK;
        if (label || label_needed) {
            int r = put_str32(v, it->getLabel(), label, label_len, label_needed);
            if (r != CRE_OK)
                rc = r;
        }
        if (pos || pos_needed) {
            int r = put_str32(v, it->getPath(), pos, pos_len, pos_needed);
            if (r != CRE_OK)
                rc = r;
        }
        return rc;
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_page_list_entry threw");
    }
}

/* ------------------------------------------------------------------------ *
 * metadata
 * ------------------------------------------------------------------------ */

int cre_get_title(cre_view* v, char* buf, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        return put_str32(v, v->doc->getTitle(), buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_get_title threw");
    }
}

int cre_get_author(cre_view* v, char* buf, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        return put_str32(v, v->doc->getAuthors(), buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_get_author threw");
    }
}

int cre_get_language(cre_view* v, char* buf, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        return put_str32(v, v->doc->getLanguage(), buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_get_language threw");
    }
}

int cre_get_description(cre_view* v, char* buf, size_t len, size_t* needed) {
    SETTER_PROLOGUE(v);
    NEED_DOC(v);
    try {
        return put_str32(v, v->doc->getDescription(), buf, len, needed);
    } catch (...) {
        return record(v, CRE_ERR_INTERNAL, "cre_get_description threw");
    }
}

/* ------------------------------------------------------------------------ *
 * errors
 * ------------------------------------------------------------------------ */

const char* cre_last_error(const cre_view* v) {
    if (!v)
        return g_err;
    return v->err;
}
