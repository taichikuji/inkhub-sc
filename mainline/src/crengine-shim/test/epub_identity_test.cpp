#include <lvstreamutils.h>
#include <cstdio>
#include <cstdlib>
static void need(bool ok, const char *why) { if (!ok) { fprintf(stderr, "%s\n", why); exit(1); } }
static void put(std::vector<lUInt8>& b, size_t at, lUInt32 n, int bytes=4) {
    for(int i=0;i<bytes;++i) b[at+i]=(n>>(8*i))&255;
}
static bool identity(const std::vector<lUInt8>& bytes, lUInt32& crc) {
    LVStreamRef s=LVCreateMemoryStream(const_cast<lUInt8*>(bytes.data()),bytes.size(),true,LVOM_READ);
    s->SetPos(7); bool ok=LVGetEpubCacheIdentity(s,crc);
    need(s->GetPos()==7,"stream position changed"); return ok;
}
int main() {
    // One valid classic ZIP directory. A large payload is deliberately absent:
    // the helper reads only the directory and tail, never interpreting payload.
    std::vector<lUInt8> b(30+47+22,0); const size_t cd=30, end=77;
    put(b,0,0x04034b50); put(b,cd,0x02014b50); put(b,cd+16,123);
    put(b,cd+28,1,2); b[cd+46]='a'; put(b,end,0x06054b50);
    put(b,end+8,1,2); put(b,end+10,1,2); put(b,end+12,47); put(b,end+16,30);
    lUInt32 original=0, changed=0;
    need(identity(b,original),"valid directory refused");
    auto edit=b; put(edit,cd+16,124); need(identity(edit,changed)&&changed!=original,"member CRC change missed");
    edit=b; edit[cd+46]='b'; need(identity(edit,changed)&&changed!=original,"member rename missed");
    edit=b; put(edit,cd+24,99); need(identity(edit,changed)&&changed!=original,"member size change missed");
    edit=b; put(edit,end+4,1,2); need(!identity(edit,changed),"multi-disk accepted");
    edit=b; put(edit,cd+20,0xffffffff); need(!identity(edit,changed),"ZIP64 accepted");
    edit=b; put(edit,end+12,0xffffffff); need(!identity(edit,changed),"unbounded directory accepted");
    edit=b; put(edit,cd+28,65535,2); need(!identity(edit,changed),"entry overrun accepted");
    edit=b; put(edit,end+10,2,2); need(!identity(edit,changed),"count mismatch accepted");
    edit=b; edit.resize(edit.size()-1); need(!identity(edit,changed),"truncated archive accepted");
    edit=b; edit.push_back(0); need(!identity(edit,changed),"unclaimed trailing byte accepted");
    edit=b; put(edit,end+20,3,2); edit.insert(edit.end(),{'a','b','c'}); need(identity(edit,changed),"ZIP comment refused");
    printf("EPUB identity: 12 checks passed\n");
}
