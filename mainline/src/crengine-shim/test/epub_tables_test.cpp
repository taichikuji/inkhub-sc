/* Publisher table defaults and column-group border regressions. */
#include "crengine_shim.h"
#include <lvdocview.h>
#include <lvrend.h>
#include <lvgraydrawbuf.h>
#include <lvstreamutils.h>
#include <ldomdocument.h>
#include <ldomnode.h>
#include <cstdio>
#include <cstdlib>
#include <fstream>
#include <iterator>
#include <string>
#include <vector>
#include <unistd.h>
static void check(bool ok, const char* why) { if (!ok) { std::fprintf(stderr,"EPUB table FAILED: %s\n",why); std::exit(1); } }
static ldomNode* find(ldomNode* n,const char* id) {
    if (!n->isElement()) return NULL;
    if (n->getAttributeValue("id")==Utf8ToUnicode(id)) return n;
    for(int i=0;i<n->getChildCount();++i) { auto r=find(n->getChildNode(i),id); if(r)return r; }
    return NULL;
}
static ldomNode* node(LVDocView& v,const char* id) { auto n=find(v.getDocument()->getRootNode(),id);check(n,id);return n; }
static std::string defaults, paragraph_defaults;
static std::string html(const std::string& content) { return "<html><head><title>Publisher tables</title></head><body>"+content+"<div style=\"display:none\">"+std::string(70000,'x')+"</div></body></html>"; }
static void configure(LVDocView& v,bool cache=false) {
 v.setDocumentCacheAllowed(cache);v.setMinFileSizeToCache(30000);v.setViewMode(DVM_PAGES,1);v.setPageHeaderInfo(0);v.setShowCover(false);v.setFontSize(24);v.setPageMargins(lvRect(0,0,0,0));v.Resize(600,900);
 std::string css="html,body,hgroup,p{display:block}head,title,style{display:none}body{margin:0;padding:0}table{display:table}tbody{display:table-row-group}thead{display:table-header-group}tfoot{display:table-footer-group}tr{display:table-row}td,th{display:table-cell}colgroup{display:table-column-group}col{display:table-column}caption{display:table-caption}";
 css+=defaults;css+=paragraph_defaults;css+="table{width:100%;border-collapse:collapse;margin:0}td,th{padding:10px} .author{background-color:#888;vertical-align:top} .edge{border-left:2px solid} .end{border-right:3px solid} .separate{border-collapse:separate}";v.setStyleSheet(lString8(css.c_str()));
}
static std::vector<unsigned char> draw(LVDocView& v,int width=600,int height=900) {
 v.Resize(width,height);v.Render();v.goToPage(0);LVGrayDrawBuf b(width,height,8);v.Draw(b,false);std::vector<unsigned char> out;
 for(int y=0;y<height;y++)out.insert(out.end(),b.GetScanLine(y),b.GetScanLine(y)+width);return out;
}
static void load(LVDocView& v,const std::string& content){configure(v);check(v.LoadDocument(LVCreateStringStream(lString8(html(content).c_str())),U"publisher-table.html"),"load table");}
static void edge(LVDocView& v,const std::vector<unsigned char>& pix,const char* id,bool present,int width=600) {
 auto n=node(v,id);auto s=n->getStyle();check((s->border_style_left!=css_border_none)==present,"column-group left border style");lvRect r;n->getAbsRect(r);int y=(r.top+r.bottom)/2;bool ink=false;
 for(int x=r.left;x<r.left+4;x++)if(x>=0&&x<width&&y>=0&&y<900&&pix[y*width+x]<64)ink=true;
 check(ink==present,"actual column-group rule pixels");
}
static const char* groups="<table><colgroup span=\"2\"/><colgroup class=\"edge\" span=\"2\"/><tbody><tr><td id=\"a\">A</td><td id=\"b\">B</td><td id=\"c\">C</td><td id=\"d\">D</td></tr><tr><td colspan=\"2\">AB</td><td id=\"span\" colspan=\"2\">CD</td></tr></tbody></table>";
int main(int argc,char**argv){check(argc==3,"usage FONTDIR EPUBCSS");cre_view* fonts=NULL;check(cre_create(&fonts)==CRE_OK,"font manager");check(cre_set_font_dir(fonts,argv[1])==CRE_OK,"font directory");std::ifstream f(argv[2]);std::string css((std::istreambuf_iterator<char>(f)),{});auto a=css.find("/* Tables */");auto b=css.find("/* Monospace",a);check(a!=std::string::npos&&b!=std::string::npos,"read actual EPUB table defaults");defaults=css.substr(a,b-a);
 auto pbegin=css.find("/* Block elements */");auto pend=css.find("blockquote {",pbegin);
 check(pbegin!=std::string::npos&&pend!=std::string::npos,"read actual paragraph defaults");
 paragraph_defaults=css.substr(pbegin,pend-pbegin);
 auto macro=paragraph_defaults.find("$def.all");check(macro!=std::string::npos,"paragraph default macro");
 // Model the engine's configured paragraph-alignment macro. The subsequent
 // actual EPUB declaration must allow publisher container inheritance.
 paragraph_defaults.replace(macro,8,"text-align:justify;");gRenderDPI=96;
 {
  LVDocView v(8,true);load(v,"<hgroup style=\"text-align:center\"><p id=\"title\">Chapter title</p>"
      "<p id=\"right\" style=\"text-align:right\">Publisher override</p></hgroup>");draw(v);
  check(node(v,"title")->getStyle()->text_align==css_ta_center,"title paragraph inherits publisher alignment");
  check(node(v,"right")->getStyle()->text_align==css_ta_right,"explicit publisher paragraph alignment wins");
 }
 {
 LVDocView v(8,true);load(v,"<table><tbody><tr><th id=\"plain\">Label</th><td>Two<br/>lines</td><th id=\"author\" class=\"author\">Author</th></tr></tbody></table>");auto pix=draw(v);auto p=node(v,"plain")->getStyle();check(p->background_color.type==css_val_unspecified,"default header has no decorative fill");check(p->vertical_align.value==css_va_middle,"default table alignment inherits middle");auto s=node(v,"author")->getStyle();check(s->background_color.value==0x888888&&s->vertical_align.value==css_va_top,"publisher background/alignment wins");
 }
 {
 LVDocView v(8,true);load(v,groups);auto first=draw(v);edge(v,first,"a",false);edge(v,first,"b",false);edge(v,first,"c",true);edge(v,first,"d",false);edge(v,first,"span",true);draw(v,900,900);check(draw(v)==first,"group borders return after rotation");
 }
 {
 LVDocView v(8,true);load(v,"<table><colgroup class=\"end\"><col span=\"2\"/></colgroup><colgroup><col/><col/></colgroup><tr><td>A</td><td>B</td><td id=\"c\">C</td><td>D</td></tr></table>");auto p=draw(v);edge(v,p,"c",true);
 }
 {
 LVDocView v(8,true);std::string s=groups;s.replace(s.find("<table>"),7,"<table class=\"separate\">");load(v,s);auto p=draw(v);edge(v,p,"c",false);
 }
 {
 LVDocView v(8,true);std::string s=groups;s.replace(s.find("<table>"),7,"<table style=\"direction:rtl\">");load(v,s);auto p=draw(v);edge(v,p,"d",true);edge(v,p,"c",false);
 }
 // Equal-width borders retain element priority, then directional precedence.
 for (bool rtl : {false, true}) {
  LVDocView v(8,true);
  std::string markup = "<table style=\"direction:" + std::string(rtl ? "rtl" : "ltr") +
      "\"><colgroup style=\"border-left:3px solid #888;border-right:3px solid #888\"/>"
      "<colgroup style=\"border-left:3px solid #000;border-right:3px solid #000\"/>"
      "<tr><td id=\"a\">A</td><td id=\"b\">B</td></tr></table>";
  load(v,markup);draw(v);
  check(node(v,rtl ? "a" : "b")->getStyle()->border_color[3].value==0x888888,
        "equal group borders follow table direction");
 }
 {
  LVDocView v(8,true);
  load(v,"<table><colgroup><col style=\"border-right:3px solid #888\"/></colgroup>"
      "<colgroup style=\"border-left:3px solid #000\"/><tr><td>A</td><td id=\"b\">B</td></tr></table>");
  draw(v);check(node(v,"b")->getStyle()->border_color[3].value==0x888888,
      "neighbor column precedes current column group");
 }
 for (const char* span : {"0", "invalid", "-2", "999999999999999999999999999999999999"}) {
  LVDocView v(8,true);
  std::string markup="<table><colgroup span=\""+std::string(span)+
      "\"/><colgroup class=\"edge\"/><tr><td>A</td><td id=\"b\">B</td></tr></table>";
  load(v,markup);draw(v);
  check((node(v,"b")->getStyle()->border_style_left!=css_border_none)==(span[0]!='9'),
      "invalid spans default to one and huge spans saturate safely");
 }
 char dir[]="/tmp/libra2-columns-XXXXXX";check(mkdtemp(dir),"cache temp");std::string path=std::string(dir)+"/table.html",cache=std::string(dir)+"/cache";{std::ofstream o(path);o<<html(groups);}check(cre_set_cache_dir(fonts,cache.c_str(),8)==CRE_OK,"cache init");std::vector<unsigned char> original;
 {LVDocView v(8,true);configure(v,true);check(v.LoadDocument(path.c_str()),"load cache source");original=draw(v);check(v.swapToCache(),"write cache");}
 {LVDocView v(8,true);configure(v,true);check(v.LoadDocument(path.c_str()),"reopen cache");check(v.getDocument()->isOpenFromCache(),"really cached");check(draw(v)==original,"cached column borders identical");draw(v,900,900);check(draw(v)==original,"cached group rotation identical");}
 cre_destroy(fonts);std::puts("EPUB table defaults, group spans/borders, RTL, rotation and cache passed");return 0;
}
