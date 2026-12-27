#include "scene.hpp"
using namespace argus::render;
namespace {
void gradient_stop(cairo_pattern_t* p,double at,unsigned c,double a) {
    cairo_pattern_add_color_stop_rgba(p,at,(c>>16)/255.,((c>>8)&255)/255.,(c&255)/255.,a);
}
}
thread_local int argus::render::light_style=0;
extern "C" void arg_effects(int style){light_style=std::clamp(style,0,2);}
extern "C" void arg_panel(double x,double y,double w,double h,double r,int kind,int wave) {
    if(w<1||h<1)return;
    const float a=static_cast<float>(time_sec*.29+x*.005+y*.002);
    if(accelerated){
        glass.push_back({{x,y,w,h},float(r),kind,light_style,.49f+.24f*std::sin(a),.33f+.18f*std::cos(a),.69f+.2f*std::sin(a-.2f),a,0});
        return;
    }
    const bool editor=kind==4,header=kind==6;
    auto* p=cairo_pattern_create_linear(x,y,x+w*.04,y+h);
    gradient_stop(p,0,editor?0x141414:0x212121,1);gradient_stop(p,.42,editor?0x080808:0x141414,1);gradient_stop(p,1,editor?0x0b0b0b:0x191919,1);
    cairo_save(cr);shape(x+.5,y+.5,w-1,h-1,r);cairo_clip(cr);cairo_set_source(cr,p);cairo_paint(cr);cairo_pattern_destroy(p);
    const double t=time_sec*.45;
    if(light_style!=1) {
        liquid({x,y,w,h},t,(editor?.088:header?.06:.152)*(light_style==2?2.45:1.),false);
    }
    auto glint=[&](double xx,double yy,bool side,double intensity){
        cairo_save(cr);cairo_translate(cr,xx,yy);cairo_scale(cr,side?10:84,side?84:10);
        auto* pat=cairo_pattern_create_radial(0,0,0,0,0,1);gradient_stop(pat,0,0xffffff,intensity);gradient_stop(pat,.36,0xffffff,intensity*.31);gradient_stop(pat,1,0xffffff,0);cairo_set_source(cr,pat);cairo_paint(cr);cairo_pattern_destroy(pat);cairo_restore(cr);
    };
    glint(x+w*(.49+.369*sin(a*.84+1.04)),y,false,.48);glint(x+w*(.50+.36*cos(a*.79+.53)),y+h,false,.36);if(w>120&&!header)glint(x,y+h*(.5+.423*sin(a+1.9)),true,.29);
    cairo_restore(cr);shape(x+.5,y+.5,w-1,h-1,r);color(0xffffff,header?.12:.235);cairo_set_line_width(cr,1);cairo_stroke(cr);
}
