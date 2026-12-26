// A small model that turns text into a direction. Texts about the same thing
// point the same way, whatever words or language they use.
#include "llama.h"
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <memory>
#include <vector>
namespace {
struct Embedder {
    llama_model* model=nullptr;
    llama_context* ctx=nullptr;
    int size=0,limit=0;
    ~Embedder(){
        if(ctx)llama_free(ctx);
        if(model)llama_model_free(model);
    }
};
}
extern "C" void* arg_embed_open(const char* path,int threads,int limit,int* size) noexcept{
    try{
        llama_log_set([](ggml_log_level level,const char* text,void*){
            if(level==GGML_LOG_LEVEL_ERROR)std::fputs(text,stderr);
        },nullptr);
        llama_backend_init();
        auto e=std::make_unique<Embedder>();
        auto p=llama_model_default_params();
        ggml_backend_dev_t none[]={nullptr};
        p.devices=none;p.n_gpu_layers=0;
        e->model=llama_model_load_from_file(path,p);
        if(!e->model)return nullptr;
        // Some models have a table of positions and stop the program past its end.
        limit=std::min(limit,int(llama_model_n_ctx_train(e->model))-2);
        if(limit<64)return nullptr;
        auto c=llama_context_default_params();
        c.n_ctx=c.n_batch=c.n_ubatch=limit;
        c.n_seq_max=1;
        c.embeddings=true;
        c.n_threads=c.n_threads_batch=threads;
        e->ctx=llama_init_from_model(e->model,c);
        if(!e->ctx||llama_pooling_type(e->ctx)==LLAMA_POOLING_TYPE_NONE)return nullptr;
        e->limit=limit;
        *size=e->size=llama_model_n_embd_out(e->model);
        return e.release();
    }catch(...){return nullptr;}
}
extern "C" void arg_embed_free(void* raw) noexcept{delete static_cast<Embedder*>(raw);}
// Writes a direction of length one. Text past the limit is left out.
extern "C" int arg_embed(void* raw,const char* text,int bytes,float* out) noexcept{
    try{
        auto& e=*static_cast<Embedder*>(raw);
        const auto* vocab=llama_model_get_vocab(e.model);
        std::vector<llama_token> ids(size_t(bytes)+8);
        int n=llama_tokenize(vocab,text,bytes,ids.data(),int(ids.size()),true,false);
        if(n<=0)return -1;
        if(n>e.limit){
            // The last token closes the text for models that read from the end.
            ids[size_t(e.limit)-1]=ids[size_t(n)-1];
            n=e.limit;
        }
        llama_memory_clear(llama_get_memory(e.ctx),true);
        const auto batch=llama_batch_get_one(ids.data(),n);
        const bool one=llama_model_has_encoder(e.model)&&!llama_model_has_decoder(e.model);
        if(one?llama_encode(e.ctx,batch):llama_decode(e.ctx,batch))return -2;
        const float* v=llama_get_embeddings_seq(e.ctx,0);
        if(!v)return -3;
        double sum=0;
        for(int i=0;i<e.size;i++)sum+=double(v[i])*v[i];
        if(!(sum>0)||!std::isfinite(sum))return -4;
        const float k=float(1/std::sqrt(sum));
        for(int i=0;i<e.size;i++)out[i]=v[i]*k;
        return n;
    }catch(...){return -9;}
}
