/* Single-type :has() regressions, patch 0017.
 * SPDX-License-Identifier: GPL-2.0-or-later
 * Usage: crengine_has_type_test FONTDIR (native build on Max only).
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
#include <unistd.h>

static void require(bool ok, const char* message) {
    if (!ok) { std::fprintf(stderr, "has(type) FAILED: %s\n", message); std::exit(1); }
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
    "html,body,section,div,p,hgroup,h1,h2,h3,h4,h5,h6{display:block}"
    "head,title,style,.hidden{display:none}"
    "body{font-family:serif;font-size:24px;margin:0;padding:0}"
    "p,h1,h2,h3,h4,h5,h6{font-size:1em;margin:0;padding:0;text-indent:0}"
    "hgroup{margin:3em 0;break-after:avoid;break-inside:avoid;text-align:center}"
    "hgroup>*{margin:0}";
static const char* publisher_css =
    "hgroup:has(h1){margin:6em 0}hgroup:has(h2){margin:4.5em 0}"
    "hgroup:has(h3){margin:3.51em 0}hgroup:has(h4){margin:3em 0}"
    "hgroup:has(h5){margin:2.49em 0}hgroup:has(h6){margin:2.01em 0}";
static const char* heading_groups =
    "<hgroup id=\"chapter\"><h3>I</h3><p>Of the Division of Labour</p></hgroup><p>Chapter text.</p>"
    "<hgroup id=\"part\"><h4>I</h4><p>Of the Expense of Defence</p></hgroup><p>Part text.</p>"
    "<hgroup id=\"article\"><h5>Article III</h5><p>Taxes Upon the Wages of Labour</p></hgroup><p>Article text.</p>";
static const char* target_group = "<hgroup id=\"target\" class=\"priority\"><h3>I</h3><p>A heading</p></hgroup><p>Following text.</p>";
static std::string book(const char* content, bool padded = false) {
    std::string html = "<!DOCTYPE html><html><head><title>Heading spacing</title></head><body>";
    html += content;
    if (padded) {
        html += "<div class=\"hidden\">";
        html.append(70000, 'x'); // exceed the engine's cache-read threshold
        html += "</div>";
    }
    html += "</body></html>";
    return html;
}
static void configure(LVDocView& view, const char* css, bool cache = false) {
    view.setDocumentCacheAllowed(cache);
    view.setMinFileSizeToCache(30000);
    view.setViewMode(DVM_PAGES, 1);
    view.setPageHeaderInfo(0);
    view.setShowCover(false);
    view.setFontSize(24);
    view.setPageMargins(lvRect(0,0,0,0));
    view.setStyleSheet(lString8((std::string(base_css) + css).c_str()));
    view.Resize(400, 1200);
}
static std::vector<unsigned char> render(LVDocView& view, int w, int h) {
    view.Resize(w,h);
    view.Render();
    view.goToPage(0);
    LVGrayDrawBuf draw(w,h,8);
    view.Draw(draw,false);
    std::vector<unsigned char> result;
    for (int y=0; y<h; ++y) {
        const unsigned char* row=draw.GetScanLine(y);
        result.insert(result.end(),row,row+w);
    }
    return result;
}
static void compare_margins(LVDocView& actual, LVDocView& reference, const char* id, const char* name) {
    ldomNode* got=find_id(actual.getDocument()->getRootNode(),id);
    ldomNode* want=find_id(reference.getDocument()->getRootNode(),id);
    require(got && want,"fixture heading retained");
    for (int i=0;i<4;++i) {
        css_length_t a=got->getStyle()->margin[i], b=want->getStyle()->margin[i];
        if (a.type!=b.type || a.value!=b.value)
            std::fprintf(stderr,"%s %s margin%d = %d/%d expected %d/%d\n",name,id,i,
                         (int)a.type,a.value,(int)b.type,b.value);
        require(a.type==b.type && a.value==b.value,name);
    }
}
static void check(const char* name, const char* content, const char* css, const char* expected,
                  const char* id="target") {
    LVDocView actual(8,true), reference(8,true);
    configure(actual,css); configure(reference,expected);
    std::string html=book(content);
    require(actual.LoadDocument(LVCreateStringStream(lString8(html.c_str())),U"has-type.html"),"load actual");
    require(reference.LoadDocument(LVCreateStringStream(lString8(html.c_str())),U"has-type.html"),"load reference");
    const int widths[]={400,700,400},heights[]={1200,800,1200};
    for(int pass=0;pass<3;++pass) {
        std::vector<unsigned char> got=render(actual,widths[pass],heights[pass]);
        std::vector<unsigned char> want=render(reference,widths[pass],heights[pass]);
        compare_margins(actual,reference,id,name);
        require(got==want,name);
        require(actual.getPageCount()==reference.getPageCount(),name);
    }
    std::printf("has(type): %s\n",name);
}
static void check_cache(cre_view* fonts) {
    char directory[]="/tmp/libra2-has-type-XXXXXX";
    require(mkdtemp(directory)!=NULL,"create isolated cache directory");
    std::string path=std::string(directory)+"/headings.html", cache=std::string(directory)+"/cache";
    std::string html=book(heading_groups,true);
    FILE* file=std::fopen(path.c_str(),"wb");
    require(file!=NULL,"open cache source");
    require(std::fwrite(html.data(),1,html.size(),file)==html.size(),"write cache source");
    require(std::fclose(file)==0,"close cache source");
    require(cre_set_cache_dir(fonts,cache.c_str(),8)==CRE_OK,"initialize isolated document cache");
    std::vector<unsigned char> portrait,landscape;
    {
        LVDocView first(8,true);
        configure(first,publisher_css,true);
        require(first.LoadDocument(path.c_str()),"load cache source");
        portrait=render(first,400,1200);
        landscape=render(first,700,800);
        require(render(first,400,1200)==portrait,"fresh rotation restores heading pixels");
        require(first.swapToCache(),"persist completed heading layout");
    }
    {
        LVDocView reopened(8,true);
        configure(reopened,publisher_css,true);
        require(reopened.LoadDocument(path.c_str()),"reopen headings");
        require(reopened.getDocument()->isOpenFromCache(),"headings really reopen from cache");
        require(render(reopened,400,1200)==portrait,"cached heading pixels equal original");
        require(render(reopened,700,800)==landscape,"cached rotation retains heading spacing");
        require(render(reopened,400,1200)==portrait,"cached rotation restores heading pixels");
    }
    std::puts("has(type): actual cache reopen and cached rotation");
}
int main(int argc,char** argv) {
    require(argc==2,"usage: crengine_has_type_test FONTDIR");
    cre_view* fonts=NULL;
    require(cre_create(&fonts)==CRE_OK,"font manager init");
    require(cre_set_font_dir(fonts,argv[1])==CRE_OK,"register fixture fonts");
    const char* explicit_margins="#chapter{margin:3.51em 0}#part{margin:3em 0}#article{margin:2.49em 0}";
    check("publisher chapter spacing",heading_groups,publisher_css,explicit_margins,"chapter");
    check("publisher part spacing",heading_groups,publisher_css,explicit_margins,"part");
    check("publisher article spacing",heading_groups,publisher_css,explicit_margins,"article");
    check("nested descendant", "<hgroup id=\"target\"><div><h3>I</h3></div></hgroup>",
          "hgroup:has(h3){margin:4em}","#target{margin:4em}");
    check("argument whitespace and comments",target_group,"hgroup:has( /*a*/ H3 /*b*/ ){margin:4em}","#target{margin:4em}");
    check("class beats two type selectors",target_group,
          ".priority{margin:2em}hgroup:has(h3){margin:4em}","#target{margin:2em}");
    const char* wrapped="<section class=\"marker\"><hgroup id=\"target\"><h3>I</h3></hgroup></section>";
    check("equal type specificity follows source order",wrapped,
          "hgroup:has(h3){margin:4em}section hgroup{margin:2em}","#target{margin:2em}");
    check("reversed equal type specificity",wrapped,
          "section hgroup{margin:2em}hgroup:has(h3){margin:4em}","#target{margin:4em}");
    check("subject retained for preceding combinators",wrapped,
          "section.marker>hgroup:has(h3){margin:4em}","#target{margin:4em}");
    check("different arguments do not share cache",target_group,
          "hgroup:has(h3){margin:4em}hgroup:has(h5){margin:5em}","#target{margin:4em}");
    check("multiple has clauses all must match",target_group,
          "hgroup:has(h3):has(h5){margin:5em}","");
    check("subject itself is not descendant","<h3 id=\"target\">Heading</h3>","h3:has(h3){margin:5em}","");
    check("following sibling is not descendant","<hgroup id=\"target\"><p>Title</p></hgroup><h3>Outside</h3>",
          "hgroup:has(h3){margin:5em}","");
    check("hidden real descendant still matches","<hgroup id=\"target\"><h3 class=\"hidden\">I</h3><p>Title</p></hgroup>",
          "hgroup:has(h3){margin:4em}","#target{margin:4em}");
    check("ordinary unqualified type argument","<hgroup id=\"target\"><div><em>Title</em></div></hgroup>",
          "hgroup:has(em){margin:4em}","#target{margin:4em}");
    const char* unsupported[]={"",">h3","h3+h4","h3 h4","h3,h4",".priority","#title","[id]",
        "*","epub|h3","h3.foo","h3[id]","h3:first-child","h3:has(span)","\"h3\"","h\\33"};
    for(const char* arg:unsupported) {
        std::string css="hgroup:has("; css+=arg;
        css+="){margin:5em}#target{padding:2px}";
        check(arg,target_group,css.c_str(),"#target{padding:2px}");
    }
    check("missing function arguments rejected",target_group,"hgroup:has{margin:5em}","");
    check("unsupported branch rejects whole selector list",target_group,
          "hgroup,section:has(>h3){margin:5em}","");
    check_cache(fonts);
    cre_destroy(fonts);
    std::puts("has(type): all cases passed");
    return 0;
}
