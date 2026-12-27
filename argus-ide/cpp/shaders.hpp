#pragma once
static const char* rectVS=R"GLSL(#version 330
uniform vec4 rect; uniform vec2 design;
out vec2 p;
void main(){vec2 uv=vec2(gl_VertexID&1,gl_VertexID>>1); p=rect.xy+uv*rect.zw;gl_Position=vec4(p.x/design.x*2.-1.,1.-p.y/design.y*2.,0,1);}
)GLSL";
static const char* glassFS=R"GLSL(#version 330
in vec2 p;
out vec4 outColor;
uniform vec4 bounds;uniform vec4 light;uniform vec2 design,pointer;uniform float radius,phase,aa,pressed;uniform int kind,wave;
float bell(float x){return exp2(-1.442695*x*x);}
float silk(float dist,float width){float x=dist/width;return .57*bell(x)+.28*bell((x+.38)*3.1)+.15*bell((x+.51)*9.);}
void main(){
 vec2 size=bounds.zw,q=p-bounds.xy;vec2 uv=clamp(q/size,0.,1.),g=p/design;
 vec2 d=abs(q-size*.5)-(size*.5-radius);float sd=length(max(d,0.))+min(max(d.x,d.y),0.)-radius;
 float cover=1.-smoothstep(-aa,aa,sd);if(cover<=0.)discard;
 bool editor=kind==4, header=kind==6, rail=size.x<90., dock=size.y<260.&&!header;
 float t=phase,x=g.x,y=g.y;float s=sin(uv.y*3.14159265);
 float l=editor?.033:(header?.072:(rail?.084:dock?.064:.081));
 l+=(editor?.043:.052)*bell(uv.y/.20);l+=(editor?.013:.021)*bell((1.-uv.y)/.26);l+=(editor?.009:.016)*bell((uv.x-.91+.26*uv.y)/.44);
 // The same analytic glass ribbon as the native CPU surface. The rim
 // redirects the underlying field, keeping text in the clear overlay.
 vec2 bevel=min(vec2(18.),size*.18);
 vec2 m=exp(-q/bevel)-exp((q-size)/bevel);
 vec2 field=(p+bevel*.63*m)/design;
 float focus=.50+.14*sin(t*.72),v=field.x-focus;
 float ribbon=.485+.056*cos(t*.4)+.062*(.55*sin(7.7*v+t*.73)-.95*sin(3.43*v+.22*t)+.64*sin(15.91*v-t*.61)+.38*m.x*sin(6.*field.x+t));
 float split=.0235*sin(5.41*v-.83+.62*sin(t*.57));
 float yy=field.y-ribbon;
 float body=.25*bell(yy/.080)+.31*bell(yy/.036)+.52*bell(yy/.014)+.84*bell(yy/.004);
 body+=.65*silk(abs(yy)-abs(split),.015)+.4*bell((abs(yy)-abs(split))/.002);
 float opacity=editor?.088:header?.06:.152;float fade=.04+.96*bell(v/.225);
 float gain=wave==1?0.:(wave==2?2.45:1.);l+=gain*opacity*body*fade;
 l+=gain*.022*bell((.92*x+y-1.01-.18*sin(phase*.6))/.24);
 if(!editor)l+=.009*cos(uv.x*2.35+uv.y*1.35+.64*phase);
 float ax=light.w+.17*phase;
 float crest=.49+.369*sin(ax*.84+1.04);float footing=.5+.36*cos(ax*.79+.53);
 float left=.5+.423*sin(ax+1.9),right=.5+.42*cos(ax*1.14);
 float xt=(uv.x-crest)*min(size.x,850.),xb=(uv.x-footing)*min(size.x,850.);
 float yl=(uv.y-left)*min(size.y,850.),yr=(uv.y-right)*min(size.y,850.);
 float px=max(0.,-sd);float edge=1.-smoothstep(.0,.91+aa,abs(sd+.42));
 float shine=bell(xt/51.)*bell(q.y/16.)+.76*bell(xb/59.)*bell((size.y-q.y)/14.);
 if(!rail&&!header){shine+=.78*bell(yl/61.)*bell(q.x/13.)+.73*bell(yr/57.)*bell((size.x-q.x)/14.);}
 float strength=rail?.58:header?.84:1.04;float glint=shine*strength*(.80+.20*sin(1.38*ax));
 float rim=(header?.107:.194)+.064*(1.-s)+.029*cos(ax+uv.x*3.8);
 l+=edge*rim+glint*(.87*edge+.32*bell(px/3.3)+.135*bell(px/11.));
 l+=.042*bell((px-2.2)/2.8)+.026*bell(px/11.)+.027*bell((uv.x-.4)/.26)*bell(q.y/5.);
 if(all(greaterThanEqual(pointer,bounds.xy))&&all(lessThanEqual(pointer,bounds.xy+size))){vec2 delta=(p-pointer)/vec2(128.,105.);l+=(.011+.20*edge)*exp2(-dot(delta,delta));}
 outColor=vec4(vec3(clamp(l,0.,1.)),cover);
}
)GLSL";
static const char* finalVS=R"GLSL(#version 330
out vec2 uv;void main(){uv=vec2(gl_VertexID&1,gl_VertexID>>1);gl_Position=vec4(uv*2.-1.,0,1);}
)GLSL";
static const char* finalFS=R"GLSL(#version 330
in vec2 uv;out vec4 outColor;uniform sampler2D materialTex;uniform sampler2D vectorTex;
void main(){vec3 c=texture(materialTex,uv).rgb;vec4 v=texture(vectorTex,vec2(uv.x,1.-uv.y));c=c*(1.-v.a)+v.rgb;uvec2 p=uvec2(gl_FragCoord.xy);uint h=p.x*0x9e3779b9u^p.y*0x85ebca6bu;h^=h>>16;h*=0x7feb352du;h^=h>>15;float n=float(h&65535u)/65536.-.5;outColor=vec4(clamp(c+vec3(n/255.),0.,1.),1.);}
)GLSL";
