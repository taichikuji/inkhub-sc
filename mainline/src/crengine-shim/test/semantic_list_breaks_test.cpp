/* Pagination fallback for semantic lists, without rewriting publisher styles. */
#include "crengine_shim.h"
#include <cstdio>
#include <cstdlib>
#include <string>
#include <unistd.h>

static void need(bool ok, const char* why) {
    if (!ok) { fprintf(stderr, "semantic list breaks: %s\n", why); exit(1); }
}
static int page(cre_view* v, const char* id) {
    need(cre_go_to_link(v, id) == CRE_OK, "navigate fixture anchor");
    int n=0; need(cre_current_page(v, &n) == CRE_OK, "read page"); return n;
}
int main(int argc, char** argv) {
    need(argc == 2, "supply font directory");
    char path[]="/tmp/inkhub-list-breaks-XXXXXX.html";
    int fd=mkstemps(path,5); need(fd>=0,"create fixture"); close(fd);
    for (int mode=0; mode<6; ++mode) {
        // The number fits on page one, but its title does not. Together the
        // entry fits page two. Explicit auto and forced breaks must still win.
        std::string css = mode==1 ? "[role~=listitem]{page-break-inside:auto}" :
                          mode==2 ? "#title{page-break-before:always}" :
                          mode==5 ? "div{page-break-inside:auto}" : "";
        std::string role = mode==3 ? "listitem-extra" : "listitem";
        std::string html="<html><head><style>html,body,div,p{display:block;margin:0;padding:0}"
            "head,style{display:none}body{font-size:20px;line-height:1}"
            "#lead{height:510px}#number{height:100px}#title{height:150px}";
        html+=css+"</style></head><body><div id=lead>Lead</div><div role='"+role+"'>"
            "<p id=number>ONE</p><p id=title>CHAPTER TITLE</p>";
        if(mode==4) html+="<p style='height:700px'>Oversized entry</p>";
        html+="</div><p id=end>End</p></body></html>";
        FILE* f=fopen(path,"wb"); need(f!=nullptr,"write fixture");
        need(fwrite(html.data(),1,html.size(),f)==html.size(),"write bytes"); fclose(f);
        cre_view* v=nullptr; need(cre_create(&v)==CRE_OK,"create");
        need(cre_set_font_dir(v,argv[1])==CRE_OK,"fonts");
        need(cre_set_document_cache(v,0)==CRE_OK,"no cache");
        need(cre_set_dpi(v,96)==CRE_OK,"dpi");
        need(cre_set_page_size(v,500,600)==CRE_OK,"size");
        need(cre_set_margins(v,0,0,0,0)==CRE_OK,"margins");
        need(cre_set_font_size(v,20)==CRE_OK,"root size");
        need(cre_set_line_spacing(v,100)==CRE_OK,"leading");
        need(cre_set_embedded_styles(v,1)==CRE_OK,"publisher styles");
        need(cre_open_file(v,path)==CRE_OK,"open");
        int a=page(v,"#number"), b=page(v,"#title"), end=page(v,"#end");
        printf("mode %d: number %d title %d end %d\n",mode,a,b,end);
        if(mode==0) need(a==b && a>1,"fitting entry stays together on next page");
        if(mode==1 || mode==2 || mode==3 || mode==5) need(b>a,"publisher break or unrelated role stays splittable");
        if(mode==4) need(end>b,"oversized entry remains paginatable");
        cre_destroy(v);
    }
    unlink(path); puts("semantic list breaks: passed");
}
