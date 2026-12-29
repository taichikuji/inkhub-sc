/* Font-variant cascade and rendering regression, patch 0013.
 * SPDX-License-Identifier: GPL-2.0-or-later
 * Usage: crengine_numeric_variant_test FONTDIR (native build on Max only).
 */
#include "crengine_shim.h"
#include <lvdocview.h>
#include <lvgraydrawbuf.h>
#include <lvstreamutils.h>
#include <ldomdocument.h>
#include <ldomnode.h>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>

static void require(bool ok, const char* name) {
    if (!ok) { std::fprintf(stderr, "font variant FAILED: %s\n", name); std::exit(1); }
}
static ldomNode* find_id(ldomNode* node, const char* id) {
    if (!node->isElement()) return NULL;
    if (node->getAttributeValue("id") == Utf8ToUnicode(id)) return node;
    for (int i = 0; i < node->getChildCount(); ++i) {
        ldomNode* found = find_id(node->getChildNode(i), id);
        if (found) return found;
    }
    return NULL;
}
static void load(LVDocView& view, const char* parent, const char* target,
                 const char* inline_style = "") {
    view.setDocumentCacheAllowed(false);
    view.setViewMode(DVM_PAGES, 1);
    view.setPageHeaderInfo(0);
    view.setFontSize(24);
    std::string css = "html,body {display:block} head,title {display:none}"
        "body{font-family:serif;font-size:24px;margin:0;padding:0;";
    css += parent;
    css += "}table{display:table}tbody{display:table-row-group}tr{display:table-row}"
        "td{display:table-cell;padding:2px}#target{";
    css += target;
    css += "}";
    view.setStyleSheet(lString8(css.c_str()));
    std::string html = "<!DOCTYPE html><html><head><title>Numeric variants</title></head>"
        "<body><table id=\"target\" style=\"";
    html += inline_style;
    html += "\"><tbody><tr><td id=\"leaf\">1234567890 1/2 17th Abc fi</td>"
        "<td>24680 Abc fi</td></tr></tbody></table></body></html>";
    require(view.LoadDocument(LVCreateStringStream(lString8(html.c_str())), U"numeric-variants.html"),
            "load table fixture");
}
static std::vector<unsigned char> pixels(LVDocView& view, int w, int h) {
    view.Resize(w, h);
    view.Render();
    view.goToPage(0);
    LVGrayDrawBuf draw(w, h, 8);
    view.Draw(draw, false);
    std::vector<unsigned char> result;
    for (int y = 0; y < h; ++y) {
        const unsigned char* row = draw.GetScanLine(y);
        result.insert(result.end(), row, row + w);
    }
    return result;
}
// Reference has no inherited features: an explicit declaration describes the
// expected complete result. Compare actual page pixels as well as computed
// features so a cascade-only fix that fails to reach font selection is caught.
static void check(const char* name, const char* parent, const char* target,
                  lUInt32 expected, const char* reference_css, const char* inline_style = "") {
    LVDocView actual(8, true), reference(8, true);
    load(actual, parent, target, inline_style);
    load(reference, "font-variant:normal", reference_css);
    const int widths[] = {320, 480, 320}, heights[] = {480, 320, 480};
    for (int pass = 0; pass < 3; ++pass) {
        std::vector<unsigned char> got = pixels(actual, widths[pass], heights[pass]);
        std::vector<unsigned char> want = pixels(reference, widths[pass], heights[pass]);
        const char* ids[] = {"target", "leaf"};
        for (const char* id : ids) {
            ldomNode* node = find_id(actual.getDocument()->getRootNode(), id);
            require(node != NULL, "table and descendant retained");
            css_style_ref_t style = node->getStyle();
            if ((lUInt32)style->font_features.value != expected)
                std::fprintf(stderr, "%s %s pass%d features=%x expected=%x\n", name, id,
                             pass, (unsigned)style->font_features.value, (unsigned)expected);
            require((lUInt32)style->font_features.value == expected, name);
            require(style->font_variant_specified == 0 && style->font_variant_inherit == 0
                && style->font_variant_important == 0 && style->font_variant_importance == 0,
                "cached style has no transient cascade masks");
        }
        require(got == want, name);
        require(actual.getPageCount() == reference.getPageCount(), name);
    }
    std::printf("font variant: %s\n", name);
}
int main(int argc, char** argv) {
    require(argc == 2, "usage: crengine_numeric_variant_test FONTDIR");
    cre_view* fonts = NULL;
    require(cre_create(&fonts) == CRE_OK, "font manager init");
    require(cre_set_font_dir(fonts, argv[1]) == CRE_OK, "register fixture fonts");
    const lUInt32 old = LFNT_OT_FEATURES_P_ONUM, tab = LFNT_OT_FEATURES_P_TNUM;
    const lUInt32 caps = LFNT_OT_FEATURES_P_SMCP, lig = LFNT_OT_FEATURES_M_LIGA;
    const char* parent = "font-variant-numeric:oldstyle-nums";
    check("publisher table replaces body oldstyle", parent, "font-variant-numeric:tabular-nums",
          tab, "font-variant-numeric:tabular-nums");
    check("unspecified numeric inherits", parent, "", old, "font-variant-numeric:oldstyle-nums");
    check("explicit inherit replaces earlier declaration", parent,
          "font-variant-numeric:tabular-nums;font-variant-numeric:inherit", old,
          "font-variant-numeric:oldstyle-nums");
    check("unset inherits", parent, "font-variant-numeric:tabular-nums;font-variant-numeric:unset",
          old, "font-variant-numeric:oldstyle-nums");
    check("normal resets inherited numeric", parent, "font-variant-numeric:normal", 0, "font-variant:normal");
    check("initial resets inherited numeric", parent, "font-variant-numeric:initial", 0, "font-variant:normal");
    check("later numeric replaces entire value", parent,
          "font-variant-numeric:oldstyle-nums slashed-zero;font-variant-numeric:tabular-nums", tab,
          "font-variant-numeric:tabular-nums");
    check("independent caps survives numeric longhand",
          "font-variant-caps:small-caps;font-variant-numeric:oldstyle-nums",
          "font-variant-numeric:tabular-nums", caps | tab, "font-variant:small-caps tabular-nums");
    check("numeric survives independent caps longhand", parent, "font-variant-caps:small-caps",
          old | caps, "font-variant:small-caps oldstyle-nums");
    check("caps shorthand resets numeric", parent, "font-variant:small-caps", caps, "font-variant:small-caps");
    check("numeric shorthand resets inherited caps", "font-variant:small-caps oldstyle-nums",
          "font-variant:tabular-nums", tab, "font-variant:tabular-nums");
    check("shorthand normal resets all", "font-variant:small-caps oldstyle-nums",
          "font-variant:normal", 0, "font-variant:normal");
    check("shorthand inherit resets prior local features", "font-variant:oldstyle-nums",
          "font-variant:small-caps;font-variant:inherit", old, "font-variant:oldstyle-nums");
    check("same-node categories combine", "", "font-variant-caps:small-caps;font-variant-numeric:tabular-nums",
          caps | tab, "font-variant:small-caps tabular-nums");
    check("caps important does not block numeric", parent,
          "font-variant-caps:small-caps!important;font-variant-numeric:tabular-nums", caps | tab,
          "font-variant:small-caps tabular-nums");
    check("numeric important does not block caps", parent,
          "font-variant-numeric:tabular-nums!important;font-variant-caps:small-caps", caps | tab,
          "font-variant:small-caps tabular-nums");
    check("important numeric resists later ordinary", parent,
          "font-variant-numeric:tabular-nums!important;font-variant-numeric:oldstyle-nums", tab,
          "font-variant-numeric:tabular-nums");
    check("later important numeric wins", parent,
          "font-variant-numeric:oldstyle-nums!important;font-variant-numeric:tabular-nums!important", tab,
          "font-variant-numeric:tabular-nums");
    check("shorthand affects unprotected categories", parent,
          "font-variant-numeric:tabular-nums!important;font-variant:small-caps", caps | tab,
          "font-variant:small-caps tabular-nums");
    check("important shorthand protects each category", parent,
          "font-variant:small-caps!important;font-variant-numeric:tabular-nums", caps,
          "font-variant:small-caps");
    check("parent important does not prevent child value", "font-variant-numeric:oldstyle-nums!important",
          "font-variant-numeric:tabular-nums", tab, "font-variant-numeric:tabular-nums");
    check("inline value overrides stylesheet", parent, "font-variant-numeric:oldstyle-nums", tab,
          "font-variant-numeric:tabular-nums", "font-variant-numeric:tabular-nums");
    check("important stylesheet resists ordinary inline", parent, "font-variant-numeric:tabular-nums!important",
          tab, "font-variant-numeric:tabular-nums", "font-variant-numeric:oldstyle-nums");
    check("numeric reset preserves ligatures", "font-variant:no-common-ligatures oldstyle-nums",
          "font-variant-numeric:normal", lig, "font-variant-ligatures:no-common-ligatures");
    check("explicit ligature reset preserves numeric", "font-variant:no-common-ligatures oldstyle-nums",
          "font-variant-ligatures:normal", old, "font-variant-numeric:oldstyle-nums");
    const char* invalid[] = {"oldstyle-nums lining-nums", "tabular-nums proportional-nums",
        "diagonal-fractions stacked-fractions", "tabular-nums tabular-nums", "slashed-zero slashed-zero",
        "tabular-nums garbage", "normal tabular-nums", "inherit tabular-nums", "initial normal", "none",
        "tabular-nums!important garbage"};
    for (const char* value : invalid) {
        std::string css = "font-variant-numeric:oldstyle-nums;font-variant-numeric:";
        css += value;
        check(value, "", css.c_str(), old, "font-variant-numeric:oldstyle-nums");
    }
    check("numeric categories combine in any order", parent,
          "font-variant-numeric:slashed-zero ordinal tabular-nums lining-nums diagonal-fractions",
          tab | LFNT_OT_FEATURES_P_LNUM | LFNT_OT_FEATURES_P_ZERO | LFNT_OT_FEATURES_P_ORDN | LFNT_OT_FEATURES_P_FRAC,
          "font-variant-numeric:lining-nums tabular-nums diagonal-fractions ordinal slashed-zero");
    check("invalid shorthand numeric conflict preserves earlier value", "",
          "font-variant:oldstyle-nums;font-variant:small-caps tabular-nums proportional-nums",
          old, "font-variant:oldstyle-nums");
    check("shorthand none disables all ligatures", "font-variant:small-caps oldstyle-nums",
          "font-variant:none", LFNT_OT_FEATURES_M_LIGA | LFNT_OT_FEATURES_M_CALT
              | LFNT_OT_FEATURES_M_DLIG | LFNT_OT_FEATURES_M_HLIG,
          "font-variant-ligatures:no-common-ligatures no-contextual no-discretionary-ligatures no-historical-ligatures");
    check("caps inherit replaces earlier local caps", "font-variant:small-caps oldstyle-nums",
          "font-variant-caps:all-small-caps;font-variant-caps:inherit", caps | old,
          "font-variant:small-caps oldstyle-nums");
    cre_destroy(fonts);
    std::puts("font variant: all cases passed");
    return 0;
}
