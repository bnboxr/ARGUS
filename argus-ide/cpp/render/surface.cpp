#include "scene.hpp"
using namespace argus::render;

namespace {
thread_local cairo_surface_t* surface=nullptr;
}
// A direct memory target for embedding. Uses the caller's stride and storage.
// No display connection, graphics context, file or other process is opened.
extern "C" int arg_surface_begin(uint8_t* bgra,size_t capacity,int w,int h,int stride,float seconds){
    if(cr||surface||!bgra||w<1||h<1||w>16384||h>16384||stride<w*4||stride%4!=0||
       reinterpret_cast<uintptr_t>(bgra)%4!=0||size_t(stride)*h>capacity||!std::isfinite(seconds))return -1;
    surface=cairo_image_surface_create_for_data(bgra,CAIRO_FORMAT_ARGB32,w,h,stride);
    cr=cairo_create(surface);
    if(cairo_status(cr)){
        arg_surface_end();
        return -2;
    }
    W=w; H=h; accelerated=false; time_sec=seconds;
    glass.clear();
    return 0;
}
extern "C" int arg_surface_end(){
    if(!surface||!cr)return -1;
    cairo_surface_flush(surface);
    const int status=cairo_status(cr);
    cairo_destroy(cr);
    cairo_surface_destroy(surface);
    cr=nullptr;surface=nullptr;
    return status?-2:0;
}
