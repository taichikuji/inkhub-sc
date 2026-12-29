/* Table layout regressions for engine patches 0008, 0009, 0012 and 0018.
 * SPDX-License-Identifier: GPL-2.0-or-later
 * Usage: crengine_table_fit_test FONTDIR
 * Actual font metrics, cell rectangles, rendered pixels and cache reopen.
 */
#include "crengine_shim.h"
#include <lvdocview.h>
#include <lvgraydrawbuf.h>
#include <lvstreamutils.h>
#include <ldomdocument.h>
#include <ldomnode.h>
#include <lvrend.h>
#include <crlog.h>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>
#include <unistd.h>

static void require(bool yes, const char* message) {
    if (!yes) {
        std::fprintf(stderr, "table fitting FAILED: %s\n", message);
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

static ldomNode* node(LVDocView& view, const char* id) {
    ldomNode* found = find_id(view.getDocument()->getRootNode(), id);
    require(found != NULL, id);
    return found;
}

static const char* css =
    "html,body,p,div {display:block} head,title,style {display:none}"
    "body {font-family:serif; font-size:32px; margin:0; padding:0}"
    "p {margin:0; padding:0; text-indent:0}"
    "table {display:table; width:100%; border-collapse:collapse; margin:0; padding:0}"
    "tbody {display:table-row-group} thead {display:table-header-group} "
    "tfoot {display:table-footer-group} caption {display:table-caption} tr {display:table-row}"
    "td,th {display:table-cell; border:1px solid; padding:2px; text-indent:0}"
    "span {display:inline} .large {font-size:150%} col {display:table-column}"
    ".nowrap {white-space:nowrap}"
    ".impossible td {padding:300px} .hidden {display:none}";

static std::string fixture(const char* content, bool cache_padding = false) {
    std::string html = "<!DOCTYPE html><html><head><title>Table fitting</title></head><body>";
    html += content;
    if (cache_padding) {
        // Writing has a 30 kB floor, but ParseDocument only checks its cache
        // above DOCUMENT_CACHING_MIN_SIZE (64 KiB). Exceed both thresholds.
        html += "<div class=\"hidden\">";
        html.append(70000, 'x');
        html += "</div>";
    }
    html += "</body></html>";
    return html;
}

static const char* wide_table =
    "<p id=\"outside\">Ordinary text.</p>"
    "<table id=\"wide\"><tbody>"
    "<tr><td id=\"a\"><span id=\"large\" class=\"large\">Extraordinary</span></td>"
    "<td id=\"b\" rowspan=\"2\">International</td><td id=\"c\">Extraordinary</td></tr>"
    "<tr><td id=\"d\">International</td><td id=\"e\">Extraordinary</td></tr>"
    "<tr><td id=\"span\" colspan=\"3\">International Extraordinary International</td></tr>"
    "</tbody></table>"
    "<table><tr><td id=\"regular\">One</td><td>Two</td></tr></table>";

static void configure(LVDocView& view, bool cache) {
    view.setDocumentCacheAllowed(cache);
    view.setMinFileSizeToCache(30000);
    view.setViewMode(DVM_PAGES, 1);
    view.setPageHeaderInfo(0);
    view.setShowCover(false);
    view.setFontSize(32);
    view.setPageMargins(lvRect(0, 0, 0, 0));
    view.setStyleSheet(lString8(css));
    // Match the persisted viewport before LoadDocument, so cache reopen can
    // reuse saved pagination instead of accidentally testing a fresh reflow.
    view.Resize(360, 900);
}

static void load(LVDocView& view, const char* content) {
    configure(view, false);
    std::string html = fixture(content);
    require(view.LoadDocument(LVCreateStringStream(lString8(html.c_str())), U"table-fit.html"), "load table fixture");
}

static std::vector<unsigned char> render(LVDocView& view, int width, int height) {
    view.Resize(width, height);
    view.Render();
    view.goToPage(0);
    LVGrayDrawBuf draw(width, height, 8);
    view.Draw(draw, false);
    std::vector<unsigned char> result;
    for (int y = 0; y < height; ++y) {
        const unsigned char* line = draw.GetScanLine(y);
        result.insert(result.end(), line, line + width);
    }
    return result;
}

static void words_fit(LVDocView& view, const char* id) {
    ldomNode* cell = node(view, id);
    int maximum = 0, minimum = 0;
    getRenderedWidths(cell, maximum, minimum, REND_DIRECTION_LTR, true,
                      view.getDocument()->getRenderBlockRenderingFlags());
    lvRect box;
    cell->getAbsRect(box);
    if (minimum > box.width())
        std::fprintf(stderr, "%s: word minimum %d > cell width %d\n", id, minimum, box.width());
    require(minimum <= box.width(), "whole longest word fits its real cell rectangle");
    require(box.width() > 0 && box.height() > 0, "cell has nonempty layout");
}

static void check_wide(LVDocView& view, bool fitted) {
    int ordinary = node(view, "outside")->getFont()->getSize();
    int cell = node(view, "b")->getFont()->getSize();
    int large = node(view, "large")->getFont()->getSize();
    require(ordinary == 32, "outside text keeps its size");
    require(node(view, "regular")->getFont()->getSize() == ordinary, "next fitting table keeps its size");
    require(cell >= 8, "type never falls below engine minimum");
    require((cell < ordinary) == fitted, "type shrinks only when intrinsic minimum overflows");
    require(large > cell, "larger inline type retains hierarchy");
    require(std::abs(large * 2 - cell * 3) <= 3, "table scales mixed font sizes proportionally");
    require(node(view, "b")->getStyle()->font_size.value == 32 * 256,
            "authored computed font size is preserved for relayout");
    const char* ids[] = {"a", "b", "c", "d", "e", "span"};
    for (const char* id : ids) words_fit(view, id);
    lvRect table, left, right, spanning;
    node(view, "wide")->getAbsRect(table);
    node(view, "a")->getAbsRect(left);
    node(view, "c")->getAbsRect(right);
    node(view, "span")->getAbsRect(spanning);
    require(left.left >= table.left && right.right <= table.right, "grid stays within table");
    require(spanning.width() >= left.width() + right.width(), "colspan still spans columns");
}

static void check_relayout() {
    LVDocView view(8, true);
    load(view, wide_table);
    std::vector<unsigned char> portrait = render(view, 360, 900);
    check_wide(view, true);
    int first_size = node(view, "b")->getFont()->getSize();
    render(view, 1200, 900);
    check_wide(view, false);
    require(render(view, 360, 900) == portrait, "portrait pixels return exactly after width-only relayout");
    check_wide(view, true);
    require(node(view, "b")->getFont()->getSize() == first_size, "repeated relayout does not accumulate shrinking");
    // This changes the root-font render context and takes the full style
    // initialization path, including rebuilding its style-to-font map.
    // The fixture's explicit 32px body still has the same authored type.
    view.setFontSize(40);
    render(view, 360, 900);
    check_wide(view, true);
    std::puts("table fitting: measured words, hierarchy, grid, spans and width-only relayout");
}


// The original Wealth of Nations appendix table: the two THEAD rows are
// already in order and the first cell spans both. The old header-reordering
// code moved the second row before the first, making Period span into TBODY
// and shifting its first row into a phantom fourth column.
static const char* appendix_caption =
    "<caption>An account of the quantity of foreign salt imported into Scotland, and of Scots salt delivered duty free from the works there for the fishery, from the 5th of April 1771 to the 5th of April 1782, with a medium of both for one year.</caption>";
static const char* appendix_head =
    "<thead><tr><th id=\"period\" rowspan=\"2\">Period</th>"
    "<th id=\"foreign\">Foreign salt imported</th>"
    "<th id=\"scots\">Scots salt delivered from the works</th></tr>"
    "<tr><th id=\"foreign-unit\">Bushels</th><th id=\"scots-unit\">Bushels</th></tr></thead>";
static const char* appendix_body =
    "<tbody><tr><th id=\"dates\" scope=\"row\">From the 5th of April 1771, to the 5th of April 1782.</th>"
    "<td id=\"foreign-total\">936,974</td><td id=\"scots-total\">168,226</td></tr>"
    "<tr><th id=\"medium\" scope=\"row\">Medium for one year</th>"
    "<td id=\"foreign-medium\">85,179⁵⁄₁₁</td><td id=\"scots-medium\">15,293³⁄₁₁</td></tr></tbody>";

static std::string appendix_table(bool move_header = false) {
    std::string result = "<table id=\"appendix-table\">";
    result += appendix_caption;
    result += move_header ? appendix_body : appendix_head;
    result += move_header ? appendix_head : appendix_body;
    result += "</table>";
    return result;
}

static lvRect rectangle(LVDocView& view, const char* id) {
    lvRect result;
    node(view, id)->getAbsRect(result);
    return result;
}

static void check_appendix_grid(LVDocView& view) {
    lvRect period = rectangle(view, "period");
    lvRect foreign = rectangle(view, "foreign");
    lvRect scots = rectangle(view, "scots");
    lvRect units = rectangle(view, "foreign-unit");
    lvRect dates = rectangle(view, "dates");
    lvRect medium = rectangle(view, "medium");
    require(period.top == foreign.top && foreign.top == scots.top,
            "appendix first header row stays together");
    require(units.top > foreign.top && units.bottom == period.bottom,
            "appendix units stay below headings inside the Period rowspan");
    require(dates.top == period.bottom && medium.top > dates.top,
            "appendix rowspan ends before the first body row");
    const char* columns[][4] = {
        {"period", "dates", "medium", NULL},
        {"foreign", "foreign-unit", "foreign-total", "foreign-medium"},
        {"scots", "scots-unit", "scots-total", "scots-medium"}
    };
    for (const auto& column : columns) {
        lvRect heading = rectangle(view, column[0]);
        for (int i = 1; i < 4 && column[i]; ++i) {
            lvRect cell = rectangle(view, column[i]);
            if (cell.left != heading.left || cell.right != heading.right)
                std::fprintf(stderr, "%s [%d,%d] != %s [%d,%d]\n", column[i],
                    cell.left, cell.right, column[0], heading.left, heading.right);
            require(cell.left == heading.left && cell.right == heading.right,
                    "appendix body and units align with their three header columns");
        }
    }
    require(period.right == foreign.left && foreign.right == scots.left,
            "appendix three columns are adjacent");
    lvRect table = rectangle(view, "appendix-table");
    require(std::abs(scots.right - table.right) <= 1,
            "appendix last column reaches table right edge with no phantom fourth column");
    std::puts("table grid: ordered two-row header, bounded rowspan and three aligned columns");
}

static void check_appendix_border(LVDocView& view, const std::vector<unsigned char>& pixels,
                                  int width, int height) {
    lvRect last = rectangle(view, "scots-medium");
    int y = (last.top + last.bottom) / 2;
    require(y > 0 && y < height, "appendix last row is on the rendered test page");
    // Collapsed borders lie on the shared cell edge; allow either pixel next
    // to it because half-border rounding differs with width and font fitting.
    bool ink = false;
    for (int x = last.right - 1; x <= last.right && x < width; ++x)
        if (x >= 0 && pixels[y * width + x] < 128) ink = true;
    require(ink, "appendix last row has a drawn right border");
}

static void check_appendix_relayout() {
    LVDocView view(8, true);
    load(view, appendix_table().c_str());
    auto portrait = render(view, 600, 1600);
    check_appendix_grid(view);
    check_appendix_border(view, portrait, 600, 1600);
    auto landscape = render(view, 1200, 900);
    check_appendix_grid(view);
    check_appendix_border(view, landscape, 1200, 900);
    require(render(view, 600, 1600) == portrait,
            "appendix grid and border pixels return after portrait-landscape-portrait");
    check_appendix_grid(view);
    // Header relocation must continue to work when CSS places it after TBODY.
    LVDocView moved(8, true);
    load(moved, appendix_table(true).c_str());
    render(moved, 600, 1600);
    check_appendix_grid(moved);
}

static void check_appendix_cache(cre_view* fonts) {
    char directory[] = "/tmp/libra2-appendix-grid-XXXXXX";
    require(mkdtemp(directory) != NULL, "create isolated appendix cache directory");
    std::string path = std::string(directory) + "/appendix.html";
    std::string cache = std::string(directory) + "/cache";
    std::string html = fixture(appendix_table().c_str(), true);
    FILE* file = std::fopen(path.c_str(), "wb");
    require(file != NULL, "create appendix cache source");
    require(std::fwrite(html.data(), 1, html.size(), file) == html.size(), "write appendix cache source");
    require(std::fclose(file) == 0, "close appendix cache source");
    require(cre_set_cache_dir(fonts, cache.c_str(), 8) == CRE_OK, "initialize appendix cache");
    std::vector<unsigned char> original;
    {
        LVDocView first(8, true);
        configure(first, true);
        first.Resize(600, 1600);
        require(first.LoadDocument(path.c_str()), "load appendix cache source");
        original = render(first, 600, 1600);
        check_appendix_grid(first);
        check_appendix_border(first, original, 600, 1600);
        require(first.swapToCache(), "write appendix layout to cache");
    }
    {
        LVDocView reopened(8, true);
        configure(reopened, true);
        reopened.Resize(600, 1600);
        require(reopened.LoadDocument(path.c_str()), "reopen cached appendix");
        require(reopened.getDocument()->isOpenFromCache(), "appendix really reopens cache");
        require(render(reopened, 600, 1600) == original, "cached appendix draws identical border and text pixels");
        check_appendix_grid(reopened);
        render(reopened, 1200, 900);
        check_appendix_grid(reopened);
        require(render(reopened, 600, 1600) == original, "cached appendix rotates back identically");
    }
    std::puts("table grid: exact appendix cache reopen and cached rotation");
}


// A nowrap label and amount should not consume almost the entire line while
// a sentence is squeezed to its longest word. Short data remains full size.
static std::string prose_table(bool specified = false) {
    std::string result = "<p id=\"prose-outside\">Ordinary text.</p><table id=\"prose-table\">";
    if (specified)
        result += "<col style=\"width:40%\"><col style=\"width:30%\"><col style=\"width:30%\">";
    result +=
        "<tr><td id=\"prose-label\" class=\"nowrap\">Barrels full packed</td>"
        "<td id=\"prose\">But a barrel of seasteeks being only reckoned two-thirds of a barrel fully packed, one-third is deducted, which brings the bounty to</td>"
        "<td id=\"prose-number\" class=\"nowrap\">252,231</td></tr>"
        "<tr><td class=\"nowrap\">Another label</td>"
        "<td>When the herrings are entered for home consumption and pay the shilling a barrel of duty, the bounty stands as described in the preceding account.</td>"
        "<td class=\"nowrap\">126,115</td></tr>"
        "<tr><td colspan=\"3\">Total for one year</td></tr></table>"
        "<table><tr><td id=\"prose-short\">One</td><td>Two</td></tr></table>";
    return result;
}

static void check_prose(LVDocView& view, bool fitted) {
    int font = node(view, "prose")->getFont()->getSize();
    require((font < 32) == fitted, "long prose gets bounded extra type fitting only when needed");
    require(font >= 21, "prose preference reduces type by at most one-third when hard minima fit");
    require(node(view, "prose-outside")->getFont()->getSize() == 32, "prose fitting keeps outside type");
    require(node(view, "prose-short")->getFont()->getSize() == 32, "short data table is unaffected by prose preference");
    lvRect prose = rectangle(view, "prose");
    require(prose.width() >= 16 * font, "long prose receives its achievable 16em line preference");
    require(prose.width() > rectangle(view, "prose-label").width(), "long prose is wider than the nowrap label");
    words_fit(view, "prose-label");
    words_fit(view, "prose-number");
    words_fit(view, "prose");
}

static void check_prose_relayout() {
    LVDocView view(8, true);
    load(view, prose_table().c_str());
    auto portrait = render(view, 800, 1400);
    check_prose(view, true);
    render(view, 1400, 800);
    check_prose(view, false);
    require(render(view, 800, 1400) == portrait, "prose fitting returns identical portrait pixels after rotation");
    check_prose(view, true);

    LVDocView specified(8, true);
    load(specified, prose_table(true).c_str());
    render(specified, 800, 1400);
    require(node(specified, "prose")->getFont()->getSize() == 32,
            "authored column widths keep the intrinsic fitting path");
    words_fit(specified, "prose-label");
    words_fit(specified, "prose-number");

    LVDocView bounded(8, true);
    const char* sentence = "This is a long piece of prose with many short words. It has enough text to need many lines in a narrow table, but no long word needs very small type to fit.";
    std::string narrow = "<table><tr><td id=\"bounded-a\">";
    narrow += sentence;
    narrow += "</td><td id=\"bounded-b\">";
    narrow += sentence;
    narrow += "</td></tr></table>";
    load(bounded, narrow.c_str());
    render(bounded, 400, 1000);
    int bounded_font = node(bounded, "bounded-a")->getFont()->getSize();
    require(bounded_font >= 21 && bounded_font < 32, "unattainable prose target stops at the extra-reduction bound");
    require(rectangle(bounded, "bounded-a").width() >= 195 && rectangle(bounded, "bounded-b").width() >= 195,
            "bounded prose preferences share available width without starving either column");
    words_fit(bounded, "bounded-a");
    words_fit(bounded, "bounded-b");
    std::puts("table prose: usable line width, nowrap data, short tables, explicit widths, bounds and rotation");
}

static void check_prose_cache(cre_view* fonts) {
    char directory[] = "/tmp/libra2-table-prose-XXXXXX";
    require(mkdtemp(directory) != NULL, "create isolated prose cache directory");
    std::string path = std::string(directory) + "/prose.html";
    std::string cache = std::string(directory) + "/cache";
    std::string html = fixture(prose_table().c_str(), true);
    FILE* file = std::fopen(path.c_str(), "wb");
    require(file != NULL, "create prose cache source");
    require(std::fwrite(html.data(), 1, html.size(), file) == html.size(), "write prose cache source");
    require(std::fclose(file) == 0, "close prose cache source");
    require(cre_set_cache_dir(fonts, cache.c_str(), 8) == CRE_OK, "initialize prose cache");
    std::vector<unsigned char> original;
    {
        LVDocView first(8, true);
        configure(first, true);
        first.Resize(800, 1400);
        require(first.LoadDocument(path.c_str()), "load prose cache source");
        original = render(first, 800, 1400);
        check_prose(first, true);
        require(first.swapToCache(), "write prose layout to cache");
    }
    {
        LVDocView reopened(8, true);
        configure(reopened, true);
        reopened.Resize(800, 1400);
        require(reopened.LoadDocument(path.c_str()), "reopen cached prose");
        require(reopened.getDocument()->isOpenFromCache(), "prose really reopens cache");
        require(render(reopened, 800, 1400) == original, "cached prose restores identical font and geometry pixels");
        check_prose(reopened, true);
        render(reopened, 1400, 800);
        check_prose(reopened, false);
        require(render(reopened, 800, 1400) == original, "cached prose rotates back identically");
    }
    std::puts("table prose: cache reopen and cached rotation");
}


// A mix of long wrapping headings and short values reproduced the negative
// redistribution bug: the sum of word minima fit, but another column lost
// a few pixels and broke "d." or "12" in the middle.
static const char* redistribution_table =
    "<table id=\"redistribution\"><tr>"
    "<td id=\"rh0\">Years</td><td id=\"rh1\">Number of busses</td>"
    "<td id=\"rh2\">Empty barrels carried out</td>"
    "<td id=\"rh3\">Barrels of herrings caught</td>"
    "<td id=\"rh4\">Bounty paid</td><td id=\"rh5\">s.</td><td id=\"rh6\">d.</td></tr>"
    "<tr><td class=\"nowrap\" id=\"rv0\">1771</td><td class=\"nowrap\" id=\"rv1\">29</td>"
    "<td class=\"nowrap\" id=\"rv2\">5,948</td><td class=\"nowrap\" id=\"rv3\">252,231</td>"
    "<td class=\"nowrap\" id=\"rv4\">1,208</td><td class=\"nowrap\" id=\"rv5\">12</td>"
    "<td class=\"nowrap\" id=\"rv6\">d.</td></tr></table>"
    "<table><tr><td id=\"single-line-control\">13</td></tr></table>";

static int redistribution_minimum(LVDocView& view) {
    int total = 0;
    for (int col = 0; col < 7; ++col) {
        int widest = 0;
        for (int row = 0; row < 2; ++row) {
            char id[8]; std::snprintf(id, sizeof id, "r%c%d", row ? 'v' : 'h', col);
            int maximum = 0, minimum = 0;
            getRenderedWidths(node(view, id), maximum, minimum, REND_DIRECTION_LTR, true,
                              view.getDocument()->getRenderBlockRenderingFlags());
            if (minimum > widest) widest = minimum;
        }
        total += widest;
    }
    return total;
}

static void check_redistribution(LVDocView& view) {
    for (int col = 0; col < 7; ++col) {
        for (int row = 0; row < 2; ++row) {
            char id[8]; std::snprintf(id, sizeof id, "r%c%d", row ? 'v' : 'h', col);
            words_fit(view, id);
            require(node(view, id)->getFont()->getSize() == 32,
                    "redistribution keeps type unchanged when all minima already fit");
        }
    }
    require(rectangle(view, "rv6").right == rectangle(view, "redistribution").right,
            "redistributed columns still end at the table right edge");
    require(rectangle(view, "rv6").height() == rectangle(view, "single-line-control").height(),
            "short number and abbreviation row uses one actual formatted line");
}

static void check_redistribution_relayout() {
    LVDocView view(8, true);
    load(view, redistribution_table);
    render(view, 1600, 1400);
    int minimum = redistribution_minimum(view);
    // Exercise integer remainders close to the word-width limit, where losing
    // even one pixel can force an otherwise unnecessary character break.
    for (int extra = 0; extra <= 12; ++extra) {
        render(view, minimum + extra, 1400);
        check_redistribution(view);
    }
    auto portrait = render(view, minimum + 1, 1400);
    render(view, 1600, 1400);
    check_redistribution(view);
    require(render(view, minimum + 1, 1400) == portrait,
            "word-preserving redistribution returns identical pixels after rotation");
    check_redistribution(view);

    // Explicit width hints must also yield to intrinsic minima when they fit.
    LVDocView specified(8, true);
    std::string html = redistribution_table;
    size_t start = html.find("<tr>");
    html.insert(start, "<col style=\"width:2%\"/><col style=\"width:40%\"/>");
    load(specified, html.c_str());
    render(specified, minimum + 1, 1400);
    check_redistribution(specified);
    std::puts("table widths: whole numbers and abbreviations, integer slack, explicit hints and rotation");
}


static void check_redistribution_cache(cre_view* fonts) {
    LVDocView measured(8, true);
    load(measured, redistribution_table);
    render(measured, 1600, 1400);
    int width = redistribution_minimum(measured) + 1;
    char directory[] = "/tmp/libra2-table-widths-XXXXXX";
    require(mkdtemp(directory) != NULL, "create isolated redistribution cache directory");
    std::string path = std::string(directory) + "/widths.html";
    std::string cache = std::string(directory) + "/cache";
    std::string html = fixture(redistribution_table, true);
    FILE* file = std::fopen(path.c_str(), "wb");
    require(file != NULL, "create redistribution cache source");
    require(std::fwrite(html.data(), 1, html.size(), file) == html.size(), "write redistribution cache source");
    require(std::fclose(file) == 0, "close redistribution cache source");
    require(cre_set_cache_dir(fonts, cache.c_str(), 8) == CRE_OK, "initialize redistribution cache");
    std::vector<unsigned char> original;
    {
        LVDocView first(8, true);
        configure(first, true);
        first.Resize(width, 1400);
        require(first.LoadDocument(path.c_str()), "load redistribution cache source");
        original = render(first, width, 1400);
        check_redistribution(first);
        require(first.swapToCache(), "write redistributed layout to cache");
    }
    {
        LVDocView reopened(8, true);
        configure(reopened, true);
        reopened.Resize(width, 1400);
        require(reopened.LoadDocument(path.c_str()), "reopen cached redistribution");
        require(reopened.getDocument()->isOpenFromCache(), "redistribution really reopens cache");
        require(render(reopened, width, 1400) == original, "cached redistribution restores identical pixels");
        check_redistribution(reopened);
        render(reopened, 1600, 1400);
        check_redistribution(reopened);
        require(render(reopened, width, 1400) == original, "cached redistribution rotates back identically");
    }
    std::puts("table widths: cache reopen and cached rotation");
}

static void check_nested_and_floor() {
    LVDocView nested(8, true);
    load(nested,
        "<table><tr><td><table><tr>"
        "<td id=\"inner-a\">Extraordinary</td><td id=\"inner-b\">International</td>"
        "<td id=\"inner-c\">Extraordinary</td></tr></table></td></tr></table>");
    std::vector<unsigned char> first = render(nested, 360, 900);
    require(node(nested, "inner-b")->getFont()->getSize() < 32, "nested table inherits fitting");
    words_fit(nested, "inner-a"); words_fit(nested, "inner-b"); words_fit(nested, "inner-c");
    render(nested, 1200, 900);
    require(node(nested, "inner-b")->getFont()->getSize() == 32, "nested table grows back on wider page");
    require(render(nested, 360, 900) == first, "nested layout does not accumulate scale");

    LVDocView impossible(8, true);
    load(impossible,
        "<table class=\"impossible\"><tr><td id=\"floor\">Extraordinary</td>"
        "<td>International</td><td>Extraordinary</td></tr></table>");
    render(impossible, 360, 900);
    require(node(impossible, "floor")->getFont()->getSize() == 8, "unfittable fixed padding stops at type floor");
    require(impossible.getPageCount() > 0 && impossible.getPageCount() < 100,
            "impossible geometry completes with explicit fallback");
    std::puts("table fitting: nested tables and bounded minimum-size fallback");
}

static void check_cache(cre_view* fonts) {
    char directory[] = "/tmp/libra2-table-fit-XXXXXX";
    require(mkdtemp(directory) != NULL, "create isolated cache fixture directory");
    std::string path = std::string(directory) + "/table.html";
    std::string cache = std::string(directory) + "/cache";
    std::string html = fixture(wide_table, true);
    FILE* file = std::fopen(path.c_str(), "wb");
    require(file != NULL, "create cache source fixture");
    require(std::fwrite(html.data(), 1, html.size(), file) == html.size(), "write cache source fixture");
    require(std::fclose(file) == 0, "close cache source fixture");
    require(cre_set_cache_dir(fonts, cache.c_str(), 8) == CRE_OK, "initialize isolated document cache");
    std::vector<unsigned char> original;
    int size = 0;
    {
        LVDocView first(8, true);
        configure(first, true);
        require(first.LoadDocument(path.c_str()), "load cache source");
        original = render(first, 360, 900);
        check_wide(first, true);
        size = node(first, "b")->getFont()->getSize();
        require(first.swapToCache(), "write completed table layout to cache");
    }
    {
        LVDocView reopened(8, true);
        configure(reopened, true);
        require(reopened.LoadDocument(path.c_str()), "reopen cached table source");
        require(reopened.getDocument()->isOpenFromCache(), "fixture really reopens document cache");
        require(render(reopened, 360, 900) == original, "cached rectangles and restored fonts draw identical pixels");
        check_wide(reopened, true);
        require(node(reopened, "b")->getFont()->getSize() == size, "cache restores effective table font");
        render(reopened, 1200, 900);
        check_wide(reopened, false);
    }
    std::printf("table fitting: cache reopen and cached relayout (%s)\n", directory);
}

int main(int argc, char** argv) {
    require(argc == 2, "usage: crengine_table_fit_test FONTDIR");
    cre_view* fonts = NULL;
    require(cre_create(&fonts) == CRE_OK, "initialize font manager");
    require(cre_set_font_dir(fonts, argv[1]) == CRE_OK, "register fixture fonts");
    if (std::getenv("LIBRA2_TABLE_TRACE")) {
        CRLog::setStderrLogger();
        CRLog::setLogLevel(CRLog::LL_TRACE);
    }
    gRenderDPI = 96;
    check_redistribution_relayout();
    check_prose_relayout();
    check_appendix_relayout();
    check_relayout();
    check_nested_and_floor();
    check_redistribution_cache(fonts);
    check_cache(fonts);
    check_appendix_cache(fonts);
    check_prose_cache(fonts);
    cre_destroy(fonts);
    return 0;
}
