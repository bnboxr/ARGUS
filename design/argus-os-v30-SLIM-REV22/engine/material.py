#!/usr/bin/env python3
"""Original Obsidian material generator. All geometry generated, no borrowed theme art.
Frames have explicit tile extents and stretch hints; strokes are inset to avoid seams.
"""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont, ImageOps, ImageFilter
import math, json, io
from slim_surface import backdrop, sheet, bake, polygon, font
from argus_brand import stamp, word_stamp
ROOT=Path(__file__).resolve().parents[1]; A=ROOT/'assets'
NAME='ObsidianForge30'; ID='obsidian-forge-30'
def put(path, text):
    p=A/path;p.parent.mkdir(parents=True,exist_ok=True);p.write_text(text);return p

def gray(v): return '#'+f'{max(0,min(255,round(v))):02x}'*3

def rect(x,y,w,h,fill,opacity=1):return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" fill="{fill}" opacity="{opacity}"/>'
def path(d, fill='none', stroke='none', sw=1):return f'<path d="{d}" fill="{fill}" stroke="{stroke}" stroke-width="{sw}" stroke-linejoin="round" stroke-linecap="butt"/>'
def gradient(id,colors,horiz=False):
    return f'<linearGradient id="{id}" x1="0" y1="0" x2="{1 if horiz else 0}" y2="{0 if horiz else 1}">'+''.join(f'<stop offset="{p}%" stop-color="{gray(v)}"/>' for p,v in colors)+'</linearGradient>'
class Atlas:
    def __init__(self): self.parts=[];self.defs=[];self.y=0;self.ids=set()
    def group(self,id,w,h,art):
        assert id not in self.ids,id;self.ids.add(id)
        # An invisible rect anchors exact bounds without painting a stray alpha pixel.
        self.parts.append(f'<g id="{id}" transform="translate(0,{self.y})">'+rect(0,0,w,h,'#000000',0)+art+'</g>');self.y+=h+4
    def hint(self,id,w=1,h=1):self.group(id,w,h,rect(0,0,w,h,'#ffffff'))
    def render(self):return f'<svg xmlns="http://www.w3.org/2000/svg" width="320" height="{self.y}" viewBox="0 0 320 {self.y}"><defs>'+''.join(self.defs)+'</defs>'+''.join(self.parts)+'</svg>\n'

