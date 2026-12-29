/* Engine behavior regressions for patches 0006 and 0007.
 * SPDX-License-Identifier: GPL-2.0-or-later
 * Usage: crengine_css_compat_test FONTDIR
 * Run on the Max alongside the shim test. No device is touched.
 */
#include "crengine_shim.h"
#include <lvdocview.h>
#include <lvgraydrawbuf.h>
#include <lvstreamutils.h>
#include <ldomdocument.h>
#include <ldomnode.h>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

static void require(bool condition, const char* name) {
    if (!condition) {
        std::fprintf(stderr, "css compatibility FAILED: %s\n", name);
        std::exit(1);
    }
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

static const char* base_css =
    "html, body, section, p { display: block; }"
    "head, title, style { display: none; }"
    "body { font-family: serif; font-size: 24px; }"
    "p { margin: 0; padding: 0; text-indent: 0; }";

static std::string book(const char* inline_style) {
    return std::string("<!DOCTYPE html><html xmlns:epub=\"http://www.idpf.org/2007/ops\">"
        "<head><title>CSS regression</title></head><body>"
        "<p id=\"target\" class=\"target\" lang=\"en-GB\" "
        "epub:type=\"frontmatter titlepage\" style=\"") + inline_style +
        "\">The duplicate title and author.</p>"
        "<p id=\"after\">Visible title illustration and book text.</p></body></html>";
}

static void load(LVDocView& view, const char* css, const char* inline_style) {
    view.setDocumentCacheAllowed(false);
    view.setViewMode(DVM_PAGES, 1);
    view.setPageHeaderInfo(0);
    view.setFontSize(24);
    view.setStyleSheet(lString8((std::string(base_css) + css).c_str()));
    std::string html = book(inline_style);
    require(view.LoadDocument(LVCreateStringStream(lString8(html.c_str())), U"css-regression.html"),
            "load fixture");
}

static std::vector<unsigned char> pixels(LVDocView& view, int width, int height) {
    view.Resize(width, height);
    view.Render();
    view.goToPage(0);
    LVGrayDrawBuf draw(width, height, 8);
    view.Draw(draw, false);
    std::vector<unsigned char> result;
    for (int y = 0; y < height; ++y) {
        const unsigned char* row = draw.GetScanLine(y);
        result.insert(result.end(), row, row + width);
    }
    return result;
}

static void check_case(const char* name, const char* css, bool hidden,
                       const char* inline_style = "") {
    LVDocView actual(8, true);
    LVDocView reference(8, true);
    load(actual, css, inline_style);
    load(reference, "", "display:none");
    // Reusing the same view in portrait, landscape, then portrait exercises
    // the dimension-independent style reuse introduced by patch 0003.
    const int widths[] = { 320, 480, 320 };
    const int heights[] = { 480, 320, 480 };
    for (int pass = 0; pass < 3; ++pass) {
        std::vector<unsigned char> got = pixels(actual, widths[pass], heights[pass]);
        std::vector<unsigned char> expected = pixels(reference, widths[pass], heights[pass]);
        ldomNode* target = find_id(actual.getDocument()->getRootNode(), "target");
        ldomNode* after = find_id(actual.getDocument()->getRootNode(), "after");
        require(target && after, "fixture nodes retained in DOM");
        if (((target->getStyle()->display == css_d_none) != hidden)
                || ((target->getRendMethod() == erm_invisible) != hidden)
                || ((got == expected) != hidden)) {
            std::fprintf(stderr,
                "%s: pass=%d hidden=%d display=%d render_method=%d pixels_equal=%d pages=%d/%d\n",
                name, pass, hidden, (int)target->getStyle()->display,
                (int)target->getRendMethod(), got == expected,
                actual.getPageCount(), reference.getPageCount());
        }
        require((target->getStyle()->display == css_d_none) == hidden, name);
        require((target->getRendMethod() == erm_invisible) == hidden, name);
        require(after->getRendMethod() != erm_invisible, "following content remains visible");
        // Equal pixels and page counts to real display:none prove that the
        // duplicate neither draws nor consumes layout space.
        require((got == expected) == hidden, name);
        if (hidden)
            require(actual.getPageCount() == reference.getPageCount(), name);
    }
    std::printf("css compatibility: %s\n", name);
}

// Compare CSS-wide reset behavior to the explicit standard value, including
// direction and cascade. A text-align:initial declaration cannot be ignored.
static void alignment_case(const char* name, const char* actual_css,
                           const char* expected_css) {
    LVDocView actual(8, true), expected(8, true);
    load(actual, actual_css, "");
    load(expected, expected_css, "");
    for (int width : {320, 480, 320}) {
        auto a = pixels(actual, width, 480);
        auto b = pixels(expected, width, 480);
        require(a == b, name);
        auto sa = find_id(actual.getDocument()->getRootNode(), "target")->getStyle();
        auto sb = find_id(expected.getDocument()->getRootNode(), "target")->getStyle();
        require(sa->text_align == sb->text_align && sa->text_align_last == sb->text_align_last, name);
    }
    std::printf("css alignment: %s\n", name);
}

int main(int argc, char** argv) {
    require(argc == 2, "usage: crengine_css_compat_test FONTDIR");
    cre_view* fonts = NULL;
    require(cre_create(&fonts) == CRE_OK, "font manager init");
    require(cre_set_font_dir(fonts, argv[1]) == CRE_OK, "register fixture fonts");

    check_case("namespaced selector after namespace declaration",
        "@charset \"utf-8\"; @namespace epub \"http://www.idpf.org/2007/ops\";"
        "p[epub|type~=\"titlepage\"] {display:none}", true);
    check_case("ordinary pipe-equals attribute operator",
        "p[lang|=\"en\"] {display:none}", true);
    check_case("attribute token matching does not match substring",
        "p[epub|type~=\"title\"] {display:none}", false);
    check_case("unknown statement preserves next rule",
        "@unknown url(\"semi;brace}inside\"); .target {display:none}", true);
    check_case("unsupported nested blocks do not leak rules",
        "@media print { @supports (display:grid) { .target {display:none} }"
        ".target {display:none} } p {color:black}", false);
    check_case("quoted escaped and commented block delimiters",
        "@unknown { x { content:\"escaped \\\" } ;\"; /* } */ }"
        " y { content:'}'; } } .target {display:none}", true);
    check_case("multiple statement at-rules",
        "@namespace a 'urn:first'; @namespace b 'urn:second';"
        ".target {display:none}", true);
    check_case("truncated unsupported block remains ignored",
        "@supports (color:black) { .target {display:none}", false);
    check_case("unknown declaration strings do not create declarations",
        ".target { --ignored:';left:-999em;'; position:absolute }", false);
    check_case("unknown declaration nested blocks do not create declarations",
        ".target { --ignored:{left:-999em;}; position:absolute }", false);
    check_case("unknown declaration quoted closing brace preserves next declaration",
        ".target { --ignored:'}'; display:none }", true);

    check_case("Standard Ebooks title duplicate",
        "@namespace epub 'http://www.idpf.org/2007/ops';"
        "p[epub|type~=\"titlepage\"] {left:-999em;position:absolute}", true);
    check_case("reverse property order",
        ".target {position:absolute;left:-999em}", true);
    check_case("properties in different matching rules",
        "p {position:absolute} .target {left:-999em}", true);
    check_case("later offset reset",
        ".target {left:-999em;position:absolute} .target {left:0}", false);
    check_case("later position reset",
        ".target {left:-999em;position:absolute} .target {position:static}", false);
    check_case("auto offset reset",
        ".target {left:-999em;position:absolute;left:auto}", false);
    check_case("initial position reset",
        ".target {left:-999em;position:absolute;position:initial}", false);
    check_case("unset position reset",
        ".target {left:-999em;position:absolute;position:unset}", false);
    check_case("initial offset reset",
        ".target {left:-999em;position:absolute;left:initial}", false);
    check_case("unset offset reset",
        ".target {left:-999em;position:absolute;left:unset}", false);
    check_case("important position reset",
        ".target {position:initial!important} .target {left:-999em;position:absolute}", false);
    check_case("important offset reset",
        ".target {left:unset!important} .target {left:-999em;position:absolute}", false);
    check_case("important offset survives ordinary reset",
        ".target {left:-999em!important;position:absolute} .target {left:0}", true);
    check_case("important position survives ordinary reset",
        ".target {position:absolute!important;left:-999em} .target {position:static}", true);
    check_case("later important offset reset",
        ".target {left:-999em!important;position:absolute} .target {left:0!important}", false);
    check_case("selector specificity wins independent cascade",
        "#target {left:0} .target {position:absolute;left:-999em}", false);
    check_case("inline offset reset",
        ".target {left:-999em;position:absolute}", false, "left:0");
    check_case("inline absolute declaration",
        "", true, "left:-999em;position:absolute");
    check_case("important stylesheet wins inline reset",
        ".target {left:-999em!important;position:absolute}", true, "left:0");
    check_case("mild negative offset stays visible",
        ".target {left:-1em;position:absolute}", false);
    check_case("relative positioning stays visible",
        ".target {left:-999em;position:relative}", false);
    check_case("fixed positioning stays visible",
        ".target {left:-999em;position:fixed}", false);
    check_case("static positioning stays visible",
        ".target {left:-999em}", false);
    check_case("other units remain outside compatibility rule",
        ".target {left:-999px;position:absolute}", false);
    check_case("invalid position value cannot hide text",
        ".target {left:-999em;position:absolute garbage}", false);
    check_case("invalid offset value cannot hide text",
        ".target {left:-999em garbage;position:absolute}", false);
    alignment_case("initial resets header-like centering",
        "body{ text-align:right } .target{text-align:center;text-align:initial}",
        "body{ text-align:right } .target{text-align:start}");
    alignment_case("initial follows RTL direction",
        "body{direction:rtl} .target{text-align:center;text-align:initial}",
        "body{direction:rtl} .target{text-align:start}");
    alignment_case("unset inherits instead of resetting to start",
        "body{text-align:right} .target{text-align:center;text-align:unset}",
        "body{text-align:right} .target{text-align:inherit}");
    alignment_case("important initial beats later ordinary alignment",
        ".target{text-align:initial!important;text-align:center}",
        ".target{text-align:start!important}");
    alignment_case("last-line initial is auto",
        ".target{text-align:justify;text-align-last:center;text-align-last:initial}",
        ".target{text-align:justify;text-align-last:auto}");
    alignment_case("last-line unset inherits",
        "body{text-align-last:right} .target{text-align-last:center;text-align-last:unset}",
        "body{text-align-last:right} .target{text-align-last:inherit}");
    check_case("attribute descendant after element", "body [class~=target]{display:none}", true);
    check_case("attribute descendant after attribute", "[class~=absent] [class~=target]{display:none}", false);
    check_case("attribute descendant requires matching ancestor", "section [class~=target]{display:none}", false);
    check_case("pseudo descendant after element", "body :first-child{display:none}", true);
    check_case("pseudo descendant requires matching ancestor", "section :first-child{display:none}", false);
    check_case("compound attribute remains on same element", "body[class~=target]{display:none}", false);
    check_case("explicit attribute child", "body > [class~=target]{display:none}", true);
    std::string ordered = ".target{position:absolute;left:-999em}";
    for (int i = 0; i < 2000; ++i) {
        ordered += ".unused" + std::to_string(i) + "{left:-999em}";
        if (i == 500) ordered += "#target{left:0}";
        if (i == 1000) ordered += ".unused,.target{left:-999em}";
        if (i == 1500) ordered += "p.target{left:-999em}";
    }
    check_case("long sorted list preserves higher specificity", ordered.c_str(), false);
    ordered += "#target,.unused{left:-999em}";
    check_case("reversed selector group retains later source order", ordered.c_str(), true);
    ordered += ".target{left:0!important}";
    check_case("lower specificity important reset after long list", ordered.c_str(), false);
    ordered += "#target{left:-999em!important}";
    check_case("important specificity after long list", ordered.c_str(), true);
    cre_destroy(fonts);
    std::puts("css compatibility: all cases passed");
    return 0;
}
