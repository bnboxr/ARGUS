// The person who speaks for ARGUS. A small software renderer: a human model
// with bones and expressions, soft shadows, skin, eyes, hair and cloth. It uses
// neither a video card nor another program.
#include "avatar.h"
#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstring>
#include <functional>
#include <mutex>
#include <thread>
#include <vector>
namespace {
struct V {float x=0,y=0,z=0;};
V operator+(V a,V b){return{a.x+b.x,a.y+b.y,a.z+b.z};}
V operator-(V a,V b){return{a.x-b.x,a.y-b.y,a.z-b.z};}
V operator*(V a,float s){return{a.x*s,a.y*s,a.z*s};}
V operator*(V a,V b){return{a.x*b.x,a.y*b.y,a.z*b.z};}
float dot(V a,V b){return a.x*b.x+a.y*b.y+a.z*b.z;}
V cross(V a,V b){return{a.y*b.z-a.z*b.y,a.z*b.x-a.x*b.z,a.x*b.y-a.y*b.x};}
V unit(V a){const float l=std::sqrt(dot(a,a));return l>1e-12f?a*(1/l):V{0,0,1};}
V mix(V a,V b,float t){return a+(b-a)*t;}
float mix(float a,float b,float t){return a+(b-a)*t;}
float clamp01(float v){return v<0?0:v>1?1:v;}
float step(float a,float b,float v){const float t=clamp01((v-a)/(b-a));return t*t*(3-2*t);}
struct M {V a{1,0,0},b{0,1,0},c{0,0,1};}; // rows
V operator*(const M& m,V v){return{dot(m.a,v),dot(m.b,v),dot(m.c,v)};}
M operator*(const M& m,const M& n){
    const V x{n.a.x,n.b.x,n.c.x},y{n.a.y,n.b.y,n.c.y},z{n.a.z,n.b.z,n.c.z};
    return{{dot(m.a,x),dot(m.a,y),dot(m.a,z)},{dot(m.b,x),dot(m.b,y),dot(m.b,z)},{dot(m.c,x),dot(m.c,y),dot(m.c,z)}};
}
M turn(const float* r){
    const float a=std::cos(r[0]),b=std::sin(r[0]),c=std::cos(r[1]),d=std::sin(r[1]),e=std::cos(r[2]),f=std::sin(r[2]);
    const M x{{1,0,0},{0,a,-b},{0,b,a}},y{{c,0,d},{0,1,0},{-d,0,c}},z{{e,-f,0},{f,e,0},{0,0,1}};
    return z*(y*x);
}
uint32_t hash(int x,int y,int z){
    uint32_t h=uint32_t(x)*374761393u+uint32_t(y)*668265263u+uint32_t(z)*2147483647u;
    h=(h^(h>>13))*1274126177u;return h^(h>>16);
}
float grain(int x,int y,int z){return float(hash(x,y,z)&0xffff)/65535.f;}
float noise(V p){
    const int x=int(std::floor(p.x)),y=int(std::floor(p.y)),z=int(std::floor(p.z));
    float u=p.x-x,v=p.y-y,w=p.z-z;u=u*u*(3-2*u);v=v*v*(3-2*v);w=w*w*(3-2*w);
    const auto e=[&](int j,int k){return mix(grain(x,y+j,z+k),grain(x+1,y+j,z+k),u);};
    return mix(mix(e(0,0),e(1,0),v),mix(e(0,1),e(1,1),v),w);
}
enum {SKIN,TEETH,TONGUE,LASH,CLOTH,EYE,HAIR};
constexpr int SHELLS=9;
/// Height of the collar.
float collar(V p){
    const float x=std::fabs(p.x);
    return 5.92f+.16f*step(.1f,-.6f,p.z)+.10f*step(.1f,.7f,x)-.30f*step(.45f,.0f,x)*step(.2f,.7f,p.z);
}
struct Shape {std::vector<uint16_t> at;std::vector<int16_t> d;};
struct Bone {int parent;V head[2];};
struct Model {
    int n=0,m=0;
    std::vector<V> male,female,base;
    std::vector<uint8_t> bone,weight,kind,ao;
    std::vector<uint16_t> tri;
    std::vector<Shape> shapes;
    std::vector<Bone> bones;
    float eye[4][4];
    std::vector<float> scalp; // how much hair grows at a vertex
    std::vector<float> suit;  // how far under the edge of the suit
    std::vector<uint16_t> hair; // triangles of the scalp
    bool ok=false;
};
/// Where hair grows, in the coordinates of the neutral head.
float scalp(V p){
    // The line goes over the forehead, before the ear and down to the neck.
    const float side=std::fabs(p.x);
    float line;
    if(p.z>1.05f)line=8.03f-side*.10f;                        // forehead
    else if(p.z>.60f)line=mix(7.22f,8.03f-side*.10f,step(.72f,1.05f,p.z)); // temple and sideburn
    else line=mix(6.78f,7.22f,step(-.25f,.45f,p.z));                   // behind the ear and nape
    const float ear=step(.695f,.735f,side)*step(7.86f,7.72f,p.y)*step(-.12f,.0f,p.z)*step(.85f,.7f,p.z);
    return step(line-.03f,line+.09f,p.y)*(1-ear);
}
Model load(const uint8_t* d,size_t size){
    Model o;
    if(size<28||std::memcmp(d,"ARGAV001",8))return o;
    const uint8_t* end=d+size;uint32_t h[5];std::memcpy(h,d+8,20);d+=28;
    const size_t n=h[0],m=h[1];
    if(!n||n>60000||!m||m>100000||h[2]!=ARGUS_SHAPES||h[3]!=ARGUS_BONES||size<28+n*28+m*6)return o;
    const auto points=[&](std::vector<V>& v){
        v.resize(n);
        for(auto& p:v){int16_t q[3];std::memcpy(q,d,6);d+=6;p={q[0]/2048.f,q[1]/2048.f,q[2]/2048.f};}
    };
    points(o.male);points(o.female);points(o.base);
    o.bone.assign(d,d+n*4);d+=n*4;o.weight.assign(d,d+n*4);d+=n*4;
    o.kind.assign(d,d+n);d+=n;o.ao.assign(d,d+n);d+=n;
    o.tri.resize(m*3);std::memcpy(o.tri.data(),d,m*6);d+=m*6;
    for(auto t:o.tri)if(t>=n)return o;
    for(auto b:o.bone)if(b>=ARGUS_BONES)return o;
    for(int i=0;i<ARGUS_SHAPES;i++){
        uint32_t c;if(end-d<4)return o;std::memcpy(&c,d,4);d+=4;
        if(c>n||size_t(end-d)<size_t(c)*8)return o;
        Shape s;s.at.resize(c);s.d.resize(c*3);
        std::memcpy(s.at.data(),d,c*2);d+=c*2;std::memcpy(s.d.data(),d,c*6);d+=c*6;
        for(auto k:s.at)if(k>=n)return o;
        o.shapes.push_back(std::move(s));
    }
    if(size_t(end-d)!=ARGUS_BONES*28+64)return o;
    for(int i=0;i<ARGUS_BONES;i++){
        Bone b;std::memcpy(&b.parent,d,4);d+=4;std::memcpy(b.head,d,24);d+=24;
        if(b.parent>=i)return o;
        o.bones.push_back(b);
    }
    std::memcpy(o.eye,d,64);
    o.n=int(n);o.m=int(m);
    // The suit starts below the neck and ends at the wrists.
    o.scalp.resize(n);o.suit.assign(n,-1);
    for(size_t i=0;i<n;i++){
        const V p=o.base[i];
        if(o.kind[i])continue;
        int hand=0;
        for(int k=0;k<4;k++){const int b=o.bone[i*4+k];if((b>=14&&b<30)||b>=36)hand+=o.weight[i*4+k];}
        o.suit[i]=std::min(collar(p)-p.y,(150-hand)/255.f);
        if(p.y>6.6f)o.scalp[i]=scalp(p);
    }
    // The jacket hangs over the body. It does not cling to it.
    // Steps in and out remove small forms and keep the volume.
    std::vector<float> loose(n,0);
    for(size_t i=0;i<n;i++){
        if(o.kind[i]||o.suit[i]<=0)continue;
        int torso=0;
        for(int k=0;k<4;k++){const int b=o.bone[i*4+k];if(b<4||b==8||b==9||b==30||b==31)torso+=o.weight[i*4+k];}
        loose[i]=step(.05f,.35f,o.suit[i])*step(10,170,float(torso));
        const V f=o.female[i];
        o.female[i].z=mix(f.z,o.male[i].z+(f.z-o.male[i].z)*.12f,loose[i]*step(3.f,3.6f,f.y)*step(0,.4f,f.z));
    }
    for(auto* body:{&o.male,&o.female})for(int pass=0;pass<120;pass++){
        std::vector<V> sum(n);std::vector<float> count(n,0);
        for(size_t t=0;t<m;t++)for(int k=0;k<3;k++){
            const int x=o.tri[t*3+k],y=o.tri[t*3+(k+1)%3];
            sum[x]=sum[x]+(*body)[y];sum[y]=sum[y]+(*body)[x];count[x]++;count[y]++;
        }
        for(size_t i=0;i<n;i++)if(loose[i]>0&&count[i]>0)(*body)[i]=mix((*body)[i],sum[i]*(1/count[i]),(pass%2?-.615f:.6f)*loose[i]);
    }
    for(size_t t=0;t<m;t++){
        const auto* k=&o.tri[t*3];
        if(!o.kind[k[0]]&&!o.kind[k[1]]&&!o.kind[k[2]]&&o.scalp[k[0]]+o.scalp[k[1]]+o.scalp[k[2]]>.02f)o.hair.insert(o.hair.end(),k,k+3);
    }
    o.ok=true;
    return o;
}
struct Vertex {V p,n,base;float ao,suit;};
struct Point {float x,y,w;};
struct Face {int a,b,c;uint8_t kind,shell;};
struct Camera {
    V eye;float focus,cx,cy;
    Point see(V p)const{const V q=p-eye;const float w=-1/std::min(q.z,-.05f);return{cx+q.x*focus*w,cy-q.y*focus*w,w};}
};
struct Scene {
    std::vector<Vertex> v;std::vector<Face> f;std::vector<Point> s;
    std::vector<int> id;std::vector<float> depth;
    std::vector<float> shade;int size=0;M light;V center;float scale=1;
};
void parallel(int rows,const std::function<void(int,int)>& f){
    const int n=std::clamp(int(std::thread::hardware_concurrency()),1,6);
    if(n==1||rows<32){f(0,rows);return;}
    // Small parts, because the middle of the picture is the most work.
    std::atomic<int> next{0};
    const int part=std::max(4,rows/(n*6));
    std::vector<std::thread> t;
    const auto work=[&]{for(;;){const int a=next.fetch_add(part);if(a>=rows)return;f(a,std::min(rows,a+part));}};
    for(int i=1;i<n;i++)t.emplace_back(work);
    work();
    for(auto& x:t)x.join();
}
template<class F> void raster(Point a,Point b,Point c,int w,int from,int to,F pixel){
    const float area=(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x);
    if(std::fabs(area)<1e-7f)return;
    const int x0=std::max(0,int(std::ceil(std::min({a.x,b.x,c.x})-.5f))),x1=std::min(w-1,int(std::floor(std::max({a.x,b.x,c.x})-.5f)));
    const int y0=std::max(from,int(std::ceil(std::min({a.y,b.y,c.y})-.5f))),y1=std::min(to-1,int(std::floor(std::max({a.y,b.y,c.y})-.5f)));
    const float k=1/area;
    for(int y=y0;y<=y1;y++)for(int x=x0;x<=x1;x++){
        const float px=x+.5f,py=y+.5f;
        const float u=((b.x-px)*(c.y-py)-(b.y-py)*(c.x-px))*k,v=((c.x-px)*(a.y-py)-(c.y-py)*(a.x-px))*k,t=1-u-v;
        if(u<-1e-6f||v<-1e-6f||t<-1e-6f)continue;
        pixel(x,y,u,v,t);
    }
}
const V KEY=unit({-.55f,.62f,.80f}),FILL=unit({.85f,.10f,.65f}),RIM=unit({.75f,.45f,-.75f}),RIM2=unit({-.85f,.25f,-.6f});
float shadow(const Scene& s,V p,V n){
    const V q=s.light*(p+n*.03f-s.center)*s.scale;
    const float x=(q.x+1)*.5f*s.size,y=(1-q.y)*.5f*s.size,z=q.z+.004f;
    float sum=0;int count=0;
    for(int j=-2;j<=2;j++)for(int i=-2;i<=2;i++){
        const int a=int(x+i*.9f),b=int(y+j*.9f);count++;
        if(a<0||b<0||a>=s.size||b>=s.size||s.shade[size_t(b)*s.size+a]<z)sum++;
    }
    return sum/count;
}
float gloss(V n,V v,V l,float rough){
    const V h=unit(v+l);const float a=rough*rough,d=clamp01(dot(n,h)),nl=clamp01(dot(n,l)),nv=std::max(.05f,dot(n,v));
    const float t=d*d*(a*a-1)+1,D=a*a/(3.14159f*t*t),k=(rough+1)*(rough+1)/8;
    const float G=(nl/(nl*(1-k)+k))*(nv/(nv*(1-k)+k)),F=.04f+.96f*std::pow(1-clamp01(dot(h,v)),5.f);
    return D*G*F/(4*std::max(.05f,nl*nv))*nl;
}
/// Eyebrow hairs, drawn along the bow of the brow. 0 is skin.
float brow(V p,float female){
    if(p.z<.9f)return 0;
    const float x=std::fabs(p.x),t=(x-.10f)/.44f;
    if(t<-.08f||t>1.05f)return 0;
    const float mid=7.405f+.085f*std::sin(clamp01(t)*2.2f)-.05f*t*t+female*.012f;
    const float half=mix(.044f,.010f,step(.35f,1.f,t))*mix(1.f,.70f,female);
    const float d=(p.y-mid)/half;
    if(std::fabs(d)>1.5f)return 0;
    const float strand=noise({(x*.75f-p.y*.6f*(1-t*.8f))*150,(p.y+x*.4f)*22,p.x>0?3.f:9.f});
    return step(1.35f,.35f,std::fabs(d))*step(-.08f,.08f,t)*step(1.05f,.8f,t)*step(.20f,.62f,strand+.18f);
}
/// The colour of the lips. The line between them is at the corner height.
float lips(V p){
    if(p.z<1.3f)return 0;
    const float x=std::fabs(p.x)/.272f;
    if(x>1.05f)return 0;
    const float c=6.606f,u=std::sqrt(std::max(0.f,1-x*x));
    const float up=.112f*std::pow(u,1.1f)-.016f*std::exp(-x*x*70),down=.118f*std::pow(u,.8f);
    const float e=p.y>c?(p.y-c)/std::max(.004f,up):(c-p.y)/std::max(.004f,down);
    return step(1.12f,.86f,e);
}
struct Surface {V color;V spec;};
V light(V n,V v,V albedo,float ao,float sh,float rough,float shine,bool skin){
    const float k=dot(n,KEY),f=dot(n,FILL),up=n.y*.5f+.5f;
    const V keyc{3.0f,2.72f,2.40f},fillc{.42f,.50f,.66f},rimc{1.5f,1.15f,.70f},rimd{.5f,.8f,1.2f};
    V d;
    if(skin){
        // Light travels in the skin, more of it red.
        const auto wrap=[](float c,float w){return clamp01((c+w)/((1+w)*(1+w)));};
        const V s{std::pow(sh,.55f),std::pow(sh,.85f),sh};
        d=V{wrap(k,.42f),wrap(k,.18f),wrap(k,.10f)}*keyc*s+V{wrap(f,.4f),wrap(f,.25f),wrap(f,.2f)}*fillc;
        const V a{std::pow(ao,.75f),ao,std::pow(ao,1.15f)};
        d=d+V{.30f,.29f,.31f}*mix(.55f,1.f,up)*a;
        d=d*mix(1.f,.35f+.65f*ao,.6f);
    }else{
        d=keyc*(clamp01(k)*sh)+fillc*clamp01(f)*ao+V{.30f,.29f,.31f}*(mix(.5f,1.f,up)*ao);
    }
    V c=albedo*d*.36f;
    const float edge=std::pow(1-clamp01(dot(n,v)),3.f);
    c=c+rimc*(clamp01(dot(n,RIM))*(.10f+edge*.6f)*ao*.35f)+rimd*(clamp01(dot(n,RIM2))*(.05f+edge*.5f)*ao*.30f);
    if(shine>0)c=c+keyc*(gloss(n,v,KEY,rough)*sh*shine)+fillc*(gloss(n,v,FILL,rough)*ao*shine);
    return c;
}
struct Eye {V center;float radius;V look,side,up;};
V paint(const Scene& s,const Face& f,float u,float v,float t,V eye,float female,const Eye* eyes,float& alpha){
    const Vertex &a=s.v[f.a],&b=s.v[f.b],&c=s.v[f.c];
    const V p=a.p*u+b.p*v+c.p*t,base=a.base*u+b.base*v+c.base*t;
    V n=unit(a.n*u+b.n*v+c.n*t);
    const V view=unit(eye-p);
    const float ao=a.ao*u+b.ao*v+c.ao*t;
    if(f.kind!=EYE&&dot(n,view)<0)n=unit(n-view*(1.02f*dot(n,view)));
    const float sh=shadow(s,p,n);
    alpha=1;
    const float suit=a.suit*u+b.suit*v+c.suit*t;
    switch(f.kind==SKIN&&suit>0?uint8_t(CLOTH):f.kind){
    case SKIN:{
        const V hd=base*34,fine=base*95;
        const float bump=.10f;
        const V g{noise(fine)-.5f,noise(fine+V{17,3,5})-.5f,noise(fine+V{5,31,9})-.5f};
        V albedo=mix(V{.62f,.385f,.275f},V{.68f,.44f,.335f},female);
        albedo=albedo*(.93f+.14f*noise(base*7))*(.965f+.07f*noise(hd));
        // Blood close to the surface: cheeks, nose, ears.
        const float x=std::fabs(base.x);
        const float cheek=std::exp(-((x-.46f)*(x-.46f)*14+(base.y-6.98f)*(base.y-6.98f)*16))*step(.7f,1.1f,base.z);
        const float nose=std::exp(-(x*x*40+(base.y-7.0f)*(base.y-7.0f)*30))*step(1.3f,1.6f,base.z);
        const float ear=step(.68f,.78f,x)*step(6.9f,7.0f,base.y)*step(7.7f,7.5f,base.y);
        albedo=mix(albedo,albedo*V{1.10f,.80f,.78f},clamp01(cheek*.55f+nose*.6f+ear*.6f));
        // Shaved beard and the skin under the hair.
        const float jaw=step(6.95f,6.70f,base.y)*step(5.95f,6.15f,base.y)*step(.35f,.7f,base.z)*(1-female);
        const float lip=lips(base);
        albedo=mix(albedo,V{.36f,.27f,.24f},jaw*(1-lip)*(.20f+.18f*grain(int(base.x*170),int(base.y*170),int(base.z*170))));
        const float hairy=base.y>6.6f?scalp(base):0;
        albedo=mix(albedo,V{.045f,.032f,.026f},clamp01(hairy*1.2f)*.92f);
        albedo=mix(albedo,mix(V{.50f,.235f,.195f},V{.56f,.17f,.17f},female),lip*.85f);
        const float br=brow(base,female);
        albedo=mix(albedo,V{.055f,.036f,.028f},br*.9f);
        // Eyelid edge.
        n=unit(n+g*(bump*(1-lip*.6f)));
        const float oil=step(.35f,.0f,x)*step(6.9f,7.3f,base.y)*step(1.f,1.2f,base.z);
        return light(n,view,albedo,ao,sh,mix(mix(.50f,.40f,oil),.34f,lip),(1-br)*mix(.75f,1.1f,std::max(oil,lip))*(1-hairy),true);
    }
    case CLOTH:{
        const float weave=noise({base.x*70,base.y*70,base.z*70});
        V albedo=V{.020f,.021f,.025f}*(.8f+.4f*weave);
        // A thin gold line, the colour of ARGUS, along the collar.
        const float trim=step(.105f,.092f,suit)*step(.040f,.052f,suit);
        const float seam=step(.012f,.006f,std::fabs(base.x))*step(.2f,.6f,base.z);
        albedo=mix(albedo,V{.55f,.36f,.12f},trim);
        albedo=albedo*(1-.6f*seam);
        const V g{noise(base*9)-.5f,noise(base*9+V{7,1,3})-.5f,noise(base*9+V{2,9,4})-.5f};
        n=unit(n+g*.16f);
        const V r=light(n,view,albedo,ao,sh,mix(.62f,.32f,trim),mix(.55f,1.4f,trim),false);
        // Cloth catches light at its edges.
        return r+V{.05f,.052f,.06f}*(std::pow(1-clamp01(dot(n,view)),3.f)*ao);
    }
    case TEETH:return light(n,view,{.60f,.56f,.49f},.62f,mix(sh,1.f,.25f),.25f,.6f,true)*mix(.16f,.95f,step(.72f,1.40f,base.z));
    case TONGUE:return light(n,view,{.42f,.15f,.14f},.5f,mix(sh,1.f,.2f),.40f,.5f,true)*mix(.10f,.75f,step(.72f,1.35f,base.z));
    case LASH:alpha=.42f;return{.012f,.010f,.010f};
    case EYE:{
        const Eye& e=eyes[f.shell];
        const V d=unit(p-e.center);
        const float x=dot(d,e.side),y=dot(d,e.up),z=dot(d,e.look),r=z>0?std::sqrt(x*x+y*y):2;
        const float iris=.395f,pupil=.155f;
        V albedo{.66f,.63f,.60f};
        albedo=mix(albedo,V{.60f,.40f,.36f},step(.55f,.98f,std::fabs(x))*.55f);
        if(r<iris+.03f){
            const float ang=std::atan2(y,x),fiber=noise({ang*9,r*7,1})*.6f+noise({ang*26,r*4,7})*.4f;
            V col=mix(V{.085f,.045f,.020f},V{.20f,.11f,.045f},fiber);
            col=mix(col,V{.26f,.15f,.06f},step(.26f,.17f,r)*.55f);
            col=col*mix(.22f,1.f,step(iris,iris-.075f,r));
            // Light that enters on one side leaves on the other.
            col=col*(1+.9f*clamp01(-(x*KEY.x+y*KEY.y)*2.2f));
            col=mix(col,V{.004f,.004f,.004f},step(pupil+.016f,pupil-.010f,r));
            albedo=mix(albedo,col,step(iris+.022f,iris-.012f,r));
        }
        // The upper lid throws a shadow on the eye.
        const float lid=mix(.32f,1.f,step(.62f,-.05f,y));
        V col=light(d,view,albedo,.85f*lid,mix(sh,1.f,.25f)*lid,.3f,0,true);
        const V wet=unit(mix(d,e.look,r<iris?.45f:0.f));
        const float glint=std::pow(clamp01(dot(unit(view+KEY),wet)),900.f)*9+std::pow(clamp01(dot(unit(view+FILL),wet)),500.f)*1.6f;
        return col+V{1,1,1}*(glint*lid);
    }
    case HAIR:{
        const float level=(f.shell+1.f)/SHELLS,grow=scalp(base);
        // Locks run from the crown to the front and to the sides.
        const V q=base-V{0,8.25f,.15f};
        const float ang=std::atan2(q.x,q.z),len=std::sqrt(q.x*q.x+q.z*q.z);
        const float bend=noise({ang*3.f,len*2.2f,2})*1.4f;
        const float strand=noise({ang*46+bend*3,len*2.4f+q.y*1.3f,5}),lock=noise({ang*11+bend,len*1.5f+q.y,1});
        const float keep=.35f*strand+.65f*lock;
        alpha=step(level*.72f-.02f,level*.72f+.10f,keep+.08f)*step(.10f,.55f,grow-level*.25f);
        if(alpha<=.01f)return{};
        const V along=unit(cross(n,V{std::cos(ang),0,-std::sin(ang)}));
        const float th=dot(along,unit(view+KEY)),tf=dot(along,unit(view+RIM));
        const V root{.010f,.0075f,.0065f},tip{.036f,.025f,.019f};
        const V albedo=mix(root,tip,level*(.4f+.6f*strand));
        const float inside=ao*mix(.45f,1.f,level);
        V col=albedo*(V{3.0f,2.72f,2.40f}*(clamp01(dot(n,KEY)*.8f+.2f)*sh)+V{.42f,.50f,.66f}*(clamp01(dot(n,FILL))*inside)+V{.34f,.34f,.38f}*inside)*.5f;
        col=col+V{.42f,.34f,.27f}*(std::pow(std::max(0.f,1-th*th),40.f)*.10f*sh*(.4f+strand)*level*clamp01(dot(n,KEY)+.3f));
        return col+V{.7f,.5f,.3f}*(std::pow(std::max(0.f,1-tf*tf),24.f)*.05f*level*clamp01(dot(n,RIM)+.2f));
    }}
    return{};
}
}
extern "C" int arg_avatar(const uint8_t* data,size_t size,uint8_t* out,int w,int h,const ArgusPose* pose){
    if(!data||!out||!pose||w<16||h<16||w>4096||h>4096)return -1;
    static std::once_flag once;static Model o;
    std::call_once(once,[&]{o=load(data,size);});
    if(!o.ok)return -2;
    // The workers must see the scene of this thread.
    static thread_local Scene scene;Scene& s=scene;
    const float g=clamp01(pose->female);
    // Bones.
    std::vector<M> rot(ARGUS_BONES);std::vector<V> move(ARGUS_BONES),rest(ARGUS_BONES);
    for(int i=0;i<ARGUS_BONES;i++){
        const auto& b=o.bones[i];
        rest[i]=mix(b.head[0],b.head[1],g);
        const M r=turn(pose->turn[i]);
        if(b.parent<0){rot[i]=r;move[i]=rest[i];}
        else{rot[i]=rot[b.parent]*r;move[i]=rot[b.parent]*(rest[i]-rest[b.parent])+move[b.parent];}
    }
    // Expressions, then cloth, then bones.
    std::vector<V> p(o.n);
    for(int i=0;i<o.n;i++)p[i]=mix(o.male[i],o.female[i],g);
    for(int k=0;k<ARGUS_SHAPES;k++){
        const float a=pose->shape[k];
        if(std::fabs(a)<.002f)continue;
        const auto& q=o.shapes[k];
        for(size_t i=0;i<q.at.size();i++){auto& v=p[q.at[i]];const float e=a/16384.f;v.x+=q.d[i*3]*e;v.y+=q.d[i*3+1]*e;v.z+=q.d[i*3+2]*e;}
    }
    const auto normals=[&](const std::vector<V>& q,std::vector<V>& n){
        n.assign(o.n,V{});
        for(int t=0;t<o.m;t++){const auto* k=&o.tri[t*3];const V c=cross(q[k[1]]-q[k[0]],q[k[2]]-q[k[0]]);for(int j=0;j<3;j++)n[k[j]]=n[k[j]]+c;}
        for(auto& v:n)v=unit(v);
    };
    static thread_local std::vector<V> n;
    normals(p,n);
    for(int i=0;i<o.n;i++)if(o.suit[i]>0)p[i]=p[i]+n[i]*(.040f*step(0,.05f,o.suit[i]));
    for(int i=0;i<o.n;i++){
        V a{};
        for(int j=0;j<4;j++){const int b=o.bone[i*4+j];const float e=o.weight[i*4+j]/255.f;if(e>0)a=a+(rot[b]*(p[i]-rest[b])+move[b])*e;}
        p[i]=a;
    }
    normals(p,n);
    s.v.resize(o.n);
    for(int i=0;i<o.n;i++)s.v[i]={p[i],n[i],o.base[i],o.ao[i]/255.f,o.suit[i]};
    s.f.clear();
    for(int t=0;t<o.m;t++){
        const auto* k=&o.tri[t*3];
        s.f.push_back({k[0],k[1],k[2],std::max({o.kind[k[0]],o.kind[k[1]],o.kind[k[2]]}),0});
    }
    // Eyes. Their surface is drawn from the direction in which they look.
    Eye eyes[2];
    for(int e=0;e<2;e++){
        const auto *a=o.eye[e*2],*b=o.eye[e*2+1];
        const V c=mix(V{a[0],a[1],a[2]},V{b[0],b[1],b[2]},g);
        const float r=mix(a[3],b[3],g)*.985f;
        const M& hr=rot[7];
        eyes[e].center=hr*(c-rest[7])+move[7];eyes[e].radius=r;
        const float gz[3]={-pose->gaze[1],pose->gaze[0]+(e?.035f:-.035f),0};
        const M look=hr*turn(gz);
        eyes[e].look=look*V{0,0,1};eyes[e].side=look*V{1,0,0};eyes[e].up=look*V{0,1,0};
        const int A=26,B=16,first=int(s.v.size());
        for(int j=0;j<=B;j++)for(int i=0;i<=A;i++){
            const float y=float(j)/B*1.75f,x=float(i)/A*6.283185f;
            const V d=hr*V{std::sin(y)*std::cos(x),std::sin(y)*std::sin(x),std::cos(y)};
            s.v.push_back({eyes[e].center+d*r,d,c,1,-1});
        }
        for(int j=0;j<B;j++)for(int i=0;i<A;i++){
            const int q=first+j*(A+1)+i;
            s.f.push_back({q,q+A+1,q+1,EYE,uint8_t(e)});s.f.push_back({q+1,q+A+1,q+A+2,EYE,uint8_t(e)});
        }
    }
    const size_t solid=s.f.size();
    // Hair is made of thin layers around the head.
    const int layers=pose->quality>0?SHELLS:5;
    const float height=mix(.17f,.16f,g);
    for(int l=0;l<layers;l++){
        const float level=(l+1.f)/layers;const int first=int(s.v.size());
        for(int i=0;i<o.n;i++){
            if(o.scalp[i]<=0){s.v.push_back(s.v[i]);continue;}
            const V b=o.base[i];const float top=step(7.6f,8.2f,b.y);
            Vertex v=s.v[i];
            v.p=v.p+(v.n+rot[7]*V{0,mix(.25f,.05f,g)*top,mix(.30f,-.55f,g)*top})*(height*level*o.scalp[i]*mix(.35f,1.f,top));
            v.ao=std::max(v.ao,.55f);
            s.v.push_back(v);
        }
        const uint8_t shell=uint8_t(std::min(SHELLS-1,int(level*SHELLS)-1));
        for(size_t t=0;t<o.hair.size();t+=3)s.f.push_back({first+o.hair[t],first+o.hair[t+1],first+o.hair[t+2],HAIR,shell});
    }
    // Shadow map of the main light.
    s.size=pose->quality>0?640:384;s.light={unit(cross({0,1,0},KEY)),{},KEY};s.light.b=cross(KEY,s.light.a);
    s.center=move[7]+V{0,-1.2f,.3f};s.scale=1/3.6f;
    s.shade.assign(size_t(s.size)*s.size,-9);
    for(size_t i=0;i<solid;i++){
        const auto& f=s.f[i];if(f.kind==EYE||f.kind==LASH)continue;
        Point q[3];const int k[3]={f.a,f.b,f.c};
        for(int j=0;j<3;j++){const V a=s.light*(s.v[k[j]].p-s.center)*s.scale;q[j]={(a.x+1)*.5f*s.size,(1-a.y)*.5f*s.size,a.z};}
        raster(q[0],q[1],q[2],s.size,0,s.size,[&](int x,int y,float u,float v,float t){auto& d=s.shade[size_t(y)*s.size+x];d=std::max(d,q[0].w*u+q[1].w*v+q[2].w*t);});
    }
    // Camera. It follows the place of the head, not its movement.
    const int k=pose->quality>0?2:1,W=w*k,H=h*k;
    const V head=rest[7];
    Camera cam;
    cam.eye={0,head.y+pose->frame[1],head.z+pose->frame[2]};
    cam.focus=H*pose->frame[0];cam.cx=W*.5f+W*pose->frame[3];cam.cy=H*.5f;
    s.s.resize(s.v.size());
    for(size_t i=0;i<s.v.size();i++)s.s[i]=cam.see(s.v[i].p);
    s.id.assign(size_t(W)*H,-1);s.depth.assign(size_t(W)*H,0);
    std::vector<float> weight(size_t(W)*H*2);
    parallel(H,[&](int from,int to){
        for(size_t i=0;i<solid;i++){
            const auto& f=s.f[i];if(f.kind==LASH)continue;
            const Point a=s.s[f.a],b=s.s[f.b],c=s.s[f.c];
            if(f.kind!=TEETH&&f.kind!=TONGUE&&(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x)>0)continue;
            raster(a,b,c,W,from,to,[&](int x,int y,float u,float v,float t){
                const size_t q=size_t(y)*W+x;const float z=a.w*u+b.w*v+c.w*t;
                if(z>s.depth[q]){s.depth[q]=z;s.id[q]=int(i);weight[q*2]=u*a.w/z;weight[q*2+1]=v*b.w/z;}
            });
        }
    });
    // Hair first, from the outer layer inwards, so what it hides costs nothing.
    std::vector<float> image(size_t(W)*H*4);
    parallel(H,[&](int from,int to){
        const auto layer=[&](size_t first,size_t last,int only){
            for(size_t i=first;i<last;i++){
                const auto& f=s.f[i];if(f.kind!=only)continue;
                const Point a=s.s[f.a],b=s.s[f.b],c=s.s[f.c];
                if(only==HAIR&&(b.x-a.x)*(c.y-a.y)-(b.y-a.y)*(c.x-a.x)>0)continue;
                raster(a,b,c,W,from,to,[&](int x,int y,float u,float v,float t){
                    const size_t q=size_t(y)*W+x;const float z=a.w*u+b.w*v+c.w*t;
                    float* o=&image[q*4];
                    if(o[3]>.97f||z<s.depth[q]*.9995f)return;
                    float al;u*=a.w/z;v*=b.w/z;
                    const V col=paint(s,f,u,v,1-u-v,cam.eye,g,eyes,al);
                    const float k=al*(1-o[3]);
                    o[0]+=col.x*k;o[1]+=col.y*k;o[2]+=col.z*k;o[3]+=k;
                });
            }
        };
        const size_t each=o.hair.size()/3;
        for(int l=layers;l-->0;)layer(solid+each*l,solid+each*(l+1),HAIR);
        layer(0,solid,LASH);
    });
    // Skin and cloth. The points of one picture dot share the same colour,
    // except where another surface begins.
    parallel(h,[&](int from,int to){
        for(int y=from;y<to;y++)for(int x=0;x<w;x++){
            V got[4];int id[4],n=0;
            for(int j=0;j<k;j++)for(int i=0;i<k;i++){
                const size_t q=size_t(y*k+j)*W+x*k+i;
                float* o=&image[q*4];const int f=s.id[q];
                if(f<0||o[3]>.97f)continue;
                int at=-1;
                for(int e=0;e<n&&at<0;e++){
                    const Face &a=s.f[f],&b=s.f[size_t(s.id[id[e]])];
                    if(a.kind==b.kind&&std::fabs(s.depth[q]-s.depth[id[e]])<s.depth[q]*.004f&&(a.kind!=SKIN||(s.v[a.a].suit>0)==(s.v[b.a].suit>0)))at=e;
                }
                if(at<0){float al;at=n++;id[at]=int(q);got[at]=paint(s,s.f[f],weight[q*2],weight[q*2+1],1-weight[q*2]-weight[q*2+1],cam.eye,g,eyes,al);}
                const float k=1-o[3];
                o[0]+=got[at].x*k;o[1]+=got[at].y*k;o[2]+=got[at].z*k;o[3]=1;
            }
        }
    });
    const auto tone=[](float v){v=std::max(0.f,v);v=(v*(2.51f*v+.03f))/(v*(2.43f*v+.59f)+.14f);v=clamp01(v);return v<=.0031308f?v*12.92f:1.055f*std::pow(v,1/2.4f)-.055f;};
    parallel(h,[&](int from,int to){
        for(int y=from;y<to;y++)for(int x=0;x<w;x++){
            float r=0,gg=0,b=0,a=0;
            for(int j=0;j<k;j++)for(int i=0;i<k;i++){
                const float* o=&image[(size_t(y*k+j)*W+x*k+i)*4];
                if(o[3]<=0)continue;
                r+=tone(o[0]/o[3])*o[3];gg+=tone(o[1]/o[3])*o[3];b+=tone(o[2]/o[3])*o[3];a+=o[3];
            }
            const float e=255.f/(k*k);
            uint8_t* d=out+(size_t(y)*w+x)*4;
            d[0]=uint8_t(b*e+.5f);d[1]=uint8_t(gg*e+.5f);d[2]=uint8_t(r*e+.5f);d[3]=uint8_t(a*e+.5f);
        }
    });
    return 0;
}