def frame(a,prefix='',c=9,t=10,b=10,edge=95,base=16,transparent=False,title=False,notch=False,alpha=1.0,mask=False):
    """One material, nine slices. Alpha on substrate only; strokes remain legible.
    Uniform horizontal fills at slice boundaries avoid visible stripes even if a renderer tiles a border.
    """
    n=lambda x:prefix+'-'+x if prefix else x
    key='g'+str(a.y); W=256; H=24
    k=min(c-1,t-1,b-1,18);k=max(1,k)
    e=gray(edge);side=gray(edge*.66);bot=gray(edge*.77)
    body=gray(base)
    def fillpath(d,fill):return f'<path d="{d}" fill="{fill}" fill-opacity="{alpha}"/>'
    def substrate(x,y,w,h,fill):return rect(x,y,w,h,fill,alpha)
    # Reflections on a single horizontal line, not a tiled vertical texture.
    a.defs.append(gradient(key+'glint',[(0,edge),(100,edge)],True))
    # A true mask uses opaque black throughout the intended shape, no ornamental edge.
    paths={'topleft':f'M{k} 0H{c}V{t}H0V{k}Z','topright':f'M0 0H{c-k}L{c} {k}V{t}H0Z','bottomleft':f'M0 0H{c}V{b}H{k}L0 {b-k}Z','bottomright':f'M0 0H{c}V{b-k}L{c-k} {b}H0Z'}
    if mask:
        for label,w,h in [('topleft',c,t),('top',W,t),('topright',c,t),('left',c,H),('center',W,H),('right',c,H),('bottomleft',c,b),('bottom',W,b),('bottomright',c,b)]:
            art=path(paths[label],'#000000') if label in paths else rect(0,0,w,h,'#000000')
            a.group(n(label),w,h,art)
        a.hint(n('hint-stretch-borders'));return
    tl=fillpath(paths['topleft'],body)+path(f'M.65 {k}L{k} .65H{c}',stroke=e,sw=.9)+rect(0,k,1,t-k,side)
    tr=fillpath(paths['topright'],body)+path(f'M0 .65H{c-k}L{c-.65} {k}',stroke=e,sw=.9)+rect(c-1,k,1,t-k,side)
    # Avoid center notches repeated by FrameSvg tiling. Fixed corner facets are never stretched.
    top=substrate(0,0,W,t,body)+rect(0,0,W,1,'url(#'+key+'glint)')
    a.group(n('topleft'),c,t,tl);a.group(n('top'),W,t,top);a.group(n('topright'),c,t,tr)
    # A transparent client is not painted over by the decoration.
    sidealpha=0 if transparent else alpha
    a.group(n('left'),c,H,rect(0,0,1,H,side)+rect(1,0,c-1,H,gray(base),sidealpha))
    a.group(n('center'),W,H,rect(0,0,W,H,gray(base),sidealpha))
    a.group(n('right'),c,H,rect(c-1,0,1,H,side)+rect(0,0,c-1,H,gray(base),sidealpha))
    bl=fillpath(paths['bottomleft'],gray(base))+path(f'M.65 0V{b-k}L{k} {b-.65}H{c}',stroke=bot,sw=.9)
    br=fillpath(paths['bottomright'],gray(base))+path(f'M0 {b-.65}H{c-k}L{c-.65} {b-k}V0',stroke=bot,sw=.9)
    a.group(n('bottomleft'),c,b,bl);a.group(n('bottom'),W,b,substrate(0,0,W,b,gray(base))+rect(0,b-1,W,1,'url(#'+key+'glint)'));a.group(n('bottomright'),c,b,br)
    a.hint(n('hint-stretch-borders'))

def decorations():
    a=Atlas();a.hint('hint-stretch-borders')
    frame(a,'decoration',c=12,t=30,b=10,edge=145,base=6,transparent=True,title=True,alpha=.55)
    frame(a,'decoration-inactive',c=12,t=30,b=10,edge=83,base=6,transparent=True,title=True,alpha=.55)
    frame(a,'decoration-opaque',c=12,t=30,b=10,edge=145,base=6,transparent=True)
    frame(a,'decoration-opaque-inactive',c=12,t=30,b=10,edge=83,base=6,transparent=True)
    frame(a,'mask',c=12,t=30,b=10,mask=True)
    a.group('decoration-maximized-center',64,30,rect(0,0,64,30,'#060606',.55))
    a.group('decoration-maximized-inactive-center',64,30,rect(0,0,64,30,'#060606',.55))
    a.group('decoration-maximized-opaque-center',64,30,rect(0,0,64,30,'#060606'))
    a.group('decoration-maximized-opaque-inactive-center',64,30,rect(0,0,64,30,'#060606'))
    put(f'aurorae/{NAME}/decoration.svg',a.render())
    put(f'aurorae/{NAME}/{NAME}rc','''[General]
TitleAlignment=Left
TitleVerticalAlignment=Center
ActiveTextColor=224,224,224,255
InactiveTextColor=148,148,148,255
UseTextShadow=false
Shadow=false
Animation=100

[Layout]
BorderLeft=2
BorderRight=2
BorderBottom=2
TitleEdgeTop=4
TitleEdgeBottom=3
TitleEdgeLeft=14
TitleEdgeRight=12
TitleBorderLeft=4
TitleBorderRight=5
TitleHeight=20
ButtonWidth=22
ButtonHeight=16
ButtonSpacing=3
ButtonMarginTop=0
PaddingLeft=0
PaddingRight=0
PaddingTop=0
PaddingBottom=0
''')
    put(f'aurorae/{NAME}/metadata.desktop',f'[Desktop Entry]\nName=ARGUS SLIM 30 / Fine Metal\nComment=Original generated monochrome chrome\nX-KDE-PluginInfo-Name={NAME}\nX-KDE-PluginInfo-Version=30.0\nX-KDE-PluginInfo-Author=ARGUS OS\n')
    marks={'minimize':'M7 12H17','maximize':'M7 6H17V16H7Z','restore':'M9 5H18V14M6 8H15V17H6Z','close':'M7 6L17 16M17 6L7 16','alldesktops':'M7 7H17V17H7Z','help':'M8 9Q8 5 12 5Q17 5 16 10L12 13M12 16v1','keepabove':'M6 14L12 8L18 14','keepbelow':'M6 8L12 14L18 8','shade':'M7 10H17M7 14H17','appmenu':'M7 6H17M7 11H17M7 16H17'}
    for name,d in marks.items():
        a=Atlas()
        for state,v in [('active',218),('inactive',145),('hover',250),('pressed',200),('hover-inactive',220),('pressed-inactive',160),('deactivated',90),('deactivated-inactive',75)]:
            art=''
            if 'hover' in state or 'pressed' in state:art=path('M4 2H20L23 5V17L20 20H4L1 17V5Z','#252525','#555555',.7)
            art+=path(d,stroke=gray(v),sw=1.15)
            a.group(state+'-center',24,22,art)
        put(f'aurorae/{NAME}/{name}.svg',a.render())

