#include <lvtinydom/ldomdoccacheimpl.h>
#include <lvstreamutils.h>
#include <unistd.h>
#include <cstdlib>
#include <cstdio>
#include <vector>
#include <string>
static void need(bool ok,const char *why) { if(!ok) {fprintf(stderr,"%s\n",why);exit(1);} }
static void add(ldomDocCacheImpl &cache,const char *name,lUInt32 source,size_t bytes) {
    lString32 path; LVStreamRef out=cache.createNew(Utf8ToUnicode(lString8(name)),1,0,source,path);
    need(!out.isNull(),"create cache"); std::vector<char> body(bytes,'x'); lvsize_t written=0;
    need(out->Write(body.data(),body.size(),&written)==LVERR_OK && written==body.size(),"write cache");
    out->Flush(true); out.Clear();
}
int main() {
    char dir[]="/tmp/inkhub-cache-budget-XXXXXX"; need(mkdtemp(dir)!=nullptr,"scratch directory");
    lString32 root=Utf8ToUnicode(lString8(dir)); lString32 path;
    {
        ldomDocCacheImpl cache(root,65536); need(cache.init(),"init");
        add(cache,"renegades.epub",433308004,4096);
        add(cache,"wonderful.epub",32900000,4096);
        // Simulate the source-size estimate left by an older installed build.
        cache.moveFileToTop(cache.makeFileName(Utf8ToUnicode(lString8("renegades.epub")),1,0),433308004);
    }
    {
        ldomDocCacheImpl cache(root,65536); need(cache.init(),"reopen");
        auto a=cache.openExisting(Utf8ToUnicode(lString8("renegades.epub")),1,0,path);
        auto b=cache.openExisting(Utf8ToUnicode(lString8("wonderful.epub")),1,0,path);
        need(!a.isNull()&&!b.isNull(),"small layouts evicted because their EPUBs are large");
        a.Clear();b.Clear();
        add(cache,"large-layout.epub",100000,60000);
    }
    {
        ldomDocCacheImpl cache(root,65536);need(cache.init(),"quota reopen");
        auto newest=cache.openExisting(Utf8ToUnicode(lString8("large-layout.epub")),1,0,path);
        need(!newest.isNull(),"newest layout lost");newest.Clear();
        auto a=cache.openExisting(Utf8ToUnicode(lString8("renegades.epub")),1,0,path);
        auto b=cache.openExisting(Utf8ToUnicode(lString8("wonderful.epub")),1,0,path);
        need(a.isNull()||b.isNull(),"actual cache bytes exceeded the budget without eviction");
        a.Clear();b.Clear();
        need(cache.clear(),"cleanup");
    }
    unlink((std::string(dir)+"/cr3cache.inx").c_str()); rmdir(dir);
    puts("Cache budget: large EPUBs retain small layouts across reopen");
}
