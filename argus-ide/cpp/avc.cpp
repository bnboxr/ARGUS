// Optional, in-process H.264. The versioned symbol rejects an incompatible ABI.
#include <cstdint>
#include <vector>
#include <memory>
#include <dlfcn.h>
#include "../engine/x264/x264.h"
namespace {
struct Video {
    void* lib=nullptr;
    x264_t* encoder=nullptr;
    int w=0,h=0;
    int64_t frame=0;
    std::vector<uint8_t> uv;
    decltype(&x264_encoder_close) close=nullptr;
    decltype(&x264_picture_init) picture=nullptr;
    decltype(&x264_encoder_encode) encode=nullptr;
    ~Video(){if(encoder)close(encoder);if(lib)dlclose(lib);}
    template<class T> T sym(const char* name){return reinterpret_cast<T>(dlsym(lib,name));}
};
}
extern "C" void* arg_avc_open(int w,int h,const uint8_t** bytes,int* length){
    try{
        if(w<2||h<2||w>7680||h>4320||((w|h)&1))return nullptr;
        auto v=std::make_unique<Video>();
        v->lib=dlopen("libx264.so.164",RTLD_LOCAL|RTLD_NOW);
        if(!v->lib)return nullptr;
        auto preset=v->sym<decltype(&x264_param_default_preset)>("x264_param_default_preset");
        auto open=v->sym<decltype(&x264_encoder_open)>("x264_encoder_open_164");
        auto headers=v->sym<decltype(&x264_encoder_headers)>("x264_encoder_headers");
        v->close=v->sym<decltype(v->close)>("x264_encoder_close");
        v->picture=v->sym<decltype(v->picture)>("x264_picture_init");
        v->encode=v->sym<decltype(v->encode)>("x264_encoder_encode");
        if(!preset||!open||!headers||!v->close||!v->picture||!v->encode)return nullptr;
        x264_param_t p{};
        if(preset(&p,"fast","zerolatency")<0)return nullptr;
        p.i_width=v->w=w;p.i_height=v->h=h;
        p.i_csp=X264_CSP_I420;p.i_bitdepth=8;
        p.i_fps_num=30;p.i_fps_den=1;p.i_timebase_num=1;p.i_timebase_den=30;
        p.i_bframe=0;p.i_keyint_max=60;p.b_annexb=0;p.b_repeat_headers=0;
        p.i_log_level=X264_LOG_ERROR;p.i_threads=4;p.b_sliced_threads=1;
        p.rc.i_rc_method=X264_RC_CRF;p.rc.f_rf_constant=15.f;
        v->uv.assign(size_t(w)*h/2,128);v->encoder=open(&p);
        if(!v->encoder)return nullptr;
        x264_nal_t* nals=nullptr;int count=0;
        *length=headers(v->encoder,&nals,&count);
        if(*length<=0||count<=0)return nullptr;
        *bytes=nals[0].p_payload;
        return v.release();
    }catch(...){return nullptr;}
}
extern "C" int arg_avc_push(void* enc,uint8_t* y,size_t size,const uint8_t** bytes,int* key){
    auto v=static_cast<Video*>(enc);
    if(!v||!y||size!=size_t(v->w)*v->h)return -1;
    x264_picture_t in{},out{};v->picture(&in);
    in.i_pts=v->frame++;
    in.img.i_csp=X264_CSP_I420;in.img.i_plane=3;
    in.img.i_stride[0]=v->w;in.img.i_stride[1]=in.img.i_stride[2]=v->w/2;
    in.img.plane[0]=y;in.img.plane[1]=v->uv.data();in.img.plane[2]=v->uv.data()+size/4;
    int count=0;x264_nal_t* nals=nullptr;
    int size_out=v->encode(v->encoder,&nals,&count,&in,&out);
    if(size_out<=0||count<=0||out.i_pts!=in.i_pts||out.i_dts!=in.i_pts)return -1;
    *key=out.b_keyframe;*bytes=nals[0].p_payload;return size_out;
}
extern "C" void arg_avc_close(void* enc){delete static_cast<Video*>(enc);}