def plasma():
    base=f'plasma/{ID}/'
    put(base+'metadata.json',json.dumps({'KPlugin':{'Id':ID,'Name':'ARGUS SLIM 30','Version':'30.0','Description':'Original graphite material','Authors':[{'Name':'ARGUS OS'}]}},indent=2))
    put(base+'plasmarc','[Settings]\nFallbackTheme=breeze-dark\n[ContrastEffect]\nenabled=false\n')
    put(base+'colors',(A/'color-schemes'/f'{NAME}.colors').read_text())
    for f,edge,body,opacity in [('widgets/panel-background.svg',135,6,.55),('dialogs/background.svg',115,6,.55),('widgets/background.svg',105,6,.55),('widgets/tooltip.svg',100,8,.96)]:
        for variant in ('','translucent/','opaque/','solid/') if f!='widgets/background.svg' else ('',):
            a=Atlas();alpha=1.0 if variant in ('opaque/','solid/') else opacity
            panel='panel-' in f
            c=12 if panel else 9; t=12 if panel else 10
            frame(a,c=c,t=t,b=t,edge=edge,base=body,alpha=alpha)
            if panel:
                frame(a,'floating',c=c,t=t,b=t,edge=edge,base=body,alpha=alpha)
                frame(a,'floating-mask',c=c,t=t,b=t,mask=True)
                for d in ['top','bottom','left','right']:a.hint('floating-hint-'+d+'-margin',3,3)
            frame(a,'mask',c=c,t=t,b=t,mask=True)
            for d in ['top','bottom','left','right']:a.hint('hint-'+d+'-margin',5,5)
            put(base+variant+f,a.render())
    a=Atlas()
    for p,v,body in [('normal',72,23),('pressed',125,26),('hover',130,25),('focus',155,23),('toolbutton-hover',100,23),('toolbutton-pressed',125,23),('toolbutton-focus',145,23)]:
        frame(a,p,c=5,t=5,b=5,edge=v,base=body)
        for d in ['top','bottom','left','right']:a.hint(p+'-hint-'+d+'-margin',4,4)
    put(base+'widgets/button.svg',a.render())
    a=Atlas()
    for p,v,body in [('normal',35,13),('hover',90,23),('focus',112,30),('minimized',45,14),('attention',160,35),('progress',70,26)]:
        frame(a,p,c=4,t=4,b=4,edge=v,base=body)
    put(base+'widgets/tasks.svg',a.render())

