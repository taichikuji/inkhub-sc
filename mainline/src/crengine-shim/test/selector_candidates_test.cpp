/* Class candidate filtering and compiled reuse must preserve the CSS cascade.
 * Usage: TEST FONTDIR. No device state or personal book is modified.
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
static void need(bool ok, const char* why) {
    if (!ok) { std::fprintf(stderr, "selector candidates: %s\n", why); std::exit(1); }
}
static void setup(LVDocView& view, const std::string& html, const std::string& css) {
    view.setDocumentCacheAllowed(false);
    view.setViewMode(DVM_PAGES, 1);
    view.setPageHeaderInfo(0);
    view.setShowCover(false);
    view.setFontSize(24);
    view.setStyleSheet(lString8(css.c_str()));
    need(view.LoadDocument(LVCreateStringStream(lString8(html.c_str())), U"candidates.html"), "load");
}
static std::vector<unsigned char> pixels(LVDocView& view, int width, int height) {
    view.Resize(width, height);
    view.Render();
    std::vector<unsigned char> result;
    for (int page = 0; page < view.getPageCount(); ++page) {
        view.goToPage(page);
        LVGrayDrawBuf draw(width, height, 8);
        view.Draw(draw, false);
        for (int y = 0; y < height; ++y) {
            const unsigned char* row = draw.GetScanLine(y);
            result.insert(result.end(), row, row + width);
        }
    }
    return result;
}
int main(int argc, char** argv) {
    need(argc == 2, "provide fonts");
    cre_view* fonts = nullptr;
    need(cre_create(&fonts) == CRE_OK && cre_set_font_dir(fonts, argv[1]) == CRE_OK, "fonts");
    std::string css = "html,body,section,p{display:block}head,title,style{display:none}"
        "p{margin:0;padding:0;font-size:18px}.common{font-weight:bold}"
        "section.left .common{color:#555555}.right>.common{font-style:italic}"
        ".common+.common{margin-top:2px}.common:first-child{text-indent:3px}"
        ".common:before{content:'*'}.common:after{content:'!'}"
        "p.common{font-size:20px}.common{font-size:16px}"
        ".c1{font-size:22px!important}.c1{font-size:12px}"
        "p[class~=\"c2\"]{font-size:23px}p.c2{font-size:19px}";
    std::string html = "<html><head><title>Candidate cache</title></head><body>";
    for (int pass = 0; pass < 2; ++pass) {
        html += pass ? "<section class=\"right\">" : "<section class=\"left\">";
        for (int n = 0; n < 140; ++n) {
            const int i = pass ? 139 - n : n;
            html += "<p class=\"common c" + std::to_string(i) + "\">Sample " + std::to_string(i) + ".</p>";
            if (!pass) css += ".c" + std::to_string(i) + "{text-align:left}";
        }
        html += "</section>";
    }
    html += "<p>No class.</p><p class=\"common\">One class.</p></body></html>";
    {
        LVDocView actual(8, true), expected(8, true);
        setup(actual, html, css);
        setup(expected, html, css);
        expected.getDocument()->getStyleSheet()->setClassCandidateCacheEnabled(false);
        expected.getDocument()->getStyleSheet()->setParsedCacheEnabled(false);
        // Compare compiled fragments to the original parser with identical IDs.
        LVStyleSheet cached(actual.getDocument()), uncached(actual.getDocument());
        uncached.setParsedCacheEnabled(false);
        for (int pass = 0; pass < 12; ++pass) {
            std::string base = pass < 6 ? "p{color:black}" : "p{color:#555555}";
            if (pass == 0 || pass == 6) {
                cached.clear(); uncached.clear();
                cached.parse(base.c_str()); uncached.parse(base.c_str());
            }
            cached.push(); uncached.push();
            for (const char* fragment : {
                    ".common{font-size:20px}.common{font-size:17px!important}",
                    "section [class~=common]{text-align:right}p:last-child{margin-top:2px}",
                    "@charset \"utf-8\"; .common:has(span){font-weight:bold}",
                    ".common{background-image:url(image.png)}"}) {
                cached.parse(fragment, pass % 2, pass % 3 ? U"one/" : U"two/");
                uncached.parse(fragment, pass % 2, pass % 3 ? U"one/" : U"two/");
                need(cached.getHash() == uncached.getHash(), "compiled fragment hash and cascade");
            }
            cached.pop(); uncached.pop();
            need(cached.getHash() == uncached.getHash(), "parent stylesheet restored");
        }
        // Exercise an actual hit independently of eviction/context variation.
        for (int pass = 0; pass < 3; ++pass) {
            cached.push(); uncached.push();
            cached.parse(css.c_str()); uncached.parse(css.c_str());
            need(cached.getHash() == uncached.getHash(), "reused compiled sheet");
            cached.pop(); uncached.pop();
        }
        need(cached.parsedCacheHits() > 0, "compiled cache exercised");
        cached.clear(); uncached.clear();
        auto fragment = [&](const char* text, lString32 base = U"") {
            cached.push(); uncached.push();
            cached.parse(text, false, base); uncached.parse(text, false, base);
            need(cached.getHash() == uncached.getHash(), "eviction preserves compiled output");
            cached.pop(); uncached.pop();
        };
        fragment(css.c_str());
        for (int i = 0; i < 12; ++i) {
            std::string empty = "/* chapter " + std::to_string(i) + " */";
            fragment(empty.c_str());
        }
        unsigned hits = cached.parsedCacheHits();
        fragment(css.c_str());
        need(cached.parsedCacheHits() == hits + 1, "empty fragments cannot evict useful rules");
        fragment("p{color:red}"); fragment("p{color:blue}"); fragment("p{color:green}");
        fragment(css.c_str()); // Most recently used, with all four slots occupied.
        fragment("p{color:white}");
        hits = cached.parsedCacheHits();
        fragment(css.c_str());
        need(cached.parsedCacheHits() == hits + 1, "retain the recently used stylesheet");
        // An evicted fragment still parses to the identical result.
        fragment("p{color:red}");
        for (int pass = 0; pass < 3; ++pass) {
            int width = pass == 1 ? 700 : 450, height = pass == 1 ? 450 : 700;
            actual.setFontSize(26 + pass * 2);
            expected.setFontSize(26 + pass * 2);
            auto a = pixels(actual, width, height), b = pixels(expected, width, height);
            need(a == b, "cascade pixels after resize/reflow");
        }
        // Replacing a stylesheet must discard cached pointers and candidates.
        css += ".common{color:#777777!important}";
        actual.setStyleSheet(lString8(css.c_str()));
        expected.setStyleSheet(lString8(css.c_str()));
        need(pixels(actual, 450, 700) == pixels(expected, 450, 700), "stylesheet replacement");
    } // Destroy views before shutting down the shared font manager.
    cre_destroy(fonts);
    std::puts("selector candidates: cascade, ancestor/sibling conditions, pseudo elements, eviction, reflow and replacement passed");
}
