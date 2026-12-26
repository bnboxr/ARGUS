#include "scene.hpp"
using namespace argus::render;
namespace argus::render {
constexpr double pi=3.141592653589793;
void color(unsigned c,double alpha) {
    double v=(.24*((c>>16)&255)+.66*((c>>8)&255)+.10*(c&255))/255.;cairo_set_source_rgba(cr,v,v,v,alpha);
}
void shape(double x,double y,double w,double h,double r) {
    r=std::min({r,w*.5,h*.5});
    if (r<=.01) {cairo_rectangle(cr,x,y,w,h);return;}
    cairo_new_path(cr);
    cairo_arc(cr,x+w-r,y+r,r,-pi/2,0);
    cairo_arc(cr,x+w-r,y+h-r,r,0,pi/2);
    cairo_arc(cr,x+r,y+h-r,r,pi/2,pi);
    cairo_arc(cr,x+r,y+r,r,pi,1.5*pi);
    cairo_close_path(cr);
}
}
extern "C" void arg_rect(double x,double y,double w,double h,double r,unsigned col,double alpha,double stroke) {
    if(w<=0||h<=0)return;
    shape(x,y,w,h,r);color(col,alpha);
    if(stroke>0){cairo_set_line_width(cr,stroke);cairo_stroke(cr);}else cairo_fill(cr);
}
extern "C" void arg_line(double x,double y,double xx,double yy,unsigned col,double a,double sw) {
    cairo_move_to(cr,x,y);cairo_line_to(cr,xx,yy);color(col,a);cairo_set_line_width(cr,sw);cairo_stroke(cr);
}
extern "C" void arg_clip(double x,double y,double w,double h) {
    cairo_save(cr);cairo_rectangle(cr,x,y,std::max(0.,w),std::max(0.,h));cairo_clip(cr);
}
extern "C" void arg_pop(){cairo_restore(cr);}
