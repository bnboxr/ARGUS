#include "scene.hpp"
#include <string>
#include <array>
#include <cstdio>
using namespace argus::render;
namespace {
constexpr unsigned white=0xffffff;
constexpr double tau=6.28318530718;
struct P {
    double x,y;
    P operator+(P b)const{return {x+b.x,y+b.y};}
};
void ink(double value,double alpha=1){cairo_set_source_rgba(cr,value,value,value,alpha);}
void poly(std::initializer_list<P> points,double val,double alpha=1,double stroke=0){
    cairo_new_path(cr);
    for(P p:points)cairo_line_to(cr,p.x,p.y);
    cairo_close_path(cr);
    ink(val,alpha);
    if(stroke>0){cairo_set_line_width(cr,stroke);cairo_stroke(cr);}else cairo_fill(cr);
}
void ln(P a,P b,double v,double alpha=1,double weight=1) {
    cairo_move_to(cr,a.x,a.y);cairo_line_to(cr,b.x,b.y);
    ink(v,alpha);cairo_set_line_width(cr,weight);cairo_stroke(cr);
}
void stop(cairo_pattern_t* p,double at,double v,double a=1) {
    cairo_pattern_add_color_stop_rgba(p,at,v,v,v,a);
}
void soft(P at,double rx,double ry,double intensity,double value=1) {
    cairo_save(cr);cairo_translate(cr,at.x,at.y);cairo_scale(cr,rx,ry);
    auto p=cairo_pattern_create_radial(0,0,0,0,0,1);
    stop(p,0,value,intensity);stop(p,.44,value,.53*intensity);stop(p,1,value,0);
    cairo_set_source(cr,p);
    cairo_rectangle(cr,-1,-1,2,2);cairo_fill(cr);
    cairo_pattern_destroy(p);cairo_restore(cr);
}
void disk(P at,double rx,double ry,double top,double bottom,double a=1) {
    cairo_save(cr);cairo_translate(cr,at.x,at.y);
    cairo_scale(cr,rx,ry);
    auto p=cairo_pattern_create_radial(-.36,-.59,.04,0,0,1.08);
    stop(p,0,top,a);stop(p,.58,top*.68+bottom*.32,a);stop(p,.91,bottom,a);
    stop(p,1,std::min(1.,bottom+.27),a);
    cairo_set_source(cr,p);cairo_arc(cr,0,0,1,0,tau);cairo_fill(cr);
    cairo_pattern_destroy(p);cairo_restore(cr);
}
void metal(double x,double y,double w,double h,double r,double top,double base,double edge=.34,double a=1){
    shape(x,y,w,h,r);
    auto pat=cairo_pattern_create_linear(x,y,x+w*.16,y+h);
    stop(pat,0,top,a);stop(pat,.12,top*.85+base*.15,a);stop(pat,.68,base,a);stop(pat,1,base+.048,a);
    cairo_set_source(cr,pat);cairo_fill_preserve(cr);cairo_pattern_destroy(pat);
    ink(1,edge);cairo_set_line_width(cr,.95);cairo_stroke(cr);
}
void txt(P at,const char* text,double size,int style,double level,double width){
    arg_text(at.x,at.y,text,size,style,(unsigned)(level*255)*0x10101u,width);
}
void wire(P a,P b,bool hot,double t){
    P m={(b.x+a.x)*.5,(a.y+b.y)*.5+std::min(23.,std::abs(a.x-b.x)*.15)};
    for(int k=0;k<2;k++){
        cairo_move_to(cr,a.x,a.y);cairo_curve_to(cr,a.x,m.y,b.x,m.y,b.x,b.y);
        ink(1,k?(hot?.86:.33):(hot?.09:.034));
        cairo_set_line_width(cr,k?1.1:6);cairo_stroke(cr);
    }
    if(t<0)return;
    for(int j=6;j>=0;j--){
        double u=t-.012*j;u-=std::floor(u);double v=1-u;
        P q={a.x+(b.x-a.x)*u*u*(3-2*u),v*v*v*a.y+3*u*v*m.y+u*u*u*b.y};
        if(!j)soft(q,18,18,.59);
        disk(q,3.-j*.32,3.-j*.32,1,.85,1.-j*.13);
    }
}
void fern(P p,double s) {
    cairo_save(cr);cairo_translate(cr,p.x,p.y);cairo_scale(cr,s,s);
    soft({2,3},33,12,.9,0);
    for(int j=-5;j<=5;j++) {
        const double x=7*j,y=-82+std::abs(j)*9-7*std::cos(j*2.7);
        cairo_move_to(cr,0,-18);cairo_curve_to(cr,x*1.1,-27,x*1.4,y+12,x*1.3,y);
        cairo_curve_to(cr,x*.36,y+3,x*.2,y+20,0,-18);
        ink(.23+.34*(1+std::cos(5.3*j))*.5);cairo_fill(cr);
        ln({0,-20},{x*1.16,y+5},1,.16,.7);
    }
    metal(-17,-29,34,32,8,.49,.088,.25);
    disk({0,-27},16,3,.12,.02);ln({-13,-21},{14,-21},1,.42,.8);
    cairo_restore(cr);
}
// Orthographic projection of a circular table. Every station is a
// camera-facing workstation at its projected position, with a curved display.
void oval(P center,double rx,double ry) {
    cairo_save(cr);cairo_translate(cr,center.x,center.y);cairo_scale(cr,rx,ry);
    cairo_new_path(cr);cairo_arc(cr,0,0,1,0,tau);cairo_restore(cr);
}
void rail(P center,double rx,double ry,double intensity,double width=1) {
    oval(center,rx,ry);ink(1,intensity);cairo_set_line_width(cr,width);cairo_stroke(cr);
}
void landscape(double w,double h,double t,bool eco) {
    auto pat=cairo_pattern_create_linear(0,0,0,h);
    stop(pat,0,.026);stop(pat,.24,.115);stop(pat,.39,.245);stop(pat,.60,.05);stop(pat,1,.022);
    cairo_rectangle(cr,0,0,w,h);cairo_set_source(cr,pat);cairo_fill(cr);cairo_pattern_destroy(pat);
    for(int j=0;j<(eco?36:116);j++){
        double x=std::fmod(.6180339*j,1.)*w,y=(.04+.29*std::fmod(.3737*j,1.))*h;
        arg_rect(x,y,1.3,1.3,.6,white,.16+.32*std::pow(std::cos(j*28.),2),0);
    }
    if(light_style!=1)liquid({0,-h*.13,w,h*.66},t*.45,light_style==2?.82:.48,true);
    for(int j=0;j<82;j++) {
        const double x=w*j/80.,top=h*(.390+.067*std::cos(j*4.92)-.116*(j%23==7));
        const double bw=w/80.+1;
        arg_rect(x,top,bw,h*.58-top,.4,0x151515,1,0);
        if(!eco)for(int m=0;m<2;m++)for(int k=0;k<8;k++){
            if((j*91+m*63+k*57)%17<6)ln({x+3+m*4.,top+6+6*k},{x+5+m*4.,top+6+6*k},1,.31,1.23);
        }
    }
    for(int k=0;k<9;k++) {
        double x=(k+.5)*w/9.;
        ln({x,0},{x,h*.58},.014,.95,4);
        ln({x+2.6,0},{x+2.6,h*.58},1,.23,1.);
        poly({{x-9,0},{x-55,h*.58},{x-30,h*.58},{x+23,0}},1,.021);
    }
    ln({0,h*.58},{w,h*.58},1,.47,1.6);
    for(double x=-w;x<2*w;x+=w*.085)ln({x,h},{x*.38+w*.31,h*.58},1,.067,.8);
    for(int j=0;j<9;j++)ln({0,h*(.58+.42*j*j/81.)},{w,h*(.58+.42*j*j/81.)},1,.071,.8);
    for(double x:{w*.093,w*.907}){
        ln({x,0},{x,h*.105},1,.54,1);
        metal(x-w*.022,h*.105,w*.044,6,3,.8,.12,.87);
        soft({x,h*.105+7},w*.056,h*.11,.48);
        disk({x,h*.105+6},w*.018,2,1,.95);
    }
    fern({.04*w,h*.82},h/590.);
    fern({.96*w,h*.82},h/590.);
}
void plate(P c,double a,double b){
    const double thickness=b*.16;
    soft(c+P{0,thickness*1.6},a*1.17,b*1.16,.94,0);
    for(int j=3;j>=0;j--){
        P p=c+P{0,j*thickness/3};
        oval(p,a,b);
        auto pat=cairo_pattern_create_linear(p.x-a,p.y,p.x+a,p.y);
        stop(pat,0,.56);stop(pat,.07,.08);stop(pat,.26,.23);stop(pat,.39,.08);stop(pat,.67,.16);stop(pat,.89,.05);stop(pat,1,.52);
        cairo_set_source(cr,pat);cairo_fill(cr);cairo_pattern_destroy(pat);
        rail(p,a,b,j==2?.87:.42,j==2?1.7:1.);
    }
    cairo_save(cr);oval(c,a,b);cairo_clip(cr);
    auto pat=cairo_pattern_create_linear(c.x-a*.4,c.y-b,c.x+a*.23,c.y+b);
    stop(pat,0,.21);stop(pat,.32,.067);stop(pat,.6,.133);stop(pat,.86,.032);stop(pat,1,.119);
    cairo_set_source(cr,pat);cairo_paint(cr);cairo_pattern_destroy(pat);
    soft(c,a*.91,b*.82,.36,0);
    for(double f:{.42,.49,.73,.77,.94,.98})
        rail(c,a*f,b*f,f==.98?.71:f==.73?.37:.16,.94);
    cairo_restore(cr);
}
void reflections(P c,double a,double b,double t,double rotation,bool eco){
    cairo_save(cr);oval(c,a,b);cairo_clip(cr);
    if(light_style!=1) liquid({c.x-a,c.y-b,2*a,2*b},t*.58,light_style==2?.63:.31,true);
    const int n=eco?60:180;
    for(int i=0;i<n;++i) {
        const double u=i*tau/n+rotation;
        const double v=i%5==0?.04:.018;
        for(double r:{.494,.88})ln(c+P{r*a*std::sin(u),r*b*std::cos(u)},
            c+P{(r+v)*a*std::sin(u),(r+v)*b*std::cos(u)},1,i%5==0?.63:.21,1.);
    }
    for(double u:{-1.11,1.83,2.4}) {
        auto pp=c+P{a*std::sin(u+.095*std::sin(t)),b*std::cos(u+.095*std::sin(t))};
        soft(pp,.23*a,.071*b,.69);
    }
    cairo_restore(cr);
    rail(c,a,b,.74,1.18);
}
void hub(P c,double size,double t) {
    cairo_save(cr);cairo_translate(cr,c.x,c.y);cairo_scale(cr,size,size);
    soft({0,0},175,94,.22);
    disk({0,4},104,55,.151,.012);
    rail({0,2},104,54,.59,1.3);rail({0,-3},104,54,.91,1.1);
    cairo_save(cr);oval({0,-3},103,53);cairo_clip(cr);
    auto pat=cairo_pattern_create_linear(0,-55,0,50);
    stop(pat,0,.35);stop(pat,.26,.122);stop(pat,.63,.031);stop(pat,1,.118);
    cairo_set_source(cr,pat);cairo_paint(cr);cairo_pattern_destroy(pat);
    if(light_style!=1)liquid({-107,-35,214,99},t*.57,1.11,true);
    soft({-27,-52},75,8,.97);soft({46,44},89,11,.59);cairo_restore(cr);
    cairo_save(cr);cairo_translate(cr,-27,-34);
    poly({{4,20},{22,-3},{37,-3},{46,20},{34,20},{30,9},{27,9},{18,20}},1);
    poly({{3,25},{16,25},{8,39},{-5,39}},1);
    poly({{19,25},{48,25},{54,39},{41,39},{38,32},{15,32}},1);
    cairo_restore(cr);
    txt({-46,34},"A R G U S",16,2,1.,102);
    cairo_restore(cr);
}
// A curved glass surface with a continuous radius across the display.
// Each row follows the same bow as the bezel, including UTF-8 glyph boundaries.
void bow(double x,double y,double w,double h,double r,double bend){
    cairo_new_path(cr);
    cairo_move_to(cr,x,y+r);
    cairo_curve_to(cr,x,y,x+r*.35,y,x+r,y+r*.25);
    cairo_curve_to(cr,x+w*.345,y+bend,x+w*.655,y+bend,x+w-r,y+r*.25);
    cairo_curve_to(cr,x+w-r*.35,y,x+w,y,x+w,y+r);
    cairo_line_to(cr,x+w,y+h-r);
    cairo_curve_to(cr,x+w,y+h,x+w-r*.4,y+h,x+w-r,y+h+r*.25);
    cairo_curve_to(cr,x+w*.655,y+h+bend,x+w*.345,y+h+bend,x+r,y+h+r*.25);
    cairo_curve_to(cr,x+r*.35,y+h,x,y+h,x,y+h-r);
    cairo_close_path(cr);
}
void row(const char* raw,double start,double y,double fs,double brightness,bool compact){
    if(compact){txt({start,y+9.},raw,fs,1,brightness,46-start);return;}
    const double pitch=fs*.603;
    double x=start;
    while(*raw && x+pitch<46) {
        const char* p=raw;
        int n=0;
        while(*raw&&n<3&&x+(n+1)*pitch<46){
            ++raw;while((*raw&0xc0)==0x80)++raw;++n;
        }
        if(!n)break;
        const double q=(x+.5*n*pitch+47.)/97.;
        std::string run(p,raw);
        txt({x,y+11.*(1-q*q)},run.c_str(),fs,1,brightness,46-x);
        x+=n*pitch;
    }
}
void monitor(const ArgusStation& station,bool detailed,bool cheap,double t){
    const bool running=station.flags&6,verify=station.flags&8,focus=station.flags&1;
    soft({-46,-34},140,96,running?.45:focus?.32:.14);
    metal(-56,-16,16,45,5,.65,.14);
    disk({-48,24},34,6,.47,.12);
    bow(-150,-107,209,111,8,15);
    ink(.07);cairo_fill_preserve(cr);ink(1,focus?.99:running?.86:.55);
    cairo_set_line_width(cr,focus?2.45:1.55);cairo_stroke(cr);
    bow(-146,-104,201,104,6,14);
    auto pat=cairo_pattern_create_linear(-146.,-31.,55.,-31.);
    stop(pat,0,.019);stop(pat,.23,.095);stop(pat,.5,.039);stop(pat,.86,.10);stop(pat,1,.02);
    cairo_set_source(cr,pat);cairo_fill_preserve(cr);cairo_pattern_destroy(pat);
    cairo_save(cr);cairo_clip(cr);
    poly({{-135,-104},{-81,-103},{-120,14},{-159,11}},1,.032);
    bow(-144,-102,197,17,4,14);ink(1,focus?.24:.134);cairo_fill(cr);
    char id[12];std::snprintf(id,sizeof(id),"A%02d",station.number);
    txt({-140,-87},id,10.,3,1,28);
    row(station.path,-112,-90.,10.,1.,cheap);
    const char* text=station.code;
    int rows=0;
    for(int j=0;j<6&&*text;j++) {
        const char* start=text;
        while(*text&&*text!='\n') ++text;
        std::string part(start,text);
        if(*text) ++text;
        double yy=-74+10.1*j;
        ln({-139,yy+1},{-135,yy+1},1,.55,1.36);
        row(part.c_str(),-130,yy,9.,j==0?.99:.83,cheap&&!detailed);
        ++rows;
    }
    if(!rows)row(station.status,-127,-49.,11,.93,cheap);
    if(verify){
        soft({-40,-44},109,53,.92,0);
        txt({-98,-35},"VERIFICARE",14,2,1.,124);
    }
    bow(-144,-21,197,20,3,14);ink(.016,.81);cairo_fill(cr);
    row(station.status,-136,-8,9.7,.98,cheap);
    cairo_restore(cr);
    if(running||verify){
        double u=std::fmod(t*.62,1.);
        soft({-141+189*u,13.-10*std::pow(2*u-1,2)},17.,7.,.92);
    }
    disk({-45,12},2.4,1.2,1,.82);
    poly({{-85,26},{-2,26},{13,46},{-75,46}},.18);
    for(int j=0;j<4;j++)for(int k=0;k<12;k++) {
        P pt={-81+6.78*k+2.94*j,29.+4.67*j};
        ln(pt,pt+P{4.93,0},1,.72,2.27);
    }
    disk({31,34},7,5,.88,.15);
}

void droid(double t,bool typing,bool reading,bool selected,int number){
    // Pivot and travel stay constrained to the chair and key bed.
    const double lift=typing?std::sin(13*t+number):0;
    const double look=reading?3.*std::sin(3*t+number):0;
    const double y=-95+lift*.83;
    const double x=68+look;
    soft({78,37},57,21,.88,0);
    for(int j=0;j<5;j++) {
        const double a=j*tau/5.;
        auto end=P{77+std::cos(a)*30,33+std::sin(a)*11};
        ln({77,31},end,.48,1.,4.);
        disk(end+P{0,3},4.6,4.2,.39,.025);
    }
    metal(72,-2,10,34,4,.54,.056);
    disk({76,0},33,12,.23,.015);
    metal(76,-63,31,66,13,.22,.043,.48);
    metal(85,-54,16,44,7,.14,.08);
    for(int k=0;k<2;k++){
        double dx=k*28.;
        ln({55+dx,-13},{36+dx,8},.34,1,13);
        disk({36+dx,9},8,9,.89,.23);
        ln({36+dx,9},{31+dx,25},.26,1,8);
        disk({26+dx,25},11,6,.83,.15);
    }
    metal(47,-73,40,59,16,.91,.23,.75);
    metal(49,-59,28,21,6,.27,.055);
    char id[8];std::snprintf(id,sizeof(id),"%02d",number);
    txt({53,-44},id,12,3,.99,20);
    const auto arm=[](P q,P e,P hand) {
        ln(q,e,.21,1,12);ln(e,hand,.32,1,8);
        ln(e,hand,.83,1,4.5);
        disk(q,8,8,1,.23);disk(e,7,7,.8,.17);
        disk(hand,9,5.3,.96,.29);
    };
    arm({47,-58},{25,-39},{-39+lift*4,-15-lift*2});
    arm({81,-52},{57,-28},{5-lift*3,-14+lift*2.7});
    // Ceramic shell, optical visor, specular reflection and ear bearings.
    soft({x,y},49,42,selected?.32:.12);
    disk({x,y},36,32,.98,.29);
    metal(x-38,y-17,60,37,17,.29,.012,.86);
    metal(x-35,y-14,53,30,14,.097,.012,.24);
    ln({x-27,y-11},{x-8,y-11},1,.46,1.2);
    for(int j:{-23,-6}) {
        P at={x+j+look,y+2-lift*.56};
        soft(at,10,12,.46);disk(at,3.55,typing?4.7:6.44,1,.92);
    }
    disk({x+29,y+2},8.9,13,.84,.14);
    disk({x+29,y+2},5.,9.,.34,.04);
    ln({x+28,y-1},{x+28,y+4},1,.85,1.6);
    ln({x+8,y-29},{x+12,y-39},.87,1,2.1);
    disk({x+12,y-39},3.6,3.6,1,.35);
    if(typing||reading)soft({x+12,y-39},16,16,.81);
}

struct Seat {P at;double scale;};
void seat(const ArgusStation& station,const Seat& seat,double t,bool eco) {
    cairo_save(cr);cairo_translate(cr,seat.at.x,seat.at.y);cairo_scale(cr,seat.scale,seat.scale);
    soft({-3,33},166,53,.81,0);
    if(station.flags&15) {
        soft({0,40},149,28,.48);
        ln({-104,46},{57,46},1,.56,1.3);
    }
    monitor(station,station.flags&1,eco||seat.scale<.49,t);
    cairo_translate(cr,25,42);
    droid(t,station.flags&4,station.flags&2,station.flags&1,station.number);
    cairo_restore(cr);
}
// Thread-owned and bounded. No references to the caller's framebuffer survive a draw.
struct Layer {
    cairo_surface_t* surface=nullptr;
    ~Layer(){reset();}
    void reset(){if(surface)cairo_surface_destroy(surface);surface=nullptr;}
    template<class Draw> bool raster(int w,int h, Draw draw){
        reset();
        surface=cairo_image_surface_create(0,w,h);
        auto* ctx=cairo_create(surface);
        auto* parent=cr;
        cr=ctx;
        if(!cairo_status(cr))draw();
        auto failed=cairo_status(cr);
        cr=parent;
        cairo_destroy(ctx);
        if(failed)reset();
        return surface!=nullptr;
    }
    void paint(double x,double y){
        cairo_set_source_surface(cr,surface,x,y);cairo_paint(cr);
    }
};
struct Tile {
    Layer layer;
    int style=-1;
    std::string file,code,status;
    void clear(){
        if(layer.surface){layer.reset();style=-1;file.clear();code.clear();status.clear();}
    }
    void draw(const ArgusStation& station,const Seat& location,double t,bool eco,int count){
        // Active sources are drawn straight from the current revision, never cached.
        if(count==1||(station.flags&14)||location.scale>1.8){
            clear();
            seat(station,location,t,eco);return;
        }
        const int quality=count>12?2:count>8?3:eco?4:5;
        const double scale=quality*.32;
        const int tag=quality*64+(eco?32:0)+(station.flags&1);
        if(!layer.surface||tag!=style||status!=station.status||file!=station.path||code!=station.code) {
            clear();
            if(!layer.raster(int(std::ceil(378*scale)),int(std::ceil(274*scale)),[&](){
                seat(station,{{190*scale,146*scale},scale},t,eco);
            })){
                seat(station,location,t,eco);return;
            }
            file=station.path;code=station.code;status=station.status;style=tag;
        }
        cairo_save(cr);
        cairo_translate(cr,location.at.x,location.at.y);
        cairo_scale(cr,location.scale/scale,location.scale/scale);
        cairo_rectangle(cr,-190*scale,-146*scale,378*scale,274*scale);cairo_clip(cr);
        layer.paint(-190*scale,-146*scale);
        cairo_restore(cr);
    }
};
struct Frame {
    Layer base;
    double width=0,height=0;
    int style=-1;
    std::array<Tile,24> seats;
    void reset(){
        if(base.surface)base.reset();
        for(auto& tile:seats)tile.clear();
    }
    void draw(P center,double w,double h,bool eco,double t,double angle){
        const int key=2*light_style+int(eco);
        const auto build=[&](){
            landscape(w,h,0.,eco);
            plate(center,w*.462,h*.361);
        };
        bool ready=w*h<=3000000. && w<=4096 && h<=4096;
        if(ready&&(!base.surface||w!=width||h!=height||key!=style)){
            style=key;width=w;height=h;
            ready=base.raster(int(std::ceil(w)),int(std::ceil(h)),build);
        }
        if(ready)base.paint(0,0);else build();
        reflections(center,w*.462,h*.361,t,angle,eco);
    }
};
thread_local Frame memory;

}
extern "C" void arg_studio_release(){memory.reset();}
extern "C" int arg_round_table(double x,double y,double width,double height,ArgusStation *desks,
                          size_t count,double seconds,int options,double rotation) {
    if(!cr || count>24 || (count&&!desks) || !std::isfinite(x+y+width+height+seconds+rotation)
       || width<1 || height<1 || seconds<0) return -1;
    for(size_t i=0;i<count;i++){
        const auto& d=desks[i];
        if(!d.path || !d.status || !d.code || d.number<1 || d.number>24) return -1;
    }
    const bool eco=options&1,still=options&2,detail=(options&4)&&count==1;
    const double t=still?0.:seconds;
    const double density=std::clamp((double(count)-6)/18.,0.,1.);
    const P center={width*.5,height*.497};
    const double a=width*(.353+.082*density),b=height*(.302+.107*density);
    arg_clip(x,y,width,height);
    cairo_translate(cr,x,y);
    const bool retain=options&8;
    if(retain)memory.draw(center,width,height,eco,t,rotation);
    else {
        memory.reset();
        landscape(width,height,t,eco);
        plate(center,width*.462,height*.361);
        reflections(center,width*.462,height*.361,t,rotation,eco);
    }
    unsigned occupied=0;
    std::array<Seat,24> seats{};
    std::array<int,24> order{};
    for(size_t i=0;i<count;i++){
        order[i]=int(i);
        const double u=count==1?0.:rotation+tau*i/count;
        const double z=std::cos(u);
        P p=center+P{a*std::sin(u),b*z};
        double size=std::min(width/892.,height/449.)*(.92+.094*z);
        if(count==1) {
            p=center+P{0,detail?0.:height*.149};
            size=detail?std::min(width/361.,height/247.):std::min(width/551.,height/329.);
        }
        size=std::min({size,p.x/164.,(width-p.x)/164.,p.y/116.,(height-p.y)/116.});
        seats[i]={p,size};
    }
    // Fit against the projected neighbours for every angle, not only
    // cardinal positions. A target never occludes the next file or agent.
    for(size_t i=0;i<count;i++){
        for(size_t j=0;j<count;j++){
            if(j==i)continue;
            double dx=std::abs(seats[i].at.x-seats[j].at.x);
            double dy=std::abs(seats[i].at.y-seats[j].at.y);
            seats[i].scale=std::min(seats[i].scale,std::max(dx/317.,dy/232.));
        }
    }
    std::sort(order.begin(),order.begin()+count,[&](int i,int j){return seats[i].at.y<seats[j].at.y;});
    for(size_t i=0;i<count;i++) {
        const auto &q=desks[i];
        const P start=seats[i].at+P{0,21.*seats[i].scale};
        wire(center,start,q.flags&15,(q.flags&14)&&!still?std::fmod(t*.6,1.):-1.);
        for(size_t j=0;j<count;j++){
            if(i==j)continue;
            bool shared=(q.peers&(1u<<(desks[j].number-1)))!=0;
            bool depends=q.depends==desks[j].number;
            if(!shared&&!depends)continue;
            const auto from=seats[j].at+P{0,21*seats[j].scale};
            wire(from,start,shared,shared&&!still?q.pulse:-1.);
        }
    }
    if(!detail) {
        const P pos=count==1?center+P{0,-height*.30}:center;
        hub(pos,std::min(width/895.,height/580.),t);
    }
    for(size_t k=0;k<count;k++){
        size_t i=order[k];auto& d=desks[i];auto p=seats[i].at;auto s=seats[i].scale;
        if(retain){
            memory.seats[d.number-1].draw(d,seats[i],t,eco,int(count));
            occupied|=(1u<<(d.number-1));
        }else seat(d,seats[i],t,eco);
        P foot=p+P{-77*s,44*s};
        wire(foot,foot+P{0,25*s},d.flags&1,!still&&(d.flags&6)?std::fmod(t*.75,1.):-1);
        double rect[]={x+p.x-153*s,y+p.y-109*s,306*s,173*s};
        double tag[]={x+p.x-124*s,y+p.y+69*s,248*s,41*s};
        std::copy(rect,rect+4,d.desk);std::copy(tag,tag+4,d.file);
    }
    if(retain)for(size_t i=0;i<24;i++)if(!(occupied&(1u<<i)))memory.seats[i].clear();
    arg_pop();
    return 0;
}
extern "C" int arg_studio(double x,double y,double width,double height,ArgusStation *desks,
                          size_t count,double seconds,int options){
    return arg_round_table(x,y,width,height,desks,count,seconds,options,0.);
}
