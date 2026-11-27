#!/usr/bin/env python3
"""Obsidian GRUB V30: deterministic grayscale material compositor + 9-slice export.
Static GRUB cannot execute Python or Canvas at boot: this program pre-renders it.
"""
from __future__ import annotations
import argparse
import math
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont, ImageFilter
import numpy as np
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[3]/"engine"))
from slim_surface import backdrop, sheet, bake
from argus_brand import stamp, word_stamp
from orbit_edge import static_grub

BASE = Path(__file__).resolve().parents[1]
THEME = BASE / 'grub' / 'obsidian-black-grub-30'
SOURCE = BASE / 'generator' / 'velvet-source.png'
W, H = 1920, 1080
RES = Image.Resampling.LANCZOS

def fnt(n:int, bold:bool=False):
    candidates= [
       '/usr/share/fonts/truetype/dejavu/DejaVuSans'+('-Bold' if bold else '')+'.ttf',
       '/usr/share/fonts/truetype/liberation2/LiberationSans-'+('Bold' if bold else 'Regular')+'.ttf',
    ]
    for path in candidates:
        if Path(path).is_file(): return ImageFont.truetype(path, n)
    return ImageFont.load_default()

def polygon(img, xy, fill, outline=None, width=1):
    d=ImageDraw.Draw(img,'RGBA')
    d.polygon(xy,fill=fill)
    if outline:d.line([*xy,xy[0]], fill=outline,width=width,joint='curve')

def shape(x,y,w,h,cut=18):
    return [(x+cut,y),(x+w-cut,y),(x+w,y+cut),
            (x+w,y+h-cut),(x+w-cut,y+h),(x+cut,y+h),
            (x,y+h-cut),(x,y+cut)]

def mask_poly(xy):
    m=Image.new('L',(W,H),0);ImageDraw.Draw(m).polygon(xy,fill=255);return m

