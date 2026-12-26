// In-process llama.cpp inference.
//
// One Pool owns the model, a single llama_context and a decoding thread. The
// master prompt is evaluated once, kept in sequence 0 and shared by the chat and
// by every agent through llama_memory_seq_cp. Its KV state is also written to
// disk, so a restart does not evaluate the same 28k tokens again.
#include "llama.h"
#include "gpu.h"
#include <algorithm>
#include <atomic>
#include <cerrno>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <cstdio>
#include <cmath>
#include <cstring>
#include <list>
#include <memory>
#include <mutex>
#include <string>
#include <thread>
#include <vector>
#include <fcntl.h>
#include <sys/stat.h>
#include <sys/statvfs.h>
#include <unistd.h>

namespace {
std::once_flag initialized;
std::atomic<bool> interrupted{false};
bool stop(void*){return interrupted.load(std::memory_order_relaxed);}
bool progress(float,void*){return !stop(nullptr);}

constexpr int CHAT=1,SEQUENCES=6; // 0 master, 1 chat, 2..5 agents
constexpr uint64_t DISK_MARGIN=768ull<<20;

// Not cryptographic. It detects truncated or damaged snapshots before use.
bool checksum(const char* path,uint64_t& size,uint64_t& value){
    int fd=open(path,O_RDONLY|O_NOFOLLOW|O_CLOEXEC);
    if(fd<0)return false;
    struct stat st;
    if(fstat(fd,&st)||!S_ISREG(st.st_mode)||st.st_nlink!=1){close(fd);return false;}
    std::vector<uint64_t> block(1<<17);
    uint64_t lane[4]={0x9E3779B97F4A7C15ull,0xC2B2AE3D27D4EB4Full,0x165667B19E3779F9ull,0x27D4EB2F165667C5ull};
    size=0;
    for(;;){
        size_t have=0;auto* raw=reinterpret_cast<char*>(block.data());
        const size_t cap=block.size()*8;
        while(have<cap){
            ssize_t n=read(fd,raw+have,cap-have);
            if(n<0&&errno==EINTR)continue;
            if(n<0){close(fd);return false;}
            if(!n)break;
            have+=size_t(n);
        }
        if(!have)break;
        if(have<cap)std::memset(raw+have,0,cap-have);
        for(size_t i=0;i<block.size();i+=4)for(int k=0;k<4;k++){
            uint64_t v=lane[k]^block[i+k];
            v*=0x9FB21C651E98DF25ull;lane[k]=v^(v>>29);
        }
        size+=have;
        if(have<cap)break;
    }
    close(fd);
    value=size;
    for(auto v:lane){value^=v;value*=0x9E3779B97F4A7C15ull;value^=value>>32;}
    return true;
}

struct Job {
    std::vector<llama_token> ids;
    std::string grammar;
    int slot=0,limit=0,threads=1;
    uint64_t room=0;
    bool (*cancel)(void*)=nullptr;
    void* token=nullptr;
    void (*push)(const char*,int,void*)=nullptr;
    void* state=nullptr;
    int position=0,generated=0,result=0,reused=0;
    llama_token last=0;
    bool started=false,done=false,spoke=false;
    std::unique_ptr<llama_sampler,decltype(&llama_sampler_free)> sampler{nullptr,llama_sampler_free};
    std::vector<llama_token> output;
    bool aborted()const{return cancel?cancel(token):stop(nullptr);}
    int need(int prefix)const{return std::max(0,int(ids.size())-prefix)+limit+1;}
};

// A small model can fall into a loop under greedy decoding. Three identical
// blocks in a row carry no information and would otherwise run to the limit.
bool looping(const std::vector<llama_token>& v){
    const int n=int(v.size());
    if(n<96||n%16)return false;
    for(int block=8;block<=160&&block*4<=n;block+=1){
        if(block*4<96)continue;
        bool same=true;
        for(int i=n-block*3;i<n&&same;i++)same=v[i]==v[i-block];
        if(same)return true;
    }
    return false;
}

struct Pool {
    llama_model* model=nullptr;
    llama_context* ctx=nullptr;
    llama_adapter_lora* lora=nullptr; // owned by the model
    std::string master,snapshot;
    std::vector<llama_token> prefix;
    std::vector<llama_token> cached[SEQUENCES];
    int reserved[SEQUENCES]={};
    int precision=0;
    uint64_t cache_bytes=0;
    Share gpu;
    bool qwen3=false,thinks=false,stored=false;
    std::atomic<int> ready{0},context{0},bits{0};
    std::atomic<uint64_t> pulse{0};
    std::atomic<bool> restored{false};

