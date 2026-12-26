// Standalone office component exercise. No user files or AI service.
#include "api.h"
#include <cassert>
#include <vector>
#include <iostream>

static std::vector<uint8_t> office(int w,int h,int count,double t,int flags,int options,double angle=0.,const char* overrideCode=nullptr) {
    std::vector<uint8_t> image(size_t(w)*h*4);
    assert(arg_surface_begin(image.data(),image.size(),w,h,4*w,0)==0);
    arg_rect(0,0,w,h,0,0,1,0);
    arg_effects(0);
    std::vector<ArgusStation> desks(count);
    int id=0;
    for(auto& d:desks){
        d.path="funcții.rs";
        d.status="Așteaptă";
        d.code="fn sum(a:i32,b:i32){\n    a + b\n}";
        if (overrideCode && id==1) d.code=overrideCode;
        d.number=++id;
        d.flags=id==1?1|flags:0;
        d.depends=id>1?1:0;
        d.pulse=.5;
    }
    assert(arg_studio(0,0,w,h,nullptr,1,t,options)<0);
    assert(arg_studio(0,0,w,h,desks.data(),25,t,options)<0);
    assert(arg_round_table(0,0,w,h,desks.data(),desks.size(),t,options,angle)==0);
    const auto overlap=[](double *a,double *b) {
        return a[0]+a[2]>b[0]&&b[0]+b[2]>a[0]&&a[1]+a[3]>b[1]&&b[1]+b[3]>a[1];
    };
    for(auto& a:desks){
        for(auto *r:{a.desk,a.file}) {
            assert(r[0]>=0&&r[1]>=0&&r[2]>0&&r[3]>0);
            assert(r[0]+r[2]<=w&&r[1]+r[3]<=h);
        }
        for(auto& b:desks){
            assert(!overlap(a.desk,b.file));
            if(&a!=&b)assert(!overlap(a.file,b.file)&& !overlap(a.desk,b.desk));
        }
    }
    assert(arg_surface_end()==0);
    for(size_t i=0;i<image.size();i+=4)assert(image[i]==image[i+1]&&image[i]==image[i+2]&&image[i+3]==255);
    return image;
}
int main(){
    for(int i=0;i<=24;i++){
        office(750,361,i,1.1,0,1,2.1*i);
        office(1100,555,i,1.1,0,0);
    }
    assert(office(980,540,1,1.,0,4)!=office(980,540,1,1.,0,0));
    assert(office(980,540,12,1.,0,0,.4)!=office(980,540,12,1.,0,0));
    auto still=office(980,540,3,1.,4,2);
    assert(still==office(980,540,3,4.,4,2));
    auto frame=office(980,540,3,1.,0,0);
    for(auto state:{2,4,8})assert(frame!=office(980,540,3,1.,state,0));
    assert(frame!=office(980,540,3,2.,0,0));
    auto cached=office(1100,555,6,1.,0,8);
    assert(cached==office(1100,555,6,1.,0,8));
    assert(cached!=office(1100,555,6,1.,0,8,0.,"fn edited() {}"));
    assert(cached==office(1100,555,6,1.,0,8));
    assert(cached!=office(1100,555,6,1.,4,8));
    office(750,361,24,1.,2,9,-.8);
    arg_studio_release();
    assert(cached==office(1100,555,6,1.,0,8));
    arg_studio_release();
    std::cout<<"Office OK / refresh and release / 0-24 stations and rotation / 2 sizes / disjoint file and desk targets / live states / glass / reduced motion / neutral pixels\n";
}