def grayscale_bg(src):
    im=Image.open(src).convert('RGB')
    # cover, preserving composition and center mountain.
    s=max(W/im.width,H/im.height)
    im=im.resize((math.ceil(im.width*s),math.ceil(im.height*s)), RES)
    im=im.crop(((im.width-W)//2,(im.height-H)//2,(im.width+W)//2,(im.height+H)//2))
    a=np.array(im,dtype=np.float32)
    luma=(a[...,0]*.2126+a[...,1]*.7152+a[...,2]*.0722)
    yy,xx=np.mgrid[0:H,0:W].astype('float32')
    # All channels are equal, no cyan/blue. Gentle edge vignette.
    vignette= 1-0.26*((xx-W/2)/(W/2))**2 -0.12*((yy-H/2)/(H/2))**2
    # Background top/center slightly darker for legibility.
    gray=np.clip(luma * 0.73 * vignette - 4, 0,255).astype('uint8')
    return Image.merge('RGB',[Image.fromarray(gray)]*3).convert('RGBA')

def metal_panel(bg,x,y,w,h,cut=24,opacity=235):
    xy=shape(x,y,w,h,cut)
    m=mask_poly(xy)
    # Shadow outside frame, no repeated border assets.
    shadow=Image.new('RGBA',(W,H),(0,0,0,0))
    sd=ImageDraw.Draw(shadow,'RGBA');sd.polygon(shape(x+2,y+13,w,h,cut),fill=(0,0,0,178))
    bg.alpha_composite(shadow.filter(ImageFilter.GaussianBlur(22)))
    # Vertical smoked-glass gradient with faint material highlights.
    yy=np.linspace(0,1,h,dtype=np.float32)[:,None]
    val=np.clip(10 + 12*(1-yy)**2 + 3*np.sin(yy*np.pi),0,255)
    a=np.zeros((h,w,4),dtype=np.uint8)
    a[:,:,:3]=np.clip(val,0,255).astype('uint8')[:,:,None]
    a[:,:,3]=np.clip(opacity -yy*20,0,255).astype('uint8')
    pane=Image.new('RGBA',(W,H),(0,0,0,0))
    pane.paste(Image.fromarray(a), (x,y))
    clipped=Image.new('RGBA',(W,H),(0,0,0,0))
    clipped.paste(pane,(0,0),m)
    bg.alpha_composite(clipped)
    d=ImageDraw.Draw(bg,'RGBA')
    # Chamfer metal tracings: high contrast but restrained.
    d.line([*xy,xy[0]],fill=(140,140,140,225),width=2,joint='curve')
    d.line([(x+cut+2,y+2),(x+w-cut-2,y+2)],fill=(216,216,216,190),width=1)
    d.line([(x+2,y+cut+2),(x+2,y+h-cut-2)],fill=(98,98,98,160),width=1)
    d.line([(x+cut+3,y+h-3),(x+w-cut-3,y+h-3)],fill=(166,166,166,120),width=1)
    # Bright machined corners.
    d.line([(x+1,y+cut),(x+cut,y+1),(x+cut+100,y+1)],fill=(230,230,230,112),width=1)
    d.line([(x+w-cut-100,y+1),(x+w-cut,y+1),(x+w-1,y+cut)],fill=(230,230,230,102),width=1)
    return bg

def draw_logo(d, cx, cy, size):
    # faceted octagonal, center diamond; no image sprite required.
    a=size//2
    pts=[(cx,cy-a),(cx+a,cy),(cx,cy+a),(cx-a,cy)]
    d.polygon(pts, fill=(17,17,17,255))
    d.line([*pts,pts[0]],fill=(188,188,188,240),width=1)
    b=a//2
    d.line([(cx,cy-b),(cx+b,cy),(cx,cy+b),(cx-b,cy),(cx,cy-b)],fill=(85,85,85,255),width=1)
    d.line([(cx-a+4,cy),(cx,cy-a+4)],fill=(230,230,230,185),width=1)

def background():
    im=Image.open(SOURCE).convert("RGB").resize((W,H),RES)
    stamp(im,32,32,42)
    word_stamp(im,84,44,152)
    px,py,pw,ph=442,388,1036,486
    im=bake(im,sheet(pw,ph,'ARGUS','GRUB / BOOT'),(px,py))
    d=ImageDraw.Draw(im,'RGBA')
    d.text((px+65,py+97),'SELECT OPERATING SYSTEM',font=fnt(16),fill=(210,210,210,255))
    d.text((px+65,py+ph-63),'ENTER / BOOT     E / EDIT     C / CONSOLE',font=fnt(13),fill=(176,176,176,255))
    im=static_grub(im,px,py,pw,ph)
    # grayscale assert
    rgb=im.convert('RGB');a=np.asarray(rgb)
    assert np.array_equal(a[:,:,0],a[:,:,1]) and np.array_equal(a[:,:,1],a[:,:,2])
    THEME.mkdir(parents=True,exist_ok=True)
    rgb.save(THEME/'background.png',optimize=True)
    return rgb

def selection(width=520,height=34):
    # Unique bevel image. Slice at 12px corners / top and bottom 10px.
    a=np.zeros((height,width,4),dtype=np.uint8)
    yy=np.arange(height,dtype=np.float32)
    for y in range(height):
        v=232
        a[y,:,:3]=int(v);a[y,:,3]=14
    im=Image.fromarray(a,'RGBA')
    m=Image.new('L',(width,height),0)
    d=ImageDraw.Draw(m)
    chamfer=7
    d.polygon(shape(0,0,width-1,height-1,chamfer),fill=255)
    im.putalpha(m.point(lambda v: round(v*14/255)))
    d=ImageDraw.Draw(im,'RGBA')
    d.line([(chamfer,0),(width-chamfer-1,0)],fill=(226,226,226,230),width=1)
    d.line([(chamfer,1),(0,chamfer)],fill=(210,210,210,225),width=1)
    d.line([(width-chamfer-1,1),(width-1,chamfer)],fill=(210,210,210,225),width=1)
    d.line([(0,chamfer),(0,height-chamfer-1)],fill=(139,139,139,235),width=1)
    d.line([(width-1,chamfer),(width-1,height-chamfer-1)],fill=(139,139,139,235),width=1)
    d.line([(chamfer,height-1),(width-chamfer-1,height-1)],fill=(155,155,155,196),width=1)
    d.line([(0,height-chamfer-1),(chamfer,height-1)],fill=(143,143,143,230),width=1)
    d.line([(width-1,height-chamfer-1),(width-chamfer-1,height-1)],fill=(143,143,143,230),width=1)
    # light accent on top edge only; no blue/cyan
    cuts=[0,12,width-12,width]
    r=[0,10,height-10,height]
    xs={'w':(0,12),'c':(12,width-12),'e':(width-12,width)}
    ys={'n':(0,10),'c':(10,height-10),'s':(height-10,height)}
    for n,(y0,y1) in ys.items():
      for e,(x0,x1) in xs.items():
        name={'n':'n','c':'','s':'s'}[n]+{'w':'w','c':'','e':'e'}[e]
        if not name:name='c'
        # 1-pixel stretchable middle pixels: no repeating artifacts
        crop=im.crop((x0,y0,x1,y1))
        if e=='c':crop=crop.crop((0,0,1,crop.height))
        if n=='c':crop=crop.crop((0,0,crop.width,1))
        crop.save(THEME/f'select_{name}.png')
    return im

def theme_file():
    # All vertical coordinates are percentage, viewport centered.
    txt='''# ARGUS OS / V30 / GRUB2
# Only visuals. Does not alter boot entries, passwords or kernel arguments.
title-text: ""
desktop-color: "#050505"
desktop-image: "background.png"
desktop-image-scale-method: "stretch"
terminal-font: "Unifont Regular 16"
terminal-border: "0"
+ boot_menu {
 left = 31%
 top = 50%
 width = 38%
 height = 24%
 item_font = "Unifont Regular 16"
 selected_item_font = "Unifont Regular 16"
 item_color = "#bcbcbc"
 selected_item_color = "#ffffff"
 item_height = 34
 item_padding = 9
 item_spacing = 7
 icon_width = 0
 icon_height = 0
 scrollbar = false
 selected_item_pixmap_style = "select_*.png"
}
+ label {
 id = "__timeout__"
 left = 38%
 top = 78%
 width = 24%
 height = 26
 align = "center"
 color = "#bcbcbc"
 font = "Unifont Regular 16"
 text = "Booting in %d seconds"
}
'''
    (THEME/'theme.txt').write_text(txt, encoding='utf-8')

def preview(base,sel):
    # Simulation only. Real GRUB menu text comes from boot configuration.
    out=base.convert('RGBA')
    d=ImageDraw.Draw(out,'RGBA')
    x=int(W*.31); y=int(H*.50)
    names=['Kali GNU/Linux','Advanced options for Kali GNU/Linux','Firmware settings']
    for i,name in enumerate(names):
        yy=y+i*41
        if i==0:
            # Stretch 9-slice using the same pieces as GRUB
            from PIL import Image
            pieces={}
            for v in ['nw','n','ne','w','c','e','sw','s','se']:
                pieces[v]=Image.open(THEME/f'select_{v}.png').convert('RGBA')
            wide=int(W*.38)
            target=Image.new('RGBA',(wide,34),(0,0,0,0))
            for v in ['nw','n','ne','w','c','e','sw','s','se']:
                p=pieces[v]
                corner_left=12;corner_top=10
                if 'w' in v: x0=0;tw=12
                elif 'e' in v: x0=wide-12;tw=12
                else:x0=12;tw=wide-24
                if 'n' in v:y0=0;th=10
                elif 's' in v:y0=34-10;th=10
                else:y0=10;th=14
                target.alpha_composite(p.resize((tw,th),RES),(x0,y0))
            out.alpha_composite(target,(x,yy))
        d=ImageDraw.Draw(out,'RGBA')
        d.text((x+14,yy+6),name,font=fnt(18),fill=(238,238,238,255) if i==0 else (184,184,184,255))
    d.text((W//2-114,int(H*.78)),'Booting in 5 seconds',font=fnt(16),fill=(185,185,185,255))
    # Small watermark to ensure preview isn't mistaken for screenshot.
    d.text((50,H-52),'PREVIEW RENDERED BY PYTHON  /  NOT A GRUB SCREENSHOT',font=fnt(15),fill=(170,170,170,255))
    out.convert('RGB').save(BASE/'GRUB-PREVIEW.png',optimize=True)

def main():
    p=argparse.ArgumentParser();p.add_argument('--only-preview',action='store_true');a=p.parse_args()
    if not SOURCE.exists():raise SystemExit('Missing Velvet source '+str(SOURCE))
    base=background(); sel=selection();theme_file();preview(base,sel)
    print('Generated',THEME,'and', BASE/'GRUB-PREVIEW.png')

if __name__=='__main__': main()
