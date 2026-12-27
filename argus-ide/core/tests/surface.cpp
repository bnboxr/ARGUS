// Draw directly to caller-owned storage. Link the same components as the IDE.
#include "argus_core.h"
#include "api.h"
#include <cassert>
#include <vector>
#include <iostream>

static std::vector<uint8_t> frame(double phase){
    constexpr int width=960,height=520,stride=width*4+32;
    std::vector<uint8_t> pixels(stride*height,0);
    assert(arg_surface_begin(pixels.data(),4,width,height,stride,1)<0);
    assert(arg_surface_begin(pixels.data(),pixels.size(),width,height,stride,1)==0);
    assert(arg_surface_begin(pixels.data(),pixels.size(),width,height,stride,1)<0);
    arg_effects(1);
    arg_rect(0,0,width,height,0,0x000000,1.,0.);
    arg_panel(4,4,width-8,height-8,12,4,0);
    auto* mark=argus_mark_new();
    std::vector<uint8_t> points(160*124*4);
    assert(argus_mark_draw(mark,points.data(),points.size(),160,124,3.8f,.3f,1)==0);
    arg_rgba(400,198,160,124,points.data(),160,124);
    argus_mark_free(mark);
    arg_clip(6,6,width-12,height-12);
    for(size_t k=0;k<5;k++){
        ArgusLane lane{};
        assert(argus_lane({0,0,width,height},5,k,&lane)==0);
        const auto& a=lane.agent;
        const auto& b=lane.file;
        const auto x1=a.x+a.width*(1.+lane.sign)*.5;
        const auto x2=b.x+b.width*(1.-lane.sign)*.5;
        arg_rect(a.x,a.y,a.width,a.height,7,0xffffff,.5,1.);
        arg_rect(b.x,b.y,b.width,b.height,7,0xffffff,.5,1.);
        arg_route(x1,a.y+a.height*.5,x2,b.y+b.height*.5,1,phase);
        assert(arg_text(0,0,"Țintă",14,2,0,-1)>0.);
        arg_text(a.x+12,a.y+20,"Țintă",14,2,0xffffff,100);
    }
    arg_pop();
    assert(arg_surface_end()==0);
    assert(arg_surface_end()<0);
    for(int y=0;y<height;y++){
        for(int x=0;x<width;x++){
            const auto* p=&pixels[stride*y+4*x];
            assert(p[0]==p[1] && p[1]==p[2] && p[3]==255);
        }
        for(int k=width*4;k<stride;k++) assert(!pixels[y*stride+k]);
    }
    return pixels;
}
int main(){
    auto a=frame(-1.);
    assert(a==frame(-1.) && a!=frame(.42));
    std::cout<<"Native memory target OK / panels / text / 5 paths / animated signals / monochrome / stride\n";
}
