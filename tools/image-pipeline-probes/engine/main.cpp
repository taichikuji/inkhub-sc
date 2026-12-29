#include <lvimg.h>
#include <lvimagesource.h>
#include <lvstreamutils.h>
#include <lvgraydrawbuf.h>
#include <cstdio>
int main(int argc,char** argv) {
 if(argc!=3)return 2;
 LVStreamRef stream=LVOpenFileStream(Utf8ToUnicode(lString8(argv[1])).c_str(),LVOM_READ);
 LVImageSourceRef image=LVCreateStreamImageSource(stream);
 if(image.isNull())return 3;
 LVGrayDrawBuf out(400,400,8);out.Clear(0xffffff);out.setSmoothScalingImages(true);
 out.Draw(image,0,0,400,400,false);
 FILE* file=fopen(argv[2],"wb");if(!file)return 4;
 fprintf(file,"P5\n400 400\n255\n");
 for(int y=0;y<400;++y)fwrite(out.GetScanLine(y),1,400,file);
 return fclose(file)!=0;
}
