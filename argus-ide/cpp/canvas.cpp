// ARGUS desktop canvas. The material and compositing passes come from the supplied v7 project.
#include <cstdint>
#include <vector>
#include <string>
#include <algorithm>
#include <cmath>
#include <iostream>
#include <memory>
#include <cstdlib>
#include "xabi.hpp"
#include "render/scene.hpp"
extern "C" cairo_surface_t* cairo_xlib_surface_create(Display*,Drawable,Visual*,int,int);
using namespace argus::render;
#include "gpu.hpp"

namespace {
Display *display=nullptr;
XID window_id=0;
Visual *visual=nullptr;
GLXContext gl=nullptr;
std::unique_ptr<GPU> gpu;
cairo_surface_t *buf=nullptr,*target=nullptr;
int width=0,height=0;
float px,py;
void release(){
    if (cr) cairo_destroy(cr);
    if (buf) cairo_surface_destroy(buf);
    if (target) cairo_surface_destroy(target);
    cr=nullptr;buf=target=nullptr;
}
}
extern "C" XVisualInfo* arg_visual(Display* d,int s) {
    int a[]={4,5,8,8,9,8,10,8,0};
    return glXChooseVisual(d,s,a);
}
extern "C" int arg_connect(Display* d,XID win,Visual* v,XVisualInfo* vi) {
    display=d;window_id=win;visual=v;
    if(vi && (gl=glXCreateContext(d,vi,nullptr,1)) && glXMakeCurrent(d,win,gl)) {
        try {gpu=std::make_unique<GPU>();}
        catch(const std::exception& e){std::cerr<<e.what()<<"\n";}
    }
    return gpu?1:0;
}
extern "C" void arg_destroy() {
    release();gpu.reset();
    if(gl){glXMakeCurrent(display,0,nullptr);glXDestroyContext(display,gl);gl=nullptr;}
}
extern "C" void arg_begin(int w,int h,double design_w,double design_h,double t,double x,double y) {
    W=design_w;H=design_h;time_sec=t;px=x;py=y;glass.clear();
    if(w!=width || h!=height || !buf) {
        release();width=w;height=h;
        buf=cairo_image_surface_create(0,w,h);
        cr=cairo_create(buf);
        if(gpu)try{gpu->resize(w,h);}catch(...){gpu.reset();}
        if(!gpu&&display)target=cairo_xlib_surface_create(display,window_id,visual,w,h);
    }
    accelerated=static_cast<bool>(gpu);
    cairo_save(cr);cairo_scale(cr,w/W,h/H);
    cairo_save(cr);
    if(gpu)cairo_set_operator(cr,CAIRO_OPERATOR_CLEAR);else color(0x030303);
    cairo_paint(cr);cairo_restore(cr);
}
static void luma(uint8_t* out,bool gl_buffer){
    const auto stride=gl_buffer?width*4:cairo_image_surface_get_stride(buf);
    std::vector<uint8_t> pixels;
    if(gl_buffer){
        pixels.resize(size_t(stride)*height);
        glReadPixels(0,0,width,height,GL_BGRA,GL_UNSIGNED_BYTE,pixels.data());
    }
    const auto* base=gl_buffer?pixels.data():cairo_image_surface_get_data(buf);
    for(int y=0;y<height;y++){
        const auto* src=base+(gl_buffer?height-y-1:y)*stride;
        for(int x=0;x<width;x++,src+=4){
            // BT.601 limited-range luma, neutral chroma planes in the encoder.
            *out++=uint8_t(16+((25*src[0]+129*src[1]+66*src[2]+128)>>8));
        }
    }
}
static int finish_frame(const char* export_path,uint8_t* plane) {
    cairo_restore(cr);cairo_surface_flush(buf);
    if(cairo_status(cr))return -1;
    if(gpu){
        gpu->draw(glass,buf,time_sec*.45f,px,py);
        if(plane)luma(plane,true);
        int rc=export_path?gpu->png(export_path):0;
        glXSwapBuffers(display,window_id);return rc;
    }
    if(target){
        auto* p=cairo_create(target);cairo_set_source_surface(p,buf,0,0);cairo_paint(p);
        cairo_destroy(p);cairo_surface_flush(target);
    }
    if(plane)luma(plane,false);
    return export_path?cairo_surface_write_to_png(buf,export_path):0;
}
extern "C" int arg_end(const char* path){return finish_frame(path,nullptr);}
extern "C" int arg_luma(uint8_t* dst,size_t count){
    if(!dst||count!=size_t(width)*height)return -2;
    try{return finish_frame(nullptr,dst);}catch(...){return -3;}
}
