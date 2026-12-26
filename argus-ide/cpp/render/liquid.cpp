#include "scene.hpp"

namespace argus::render {
// A continuous wave in scene space. The meniscus bends the projected
// coordinates near the rim. Draw a tapered caustic inside each glass pane.
void liquid(Rect rect,double t,double exposure,bool lens) {
    auto [x,y,w,h]=rect;
    if (w<=0 || h<=0 || exposure<=0) return;
    const auto [left,top,span,depth]=lens?rect:Rect{0,0,W,H};
    const double focus=.50+.14*std::sin(t*.72);
    const double amplitude=(lens?.108:.062)*depth;
    const double off=lens?.515:.485+.056*std::cos(.4*t);
    const int n=std::clamp(int(w/6.),24,180);
    const double bw=std::min(w*.18,18.);
    auto band=[&](int side,double width,double strength,double spread) {
        auto* p=cairo_pattern_create_linear(left,0,left+span,0);
        const double a=std::min(1.,exposure*strength);
        for (auto k:{0.,.20,.42,.50,.58,.80,1.}) {
            double u=k<=.5?2*k*focus:focus+2*(k-.5)*(1-focus);
            cairo_pattern_add_color_stop_rgba(p,u,1,1,1,a*(.035+.965*std::pow(std::sin(k*3.141593),4.)));
        }
        for(int j=0;j<=n;j++) {
            double d=w*j/n;
            double m=std::exp(-d/bw)-std::exp((d-w)/bw);
            double u=(x+d-left+bw*.63*m)/span;
            double v=u-focus;
            double yy=top+off*depth+amplitude*(.55*std::sin(7.7*v+t*.73)-.95*std::sin(3.43*v+.22*t)+.64*std::sin(15.91*v-t*.61)
                 +side*spread*std::sin(5.41*v-.83+.62*std::sin(t*.57))+.38*m*std::sin(6*u+t));
            if(j==0)cairo_move_to(cr,x,yy); else cairo_line_to(cr,x+d,yy);
        }
        cairo_set_source(cr,p);
        cairo_set_line_width(cr,width);
        cairo_stroke(cr);
        cairo_pattern_destroy(p);
    };
    const double b=lens?std::max(3.,h*.11):std::max(15.,H*.041);
    band(0,b*3.6,.062,0);
    band(0,b*2.3,.085,0);
    band(0,b*1.35,.122,0);
    for(int dir:{-1,1}) {
        band(dir,b*.8,.123,.36);
        band(dir,b*.46,.155,.38);
        band(dir,b*.22,.165,.40);
        band(dir,std::max(.85,b*.064),.24,.42);
    }
    band(0,b*.37,.32,0);
    band(0,b*.16,.33,0);
    band(0,std::max(1.,b*.058),.52,0);
}
}

