/* Establish the stock portrait framebuffer before InkHub owns the panel. */
#include <fcntl.h>
#include <linux/fb.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>
int main(void) {
    char model[64]={0};
    int fd=open("/proc/device-tree/model",O_RDONLY|O_CLOEXEC);
    if(fd<0) return 1;
    ssize_t n=read(fd,model,sizeof(model)-1);close(fd);
    if(n<=0 || strcmp(model,"reMarkable 1.0")) return 1;
    fd=open("/dev/fb0",O_RDWR|O_CLOEXEC);
    if(fd<0) return 1;
    struct fb_var_screeninfo v;
    if(ioctl(fd,FBIOGET_VSCREENINFO,&v)<0) {perror("read display");close(fd);return 1;}
    fprintf(stderr,"InkHub display: %ux%u, %u bpp, rotation %u\n",v.xres,v.yres,v.bits_per_pixel,v.rotate);
    if(v.xres==1404 && v.yres==1872 && v.bits_per_pixel==16 && v.rotate==FB_ROTATE_CW && !v.xoffset && !v.yoffset) {close(fd);return 0;}
    if(!((v.xres==1404 && v.yres==1872)||(v.xres==1872 && v.yres==1404))) {close(fd);return 1;}
    v.rotate=FB_ROTATE_CW;v.xres=1404;v.yres=1872;
    v.xres_virtual=1408;v.yres_virtual=3840;
    v.xoffset=0;v.yoffset=0;v.bits_per_pixel=16;v.grayscale=0;v.activate=FB_ACTIVATE_NOW;
    if(ioctl(fd,FBIOPUT_VSCREENINFO,&v)<0) {perror("configure display");close(fd);return 1;}
    if(ioctl(fd,FBIOGET_VSCREENINFO,&v)<0) {close(fd);return 1;}
    close(fd);
    fprintf(stderr,"InkHub portrait: %ux%u, %u bpp, rotation %u\n",v.xres,v.yres,v.bits_per_pixel,v.rotate);
    return !(v.xres==1404 && v.yres==1872 && v.bits_per_pixel==16 && v.rotate==FB_ROTATE_CW && !v.xoffset && !v.yoffset);
}