    std::mutex lock;
    std::condition_variable wake,finished;
    std::list<Job*> waiting,active;
    bool closing=false;
    std::thread loop;

    // Written only between decodes, read by the abort callback while decoding.
    std::vector<Job*> decoding;

    static bool abort(void* raw){
        auto* p=static_cast<Pool*>(raw);
        p->pulse.fetch_add(1,std::memory_order_relaxed);
        if(p->decoding.empty())return false;
        for(auto* j:p->decoding)if(!j->aborted())return false;
        return true;
    }
    ~Pool(){
        {std::lock_guard<std::mutex> g(lock);closing=true;}
        wake.notify_all();
        if(loop.joinable())loop.join();
        if(ctx)llama_free(ctx);
        if(model)llama_model_free(model);
    }
    int encode(const char* local,const char* user,bool terse,std::vector<llama_token>& ids)const{
        std::string sys=master;
        if(local&&*local){sys+="\n\n";sys+=local;}
        llama_chat_message turns[]={{"system",sys.c_str()},{"user",user}};
        const char* tmpl=llama_model_chat_template(model,nullptr);
        int n=llama_chat_apply_template(tmpl,turns,2,true,nullptr,0);
        if(n<=0||n>3000000)return -3;
        std::vector<char> s(n+1);
        if(llama_chat_apply_template(tmpl,turns,2,true,s.data(),s.size())!=n)return -3;
        std::string text(s.data(),n);
        if(text.find(sys)==std::string::npos)return -12;
        // A closed reasoning block: structured answers start immediately.
        if(terse&&thinks)text+="<think>\n\n</think>\n\n";
        auto vocab=llama_model_get_vocab(model);
        int count=llama_tokenize(vocab,text.data(),int(text.size()),nullptr,0,true,true);
        if(count>=0||count< -3000000)return -3;
        ids.resize(size_t(-count));
        return llama_tokenize(vocab,text.data(),int(text.size()),ids.data(),int(ids.size()),true,true)==-count ? -count : -3;
    }
    uint64_t estimate(uint64_t len,int block)const{
        const auto heads=std::max(1,llama_model_n_head(model));
        const uint64_t width=std::max(128,(llama_model_n_embd(model)+heads-1)/heads);
        const uint64_t kv=std::max(1,llama_model_n_head_kv(model));
        const uint64_t layers=std::max(1,llama_model_n_layer(model));
        // The part on the video card does not use the memory of the computer.
        const uint64_t here=layers-std::min<uint64_t>(layers,gpu.layers);
        return len*std::max<uint64_t>(1,here)*2*kv*((width+31)/32)*block;
    }
    std::string file()const{
        return snapshot.empty()?std::string():snapshot+"-"+std::to_string(precision)+"-"+std::to_string(prefix.size())+".kv";
    }
    void clear(){
        for(auto& c:cached)c.clear();
        ready=0;
    }
    void release(){
        clear();
        if(ctx){llama_free(ctx);ctx=nullptr;}
        cache_bytes=0;precision=0;context=0;bits=0;
    }
    int allocate(int cells,int threads,uint64_t room){
        room+=cache_bytes;
        int choice=16,block=64;
        const auto fits=[&](uint64_t n){return estimate(n,block)<=room;};
        const uint64_t minimum=(uint64_t(cells)+255)/256*256;
        if(qwen3){
            choice=8;block=34;
            if(!fits(minimum)){choice=4;block=18;}
        }
        if(!fits(minimum))return -13;
        // Growing means rebuilding, so take some room for later turns when it exists.
        uint64_t size=minimum;
        for(uint64_t extra:{8192,4096,2048,1024})if(fits(minimum+extra)&&estimate(minimum+extra,block)<room/10*9){size=minimum+extra;break;}
        release();
        auto p=llama_context_default_params();
        p.n_ctx=uint32_t(size);
        p.n_seq_max=SEQUENCES;
        p.kv_unified=true;
        if(choice==8)p.type_k=p.type_v=GGML_TYPE_Q8_0;
        if(choice==4)p.type_k=p.type_v=GGML_TYPE_Q4_0;
        p.flash_attn_type=choice==16?LLAMA_FLASH_ATTN_TYPE_AUTO:LLAMA_FLASH_ATTN_TYPE_ENABLED;
        p.n_batch=p.n_ubatch=threads<=2?256:512;
        p.n_threads=p.n_threads_batch=std::clamp(threads,1,16);
        p.abort_callback=abort;p.abort_callback_data=this;
        ctx=llama_init_from_model(model,p);
        if(!ctx)return -2;
        float one=1;
        if(lora&&llama_set_adapters_lora(ctx,&lora,1,&one)){release();return -2;}
        precision=choice;bits=choice;
        cache_bytes=estimate(size,block);
        context=int(llama_n_ctx(ctx));
        restore();
        return 0;
    }
    void restore(){
        const auto path=file();
        if(path.empty())return;
        uint64_t size=0,sum=0,want=0,value=0;
        if(FILE* f=fopen((path+".sum").c_str(),"r")){
            if(fscanf(f,"%lu %lu",&want,&value)!=2)want=0;
            fclose(f);
        }
        if(!want)return;
        if(!checksum(path.c_str(),size,sum)||size!=want||sum!=value){
            unlink((path+".sum").c_str());unlink(path.c_str());return;
        }
        std::vector<llama_token> found(prefix.size()+1);
        size_t n=0;
        if(!llama_state_seq_load_file(ctx,path.c_str(),0,found.data(),found.size(),&n)){
            llama_memory_clear(llama_get_memory(ctx),true);return;
        }
        found.resize(n);
        if(n>prefix.size()||!std::equal(found.begin(),found.end(),prefix.begin())){
            llama_memory_clear(llama_get_memory(ctx),true);return;
        }
        cached[0]=std::move(found);ready=int(n);
        stored=n==prefix.size();restored=stored;
    }
    void store(){
        const auto path=file();
        if(path.empty()||stored||cached[0].size()<512)return;
        const uint64_t bytes=llama_state_seq_get_size(ctx,0);
        struct statvfs disk;
        const auto parent=path.substr(0,path.rfind('/'));
        if(statvfs(parent.c_str(),&disk)||uint64_t(disk.f_bavail)*disk.f_frsize<bytes+DISK_MARGIN)return;
        const auto part=path+".part";
        unlink(part.c_str());
        if(!llama_state_seq_save_file(ctx,part.c_str(),0,cached[0].data(),cached[0].size())){unlink(part.c_str());return;}
        chmod(part.c_str(),0600);
        uint64_t size=0,sum=0;
        if(!checksum(part.c_str(),size,sum)){unlink(part.c_str());return;}
        unlink((path+".sum").c_str());
        if(rename(part.c_str(),path.c_str())){unlink(part.c_str());return;}
        const auto note=path+".sum.part";
        if(FILE* f=fopen(note.c_str(),"w")){
            const bool ok=fprintf(f,"%lu %lu\n",size,sum)>0;
            if(fclose(f)==0&&ok)rename(note.c_str(),(path+".sum").c_str());
        }
        stored=cached[0].size()==prefix.size();
    }
    // Room for a request besides those already running. Idle tails are disposable.
    bool place(Job* j){
        int busy=int(prefix.size());
        for(auto* a:active)busy+=reserved[a->slot];
        const int own=j->need(int(prefix.size()));
        if(ctx&&busy+own<=context){
            int idle=0;
            for(int s=1;s<SEQUENCES;s++)if(s!=j->slot&&!used(s))idle+=std::max(0,int(cached[s].size()-std::min(cached[s].size(),prefix.size())));
            if(busy+own+idle>context){
                for(int s=1;s<SEQUENCES;s++)if(s!=j->slot&&!used(s)&&!cached[s].empty()){
                    llama_memory_seq_rm(llama_get_memory(ctx),s,-1,-1);cached[s].clear();
                }
            }
            reserved[j->slot]=own;
            return true;
        }
        if(!active.empty())return false;
        if(int r=allocate(busy+own,j->threads,j->room)){j->result=r;j->done=true;return true;}
        reserved[j->slot]=own;
        return true;
    }
    bool used(int slot)const{
        for(auto* a:active)if(a->slot==slot)return true;
        return false;
    }
    int decode(std::vector<llama_token>& tokens,std::vector<llama_pos>& pos,std::vector<int>& seq,std::vector<int8_t>& logits){
        std::vector<int32_t> count(tokens.size(),1);
        std::vector<llama_seq_id> id(seq.begin(),seq.end());
        std::vector<llama_seq_id*> ids(tokens.size());
        for(size_t i=0;i<ids.size();i++)ids[i]=&id[i];
        llama_batch b{};
        b.n_tokens=int32_t(tokens.size());
        b.token=tokens.data();b.pos=pos.data();b.n_seq_id=count.data();b.seq_id=ids.data();b.logits=logits.data();
        pulse.fetch_add(1,std::memory_order_relaxed);
        return llama_decode(ctx,b);
    }
    // Evaluates the next part of the master prompt. An interruption keeps it.
    int warm(){
        auto memory=llama_get_memory(ctx);
        const int from=int(cached[0].size()),step=int(llama_n_batch(ctx));
        const int n=std::min(step,int(prefix.size())-from);
        std::vector<llama_token> tokens(prefix.begin()+from,prefix.begin()+from+n);
        std::vector<llama_pos> pos(n);
        std::vector<int> seq(n,0);
        std::vector<int8_t> logits(n,0);
        for(int i=0;i<n;i++)pos[i]=from+i;
        if(int r=decode(tokens,pos,seq,logits)){
            llama_memory_seq_rm(memory,0,from,-1);
            return r==2?-5:-6;
        }
        cached[0].insert(cached[0].end(),tokens.begin(),tokens.end());
        const int now=int(cached[0].size()),quarter=std::max(2048,int(prefix.size())/4);
        ready=now;
        if(now==int(prefix.size())||now/quarter!=from/quarter)store();
        return 0;
    }
    void start(Job* j){
        auto memory=llama_get_memory(ctx);
        auto& have=cached[j->slot];
        const auto common=[&](const std::vector<llama_token>& a){
            size_t n=0;while(n<a.size()&&n+1<j->ids.size()&&a[n]==j->ids[n])++n;return n;
        };
        size_t same=common(have);
        const size_t base=common(cached[0]);
        if(same<base||!llama_memory_seq_rm(memory,j->slot,llama_pos(same),-1)){
            llama_memory_seq_rm(memory,j->slot,-1,-1);
            if(base)llama_memory_seq_cp(memory,0,j->slot,0,llama_pos(base));
            same=base;
        }
        have.assign(j->ids.begin(),j->ids.begin()+same);
        j->position=j->reused=int(same);
        auto* chain=llama_sampler_chain_init(llama_sampler_chain_default_params());
        if(!j->grammar.empty()){
            auto* g=llama_sampler_init_grammar(llama_model_get_vocab(model),j->grammar.c_str(),"root");
            if(!g){llama_sampler_free(chain);j->result=-7;j->done=true;return;}
            llama_sampler_chain_add(chain,g);
        }
        llama_sampler_chain_add(chain,llama_sampler_init_greedy());
        j->sampler.reset(chain);
        j->started=true;
    }
    void finish(Job* j,int result){
        j->result=result;j->done=true;
    }
    void retire(){
        bool any=false;
        for(auto it=active.begin();it!=active.end();){
            if((*it)->done){reserved[(*it)->slot]=0;it=active.erase(it);any=true;}else ++it;
        }
        if(any)finished.notify_all();
    }
    void step(){
        std::vector<llama_token> tokens;std::vector<llama_pos> pos;std::vector<int> seq;std::vector<int8_t> logits;
        struct Part{Job* job;int count,index;};
        std::vector<Part> parts;
        const int capacity=int(llama_n_batch(ctx));
        for(auto* j:active)if(!j->started)start(j);
        int reading=0,writing=0;
        for(auto* j:active)if(!j->done)(j->position<int(j->ids.size())?reading:writing)++;
        for(auto* j:active){
            if(j->done||j->position<int(j->ids.size()))continue;
            parts.push_back({j,1,int(tokens.size())});
            tokens.push_back(j->last);pos.push_back(int(cached[j->slot].size()));seq.push_back(j->slot);logits.push_back(1);
        }
        // While somebody is writing, reading advances in smaller parts.
        int budget=writing?std::min(capacity-writing,96):capacity;
        for(auto* j:active){
            if(j->done||j->position>=int(j->ids.size())||budget<=0)continue;
            const int left=int(j->ids.size())-j->position,n=std::min(left,std::max(1,budget/std::max(1,reading)));
            for(int i=0;i<n;i++){
                tokens.push_back(j->ids[j->position+i]);pos.push_back(j->position+i);seq.push_back(j->slot);
                logits.push_back(n==left&&i==n-1);
            }
            parts.push_back({j,n,int(tokens.size())-1});
            budget-=n;--reading;
        }
        if(tokens.empty())return;
        decoding.clear();for(auto& p:parts)decoding.push_back(p.job);
        const int r=decode(tokens,pos,seq,logits);
        decoding.clear();
        if(r){
            auto memory=llama_get_memory(ctx);
            for(auto& p:parts){
                llama_memory_seq_rm(memory,p.job->slot,llama_pos(cached[p.job->slot].size()),-1);
                finish(p.job,r==2?-5:-6);
            }
            return;
        }
        auto vocab=llama_model_get_vocab(model);
        size_t offset=0;
        for(auto& p:parts){
            auto* j=p.job;auto& have=cached[j->slot];
            have.insert(have.end(),tokens.begin()+offset,tokens.begin()+offset+p.count);
            offset+=p.count;
            if(j->position<int(j->ids.size())){
                j->position+=p.count;
                if(j->position<int(j->ids.size()))continue;
            }
            // Greedy decoding can pick the end marker before the first word.
            // No caller accepts an empty answer, so ask for the next best token.
            if(!j->spoke&&j->grammar.empty()&&j->generated<8)
                if(float* scores=llama_get_logits_ith(ctx,p.index))
                    for(int t=0,n=llama_vocab_n_tokens(vocab);t<n;t++)
                        if(llama_vocab_is_eog(vocab,t))scores[t]=-INFINITY;
            const auto id=llama_sampler_sample(j->sampler.get(),ctx,p.index);
            if(llama_vocab_is_eog(vocab,id)){finish(j,j->generated);continue;}
            char piece[8192];
            const int len=llama_token_to_piece(vocab,id,piece,sizeof piece,0,false);
            if(len<0){finish(j,-8);continue;}
            j->push(piece,len,j->state);
            for(int i=0;i<len;i++)if(!std::strchr(" \t\r\n",piece[i]))j->spoke=true;
            j->last=id;j->output.push_back(id);
            if(++j->generated>=j->limit){finish(j,j->generated);continue;}
            if(looping(j->output))finish(j,-14);
        }
    }
    void run(){
        std::unique_lock<std::mutex> g(lock);
        for(;;){
            wake.wait(g,[&]{return closing||!waiting.empty()||!active.empty();});
            if(closing){
                for(auto* j:waiting)finish(j,-5);
                for(auto* j:active)finish(j,-5);
                waiting.clear();active.clear();finished.notify_all();
                return;
            }
            for(auto* j:active)if(j->aborted())finish(j,-5);
            retire();
            for(auto it=waiting.begin();it!=waiting.end();){
                auto* j=*it;
                bool out=true;
                try{
                    if(j->aborted())finish(j,-5);
                    else if(!place(j))out=false;
                }catch(...){finish(j,-9);}
                if(!out)break; // Keep the order. A large request must not starve.
                it=waiting.erase(it);
                if(j->done)finished.notify_all();else active.push_back(j);
            }
            if(active.empty())continue;
            if(ctx){
                int threads=1;
                for(auto* j:active)threads=std::max(threads,j->threads);
                threads=std::clamp(threads,1,16);
                llama_set_n_threads(ctx,threads,threads);
            }
            g.unlock();
            try{
                if(ready<int(prefix.size())){
                    decoding.assign(active.begin(),active.end());
                    const int r=warm();
                    decoding.clear();
                    if(r)for(auto* j:active)finish(j,r);
                }else step();
            }catch(...){
                decoding.clear();
                for(auto* j:active)finish(j,-9);
            }
            g.lock();
            retire();
        }
    }
    int submit(Job& j){
        std::unique_lock<std::mutex> g(lock);
        if(closing)return -5;
        waiting.push_back(&j);
        wake.notify_all();
        finished.wait(g,[&]{return j.done;});
        return j.result;
    }
};
struct Engine {
    std::shared_ptr<Pool> pool;
    int slot=CHAT;
    bool (*cancel)(void*)=nullptr;
    void* token=nullptr;
    int reused=0;
};
std::mutex slots;
uint32_t taken=0;
}
extern "C" void arg_cancel(int value){interrupted.store(value!=0);}
extern "C" void* arg_model_load(const char* path,const char* master,const char* snapshot,const char* adapter,int* status,int* train){
    *status=-1;*train=0;
    try{
        if(!master||!*master)return nullptr;
        std::call_once(initialized,[]{
            // Only problems. The library otherwise reports every graph.
            llama_log_set([](ggml_log_level level,const char* text,void*){
                if(level==GGML_LOG_LEVEL_ERROR)std::fputs(text,stderr);
            },nullptr);
            llama_backend_init();
        });
        auto pool=std::make_shared<Pool>();
        pool->master=master;
        if(snapshot)pool->snapshot=snapshot;
        auto p=llama_model_default_params();
        struct stat st;
        if(!stat(path,&st))pool->gpu=gpu_share(path,uint64_t(st.st_size));
        // An empty list means only the processor, also when a card is open.
        ggml_backend_dev_t only[]={pool->gpu.device,nullptr};
        p.devices=only;
        p.n_gpu_layers=pool->gpu.layers;p.progress_callback=progress;p.check_tensors=true;
        pool->model=llama_model_load_from_file(path,p);
        if(!pool->model||stop(nullptr))return nullptr;
        if(adapter&&*adapter&&!(pool->lora=llama_adapter_lora_init(pool->model,adapter))){*status=-14;return nullptr;}
        char architecture[128]={};
        pool->qwen3=llama_model_meta_val_str(pool->model,"general.architecture",architecture,sizeof architecture)>0
            &&std::string(architecture)=="qwen3";
        if(const char* t=llama_model_chat_template(pool->model,nullptr))pool->thinks=std::strstr(t,"<think>")!=nullptr;
        *train=llama_model_n_ctx_train(pool->model);
        std::vector<llama_token> ids,other;
        // A tokenizer check at load is not an inference or a hidden chat turn.
        *status=pool->encode("","ARGUS",false,ids);
        if(*status<=0||*status+32>*train||stop(nullptr))return nullptr;
        if(pool->encode("Zq","x",false,other)<=0)return nullptr;
        size_t n=0;
        while(n<ids.size()&&n<other.size()&&ids[n]==other[n])++n;
        ids.resize(n?n-1:0);
        if(ids.empty())return nullptr;
        pool->prefix=std::move(ids);
        auto engine=std::make_unique<Engine>();
        pool->loop=std::thread([p=pool.get()]{p->run();});
        engine->pool=std::move(pool);
        return engine.release();
    }catch(...){*status=-9;return nullptr;}
}
extern "C" void arg_bind(void* raw,bool (*cancel)(void*),void* token){
    auto* e=static_cast<Engine*>(raw);
    if(e){e->cancel=cancel;e->token=token;}
}
extern "C" void* arg_team_fork(const void* raw,bool (*cancel)(void*),void* token) noexcept{
    try{
        if(!raw||!cancel||!token)return nullptr;
        auto worker=std::make_unique<Engine>();
        worker->pool=static_cast<const Engine*>(raw)->pool;
        worker->slot=0;
        worker->cancel=cancel;
        worker->token=token;
        return worker.release();
    }catch(...){return nullptr;}
}
extern "C" void arg_model_free(void* raw){delete static_cast<Engine*>(raw);}
// Drops request history. The shared master state stays valid by construction.
extern "C" void arg_reset_kv(void* raw){
    auto* e=static_cast<Engine*>(raw);
    if(!e)return;
    std::lock_guard<std::mutex> g(e->pool->lock);
    e->reused=0;
    if(!e->pool->ctx||!e->pool->active.empty()||!e->pool->waiting.empty())return;
    for(int s=1;s<SEQUENCES;s++){
        llama_memory_seq_rm(llama_get_memory(e->pool->ctx),s,-1,-1);
        e->pool->cached[s].clear();
    }
}
// Releases the whole context, for a second model that needs the memory.
extern "C" void arg_release_kv(void* raw){
    auto* e=static_cast<Engine*>(raw);
    if(!e)return;
    std::lock_guard<std::mutex> g(e->pool->lock);
    if(e->pool->active.empty()&&e->pool->waiting.empty())e->pool->release();
}
extern "C" int arg_gpu_layers(const void* raw,int* of){
    if(!raw)return 0;
    const auto& g=static_cast<const Engine*>(raw)->pool->gpu;
    if(of)*of=g.blocks+1;
    return g.layers;
}
extern "C" int arg_reused(const void* raw){return raw?static_cast<const Engine*>(raw)->reused:0;}
extern "C" int arg_context_len(const void* raw){return raw?static_cast<const Engine*>(raw)->pool->context.load():0;}
extern "C" int arg_kv_bits(const void* raw){return raw?static_cast<const Engine*>(raw)->pool->bits.load():0;}
// Lock free on purpose: the editor reads it while a decode is running.
extern "C" uint64_t arg_progress(const void* raw,int* ready,int* total,int* restored){
    if(!raw)return 0;
    const auto& p=*static_cast<const Engine*>(raw)->pool;
    *ready=p.ready;*total=int(p.prefix.size());*restored=p.restored;
    return p.pulse;
}
extern "C" int arg_generate(void* raw,const char* local,const char* user,const char* grammar,int think,int threads,int limit,uint64_t room,
    void (*push)(const char*,int,void*),void* state,int* prompt_count) {
    try{
        if(!raw||!push||!user||limit<1||limit>65536)return -1;
        auto& e=*static_cast<Engine*>(raw);
        Job j;
        if(grammar&&*grammar)j.grammar=grammar;
        const int n=e.pool->encode(local,user,!think||!j.grammar.empty(),j.ids);
        if(n<=0)return n;
        *prompt_count=n;
        if(n+limit+1>llama_model_n_ctx_train(e.pool->model))return -4;
        j.limit=limit;j.threads=threads;j.room=room;
        j.cancel=e.cancel;j.token=e.token;j.push=push;j.state=state;
        struct Lease{int s=0;~Lease(){if(s){std::lock_guard<std::mutex> g(slots);taken&=~(1u<<s);}}} lease;
        j.slot=e.slot;
        while(!j.slot){
            {
                std::lock_guard<std::mutex> g(slots);
                for(int s=CHAT+1;s<SEQUENCES;s++)if(!(taken>>s&1)){taken|=1u<<s;j.slot=lease.s=s;break;}
            }
            if(j.slot)break;
            if(j.aborted())return -5;
            std::this_thread::sleep_for(std::chrono::milliseconds(20));
        }
        const int r=e.pool->submit(j);
        e.reused=j.reused;
        return r;
    }catch(...){return -9;}
}