def kvantum():
    import re
    p=A/'kvantum'/NAME/f'{NAME}.kvconfig'; s=p.read_text()
    s=s.replace('frame.top=8','frame.top=4').replace('frame.bottom=8','frame.bottom=4').replace('frame.left=8','frame.left=4').replace('frame.right=8','frame.right=4').replace('animate_states=true','animate_states=false').replace('layout_margin=5','layout_margin=4').replace('layout_spacing=4','layout_spacing=5').replace('text.margin.top=3','text.margin.top=2').replace('text.margin.bottom=3','text.margin.bottom=2').replace('button.color=#242424','button.color=#191919')
    s=s.replace('translucent_windows=false','translucent_windows=true').replace('blurring=false','blurring=true').replace('popup_blurring=false','popup_blurring=true').replace('blur_translucent=false','blur_translucent=true').replace('transparent_dolphin_view=false','transparent_dolphin_view=true')
    if 'reduce_window_opacity=' not in s:s=s.replace('translucent_windows=true','translucent_windows=true\nreduce_window_opacity=45\nreduce_menu_opacity=45\nopaque=argus-glass,obsidian-argus,konsole,org.kde.konsole,systemsettings,kscreenlocker_greet,sddm-greeter,sddm-greeter-qt6')
    s=re.sub(r"^reduce_window_opacity=\d+", "reduce_window_opacity=45", s, flags=re.M)
    s=re.sub(r"^reduce_menu_opacity=\d+", "reduce_menu_opacity=45", s, flags=re.M)
    s=s.replace("window.color=#111111","window.color=#060606").replace("base.color=#0b0b0b","base.color=#060606")
    p.write_text(s)
    # Original fine widget art; distinct interiors and borders, thinner than V24.
    import re
    parts=sorted(set(re.findall(r'^frame.element=([\w-]+)',s,re.M))|set(re.findall(r'^interior.element=([\w-]+)',s,re.M)))
    a=Atlas()
    for part in parts:
        for state in ('normal','focused','pressed','toggled','disabled'):
            base={'normal':23,'focused':27,'pressed':17,'toggled':29,'disabled':16}[state];edge={'normal':65,'focused':145,'pressed':115,'toggled':95,'disabled':39}[state]
            if part in ('window','menu','common','tabframe','group','dock'):base=6;edge=43
            if part=='itemview':base={'normal':11,'focused':29,'pressed':25,'toggled':39,'disabled':10}[state];edge=37 if state=='normal' else 85
            if part in ('toolbar','menubar','header','tabbarframe'):base=6;edge=40
            if part in ('scrollbarslider','slidercursor'):base=52;edge=85
            if part in ('slider','scrollbar','splitter'):base=12;edge=35
            if part in ('lineedit','combo'):base=12
            if part in ('flatbutton','tbutton','menuitem','menubaritem') and state=='normal':base=15;edge=15
            # Kvantum frame and interior are separate; frame center is ignored.
            key=f'{part}-{state}'; frame(a,key,c=4,t=4,b=4,edge=edge,base=base)
            art=rect(0,0,32,20,gray(base))
            if part in ('flatbutton','tbutton','menuitem','menubaritem') and state=='normal':art=rect(0,0,32,20,'#111111',0)
            if part in ('checkbox','radio'):
                art=path('M3 3H13L16 6V14L13 17H3L0 14V6Z','#141414','#8c8c8c',.8) if part=='checkbox' else '<circle cx="8" cy="10" r="7" fill="#141414" stroke="#8c8c8c"/>'
                if state=='toggled':art+=path('M3 10L7 14L13 6',stroke='#dddddd',sw=1.6) if part=='checkbox' else '<circle cx="8" cy="10" r="3" fill="#dddddd"/>'
                a.group(key,16,20,art)
            else:a.group(key,32,20,art)
    for prefix in ['arrow','arrow-down']:
        for state in ('normal','focused','pressed','toggled','disabled'):
            a.group(prefix+'-'+state,12,12,path('M2 4L6 8L10 4',stroke='#bbbbbb',sw=1.1))
    put(f'kvantum/{NAME}/{NAME}.svg',a.render())

