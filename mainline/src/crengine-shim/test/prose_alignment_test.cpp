/* Public-shim alignment policy regression, engine patch 0019.
 * SPDX-License-Identifier: GPL-2.0-or-later
 * Usage: crengine_prose_alignment_test FONTDIR (native on Max only).
 * Uses only public shim calls and compares all rendered page pixels.
 */
#include "crengine_shim.h"
#include <cstdio>
#include <cstdlib>
#include <string>
#include <vector>
#include <unistd.h>

static void require(bool ok, const char* message) {
    if (!ok) { std::fprintf(stderr,"prose alignment FAILED: %s\n",message); std::exit(1); }
}
static void ok(int result, const char* message) { require(result==CRE_OK,message); }
static const char* prose = "A reader can choose the alignment of ordinary prose. These sentences have different word lengths and fill several lines, so flush left and justified pages have visibly different spacing. The publisher still controls the arrangement of chapter titles, poetry and the numerical material in tables.";
static std::string fixture(int reference_mode) {
    // -2 is the actual publisher document. References model the result of the
    // user's choice only in ordinary prose, without any private selector.
    const char* body_align=reference_mode==1 ? "justify" : "left";
    const char* prose_align=reference_mode==1 ? "justify" : reference_mode==0 ? "left" : "center";
    std::string html="<!DOCTYPE html><html xmlns:epub=\"http://www.idpf.org/2007/ops\"><head><title>Alignment policy</title>"
        "<style>html,body,section,div,p,header,hgroup,h3{display:block}head,title,style{display:none}"
        "body{font-family:serif;font-size:24px;margin:0;padding:0;text-align:";
    html+=body_align;
    html+="}p,h3{font-size:1em;margin:0 0 8px;padding:0;text-indent:0}"
        "header{ text-align:right }hgroup{text-align:center}"
        "table{display:table;border-collapse:collapse;width:100%}tbody{display:table-row-group}"
        "tr{display:table-row}td{display:table-cell;padding:2px;border:1px solid;text-align:right}"
        "ul{display:block;margin:0;padding:0 0 0 30px}li{display:list-item;margin:0;padding:0}"
        ".verse p{ text-align:initial }.poetry{text-align:right}"
        ".bridgehead{text-align:justify}.label{font-weight:bold}"
        "</style></head><body>"
        "<hgroup><h3>Chapter I</h3><p>A Short Centred Chapter Title</p>"
        "<div><p>A Nested Centred Subtitle</p></div></hgroup>"
        "<header><p>A Right Aligned Header</p><div><p style=\"text-align:center\">An Explicitly Centred Header Paragraph</p></div>"
        "<ul><li>A Header List Item</li></ul></header>"
        "<table><tbody><tr><td><div><p>12345 67890</p></div></td><td><p style=\"text-align:center\">A Centred Table Paragraph</p></td></tr></tbody></table>"
        "<section class=\"verse\" epub:type=\"foo&#x9;z3998:verse&#xA;bar\"><div><p>A line of verse begins here.</p><p>A shorter line.</p></div></section>"
        "<section class=\"poetry\" epub:type=\"poetry\"><div><p>A right aligned poetry line.</p></div></section>"
        "<section class=\"poetry\" epub:type=\"z3998:poem\"><ul><li>A right aligned poem list item.</li></ul></section>"
        "<p epub:type=\"verse\" style=\"text-align:right\">A verse paragraph carries its own semantics.</p>"
        "<p class=\"bridgehead\" epub:type=\"se:bridgehead\">";
    html+=prose;
    html+="</p><div epub:type=\"bridgehead\"><p style=\"text-align:right\">A bridgehead descendant keeps its alignment.</p></div>"
        "<p style=\"text-align:";
    html+=prose_align;
    html+="!important\">";
    html+=prose;
    html+="</p><section><div><p style=\"text-align:";
    html+=prose_align;
    html+="\">";
    html+=prose;
    html+="</p></div></section><ul><li style=\"text-align:";
    html+=prose_align;
    html+="\">";
    html+=prose;
    html+="</li></ul><p epub:type=\"not-z3998:verse se:bridgehead-extra\" style=\"text-align:";
    html+=prose_align;
    html+="\">";
    html+=prose;
    html+="</p></body></html>";
    return html;
}
static void write_file(const std::string& path,const std::string& content) {
    FILE* f=std::fopen(path.c_str(),"wb");
    require(f!=NULL,"open fixture");
    require(std::fwrite(content.data(),1,content.size(),f)==content.size(),"write fixture");
    require(std::fclose(f)==0,"close fixture");
}
static cre_view* create(const char* fontdir,int justify,const std::string& path) {
    cre_view* v=NULL;
    ok(cre_create(&v),"create view");
    ok(cre_set_font_dir(v,fontdir),"register fonts");
    ok(cre_set_document_cache(v,0),"disable document cache");
    ok(cre_set_page_size(v,500,1200),"set initial page size");
    ok(cre_set_font_size(v,24),"set font size");
    ok(cre_set_margins(v,12,12,12,12),"set page margins");
    ok(cre_set_embedded_styles(v,1),"enable publisher styles");
    ok(cre_set_justify(v,justify),"set initial alignment preference");
    ok(cre_open_file(v,path.c_str()),"open fixture");
    return v;
}
static std::vector<unsigned char> render(cre_view* v,int width,int height) {
    ok(cre_set_page_size(v,width,height),"resize public view");
    int count=0;
    ok(cre_page_count(v,&count),"get page count");
    require(count>0 && count<20,"reasonable fixture page count");
    std::vector<unsigned char> all, page((size_t)width*height);
    for(int p=1;p<=count;++p) {
        ok(cre_go_to_page(v,p),"go to page");
        ok(cre_render_page(v,page.data(),page.size(),width,height,width),"render public page");
        all.insert(all.end(),page.begin(),page.end());
    }
    return all;
}
int main(int argc,char** argv) {
    require(argc==2,"usage: crengine_prose_alignment_test FONTDIR");
    char directory[]="/tmp/libra2-prose-alignment-XXXXXX";
    require(mkdtemp(directory)!=NULL,"create isolated fixture directory");
    std::string actual_path=std::string(directory)+"/publisher.html";
    write_file(actual_path,fixture(-2));
    cre_view* actual=create(argv[1],1,actual_path);
    std::vector<unsigned char> justified, left, publisher;
    const int modes[]={1,0,-1,1};
    for(int mode:modes) {
        ok(cre_set_justify(actual,mode),"change live alignment preference");
        std::string path=std::string(directory)+"/reference-"+std::to_string(mode)+".html";
        write_file(path,fixture(mode));
        cre_view* reference=create(argv[1],-1,path);
        const int widths[]={500,800,500}, heights[]={1200,800,1200};
        std::vector<unsigned char> first;
        for(int pass=0;pass<3;++pass) {
            std::vector<unsigned char> got=render(actual,widths[pass],heights[pass]);
            std::vector<unsigned char> want=render(reference,widths[pass],heights[pass]);
            if(got!=want)
                std::fprintf(stderr,"mode%d pass%d bytes=%lu/%lu\n",mode,pass,
                             (unsigned long)got.size(),(unsigned long)want.size());
            require(got==want,"prose preference preserves exact publisher structural alignment");
            if(pass==0) first=got;
            if(pass==2) require(got==first,"rotation restores every page's pixels");
        }
        if(mode==1) justified=first;
        else if(mode==0) left=first;
        else publisher=first;
        cre_destroy(reference);
        std::printf("prose alignment: mode%d preserves publisher structures across rotation\n",mode);
    }
    require(justified!=left,"ordinary prose visibly responds to Justified versus Left");
    require(left!=publisher,"ordinary inline centred prose responds to Left");
    require(justified!=publisher,"ordinary inline centred prose responds to Justified");
    cre_destroy(actual);
    // Inline padding must survive source boundaries, collapsed spaces and
    // repeated layout. The unstyled inner span adds a source boundary only.
    std::vector<unsigned char> padding_reference[3];
    for (int split=0; split<2; ++split) {
        std::string html="<!DOCTYPE html><html><head><style>"
            "html,body,p{display:block}head,style{display:none}span{display:inline}"
            "body{font-family:serif;font-size:24px;margin:0;padding:0;text-align:left}"
            "p{margin:0 0 12px;padding:0;text-indent:0}"
            ".outer{padding-left:23px;padding-right:31px;border-left:2px solid;border-right:3px solid}"
            ".inner{padding-left:11px;padding-right:17px}"
            "</style></head><body>";
        for (int row=0; row<8; ++row) {
            html+="<p>Before <span class=\"outer\">   The measured words ";
            html+=split ? "<span>cross source boundaries </span>" : "cross source boundaries ";
            html+="<span class=\"inner\">with nested padding and several words inside</span> ";
            html+=split ? "<span>and retain their final advance.</span>" : "and retain their final advance.";
            html+="   </span> After.</p>";
        }
        html+="</body></html>";
        std::string path=std::string(directory)+"/padding-"+std::to_string(split)+".html";
        write_file(path,html);
        cre_view* view=create(argv[1],-1,path);
        const int widths[]={500,800,500}, heights[]={1200,800,1200};
        for (int pass=0; pass<3; ++pass) {
            auto pixels=render(view,widths[pass],heights[pass]);
            if (!split) padding_reference[pass]=pixels;
            else require(pixels==padding_reference[pass],"inline padding preserves pixels across source boundaries");
            if (pass==2) require(pixels==padding_reference[0],"inline padding pixels survive rotation");
            // Retain a whole-render fingerprint for before/after engine audits.
            unsigned long long hash=14695981039346656037ULL;
            for (unsigned char pixel:pixels) { hash^=pixel; hash*=1099511628211ULL; }
            std::printf("inline padding: split%d pass%d bytes=%lu hash=%016llx\n",split,pass,(unsigned long)pixels.size(),hash);
        }
        cre_destroy(view);
    }
    std::puts("prose alignment: all cases passed");
    return 0;
}
