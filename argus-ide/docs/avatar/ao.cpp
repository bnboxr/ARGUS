// Adauga ocluzia ambientala pe varf (o singura data, la pregatirea modelului).
#include <cstdio>
#include <cstdint>
#include <cmath>
#include <vector>
#include <thread>
#include <algorithm>
struct V{float x,y,z;};
static V sub(V a,V b){return{a.x-b.x,a.y-b.y,a.z-b.z};}
static V cr(V a,V b){return{a.y*b.z-a.z*b.y,a.z*b.x-a.x*b.z,a.x*b.y-a.y*b.x};}
static float dot(V a,V b){return a.x*b.x+a.y*b.y+a.z*b.z;}
int main(int,char**a){
    FILE*f=fopen(a[1],"rb");std::vector<uint8_t>d(1<<22);d.resize(fread(d.data(),1,d.size(),f));fclose(f);
    uint32_t*h=(uint32_t*)(d.data()+8);int n=h[0],m=h[1];
    auto*p=(int16_t*)(d.data()+28);auto*mat=d.data()+28+n*18+n*8;auto*t=(uint16_t*)(mat+n);
    std::vector<V>v(n),nn(n,{0,0,0});for(int i=0;i<n;i++)v[i]={p[i*3]/2048.f,p[i*3+1]/2048.f,p[i*3+2]/2048.f};
    for(int i=0;i<m;i++){V c=cr(sub(v[t[i*3+1]],v[t[i*3]]),sub(v[t[i*3+2]],v[t[i*3]]));for(int k=0;k<3;k++){V&o=nn[t[i*3+k]];o={o.x+c.x,o.y+c.y,o.z+c.z};}}
    const float C=.35f,M=1.6f;const int X=40,Y=30,Z=20;std::vector<std::vector<int>>g(X*Y*Z);auto cell=[&](float q,float lo,int s){return std::clamp(int((q-lo)/C),0,s-1);};
    for(int i=0;i<m;i++){V lo=v[t[i*3]],hi=lo;for(int k=1;k<3;k++){V q=v[t[i*3+k]];lo={std::min(lo.x,q.x),std::min(lo.y,q.y),std::min(lo.z,q.z)};hi={std::max(hi.x,q.x),std::max(hi.y,q.y),std::max(hi.z,q.z)};}
        for(int z=cell(lo.z,-2,Z);z<=cell(hi.z,-2,Z);z++)for(int y=cell(lo.y,0,Y);y<=cell(hi.y,0,Y);y++)for(int x=cell(lo.x,-7,X);x<=cell(hi.x,-7,X);x++)g[(z*Y+y)*X+x].push_back(i);}
    std::vector<uint8_t>ao(n);auto job=[&](int k){for(int i=k;i<n;i+=4){V N=nn[i];float l=std::sqrt(dot(N,N))+1e-9f;N={N.x/l,N.y/l,N.z/l};float open=0,all=0;
        for(int s=0;s<192;s++){float z=1-2*(s+.5f)/192,r=std::sqrt(1-z*z),q=s*2.39996f;V d{r*std::cos(q),z,r*std::sin(q)};float w=dot(d,N);if(w<.05f)continue;all+=w;bool hit=false;V o{v[i].x+N.x*.012f,v[i].y+N.y*.012f,v[i].z+N.z*.012f};int last=-1;
            for(float e=0;e<M&&!hit;e+=C*.45f){int c=(cell(o.z+d.z*e,-2,Z)*Y+cell(o.y+d.y*e,0,Y))*X+cell(o.x+d.x*e,-7,X);if(c==last)continue;last=c;for(int j:g[c]){if(mat[t[j*3]]==3)continue;V A=v[t[j*3]],e1=sub(v[t[j*3+1]],A),e2=sub(v[t[j*3+2]],A),P=cr(d,e2);float D=dot(e1,P);if(std::fabs(D)<1e-9f)continue;V T=sub(o,A);float u=dot(T,P)/D;if(u<0||u>1)continue;V Q=cr(T,e1);float w2=dot(d,Q)/D;if(w2<0||u+w2>1)continue;float tt=dot(e2,Q)/D;if(tt>.004f&&tt<M){hit=true;break;}}}
            if(!hit)open+=w;}
        ao[i]=uint8_t(255*open/std::max(all,1e-6f));}};
    std::vector<std::thread>th;for(int k=0;k<4;k++)th.emplace_back(job,k);for(auto&x:th)x.join();
    f=fopen(a[2],"wb");fwrite(d.data(),1,28+n*27,f);fwrite(ao.data(),1,n,f);fwrite(d.data()+28+n*27,1,d.size()-28-n*27,f);fclose(f);}
