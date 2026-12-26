// Local speech on dedicated worker threads. No microphone or speaker access here.
#include "whisper.h"
#include "onnxruntime_c_api.h"
#include "speak_lib.h"
#include <dlfcn.h>
#include <algorithm>
#include <cmath>
#include <cstring>
#include <memory>
#include <mutex>
#include <random>
#include <string>
#include <vector>
#include <stdexcept>
namespace {
using Text=void(*)(const char*,size_t,void*);
using Stop=bool(*)(void*);
using Sound=void(*)(const int16_t*,size_t,int,void*);
struct ASR{
    whisper_context *ctx=nullptr;
    std::string file;
    ~ASR(){if(ctx)whisper_free(ctx);}
};
thread_local ASR rec;
}
extern "C" int arg_stt(const char* file,const float* signal,int n,int threads,bool preliminary,
                       Stop stop,void* state,Text result) noexcept {
    try {
        if(n<1600||n>16000*31||!signal||!file||!state)return -1;
        if(!rec.ctx||rec.file!=file){
            auto opts=whisper_context_default_params();
            opts.use_gpu=false;opts.flash_attn=false;
            auto next=whisper_init_from_file_with_params(file,opts);
            if(!next)return -2;
            if(rec.ctx)whisper_free(rec.ctx);
            rec.ctx=next;rec.file=file;
        }
        if(stop(state))return -3;
        auto p=whisper_full_default_params(WHISPER_SAMPLING_GREEDY);
        p.n_threads=std::clamp(threads,1,6);p.language="ro";p.translate=false;
        p.no_context=true;p.no_timestamps=true;p.print_realtime=false;p.print_progress=false;
        p.print_special=false;p.print_timestamps=false;p.suppress_blank=true;p.suppress_nst=true;
        p.temperature=0.f;p.temperature_inc=0.f;p.no_speech_thold=0.65f;
        p.greedy.best_of=1;p.single_segment=preliminary;
        p.abort_callback=stop;p.abort_callback_user_data=state;
        if(whisper_full(rec.ctx,p,signal,n)!=0)return -4;
        for(int i=0;i<whisper_full_n_segments(rec.ctx);++i){
            auto str=whisper_full_get_segment_text(rec.ctx,i);
            if(str&&whisper_full_get_segment_no_speech_prob(rec.ctx,i)<0.80f)
                result(str,std::strlen(str),state);
        }
        return 0;
    } catch(...) {return -5;}
}
namespace {
template<typename F> F symbol(void *lib,const char *name){
    return lib ? reinterpret_cast<F>(dlsym(lib,name)) : nullptr;
}
struct Phonetics {
    void *lib=dlopen("libespeak-ng.so.1",RTLD_LOCAL|RTLD_NOW);
    decltype(&espeak_Initialize) init=symbol<decltype(init)>(lib,"espeak_Initialize");
    decltype(&espeak_SetVoiceByName) voice=symbol<decltype(voice)>(lib,"espeak_SetVoiceByName");
    decltype(&espeak_TextToPhonemes) ipa=symbol<decltype(ipa)>(lib,"espeak_TextToPhonemes");
    decltype(&espeak_Synth) synth=symbol<decltype(synth)>(lib,"espeak_Synth");
    decltype(&espeak_SetSynthCallback) callback=symbol<decltype(callback)>(lib,"espeak_SetSynthCallback");
    int rate=0;
    Phonetics(){
        if(init&&voice&&ipa&&synth&&callback){
            rate=init(AUDIO_OUTPUT_SYNCHRONOUS,30,nullptr,espeakINITIALIZE_DONT_EXIT);
            if(rate<=0||voice("ro")!=EE_OK)rate=0;
        }
    }
};
Phonetics& phonetics(){static Phonetics instance;return instance;}
thread_local std::vector<int16_t> spoken;
int on_voice(short* data,int samples,espeak_EVENT*){
    if(samples>0&&data&&spoken.size()+samples<2000000)spoken.insert(spoken.end(),data,data+samples);
    return 0;
}
const OrtApi *loaded=nullptr;
std::mutex loading;
// The pinned copy comes first. System libraries are the offline fallback.
const OrtApi* runtime(const char *pinned=nullptr){
    std::lock_guard<std::mutex> guard(loading);
    if(loaded)return loaded;
    auto attempt=[](const char *name){
        void *handle=dlopen(name,RTLD_NOW|RTLD_LOCAL);
        auto base=symbol<decltype(&OrtGetApiBase)>(handle,"OrtGetApiBase");
        return base?base()->GetApi(14):nullptr;
    };
    if(pinned)return loaded=attempt(pinned);
    for(auto name:{"libonnxruntime.so.1","libonnxruntime.so","libonnxruntime.so.1.25","libonnxruntime.so.1.24","libonnxruntime.so.1.23","libonnxruntime.so.1.22","libonnxruntime.so.1.21","libonnxruntime.so.1.20","libonnxruntime.so.1.19","libonnxruntime.so.1.18","libonnxruntime.so.1.17","libonnxruntime.so.1.16"})
        if((loaded=attempt(name)))return loaded;
    return nullptr;
}
// One loudness for every sentence, short fades, no long silent tail.
int finish(const float *pcm,size_t n,int rate,Sound send,void *ctx){
    float peak=0.f;
    for(size_t i=0;i<n;++i){if(!std::isfinite(pcm[i]))return -5;peak=std::max(peak,std::abs(pcm[i]));}
    if(peak<0.001f)return -3;
    const float quiet=std::max(0.004f,peak*0.012f);
    size_t first=0,last=n;
    while(first<n&&std::abs(pcm[first])<quiet)++first;
    while(last>first&&std::abs(pcm[last-1])<quiet)--last;
    const size_t margin=rate/40;
    first=first>margin?first-margin:0;last=std::min(n,last+margin);
    double sum=0;size_t loud=0;
    for(size_t i=first;i<last;++i)if(std::abs(pcm[i])>quiet){sum+=double(pcm[i])*pcm[i];++loud;}
    const float rms=std::sqrt(float(sum/std::max<size_t>(loud,1)));
    const float gain=std::min(0.13f/rms,0.92f/peak);
    const size_t fade=std::max(1,rate/125);
    std::vector<int16_t> data(last-first);
    for(size_t i=0;i<data.size();++i){
        const float edge=std::min({1.f,float(i)/fade,float(data.size()-1-i)/fade});
        data[i]=int16_t(pcm[first+i]*gain*edge*32767.f);
    }
    send(data.data(),data.size(),rate,ctx);
    return 0;
}
struct OrtVoice{
    const OrtApi *api=nullptr;
    OrtEnv *env=nullptr;
    OrtSession *session=nullptr;
    OrtMemoryInfo *cpu=nullptr;
    std::string file;
    size_t inputs=0;
    void check(OrtStatus* s){
        if(!s)return;
        api->ReleaseStatus(s);
        throw std::runtime_error("ORT");
    }
    void load(const char* path){
        if(session&&file==path)return;
        api=runtime();if(!api)throw std::runtime_error("ORT absent");
        if(!env)check(api->CreateEnv(ORT_LOGGING_LEVEL_ERROR,"argus-ro",&env));
        if(!cpu)check(api->CreateCpuMemoryInfo(OrtArenaAllocator,OrtMemTypeDefault,&cpu));
        OrtSessionOptions* options=nullptr;
        check(api->CreateSessionOptions(&options));
        std::unique_ptr<OrtSessionOptions,decltype(api->ReleaseSessionOptions)> release(options,api->ReleaseSessionOptions);
        check(api->SetIntraOpNumThreads(options,2));check(api->SetInterOpNumThreads(options,1));
        OrtSession *next=nullptr;check(api->CreateSession(env,path,options,&next));
        if(session)api->ReleaseSession(session);
        session=next;file=path;
        check(api->SessionGetInputCount(session,&inputs));
    }
    ~OrtVoice(){
        if(session)api->ReleaseSession(session);
        if(cpu)api->ReleaseMemoryInfo(cpu);
        if(env)api->ReleaseEnv(env);
    }
};
thread_local OrtVoice tts;
}
extern "C" bool arg_has_ort(const char *pinned) noexcept{return runtime(pinned)!=nullptr;}
extern "C" int arg_ipa(const char* text,Text receiver,void* ctx) noexcept{
    try{
        auto& e=phonetics();if(!e.rate)return -1;
        const void* p=text;
        for(int i=0;p&&i<128;++i){
            auto prev=p;
            const char *part=e.ipa(&p,espeakCHARS_UTF8,espeakPHONEMES_IPA);
            if(!part)break;
            receiver(part,std::strlen(part),ctx);
            if(p==prev)break;
            if(p)receiver(" ",1,ctx);
        }return 0;
    }catch(...){return -2;}
}
extern "C" int arg_spoken(const char* text,Sound send,void *ctx) noexcept{
    try{
        auto& e=phonetics();if(!e.rate)return -1;
        spoken.clear();e.callback(on_voice);
        if(e.synth(text,strlen(text)+1,0,POS_CHARACTER,0,espeakCHARS_UTF8|espeakENDPAUSE,nullptr,nullptr)!=EE_OK||spoken.empty())return -2;
        send(spoken.data(),spoken.size(),e.rate,ctx);
        std::fill(spoken.begin(),spoken.end(),0);
        return 0;
    }catch(...){return -3;}
}
extern "C" int arg_mihai(const char* path,const int64_t* ids,int64_t count,int rate,float speed,
                         Sound send,void* ctx) noexcept{
    if(count<3||count>2400||rate<8000||rate>48000)return -1;
    try{
        tts.load(path);
        auto api=tts.api; if(tts.inputs!=3&&tts.inputs!=4)return -2;
        struct Vars{
            const OrtApi *api;
            OrtValue *v[5]={};
            ~Vars(){for(auto p:v)if(p)api->ReleaseValue(p);}
        } vars{api};
        int64_t shape[]={1,count},one=1,three=3,zero=0;
        float scales[]={0.667f,std::clamp(speed,0.70f,1.3f),0.8f};
        tts.check(api->CreateTensorWithDataAsOrtValue(tts.cpu,const_cast<int64_t*>(ids),count*8,shape,2,ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64,&vars.v[0]));
        tts.check(api->CreateTensorWithDataAsOrtValue(tts.cpu,&count,8,&one,1,ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64,&vars.v[1]));
        tts.check(api->CreateTensorWithDataAsOrtValue(tts.cpu,scales,sizeof(scales),&three,1,ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT,&vars.v[2]));
        if(tts.inputs==4)tts.check(api->CreateTensorWithDataAsOrtValue(tts.cpu,&zero,8,&one,1,ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64,&vars.v[3]));
        const char* names[]={"input","input_lengths","scales","sid"};const char* output="output";
        tts.check(api->Run(tts.session,nullptr,names,vars.v,tts.inputs,&output,1,&vars.v[4]));
        OrtTensorTypeAndShapeInfo *shapeInfo=nullptr;
        tts.check(api->GetTensorTypeAndShape(vars.v[4],&shapeInfo));
        std::unique_ptr<OrtTensorTypeAndShapeInfo,decltype(api->ReleaseTensorTypeAndShapeInfo)> release(shapeInfo,api->ReleaseTensorTypeAndShapeInfo);
        ONNXTensorElementDataType kind;
        tts.check(api->GetTensorElementType(shapeInfo,&kind));
        size_t n=0;tts.check(api->GetTensorShapeElementCount(shapeInfo,&n));
        if(n<100||n>size_t(rate)*90||kind!=ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT)return -3;
        void *ptr=nullptr;tts.check(api->GetTensorMutableData(vars.v[4],&ptr));
        const auto *pcm=static_cast<const float*>(ptr);
        return finish(pcm,n,rate,send,ctx);
    }catch(...){return tts.api ? -4 : -6;}
}

