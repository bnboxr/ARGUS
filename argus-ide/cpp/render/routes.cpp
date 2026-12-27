#include "scene.hpp"
using namespace argus::render;

// Each edge crosses the Rust/C boundary once. A negative phase is a static edge.
extern "C" void arg_route(double x,double y,double u,double v,int selected,double phase) {
    const double m=x+(u-x)*.51;
    const auto stroke=[&](double weight,double opacity){
        cairo_move_to(cr,x,y);
        cairo_curve_to(cr,m,y,m,v,u,v);
        color(0xffffff,opacity);
        cairo_set_line_width(cr,weight);
        cairo_stroke(cr);
    };
    const auto point=[&](double a,double b,double r,double opacity){
        cairo_new_path(cr);
        cairo_arc(cr,a,b,r,0.,6.283185307179586);
        color(0xffffff,opacity);
        cairo_fill(cr);
    };
    if(selected){stroke(7.,.036); stroke(3.,.086);}
    stroke(selected?1.42:1.04,selected?.94:.43);
    point(x,y,3.8,.89);
    point(u,v,2.4,.94);
    if(phase<0 || !std::isfinite(phase))return;
    for(int j=13;j>=0;--j){
        const double a=phase-j*.008;
        const double t=a-std::floor(a),s=1.-t;
        const double px=s*s*s*x+3.*s*t*m+t*t*t*u;
        const double py=y+(v-y)*t*t*(3.-2.*t);
        if(!j){point(px,py,8,.12); point(px,py,4.6,.19);}
        point(px,py,2.48-.12*j,.96-j*.065);
    }
}
