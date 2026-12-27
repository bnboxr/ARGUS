// Chooses the inference kernels compiled for this processor.
#include "ggml-backend.h"
#include <cstdlib>
#include <cstring>
extern "C" {
ggml_backend_reg_t ggml_backend_cpu_reg_base(void);
ggml_backend_reg_t ggml_backend_cpu_reg_avx2(void);
ggml_backend_reg_t ggml_backend_cpu_reg_vnni(void);
ggml_backend_reg_t ggml_backend_cpu_reg_avx512(void);
}
#include <cpuid.h>
namespace {
struct Kernel {const char* name;ggml_backend_reg_t (*reg)();bool usable;};
bool avxvnni(){
    unsigned a=0,b=0,c=0,d=0;
    return __get_cpuid_count(7,1,&a,&b,&c,&d)&&(a>>4&1);
}
// __builtin_cpu_supports also checks that the system saves the wide registers.
const Kernel& kernel(){
    static const Kernel chosen=[]{
        __builtin_cpu_init();
        const bool v3=__builtin_cpu_supports("x86-64-v3");
        const Kernel all[]={
            {"avx512",ggml_backend_cpu_reg_avx512,__builtin_cpu_supports("x86-64-v4")&&__builtin_cpu_supports("avx512vnni")&&__builtin_cpu_supports("avx512vbmi")},
            {"vnni",ggml_backend_cpu_reg_vnni,v3&&avxvnni()},
            {"avx2",ggml_backend_cpu_reg_avx2,v3},
            {"base",ggml_backend_cpu_reg_base,true}};
        // For measurements. An unusable or unknown name is ignored.
        if(const char* want=std::getenv("ARGUS_KERNELS"))
            for(const auto& k:all)if(k.usable&&!std::strcmp(want,k.name))return k;
        for(const auto& k:all)if(k.usable)return k;
        return all[3];
    }();
    return chosen;
}
}
extern "C" ggml_backend_reg_t ggml_backend_cpu_reg(void){return kernel().reg();}
extern "C" const char* arg_kernels(void){return kernel().name;}
extern "C" int arg_kernels_usable(void){return __builtin_cpu_supports("sse4.2")&&__builtin_cpu_supports("popcnt");}
