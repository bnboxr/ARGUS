// The video card, of any maker, through Vulkan. The driver library is opened
// only when it is needed, so ARGUS also starts on computers without one.
#include "llama.h"
#include "ggml-backend.h"
#include "gguf.h"
#include "gpu.h"
#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <vector>
#include <dlfcn.h>
#ifdef ARGUS_VULKAN
#include "ggml-vulkan.h"
// The engine calls these four by name. Everything else it asks from them.
#define FORWARD(name) \
    extern "C" __attribute__((visibility("hidden"))) void* to_##name; void* to_##name=nullptr; \
    __asm__(".text\n.globl " #name "\n.type " #name ",@function\n" #name ":\n\tendbr64\n\tjmp *to_" #name "(%rip)\n.size " #name ",.-" #name "\n");
FORWARD(vkGetInstanceProcAddr)
FORWARD(vkGetDeviceProcAddr)
FORWARD(vkCmdCopyBuffer)
FORWARD(vkGetPhysicalDeviceFeatures2)
#endif
namespace {
std::mutex gate;
int state=0; // 0 unopened, 1 open, -1 no library, -2 no usable device, -3 built without
ggml_backend_dev_t chosen=nullptr;
uint64_t reserve=0,context=0;
std::vector<ggml_backend_dev_t> devices(){
    std::vector<ggml_backend_dev_t> v;
    for(size_t i=0;i<ggml_backend_dev_count();i++){
        auto d=ggml_backend_dev_get(i);
        const auto t=ggml_backend_dev_type(d);
        if(t!=GGML_BACKEND_DEVICE_TYPE_CPU&&t!=GGML_BACKEND_DEVICE_TYPE_ACCEL)v.push_back(d);
    }
    return v;
}
int64_t number(gguf_context* g,const std::string& key){
    const auto i=gguf_find_key(g,key.c_str());
    if(i<0||gguf_get_kv_type(g,i)!=GGUF_TYPE_UINT32)return 0;
    return gguf_get_val_u32(g,i);
}
}
extern "C" int arg_gpu_open(void){
    std::lock_guard<std::mutex> g(gate);
    if(state)return state;
#ifdef ARGUS_VULKAN
    void* lib=dlopen("libvulkan.so.1",RTLD_NOW|RTLD_LOCAL);
    if(!lib)return state=-1;
    to_vkGetInstanceProcAddr=dlsym(lib,"vkGetInstanceProcAddr");
    to_vkGetDeviceProcAddr=dlsym(lib,"vkGetDeviceProcAddr");
    to_vkCmdCopyBuffer=dlsym(lib,"vkCmdCopyBuffer");
    to_vkGetPhysicalDeviceFeatures2=dlsym(lib,"vkGetPhysicalDeviceFeatures2");
    if(!to_vkGetInstanceProcAddr||!to_vkGetDeviceProcAddr||!to_vkCmdCopyBuffer||!to_vkGetPhysicalDeviceFeatures2)return state=-1;
    try{
        auto reg=ggml_backend_vk_reg();
        if(!reg||!ggml_backend_reg_dev_count(reg))return state=-2;
        ggml_backend_register(reg);
    }catch(...){return state=-2;}
    return state=1;
#else
    return state=-3;
#endif
}
extern "C" int arg_gpu_count(void){return state==1?int(devices().size()):0;}
extern "C" int arg_gpu_info(int i,char* name,int size,uint64_t* free,uint64_t* total,int* shared){
    const auto v=devices();
    if(i<0||size_t(i)>=v.size())return -1;
    try{
        size_t f=0,t=0;
        ggml_backend_dev_memory(v[i],&f,&t);
        *free=f;*total=t;
        *shared=ggml_backend_dev_type(v[i])==GGML_BACKEND_DEVICE_TYPE_IGPU;
        std::snprintf(name,size,"%s",ggml_backend_dev_description(v[i]));
        return 0;
    }catch(...){return -2;}
}
// What the next model uses. A negative index means only the processor.
extern "C" void arg_gpu_use(int i,uint64_t keep,uint64_t tokens){
    std::lock_guard<std::mutex> g(gate);
    const auto v=devices();
    chosen=state==1&&i>=0&&size_t(i)<v.size()?v[i]:nullptr;
    reserve=keep;context=tokens;
}
Share gpu_share(const char* path,uint64_t size){
    std::lock_guard<std::mutex> g(gate);
    Share s;
    if(!chosen)return s;
    gguf_init_params p{true,nullptr};
    auto* f=gguf_init_from_file(path,p);
    if(!f)return s;
    const auto k=gguf_find_key(f,"general.architecture");
    const std::string arch=k<0||gguf_get_kv_type(f,k)!=GGUF_TYPE_STRING?"":gguf_get_val_str(f,k);
    const int64_t blocks=number(f,arch+".block_count"),heads=number(f,arch+".attention.head_count");
    int64_t kv=number(f,arch+".attention.head_count_kv"),width=number(f,arch+".attention.key_length");
    if(!kv)kv=heads;
    if(!width&&heads)width=number(f,arch+".embedding_length")/heads;
    gguf_free(f);
    if(blocks<=0||blocks>1000)return s;
    size_t free=0,total=0;
    ggml_backend_dev_memory(chosen,&free,&total);
    if(free<=reserve)return s;
    // One more part for the output layer, which is the size of a block or less.
    const uint64_t part=size/uint64_t(blocks+1)+context*2*uint64_t(kv*width)/32*34;
    s.layers=int(std::min<uint64_t>(uint64_t(blocks+1),(free-reserve)/std::max<uint64_t>(1,part)));
    s.blocks=int(blocks);
    // A few layers cost more in copies than they bring.
    if(s.layers*4<blocks)s.layers=0;
    if(s.layers)s.device=chosen;
    return s;
}
// Compares one device with the processor on the same text. The device is
// trusted only when it picks the same next words.
extern "C" int arg_gpu_trial(const char* path,int index,int threads,uint64_t keep,uint64_t tokens,double* out){
    try{
        llama_log_set([](ggml_log_level l,const char* t,void*){if(l==GGML_LOG_LEVEL_ERROR)std::fputs(t,stderr);},nullptr);
        llama_backend_init();
        FILE* f=std::fopen(path,"rb");
        if(!f)return -1;
        std::fseek(f,0,SEEK_END);const uint64_t size=std::ftell(f);std::fclose(f);
        constexpr int READ=512,WRITE=24;
        std::vector<llama_token> ids,words;
        int same=0;
        for(int turn=0;turn<2;turn++){
            arg_gpu_use(turn?index:-1,keep,tokens);
            const Share share=gpu_share(path,size);
            if(turn&&!share.layers)return -2;
            ggml_backend_dev_t only[]={share.device,nullptr};
            auto mp=llama_model_default_params();
            mp.devices=only;mp.n_gpu_layers=share.layers;
            std::unique_ptr<llama_model,decltype(&llama_model_free)> model(llama_model_load_from_file(path,mp),llama_model_free);
            if(!model)return -3;
            auto cp=llama_context_default_params();
            cp.n_ctx=1024;cp.n_batch=cp.n_ubatch=512;cp.n_threads=cp.n_threads_batch=threads;
            cp.type_k=cp.type_v=GGML_TYPE_Q8_0;cp.flash_attn_type=LLAMA_FLASH_ATTN_TYPE_ENABLED;
            std::unique_ptr<llama_context,decltype(&llama_free)> ctx(llama_init_from_model(model.get(),cp),llama_free);
            if(!ctx)return -4;
            const auto* vocab=llama_model_get_vocab(model.get());
            const int n=llama_vocab_n_tokens(vocab);
            if(ids.empty()){
                std::string s;
                while(s.size()<6000)s+="fn add(a: i32, b: i32) -> i32 { a + b }\nARGUS citește codul, îl explică și propune o schimbare mică.\n";
                ids.resize(4096);
                const int got=llama_tokenize(vocab,s.data(),int(s.size()),ids.data(),int(ids.size()),true,false);
                if(got<READ)return -5;
                ids.resize(READ);
            }
            const auto best=[&]{const float* l=llama_get_logits_ith(ctx.get(),-1);return llama_token(std::max_element(l,l+n)-l);};
            using clock=std::chrono::steady_clock;
            const auto seconds=[](clock::time_point a){return std::chrono::duration<double>(clock::now()-a).count();};
            // The first pass prepares the shaders and is not measured.
            for(int pass=0;pass<2;pass++){
                llama_memory_clear(llama_get_memory(ctx.get()),true);
                auto t=clock::now();
                if(llama_decode(ctx.get(),llama_batch_get_one(ids.data(),READ)))return -6;
                llama_synchronize(ctx.get());
                out[turn*2]=READ/seconds(t);
                if(!pass&&!turn)continue;
                t=clock::now();
                for(int i=0;i<WRITE;i++){
                    llama_token w=best();
                    if(!turn)words.push_back(w);
                    else if(pass){same+=w==words[i];w=words[i];}
                    if(llama_decode(ctx.get(),llama_batch_get_one(&w,1)))return -6;
                }
                llama_synchronize(ctx.get());
                out[turn*2+1]=WRITE/seconds(t);
            }
            out[5]=share.layers;out[6]=share.blocks+1;
        }
        out[4]=double(same)/WRITE;
        return 0;
    }catch(...){return -9;}
}
