#include "scene.hpp"
using namespace argus::render;
extern "C" void arg_rgba(double x,double y,double w,double h,const uint8_t* src,int iw,int ih) {
    if(!src||iw<1||ih<1||iw>16384||ih>16384||w<1||h<1)return;
    auto* img=cairo_image_surface_create(0,iw,ih);
    auto* dst=cairo_image_surface_get_data(img);
    if(!dst){cairo_surface_destroy(img);return;}
    for(int i=0;i<iw*ih;i++,src+=4,dst+=4){
        uint32_t a=src[3];dst[0]=(src[2]*a+127)/255;dst[1]=(src[1]*a+127)/255;dst[2]=(src[0]*a+127)/255;dst[3]=a;
    }
    cairo_surface_mark_dirty(img);
    cairo_save(cr);cairo_translate(cr,x,y);cairo_scale(cr,w/iw,h/ih);
    cairo_set_source_surface(cr,img,0,0);cairo_paint(cr);cairo_restore(cr);cairo_surface_destroy(img);
}


