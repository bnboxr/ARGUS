// GGUF serialization for the local trainable byte predictor. Not a llama model.
// Tensor size, names, precision and architecture must match before inference.
#include "ggml.h"
#include "gguf.h"
#include <cstdint>
#include <cstring>
#include <memory>
namespace {
constexpr int N=256*32;
constexpr const char *names[]={"byte.in.weight","byte.out.weight"};
constexpr const char *arch="argus-byte-v1";
using Ctx=std::unique_ptr<ggml_context,decltype(&ggml_free)>;
using File=std::unique_ptr<gguf_context,decltype(&gguf_free)>;
ggml_type precision(int bits){
    return bits==16?GGML_TYPE_F16:bits==8?GGML_TYPE_Q8_0:GGML_TYPE_Q4_0;
}
}
extern "C" int arg_save_predictor(const char* path,const float* weights,int bits) noexcept{
    try{
        if(!weights||!path||(bits!=4&&bits!=8&&bits!=16))return -1;
        const auto type=precision(bits);
        Ctx ctx(ggml_init({1<<20,nullptr,false}),ggml_free);
        File file(gguf_init_empty(),gguf_free);
        if(!ctx||!file)return -2;
        gguf_set_val_str(file.get(),"general.architecture",arch);
        gguf_set_val_str(file.get(),"general.name","ARGUS byte predictor");
        gguf_set_val_str(file.get(),"tokenizer.ggml.model","argus-raw-byte");
        gguf_set_val_u32(file.get(),"general.quantization_version",GGML_QNT_VERSION);
        for(int i=0;i<2;++i){
            auto* tensor=ggml_new_tensor_2d(ctx.get(),type,32,256);
            ggml_set_name(tensor,names[i]);
            if(type==GGML_TYPE_F16)
                ggml_fp32_to_fp16_row(weights+i*N,static_cast<ggml_fp16_t*>(tensor->data),N);
            else if(ggml_quantize_chunk(type,weights+i*N,tensor->data,0,256,32,nullptr)!=ggml_nbytes(tensor))
                return -3;
            gguf_add_tensor(file.get(),tensor);
        }
        return gguf_write_to_file(file.get(),path,false)?0:-4;
    }catch(...){return -5;}
}
extern "C" int arg_load_predictor(const uint8_t* bytes,size_t length,float* out,int bits) noexcept{
    try{
        if(!out||!bytes||length>131072||length<128)return -1;
        ggml_context* storage=nullptr;
        File file(gguf_init_from_buffer(bytes,length,{false,&storage}),gguf_free);
        Ctx ctx(storage,ggml_free);
        if(!ctx||!file||gguf_get_n_tensors(file.get())!=2)return -2;
        auto k=gguf_find_key(file.get(),"general.architecture");
        if(k<0||gguf_get_kv_type(file.get(),k)!=GGUF_TYPE_STRING||
            std::strcmp(gguf_get_val_str(file.get(),k),arch))return -3;
        for(int i=0;i<2;++i){
            auto* t=ggml_get_tensor(ctx.get(),names[i]);
            if(!t||t->type!=precision(bits)||t->ne[0]!=32||t->ne[1]!=256||
                ggml_nelements(t)!=N||!ggml_is_contiguous(t))return -4;
            if(t->type==GGML_TYPE_F16)
                ggml_fp16_to_fp32_row(static_cast<const ggml_fp16_t*>(t->data),out+i*N,N);
            else{
                auto decode=ggml_get_type_traits(t->type)->to_float;
                if(!decode)return -5;
                decode(t->data,out+i*N,N);
            }
        }
        return 0;
    }catch(...){return -6;}
}
