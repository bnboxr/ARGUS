// Fine-tuning of the chat model on this computer. The model stays quantized and
// untouched; two small matrices beside each attention projection learn, and are
// written as a GGUF adapter any llama.cpp program can read.
#include "llama.h"
#include "llama-adapter.h"
#include "llama-model.h"
#include "llama-cpp.h"
#include "ggml-opt.h"
#include "ggml-cpp.h"
#include "gguf.h"
#include <cmath>
#include <cstdio>
#include <cstring>
#include <fcntl.h>
#include <numeric>
#include <random>
#include <string>
#include <unistd.h>
#include <vector>
namespace{
using Report=bool(*)(void*,const char* kind,int step,int total,double loss);
struct Window{std::vector<llama_token> tokens,labels;int learned=0;};
struct Run{
    Report report;void* token;
    double factor=1;int step=0,total=1;float rate=0;
};
Run* active=nullptr;
ggml_opt_optimizer_params pace(void* raw){
    auto& r=*static_cast<Run*>(raw);
    auto p=ggml_opt_get_default_optimizer_params(nullptr);
    const float warm=std::min(1.f,(r.step+1)/float(std::max(1,std::min(20,r.total/10))));
    const float left=1.f-r.step/float(std::max(1,r.total));
    p.adamw.alpha=r.rate*warm*(.1f+.9f*left);p.adamw.wd=0;
    return p;
}
std::string meta(const llama_model* m,const char* key){
    char b[128]={};return llama_model_meta_val_str(m,key,b,sizeof b)>0?b:"";
}
bool store(const std::string& path,const std::string& arch,float alpha,const std::vector<std::pair<std::string,ggml_tensor*>>& list){
    size_t bytes=0;for(auto& t:list)bytes+=ggml_nbytes(t.second)+ggml_tensor_overhead()+64;
    ggml_context_ptr ctx{ggml_init({bytes,nullptr,false})};
    gguf_context_ptr g{gguf_init_empty()};
    if(!ctx||!g)return false;
    gguf_set_val_str(g.get(),"general.type","adapter");
    gguf_set_val_str(g.get(),"general.architecture",arch.c_str());
    gguf_set_val_str(g.get(),"adapter.type","lora");
    gguf_set_val_f32(g.get(),"adapter.lora.alpha",alpha);
    for(auto& t:list){
        auto* c=ggml_dup_tensor(ctx.get(),t.second);ggml_set_name(c,t.first.c_str());
        if(t.second->buffer)ggml_backend_tensor_get(t.second,c->data,0,ggml_nbytes(c));
        else std::memcpy(c->data,t.second->data,ggml_nbytes(c));
        gguf_add_tensor(g.get(),c);
    }
    const std::string part=path+".part";
    if(!gguf_write_to_file(g.get(),part.c_str(),false))return false;
    const int f=open(part.c_str(),O_RDONLY);if(f>=0){fsync(f);close(f);}
    return rename(part.c_str(),path.c_str())==0;
}
// A fresh adapter changes nothing: B starts at zero.
bool fresh(const std::string& path,const llama_model* model,int rank,int layers){
    const int count=llama_model_n_layer(model);
    std::vector<std::pair<std::string,ggml_tensor*>> list;
    std::vector<std::pair<std::string,const ggml_tensor*>> sources;
    size_t bytes=0;
    for(int l=std::max(0,count-layers);l<count;l++)for(const char* part:{"attn_q","attn_k","attn_v","attn_output"}){
        const auto name="blk."+std::to_string(l)+"."+part+".weight";
        const auto* w=model->get_tensor(name.c_str());
        if(!w)continue;
        sources.push_back({name,w});
        bytes+=size_t(w->ne[0]+w->ne[1])*rank*4+2*ggml_tensor_overhead()+64;
    }
    if(sources.empty())return false;
    ggml_context_ptr ctx{ggml_init({bytes,nullptr,false})};
    std::mt19937 random(9124);
    for(auto& s:sources){
        auto* a=ggml_new_tensor_2d(ctx.get(),GGML_TYPE_F32,s.second->ne[0],rank);
        auto* b=ggml_new_tensor_2d(ctx.get(),GGML_TYPE_F32,rank,s.second->ne[1]);
        std::normal_distribution<float> d(0,1.f/std::sqrt(float(rank)));
        for(int64_t i=0;i<ggml_nelements(a);i++)((float*)a->data)[i]=d(random)*.1f;
        std::memset(b->data,0,ggml_nbytes(b));
        list.push_back({s.first+".lora_a",a});list.push_back({s.first+".lora_b",b});
    }
    return store(path,meta(model,"general.architecture"),float(rank*2),list);
}
std::vector<llama_token> tokenize(const llama_vocab* v,const std::string& s){
    int n=-llama_tokenize(v,s.data(),int(s.size()),nullptr,0,false,true);
    std::vector<llama_token> out(std::max(0,n));
    if(n>0)llama_tokenize(v,s.data(),int(s.size()),out.data(),n,false,true);
    return out;
}
// Short examples share a window. Only the answers are learned.
std::vector<Window> windows(const llama_model* model,const char* system,const char* const* users,const char* const* answers,int n,int size,int& skipped){
    const auto* vocab=llama_model_get_vocab(model);
    const char* tmpl=llama_model_chat_template(model,nullptr);
    std::vector<Window> out;std::vector<llama_token> text;std::vector<bool> learn;
    const llama_token pad=llama_vocab_eot(vocab)>=0?llama_vocab_eot(vocab):llama_vocab_eos(vocab);
    const auto close=[&]{
        if(text.empty())return;
        Window w;
        // One token more than the window, because the label of each position is the next token.
        text.resize(size+1,pad);learn.resize(size+1,false);
        for(int i=0;i<size;i++){
            w.tokens.push_back(text[i]);w.labels.push_back(learn[i+1]?text[i+1]:-1);w.learned+=learn[i+1];
        }
        if(w.learned)out.push_back(std::move(w));
        text.clear();learn.clear();
    };
    for(int i=0;i<n;i++){
        // Every other example follows the end of the ARGUS prompt, as in the chat.
        llama_chat_message all[]={{"system",system},{"user",users[i]}};
        const auto* turn=all+(i%2==0);const size_t turns=i%2?2:1;
        int len=llama_chat_apply_template(tmpl,turn,turns,true,nullptr,0);
        if(len<0){skipped++;continue;}
        std::string head(len,0);
        if(llama_chat_apply_template(tmpl,turn,turns,true,head.data(),len)!=len){skipped++;continue;}
        auto a=tokenize(vocab,head),b=tokenize(vocab,answers[i]);
        b.push_back(pad);
        if(int(a.size()+b.size())>size+1){skipped++;continue;}
        if(int(text.size()+a.size()+b.size())>size+1)close();
        for(auto t:a){text.push_back(t);learn.push_back(false);}
        for(auto t:b){text.push_back(t);learn.push_back(true);}
    }
    close();
    return out;
}
ggml_opt_dataset_t dataset(const std::vector<Window>& w,const std::vector<int>& order,int size){
    auto d=ggml_opt_dataset_init(GGML_TYPE_I32,GGML_TYPE_I32,size,size,int64_t(w.size()),1);
    auto* t=(int32_t*)ggml_opt_dataset_data(d)->data;auto* l=(int32_t*)ggml_opt_dataset_labels(d)->data;
    for(size_t i=0;i<order.size();i++){
        std::memcpy(t+i*size,w[order[i]].tokens.data(),size*4);std::memcpy(l+i*size,w[order[i]].labels.data(),size*4);
    }
    return d;
}
double factor(const std::vector<Window>& w,int size){
    double n=0;for(auto& x:w)n+=x.learned;return double(w.size())*size/std::max(1.,n);
}
void after(bool train,ggml_opt_context_t,ggml_opt_dataset_t,ggml_opt_result_t result,int64_t,int64_t,int64_t){
    if(!train||!active)return;
    auto& r=*active;double loss=0,u=0;ggml_opt_result_loss(result,&loss,&u);
    r.step++;
    r.report(r.token,"pas",r.step,r.total,loss*r.factor);
}
}
// Runs in its own process: the engine stops the whole program on an internal
// error, and the owner can cancel at any time by ending it.
extern "C" int arg_lora_train(const char* path,const char* adapter,const char* system,int resume,const char* const* users,const char* const* answers,int train,int held,
    int size,int rank,int layers,int epochs,float rate,int threads,Report report,void* token){
    llama_log_set([](ggml_log_level level,const char* text,void*){if(level==GGML_LOG_LEVEL_ERROR)fputs(text,stderr);},nullptr);
    llama_backend_init();
    auto mp=llama_model_default_params();
    ggml_backend_dev_t none[]={nullptr};
    mp.devices=none;
    mp.use_extra_bufts=false; // repacked weights have no backward pass
    llama_model_ptr model{llama_model_load_from_file(path,mp)};
    if(!model)return -1;
    if(!llama_model_chat_template(model.get(),nullptr))return -2;
    if(!resume&&!fresh(adapter,model.get(),rank,layers))return -3;
    auto* lora=llama_adapter_lora_init(model.get(),adapter);
    if(!lora)return -4;
    int skipped=0;
    auto learn=windows(model.get(),system,users,answers,train,size,skipped);
    auto check=windows(model.get(),system,users+train,answers+train,held,size,skipped);
    report(token,"omise",skipped,train+held,0);
    if(learn.empty()||check.empty())return -5;
    auto cp=llama_context_default_params();
    cp.n_ctx=cp.n_batch=cp.n_ubatch=size;cp.n_seq_max=1;cp.n_threads=cp.n_threads_batch=threads;
    cp.type_k=cp.type_v=GGML_TYPE_F32;cp.flash_attn_type=LLAMA_FLASH_ATTN_TYPE_DISABLED;
    llama_context_ptr ctx{llama_init_from_model(model.get(),cp)};
    if(!ctx||int(llama_n_ctx(ctx.get()))!=size)return -6;
    float one=1;
    if(llama_set_adapters_lora(ctx.get(),&lora,1,&one))return -4;
    Run run{report,token,factor(learn,size),0,int(learn.size())*epochs,rate};
    active=&run;
    llama_opt_params op{};
    op.n_ctx_train=size;op.param_filter=[](const ggml_tensor*,void*){return false;};
    op.get_opt_pars=pace;op.get_opt_pars_ud=&run;op.optimizer_type=GGML_OPT_OPTIMIZER_TYPE_ADAMW;
    llama_opt_init(ctx.get(),model.get(),op);
    std::vector<std::pair<std::string,ggml_tensor*>> parts;
    for(auto& w:lora->ab_map){
        ggml_set_param(w.second.a);ggml_set_param(w.second.b);
        parts.push_back({w.first+".lora_a",w.second.a});parts.push_back({w.first+".lora_b",w.second.b});
    }
    const auto arch=meta(model.get(),"general.architecture");
    std::vector<int> order(check.size());std::iota(order.begin(),order.end(),0);
    auto* tests=dataset(check,order,size);
    const double scale=factor(check,size);
    const auto measure=[&]{
        auto* r=ggml_opt_result_init();
        llama_opt_epoch(ctx.get(),tests,r,r,0,nullptr,nullptr);
        double loss=0,u=0;ggml_opt_result_loss(r,&loss,&u);ggml_opt_result_free(r);return loss*scale;
    };
    double best=measure();int worse=0;
    report(token,"control",0,run.total,best);
    order.resize(learn.size());std::iota(order.begin(),order.end(),0);
    std::mt19937 random(77);
    for(int e=0;e<epochs;e++){
        std::shuffle(order.begin(),order.end(),random);
        auto* data=dataset(learn,order,size);auto* r=ggml_opt_result_init();
        llama_opt_epoch(ctx.get(),data,r,r,int64_t(learn.size()),after,nullptr);
        ggml_opt_result_free(r);ggml_opt_dataset_free(data);
        // The file always holds the round that did best on the examples kept apart.
        const double now=measure();
        report(token,"control",run.step,run.total,now);
        if(now<best){best=now;worse=0;if(!store(adapter,arch,lora->alpha,parts))return -7;}
        else if(++worse==2)break;
    }
    ggml_opt_dataset_free(tests);active=nullptr;
    return 0;
}