namespace {
// A set of graphs from one verified folder.
struct Graphs{
    std::vector<const char*> files;
    const OrtApi *api=nullptr;
    OrtEnv *env=nullptr;
    OrtMemoryInfo *cpu=nullptr;
    std::vector<OrtSession*> graph;
    std::string dir;
    void check(OrtStatus *s){
        if(!s)return;
        api->ReleaseStatus(s);
        throw std::runtime_error("ORT");
    }
    void clear(){for(auto g:graph)if(g)api->ReleaseSession(g);graph.clear();dir.clear();}
    bool load(const char *folder,int threads){
        if(dir==folder)return false;
        api=runtime();if(!api)throw std::runtime_error("ORT absent");
        clear();
        if(!env)check(api->CreateEnv(ORT_LOGGING_LEVEL_ERROR,"argus-graphs",&env));
        if(!cpu)check(api->CreateCpuMemoryInfo(OrtArenaAllocator,OrtMemTypeDefault,&cpu));
        OrtSessionOptions *options=nullptr;
        check(api->CreateSessionOptions(&options));
        std::unique_ptr<OrtSessionOptions,decltype(api->ReleaseSessionOptions)> release(options,api->ReleaseSessionOptions);
        check(api->SetIntraOpNumThreads(options,std::clamp(threads,1,4)));check(api->SetInterOpNumThreads(options,1));
        // Idle workers sleep, so the interface keeps its cores between sentences.
        check(api->AddSessionConfigEntry(options,"session.intra_op.allow_spinning","0"));
        for(auto name:files){graph.push_back(nullptr);check(api->CreateSession(env,(std::string(folder)+"/"+name).c_str(),options,&graph.back()));}
        dir=folder;return true;
    }
    ~Graphs(){
        if(!api)return;
        clear();
        if(cpu)api->ReleaseMemoryInfo(cpu);
        if(env)api->ReleaseEnv(env);
    }
};
// Duration, text, flow matching and vocoder.
thread_local Graphs natural{{"duration_predictor.int8.onnx","text_encoder.int8.onnx","vector_estimator.int8.onnx","vocoder.int8.onnx"}};
struct Values{
    Graphs &n;
    std::vector<OrtValue*> all;
    ~Values(){for(auto v:all)if(v)n.api->ReleaseValue(v);}
    template<typename T> OrtValue* tensor(const T *data,size_t count,std::vector<int64_t> shape,ONNXTensorElementDataType kind){
        OrtValue *v=nullptr;
        n.check(n.api->CreateTensorWithDataAsOrtValue(n.cpu,const_cast<T*>(data),count*sizeof(T),shape.data(),shape.size(),kind,&v));
        all.push_back(v);return v;
    }
    OrtValue* real(const std::vector<float> &data,std::vector<int64_t> shape){
        return tensor(data.data(),data.size(),std::move(shape),ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT);
    }
    std::vector<float> run(int graph,std::vector<const char*> names,std::vector<const OrtValue*> in,const char *output){
        OrtValue *v=nullptr;
        n.check(n.api->Run(n.graph[graph],nullptr,names.data(),in.data(),in.size(),&output,1,&v));
        all.push_back(v);
        OrtTensorTypeAndShapeInfo *info=nullptr;
        n.check(n.api->GetTensorTypeAndShape(v,&info));
        std::unique_ptr<OrtTensorTypeAndShapeInfo,decltype(n.api->ReleaseTensorTypeAndShapeInfo)> release(info,n.api->ReleaseTensorTypeAndShapeInfo);
        ONNXTensorElementDataType kind;size_t count=0;
        n.check(n.api->GetTensorElementType(info,&kind));n.check(n.api->GetTensorShapeElementCount(info,&count));
        if(kind!=ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT||!count)throw std::runtime_error("output");
        void *data=nullptr;n.check(n.api->GetTensorMutableData(v,&data));
        auto p=static_cast<const float*>(data);
        return {p,p+count};
    }
};
}
/// style holds 50x256 text values, then 8x16 duration values.
extern "C" int arg_natural(const char *folder,const int64_t *ids,int64_t count,const float *style,int steps,
                           float speed,uint32_t seed,int threads,Stop stop,Sound send,void *ctx) noexcept{
    constexpr int RATE=44100,HOP=3072,BANDS=144;
    if(!folder||!ids||!style||count<9||count>1200||steps<1||steps>32)return -1;
    try{
        natural.load(folder,threads);
        if(stop(ctx))return -7;
        Values v{natural,{}};
        const std::vector<float> text(style,style+12800),pace(style+12800,style+12928),mask(count,1.f);
        auto tokens=v.tensor(ids,count,{1,count},ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64);
        auto voice=v.real(text,{1,50,256}),manner=v.real(pace,{1,8,16}),seen=v.real(mask,{1,1,count});
        const auto length=v.run(0,{"text_ids","style_dp","text_mask"},{tokens,manner,seen},"duration");
        const float seconds=length[0]/std::clamp(speed,0.7f,1.4f);
        if(!std::isfinite(seconds)||seconds<0.05f||seconds>60.f)return -3;
        const size_t samples=size_t(seconds*RATE);
        const int64_t frames=(samples+HOP-1)/HOP;
        const auto meaning=v.run(1,{"text_ids","style_ttl","text_mask"},{tokens,voice,seen},"text_emb");
        if(meaning.size()!=size_t(256*count))return -3;
        std::mt19937 source(seed);std::normal_distribution<float> normal(0.f,1.f);
        std::vector<float> latent(BANDS*frames);for(auto &x:latent)x=normal(source);
        const std::vector<float> open(frames,1.f),total{float(steps)};
        auto emb=v.real(meaning,{1,256,count}),lane=v.real(open,{1,1,frames}),all=v.real(total,{1});
        for(int i=0;i<steps;++i){
            if(stop(ctx))return -7;
            Values step{natural,{}};
            const std::vector<float> now{float(i)};
            auto next=step.run(2,{"noisy_latent","text_emb","style_ttl","latent_mask","text_mask","current_step","total_step"},
                {step.real(latent,{1,BANDS,frames}),emb,voice,lane,seen,step.real(now,{1}),all},"denoised_latent");
            if(next.size()!=latent.size())return -3;
            latent.swap(next);
        }
        if(stop(ctx))return -7;
        const auto wave=v.run(3,{"latent"},{v.real(latent,{1,BANDS,frames})},"wav_tts");
        return finish(wave.data(),std::min(samples,wave.size()),RATE,send,ctx);
    }catch(...){return natural.api ? -4 : -6;}
}

