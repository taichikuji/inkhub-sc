// SPDX-License-Identifier: GPL-2.0-or-later
#include <cstdio>
#include <cstdlib>
#include <cstring>
#undef NDEBUG
#include <cassert>
#include <vector>
#include <string>
#include <png.h>
#include <unistd.h>
#include <jpeglib.h>
#include <lvimg.h>
#include <lvimagesource.h>
#include <lvstreamutils.h>
#include <lvimg/lvimagedecodercallback.h>
#include "../jpeg_scaled.h"
#include "../crengine_shim.h"

static void make(const char *path, int orientation, int width=1200, int height=800) {
    FILE *out = fopen(path, "wb"); assert(out);
    jpeg_compress_struct jpeg = {}; jpeg_error_mgr error = {};
    jpeg.err = jpeg_std_error(&error); jpeg_create_compress(&jpeg); jpeg_stdio_dest(&jpeg,out);
    jpeg.image_width=width; jpeg.image_height=height; jpeg.input_components=3; jpeg.in_color_space=JCS_RGB;
    jpeg_set_defaults(&jpeg); jpeg_set_quality(&jpeg,95,TRUE); jpeg_start_compress(&jpeg,TRUE);
    unsigned char exif[] = {'E','x','i','f',0,0,'I','I',42,0,8,0,0,0,1,0,0x12,1,3,0,1,0,0,0,1,0,0,0,0,0,0,0};
    exif[24]=(unsigned char)orientation;
    jpeg_write_marker(&jpeg,JPEG_APP0+1,exif,sizeof(exif));
    std::vector<unsigned char> row(width*3);
    while(jpeg.next_scanline<(unsigned int)height) {
        for(int x=0;x<width;x++) {
            row[x*3]=(unsigned char)(x*255/(width-1));
            row[x*3+1]=(unsigned char)(jpeg.next_scanline*255/(height-1));
            row[x*3+2]=(x/100%2)?40:200;
        }
        JSAMPROW ptr=row.data(); jpeg_write_scanlines(&jpeg,&ptr,1);
    }
    jpeg_finish_compress(&jpeg); jpeg_destroy_compress(&jpeg); fclose(out);
}
int main(int argc, char **argv) {
    char path[]="/tmp/inkhub-jpeg-test-XXXXXX"; int fd=mkstemp(path); assert(fd>=0); close(fd);
    make(path,1); int w,h,o;
    unsigned char *reference=inkhub_jpeg_scaled(path,100,100,&w,&h,&o);
    assert(reference && o==1 && w==150 && h==100);
    {
        LVStreamRef stream=LVOpenFileStream(Utf8ToUnicode(lString8(path)).c_str(),LVOM_READ);
        LVImageSourceRef original=LVCreateStreamImageSource(stream);
        assert(!original.isNull() && original->GetWidth()==1200 && original->GetHeight()==800);
        LVImageSourceRef reduced(original->ScaledSource(100,66));
        assert(!reduced.isNull() && reduced->GetWidth()==150 && reduced->GetHeight()==100);
        struct Rows: LVImageDecoderCallback {
            int rows=0; bool ended=false;
            void OnStartDecode(LVImageSource* image) override { assert(image->GetWidth()==150 && image->GetHeight()==100); }
            bool OnLineDecoded(LVImageSource*,int y,lUInt32* data) override { assert(data && y==rows); ++rows; return true; }
            void OnEndDecode(LVImageSource*,bool error) override { assert(!error); ended=true; }
        } rows;
        assert(reduced->Decode(&rows) && rows.ended && rows.rows==100);
        assert(original->GetWidth()==1200 && original->GetHeight()==800);
        assert(original->ScaledSource(1200,800)==nullptr);
        assert(original->ScaledSource(0,100)==nullptr);
        assert(reduced->ScaledSource(10,10)==nullptr);
    }
    cre_view *view=nullptr; assert(cre_create(&view)==CRE_OK);
    for(int orient=1;orient<=8;orient++) {
        make(path,orient);
        if (argc == 2) { std::string name = std::string(argv[1]) + "/orientation-" + std::to_string(orient) + ".jpg"; make(name.c_str(), orient); }
        int ow,oh,seen;
        unsigned char *pixels=inkhub_jpeg_scaled(path,100,100,&ow,&oh,&seen);
        assert(pixels && seen==orient);
        assert(ow==(orient>=5?h:w) && oh==(orient>=5?w:h));
        for(int y=0;y<h;y++) for(int x=0;x<w;x++) {
            int tx=x,ty=y;
            switch(orient) {
            case 2:tx=w-1-x;break;case 3:tx=w-1-x;ty=h-1-y;break;case 4:ty=h-1-y;break;
            case 5:tx=y;ty=x;break;case 6:tx=h-1-y;ty=x;break;
            case 7:tx=h-1-y;ty=w-1-x;break;case 8:tx=y;ty=w-1-x;break;
            }
            assert(!memcmp(pixels+(ty*ow+tx)*4,reference+(y*w+x)*4,4));
        }
        free(pixels);
        std::vector<unsigned char> panel(10000);
        assert(cre_fit_image(view,path,panel.data(),panel.size(),100,100)==CRE_OK);
        assert(panel[0]==255 && panel.back()==255);
    }
    if (argc==2) make((std::string(argv[1])+"/large.jpg").c_str(),1,4800,3200);
    free(reference);
    make(path,1);
    FILE *file=fopen(path,"rb+"); assert(file); fseek(file,0,SEEK_END); long len=ftell(file);
    assert(ftruncate(fileno(file),len/2)==0); fclose(file);
    unsigned char *bad=inkhub_jpeg_scaled(path,100,100,&w,&h,&o);
    assert(!bad && w<0);
    bad=inkhub_jpeg_scaled(path,1264,1680,&w,&h,&o);
    assert(!bad && w<0);
    std::vector<unsigned char> panel(10000);
    assert(cre_fit_image(view,path,panel.data(),panel.size(),100,100)!=CRE_OK);
    png_image png = {}; png.version=PNG_IMAGE_VERSION; png.width=64; png.height=32; png.format=PNG_FORMAT_RGBA;
    std::vector<unsigned char> rgba(64*32*4,0);
    for(int y=0;y<32;y++)for(int x=32;x<64;x++)rgba[(y*64+x)*4+3]=255;
    assert(png_image_write_to_file(&png,path,0,rgba.data(),0,nullptr));
    std::vector<unsigned char> alpha(128*128);
    assert(cre_fit_image(view,path,alpha.data(),alpha.size(),128,128)==CRE_OK);
    assert(alpha[64*128+24]==255 && alpha[64*128+104]==0 && alpha[0]==255);
    file=fopen(path,"rb+"); assert(file); assert(ftruncate(fileno(file),40)==0); fclose(file);
    assert(cre_fit_image(view,path,alpha.data(),alpha.size(),128,128)!=CRE_OK);
    cre_destroy(view); unlink(path);
    puts("JPEG scaling, all eight EXIF orientations, fitted bounds and truncation rejection passed");
}