def tabs():
    p=A/'konsole';p.mkdir(exist_ok=True)
    # Sliced PNG tabs use alpha and no cyan; antialias from 3x render.
    for state,v,edge in [('active',6,177),('idle',6,66),('hover',12,121)]:
        w,h=220,40;S=3;im=Image.new('RGBA',(w*S,h*S));mask=Image.new('L',im.size);d=ImageDraw.Draw(mask)
        pts=[(1,39),(14,7),(20,3),(w-20,3),(w-14,7),(w-1,39)]
        pts=[(x*S,y*S) for x,y in pts];d.polygon(pts,fill=255)
        body=Image.new('RGBA',im.size);b=ImageDraw.Draw(body)
        for y in range(h*S):
            g=v;b.line((0,y,w*S,y),fill=(g,g,g,140))
        im.paste(body,(0,0),mask);d=ImageDraw.Draw(im);d.line(pts,fill=(edge,edge,edge,255),width=S,joint='curve')
        im.resize((w,h),Image.Resampling.LANCZOS).save(p/f'tab-{state}.png')
    colors='[General]\nDescription=ARGUS SLIM 30 / Smoked Glass\nOpacity=0.55\nBlur=true\nWallpaper=\n\n'
    for name,v in [('Background',6),('BackgroundIntense',6),('BackgroundFaint',6),('Foreground',215),('ForegroundIntense',245),('ForegroundFaint',143)]+[(f'Color{i}{suffix}',value) for i,v in enumerate([16,171,190,204,163,184,193,222]) for suffix,value in [('',v),('Intense',min(247,v+25)),('Faint',max(12,v-30))]]:colors+=f'[{name}]\nColor={v},{v},{v}\n\n'
    put(f'konsole/{NAME}.colorscheme',colors)
    put(f'konsole/{NAME}.profile',f'[General]\nName=ARGUS SLIM 30\nParent=FALLBACK/\nTerminalMargin=8\nLocalTabTitleFormat=%d : %n\n\n[Appearance]\nColorScheme={NAME}\nFont=Monospace,11,-1,5,50,0,0,0,0,0\n\n[Scrolling]\nScrollBarPosition=2\n')
    put('konsole/tabs.css.in','''QTabWidget::tab-bar { alignment: left; }
QTabBar { background: transparent; qproperty-drawBase: 0; qproperty-expanding: 0; }
QTabBar::tab { color:#bdbdbd; height:20px; min-width:110px; max-width:245px; padding:0px 4px; margin:0px; border-style:solid; border-color:transparent; border-width:3px 22px 1px 22px; background:transparent; border-image:url("{idle}") 3 22 1 22 stretch stretch; }
QTabBar::tab:selected { color:#efefef; border-image:url("{active}") 3 22 1 22 stretch stretch; }
QTabBar::tab:hover:!selected { color:#e1e1e1; border-image:url("{hover}") 3 22 1 22 stretch stretch; }
QTabWidget::pane { border:0px; background:transparent; }
QTabBar::close-button { width:13px; height:13px; subcontrol-position:right; }
QTabWidget QToolButton { border:0; padding:5px; background:transparent; color:#dddddd; }
QTabWidget QToolButton:hover { background:#262626; }
''')

def landscape():
    import shutil
    p=A/'wallpaper';p.mkdir(exist_ok=True)
    source=ROOT/'engine/velvet/static.png'
    shutil.copy2(source,p/(ID+'.png'))
    shutil.copy2(source,A/'lock'/'obsidian-lock-wallpaper.png')

def boot_tracks():
    import shutil
    p=A/'plymouth'/ID; s=A/'sddm'/ID
    shutil.copy2(ROOT/'engine/velvet/static.png',s/'background.png')
    Image.open(s/'background.png').filter(ImageFilter.GaussianBlur(12)).save(s/'background-frost.png')
    shutil.copy2(ROOT/'engine/velvet/boot-base.png',p/'background.png')
    from particle_boot import generate
    generate(p)

if __name__=='__main__':
    # Do not regenerate existing application interiors; REV8 only updates the exterior and backdrop.
    decorations()
    from velvet_shell import apply
    apply(A/'aurorae'/NAME)
    landscape();boot_tracks();print('Generated ARGUS REV8 chrome and Velvet assets')