namespace {
// Streaming Zipformer keyword spotter. 45 feature frames in, 32 frames forward.
struct Wake{
    static constexpr int VOCAB=500,WIDTH=320,FRAMES=45,MEL=80;
    Graphs g{{"encoder-epoch-12-avg-2-chunk-16-left-64.int8.onnx","decoder-epoch-12-avg-2-chunk-16-left-64.onnx","joiner-epoch-12-avg-2-chunk-16-left-64.int8.onnx"}};
    // BPE ids of the model: "HEY ARGUS", "HI ARGUS" and close Romanian pronunciations.
    const std::vector<std::vector<int64_t>> phrases{
        {49,17,6,24,32,192},{49,17,6,24,32,28,3},{397,6,24,32,192},{49,17,6,24,32,22,3}};
    static constexpr float NONE=-1e9f;
    struct State{size_t phrase,done;float sum=NONE;int start=0,last=0;};
    std::vector<State> states;
    std::vector<float> context;
    std::vector<std::string> in,out;
    std::vector<std::vector<int64_t>> shapes;
    std::vector<ONNXTensorElementDataType> kinds;
    std::vector<std::vector<char>> cache;
    int now=0;
    void reset(){
        now=0;
        for(auto &s:states)s.sum=s.done?NONE:0.f;
        for(auto &c:cache)std::fill(c.begin(),c.end(),0);
    }
    void prepare(const char *folder){
        if(!g.load(folder,1))return;
        in.clear();out.clear();shapes.clear();kinds.clear();cache.clear();states.clear();
        OrtAllocator *heap=nullptr;g.check(g.api->GetAllocatorWithDefaultOptions(&heap));
        size_t n=0;g.check(g.api->SessionGetInputCount(g.graph[0],&n));
        for(size_t i=0;i<n;++i){
            char *name=nullptr;g.check(g.api->SessionGetInputName(g.graph[0],i,heap,&name));
            in.emplace_back(name);g.check(g.api->AllocatorFree(heap,name));
            OrtTypeInfo *type=nullptr;g.check(g.api->SessionGetInputTypeInfo(g.graph[0],i,&type));
            std::unique_ptr<OrtTypeInfo,decltype(g.api->ReleaseTypeInfo)> release(type,g.api->ReleaseTypeInfo);
            const OrtTensorTypeAndShapeInfo *info=nullptr;g.check(g.api->CastTypeInfoToTensorInfo(type,&info));
            size_t rank=0;ONNXTensorElementDataType kind;
            g.check(g.api->GetDimensionsCount(info,&rank));g.check(g.api->GetTensorElementType(info,&kind));
            std::vector<int64_t> shape(rank);g.check(g.api->GetDimensions(info,shape.data(),rank));
            size_t count=1;for(auto &d:shape){if(d<1)d=1;count*=d;}
            if(kind!=ONNX_TENSOR_ELEMENT_DATA_TYPE_FLOAT&&kind!=ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64)throw std::runtime_error("input");
            shapes.push_back(shape);kinds.push_back(kind);
            cache.emplace_back(i?count*(kind==ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64?8:4):0);
            out.push_back(i?"new_"+in.back():"encoder_out");
        }
        std::vector<int64_t> pairs;
        for(size_t p=0;p<phrases.size();++p)for(size_t k=0;k<=phrases[p].size();++k){
            states.push_back({p,k});
            pairs.push_back(k>1?phrases[p][k-2]:0);pairs.push_back(k>0?phrases[p][k-1]:0);
        }
        Values v{g,{}};
        const int64_t count=states.size();
        context=v.run(1,{"y"},{v.tensor(pairs.data(),pairs.size(),{count,2},ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64)},"decoder_out");
        if(context.size()!=size_t(count)*WIDTH)throw std::runtime_error("decoder");
        reset();
    }
    std::vector<float> encode(const float *mel){
        Values v{g,{}};
        std::vector<const OrtValue*> values;std::vector<const char*> names,results;
        for(size_t i=0;i<in.size();++i){
            OrtValue *t=nullptr;
            void *data=i?static_cast<void*>(cache[i].data()):const_cast<float*>(mel);
            const size_t bytes=i?cache[i].size():FRAMES*MEL*sizeof(float);
            g.check(g.api->CreateTensorWithDataAsOrtValue(g.cpu,data,bytes,shapes[i].data(),shapes[i].size(),kinds[i],&t));
            v.all.push_back(t);values.push_back(t);names.push_back(in[i].c_str());results.push_back(out[i].c_str());
        }
        std::vector<OrtValue*> next(out.size(),nullptr);
        auto status=g.api->Run(g.graph[0],nullptr,names.data(),values.data(),values.size(),results.data(),results.size(),next.data());
        for(auto x:next)v.all.push_back(x);
        g.check(status);
        std::vector<float> encoded;
        for(size_t i=0;i<next.size();++i){
            OrtTensorTypeAndShapeInfo *info=nullptr;size_t count=0;void *data=nullptr;
            g.check(g.api->GetTensorTypeAndShape(next[i],&info));
            std::unique_ptr<OrtTensorTypeAndShapeInfo,decltype(g.api->ReleaseTensorTypeAndShapeInfo)> release(info,g.api->ReleaseTensorTypeAndShapeInfo);
            g.check(g.api->GetTensorShapeElementCount(info,&count));g.check(g.api->GetTensorMutableData(next[i],&data));
            if(!i)encoded.assign(static_cast<float*>(data),static_cast<float*>(data)+count);
            else{
                const size_t bytes=count*(kinds[i]==ONNX_TENSOR_ELEMENT_DATA_TYPE_INT64?8:4);
                if(bytes!=cache[i].size())throw std::runtime_error("cache");
                std::memcpy(cache[i].data(),data,bytes);
            }
        }
        return encoded;
    }
    // Score of the best phrase completed in this block. Every step is compared with the
    // most likely symbol, blank included, so 1 means that the model heard exactly this phrase.
    float step(const float *mel){
        const auto encoded=encode(mel);
        const size_t count=states.size();
        float best=0;
        for(size_t t=0;t+WIDTH<=encoded.size();t+=WIDTH,++now){
            std::vector<float> repeated;repeated.reserve(count*WIDTH);
            for(size_t i=0;i<count;++i)repeated.insert(repeated.end(),encoded.begin()+t,encoded.begin()+t+WIDTH);
            Values v{g,{}};
            const auto logits=v.run(2,{"encoder_out","decoder_out"},{v.real(repeated,{int64_t(count),WIDTH}),v.real(context,{int64_t(count),WIDTH})},"logit");
            if(logits.size()!=count*VOCAB)throw std::runtime_error("joiner");
            for(size_t i=count;i-->0;){
                auto &s=states[i];const auto &phrase=phrases[s.phrase];
                if(s.done==phrase.size()){s.sum=NONE;continue;}
                // Spoken phrase: at most 1.6 s, with no gap over 0.6 s.
                if(s.done&&(s.sum<=NONE||now-s.start>40||now-s.last>15)){s.sum=NONE;continue;}
                const float *row=&logits[i*VOCAB];
                const float top=*std::max_element(row,row+VOCAB);
                const float emit=s.sum+std::max(row[phrase[s.done]]-top,-6.f);
                if(s.done)s.sum+=std::max(row[0]-top,-6.f);
                auto &n=states[i+1];
                if(emit>n.sum){n.sum=emit;n.start=s.done?s.start:now;n.last=now;}
                if(n.done==phrase.size()&&n.sum>NONE)best=std::max(best,std::exp(n.sum/phrase.size()));
            }
        }
        return best;
    }
};
thread_local Wake wake;
}
/// One block of 45x80 log-mel values. Returns a score from 0 to 1, or a negative error.
extern "C" float arg_wake(const char *folder,const float *mel,bool fresh) noexcept{
    try{
        wake.prepare(folder);
        if(fresh)wake.reset();
        return wake.step(mel);
    }catch(...){wake.g.dir.clear();return -1.f;}
}
