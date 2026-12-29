/* Native image dimensions: EPUB reuse and mutable-resource invalidation. */
#include "crengine_shim.h"
#include <lvdocview.h>
#include <lvdocprops.h>
#include <ldomdocument.h>
#include <ldomnode.h>
#include <lvstreamutils.h>
#include <lvgraydrawbuf.h>
#include <cstdio>
#include <cstdlib>
#include <string>
#include <unistd.h>
static void need(bool ok,const char* why) { if(!ok){std::fprintf(stderr,"image dimensions: %s\n",why);std::exit(1);} }
static ldomNode* findImage(ldomNode* n) {
 if(n->isElement() && n->getAttributeValue("id")==U"picture") return n;
 for(int i=0;i<n->getChildCount();++i) { auto found=findImage(n->getChildNode(i)); if(found) return found; }
 return nullptr;
}
static const unsigned char small[]={137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,2,0,0,0,3,8,2,0,0,0,54,136,73,214,0,0,0,11,73,68,65,84,120,156,99,96,192,2,0,0,21,0,1,170,101,151,196,0,0,0,0,73,69,78,68,174,66,96,130};
static const unsigned char large[]={137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82,0,0,0,7,0,0,0,5,8,2,0,0,0,6,248,97,143,0,0,0,12,73,68,65,84,120,156,99,96,160,39,0,0,0,110,0,1,72,93,122,99,0,0,0,0,73,69,78,68,174,66,96,130};
int main(int argc,char** argv) {
 need(argc==2,"provide fonts");
 cre_view* fonts=nullptr;
 need(cre_create(&fonts)==CRE_OK && cre_set_font_dir(fonts,argv[1])==CRE_OK,"fonts");
 char directory[]="/tmp/inkhub-image-dimensions-XXXXXX";
 need(mkdtemp(directory)!=nullptr,"temporary directory");
 std::string path=std::string(directory)+"/picture.png";
 auto write=[&](const unsigned char* data,size_t size) {
  FILE* f=std::fopen(path.c_str(),"wb");need(f!=nullptr,"open image");
  need(std::fwrite(data,1,size,f)==size && std::fclose(f)==0,"write image");
 };
 write(small,sizeof(small));
 {
  LVDocView view;
  view.setDocumentCacheAllowed(false);
  need(view.LoadDocument(LVCreateStringStream(lString8(R"(<html><body><img id="picture" src="picture.png"/></body></html>)")),U"fixture.html"),"load document");
  auto doc=view.getDocument(); auto node=findImage(doc->getRootNode());need(node!=nullptr,"image node");
  auto container=LVOpenDirectory(Utf8ToUnicode(directory).c_str());need(!container.isNull(),"container");
  doc->setContainer(container);doc->getProps()->setInt(DOC_PROP_FILE_FORMAT_ID,doc_format_epub);
  auto dimensions=[&](int w,int h) {
   auto image=node->getObjectImageSource();need(!image.isNull(),"image source");
   need(image->GetWidth()==w && image->GetHeight()==h,"expected native dimensions");
   return image;
  };
  dimensions(2,3);int w=0,h=0;
  need(doc->getCachedImageDimensions(U"picture.png",w,h) && w==2 && h==3,"EPUB cache populated");
  write(large,sizeof(large));dimensions(2,3);
  doc->setContainer(container);
  need(!doc->getCachedImageDimensions(U"picture.png",w,h),"container replacement invalidates");
  dimensions(7,5);
  doc->clear();need(!doc->getCachedImageDimensions(U"picture.png",w,h),"document clear invalidates");
  write(small,sizeof(small));dimensions(2,3);
  doc->getProps()->setInt(DOC_PROP_FILE_FORMAT_ID,doc_format_html);
  write(large,sizeof(large));dimensions(7,5);
  write(small,sizeof(small));dimensions(2,3);
  need(!doc->getCachedImageDimensions(U"picture.png",w,h),"mutable HTML is uncached");
  doc->getProps()->setInt(DOC_PROP_FILE_FORMAT_ID,doc_format_epub);
  doc->setContainer(container);
  node->setAttributeValue(0,doc->getAttrNameIndex("src"),U"absent.png");
  need(node->getObjectImageSource().isNull(),"changed path cannot reuse other image dimensions");
  node->setAttributeValue(0,doc->getAttrNameIndex("src"),U"picture.png");
  need(unlink(path.c_str())==0,"remove image");
  need(node->getObjectImageSource().isNull(),"missing image read");
  write(large,sizeof(large));dimensions(7,5);
  doc->setContainer(container);write(small,0);
  // The existing decoder uses a 50x50 placeholder for unrecognised bytes.
  // Keep that behaviour, and discard it when the container is replaced.
  dimensions(50,50);
  write(large,sizeof(large));doc->setContainer(container);
  dimensions(7,5);
  auto image=dimensions(7,5); // Decode the cache-hit proxy too.
  LVGrayDrawBuf draw(7,5,8);draw.Clear(0xffffff);draw.Draw(image,0,0,7,5,false);
  need(draw.GetScanLine(2)[3]==0,"proxy decodes pixels without cache recursion");
 }
 unlink(path.c_str());rmdir(directory);cre_destroy(fonts);
 std::puts("image dimensions: EPUB reuse, container/clear invalidation, mutable HTML, retry and pixels passed");
}
