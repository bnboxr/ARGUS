#include "api.h"
#include "../cairo_abi.hpp"
#include <algorithm>
// Resolve the local PDF renderer once. Never open external URLs, launch a
// viewer, run actions or follow embedded links.
#include <dlfcn.h>
struct PdfApi {
    void* m=dlopen("libpoppler-glib.so.8",RTLD_LOCAL|RTLD_NOW);
    template<class T> T get(const char* name){return m?reinterpret_cast<T>(dlsym(m,name)):nullptr;}
    using V=void*;
    V (*bytes)(const void*,size_t)=get<decltype(bytes)>("g_bytes_new");
    void (*dropbytes)(V)=get<decltype(dropbytes)>("g_bytes_unref");
    V (*doc)(V,const char*,V*)=get<decltype(doc)>("poppler_document_new_from_bytes");
    int (*pages)(V)=get<decltype(pages)>("poppler_document_get_n_pages");
    V (*page)(V,int)=get<decltype(page)>("poppler_document_get_page");
    void (*size)(V,double*,double*)=get<decltype(size)>("poppler_page_get_size");
    void (*paint)(V,cairo_t*)=get<decltype(paint)>("poppler_page_render");
    void (*drop)(V)=get<decltype(drop)>("g_object_unref");
    bool valid()const{return bytes&&dropbytes&&doc&&pages&&page&&size&&paint&&drop;}
};
extern "C" int arg_pdf(const unsigned char* input,size_t length,int page,unsigned char* output,int w,int h){
    static PdfApi api;
    if(!api.valid())return -1;
    auto b=api.bytes(input,length);
    auto doc=api.doc(b,nullptr,nullptr);api.dropbytes(b);
    if(!doc)return -2;
    int count=api.pages(doc);
    auto p=(page<0||page>=count)?nullptr:api.page(doc,page);
    if(!p){api.drop(doc);return -3;}
    auto* surface=cairo_image_surface_create_for_data(output,0,w,h,w*4);
    auto* ctx=cairo_create(surface);
    double pw=0,ph=0;api.size(p,&pw,&ph);
    if(pw>0.1&&ph>0.1&&pw<1e6&&ph<1e6){
        double scale=std::min(w/pw,h/ph);
        cairo_translate(ctx,(w-scale*pw)/2,(h-scale*ph)/2);
        cairo_scale(ctx,scale,scale);
        cairo_rectangle(ctx,0,0,pw,ph);cairo_clip(ctx);
        cairo_set_source_rgba(ctx,1,1,1,1);cairo_paint(ctx);api.paint(p,ctx);
    }else count=-3;
    if(cairo_status(ctx))count=-3;
    cairo_destroy(ctx);cairo_surface_flush(surface);cairo_surface_destroy(surface);
    api.drop(p);api.drop(doc);return count;
}

