#pragma once
#include "api.h"
#include "../cairo_abi.hpp"
#include <vector>
#include <cmath>
#include <algorithm>
namespace argus::render {
struct Rect {double x,y,w,h;};
struct GlassDraw {Rect r;float radius;int kind,wave;float u,v,pulse,angle,press;};
// Desktop attaches one surface per render thread. No display, GL or event API here.
inline thread_local cairo_t *cr=nullptr;
inline thread_local double W=1648,H=928;
inline thread_local float time_sec=0;
inline thread_local bool accelerated=false;
inline thread_local std::vector<GlassDraw> glass;
void color(unsigned c,double alpha=1);
void shape(double x,double y,double w,double h,double r);
}
namespace argus::render {
void liquid(Rect rect,double time,double exposure,bool lens);
extern thread_local int light_style;
}
