#include "scene.hpp"
using namespace argus::render;
extern "C" double arg_text(double x,double y,const char* s,double size,int style,unsigned col,double maxw) {
    cairo_select_font_face(cr,(style&1)?"DejaVu Sans Mono":"DejaVu Sans",0,(style>>1)&1);
    cairo_set_font_size(cr,size);
    cairo_text_extents_t ext{};
    if(maxw<0){cairo_text_extents(cr,s,&ext);return ext.x_advance;}
    if(maxw>0)arg_clip(x-1,y-size-3,maxw+1,size*1.6+6);
    color(col);cairo_move_to(cr,x,y);cairo_show_text(cr,s);
    if(maxw>0)arg_pop();
    return 0;
}
