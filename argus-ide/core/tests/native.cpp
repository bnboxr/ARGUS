// Standalone C++ consumer for the dynamic ABI. No window server is required.
#include "argus_core.h"
#include <cassert>
#include <iostream>
#include <string>
#include <vector>

int main(){
    static_assert(sizeof(ArgusState)==16 && sizeof(ArgusLane)==80);
    assert(argus_abi_version()==1);
    auto text=std::string("șir\r\n");
    auto *doc=argus_doc_new(reinterpret_cast<const uint8_t*>(text.data()),text.size());
    assert(doc && argus_doc_read(doc,nullptr,0)==5);
    const uint8_t c='S';
    assert(argus_doc_edit(doc,0,1,&c,1)<0);
    assert(argus_doc_edit(doc,0,2,&c,1)==0);
    uint8_t output[12]={};
    assert(argus_doc_read(doc,output,4)==4 && std::string((char*)output,4)=="Sir\n");
    assert(argus_doc_history(doc,0)==0 && argus_doc_read(doc,output,12)==5);
    assert(std::string((char*)output,5)=="șir\n");
    assert(argus_doc_history(doc,1)==0 && argus_doc_read(doc,nullptr,0)==4);
    argus_doc_free(doc);
    ArgusState states[]={{3,-1,0},{2,-1,0},{1,1,0}};
    assert(argus_ready(states,3)==2);
    states[1].flags=ARGUS_DONE;
    assert(argus_ready(states,3)==4);
    states[1].after=2;
    assert(argus_ready(states,3)<0);
    ArgusLane lane{};
    for(size_t n=1;n<=ARGUS_MAX_AGENTS;n++){
        for(size_t k=0;k<n;k++){
            assert(argus_lane({0,0,1010,541},n,k,&lane)==0);
            assert((lane.file.x-lane.agent.x)*lane.sign>0);
        }
    }
    assert(argus_lane({0,0,1000,500},25,0,&lane)<0);
    auto *mark=argus_mark_new();
    std::vector<uint8_t> a(320*240*4),b(a.size());
    assert(mark && argus_mark_draw(mark,a.data(),3,320,240,2.1f,0,0)<0);
    assert(argus_mark_draw(mark,a.data(),a.size(),320,240,3.8f,0,0)==0);
    assert(argus_mark_draw(mark,b.data(),b.size(),320,240,3.8f,0.8f,1)==0);
    assert(a!=b);
    argus_mark_free(mark);
    std::cout<<"ABI 1 OK / UTF-8 edit and history / scheduler / 300 routes / reactive RGBA\n";
}
