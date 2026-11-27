"""Build real GRUB theme resources, not a screenshot. Geometry follows the approved EMBER reference.
All menu rows, selection and icons are rendered by GRUB at runtime.
"""
from pathlib import Path
import math, sys
import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageFilter
import cairosvg, io
ROOT=Path(__file__).resolve().parents[1]; G=ROOT/'grub/obsidian-os-v30-GRUB-SLIM/grub/obsidian-black-grub-30'; A=ROOT/'assets'; W,H=1648,928
FONT='/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf'

def path(x,y,w,h,c):return [(x+c,y),(x+w-c,y),(x+w,y+c),(x+w,y+h-c),(x+w-c,y+h),(x+c,y+h),(x,y+h-c),(x,y+c),(x+c,y)]
def text(im,xy,s,size,col,anchor=None): ImageDraw.Draw(im).text(xy,s,font=ImageFont.truetype(FONT,size),fill=col,anchor=anchor)
def lineglow(im,pts,hotspots,base=(125,56,16),width=1):
    # Soft optical falloff around actual polygon, with two white-hot reflections.
    mask=Image.new('L',im.size);ImageDraw.Draw(mask).line(pts,fill=255,width=width,joint='curve')
    y,x=np.ogrid[:im.height,:im.width];power=np.zeros((im.height,im.width),np.float32)
    for xx,yy,sx,sy in hotspots:power=np.maximum(power,np.exp(-((x-xx)/sx)**2-((y-yy)/sy)**2))
    for r,amp,c in [(40,16.0,(255,69,0)),(18,10.0,(255,94,0)),(6,4.2,(255,134,20)),(2,1.5,(255,197,120)),(0,1,(255,239,207))]:
        m=np.asarray(mask.filter(ImageFilter.GaussianBlur(r)),dtype=np.float32); a=np.clip(m*power*amp,0,255).astype('uint8');l=Image.new('RGBA',im.size,c);l.putalpha(Image.fromarray(a));im.alpha_composite(l)
    # base contour + colored gradient, then hot core
    m=np.asarray(mask,dtype=np.float32); l=Image.new('RGBA',im.size,base);l.putalpha(Image.fromarray((m*.8).astype('uint8')));im.alpha_composite(l)
    l=Image.new('RGBA',im.size,(255,230,191));l.putalpha(Image.fromarray(np.uint8(np.clip(m*power,0,255))));im.alpha_composite(l)

def mark(size):return Image.open(io.BytesIO(cairosvg.svg2png(url=str(A/'sddm/obsidian-forge-30/argus-a.svg'),output_width=size,output_height=size))).convert('RGBA')
def spaced(im,xy,s,size,spacing,color):
    x,y=xy;f=ImageFont.truetype(FONT,size);d=ImageDraw.Draw(im)
    for c in s:d.text((x,y),c,font=f,fill=color);x+=f.getlength(c)+spacing

def background():
    im=Image.open(A/'wallpaper/obsidian-forge-30.png').convert('RGBA').resize((W,H),Image.Resampling.LANCZOS).filter(ImageFilter.MedianFilter(5))
    # Clean velvet, without previously baked labels or selection.
    o=Image.new('RGBA',im.size);d=ImageDraw.Draw(o);d.polygon(path(138,140,1374,650,43),fill=(9,7,6,140));im.alpha_composite(o)
    lineglow(im,path(138,140,1374,650,43),[(408,140,165,110),(1160,790,155,110),(138,197,48,90),(1512,730,48,80)],(90,58,43),2)
    inner=[(177,208),(209,174),(591,174),(655,235),(1452,235),(1479,257),(1479,723),(1443,760),(212,760),(177,729),(177,208)]
    o=Image.new('RGBA',im.size);d=ImageDraw.Draw(o);d.polygon(inner,fill=(9,7,6,86));d.polygon([(177,208),(209,174),(591,174),(655,235),(177,242)],fill=(38,19,9,110));im.alpha_composite(o)
    lineglow(im,inner,[(355,174,150,50),(1200,760,200,60)],(174,80,16),1)
    d=ImageDraw.Draw(im);d.line((177,242,655,235),fill=(164,66,8),width=1);d.line((210,697,1447,697),fill=(136,61,12),width=1)
    im.alpha_composite(mark(66),(217,178));spaced(im,(295,194),'ARGUS',24,6,'#f2e6dc')
    for j in range(10):d.line((466+j*11,219,486+j*11,199),fill='#c65d13',width=1)
    spaced(im,(1205,191),'GRUB BOOT MENU',18,2,'#e7ddd3');text(im,(1428,191),'//',22,'#ff7900')
    spaced(im,(229,713),'ARGUS',17,2,'#e3d9d0');text(im,(303,712),'//',19,'#ff7900');text(im,(340,712),'boot sequence ready',18,'#a89a8e')
    for j in range(6):d.line((1352+j*12,729,1366+j*12,717),fill='#ff7900',width=2)
    rgb=np.array(im.convert('RGB').resize((1920,1080),Image.Resampling.LANCZOS));rgb[:,:,1]=np.minimum(rgb[:,:,0],rgb[:,:,1]);rgb[:,:,2]=np.minimum(rgb[:,:,1],rgb[:,:,2]);Image.fromarray(rgb).save(G/'background.png')

def nine(im,prefix,x,y):
    w,h=im.size;boxes={'nw':(0,0,x,y),'n':(x,0,x+1,y),'ne':(x+1,0,w,y),'w':(0,y,x,y+1),'c':(x,y,x+1,y+1),'e':(x+1,y,w,y+1),'sw':(0,y+1,x,h),'s':(x,y+1,x+1,h),'se':(x+1,y+1,w,h)}
    for k,b in boxes.items():im.crop(b).save(G/f'{prefix}_{k}.png')
def slice_box(prefix,active=False,console=False):
    x,y=(24,24) if console else (12,10);w,h=2*x+1,2*y+1;s=4
    im=Image.new('RGBA',(w*s,h*s));d=ImageDraw.Draw(im);pts=path(1*s,1*s,(w-2)*s,(h-2)*s,(10 if console else 6)*s)
    d.polygon(pts,fill=(10,8,7,249) if console else ((67,24,4,158) if active else (12,10,9,185)))
    if active or console:
        for lw,alpha in [(7,28),(4,55),(2,135)]:d.line(pts,fill=(255,90,0,alpha),width=lw*s,joint='curve')
    d.line(pts,fill=(255,145,28,255) if active or console else (125,59,13,210),width=s,joint='curve')
    im=im.resize((w,h),Image.Resampling.LANCZOS)
    if active:
        # Nine-slice edges stretch cleanly; a warm translucent center and
        # vertical lighting on corner slices give the row a raised glass look.
        im.putpixel((x,y),(67,24,4,158))
        for xx in range(6,w-6):
            for yy in (2,h-3):
                if im.getpixel((xx,yy))[3]>0:im.putpixel((xx,yy),(255,186,95,245))
    nine(im,prefix,x,y)

def wave(w,h):
    im=Image.new('RGBA',(w,h));d=ImageDraw.Draw(im)
    for r in range(13):
        pts=[]
        for x in range(0,w,4):
            u=x/(w-1);y=h-12-r*3.0-(15+r*1.3)*(math.sin(u*10+r*.2)+.4*math.sin(u*21))*(.4+.6*u)
            pts.append((x,y));
            if x%12==0:d.ellipse((x-.6,y-.6,x+.6,y+.6),fill=(255,123,16,70+r*6))
        d.line(pts,fill=(255,106,0,18+r*7),width=1)
    return im

def build():
    background();slice_box('item');slice_box('select',True);slice_box('console',console=True)
    icons=G/'icons';icons.mkdir(exist_ok=True)
    for n in ('kali','linux','gnu-linux','gnu','os'):mark(32).save(icons/f'{n}.png')
    # Distinct firmware/recovery icons when actual GRUB menu classes supply them.
    for n in ('uefi','efi','firmware','recovery'):
        im=Image.new('RGBA',(96,96));d=ImageDraw.Draw(im);c='#ff982f';d.ellipse((25,25,71,71),outline=c,width=5);d.ellipse((39,39,57,57),outline=c,width=4)
        for k in range(8):
            a=k*math.pi/4;d.line((48+23*math.cos(a),48+23*math.sin(a),48+33*math.cos(a),48+33*math.sin(a)),fill=c,width=7)
        im.resize((32,32),Image.Resampling.LANCZOS).save(icons/f'{n}.png')
    wave(1366,128).save(A/'sddm/obsidian-forge-30/ember-wave.png')
    p=A/'plymouth/obsidian-forge-30';base=Image.open(A/'wallpaper/obsidian-forge-30.png').convert('RGBA');base.alpha_composite(wave(1920,160),(0,920));base.convert('RGB').save(p/'background.png')

def stitch(prefix,w,h):
    p={k:Image.open(G/f'{prefix}_{k}.png').convert('RGBA') for k in ('nw','n','ne','w','c','e','sw','s','se')};x,y=p['nw'].size;out=Image.new('RGBA',(w,h))
    for k,xx,yy,ww,hh in [('nw',0,0,x,y),('n',x,0,w-2*x,y),('ne',w-x,0,x,y),('w',0,y,x,h-2*y),('c',x,y,w-2*x,h-2*y),('e',w-x,y,x,h-2*y),('sw',0,h-y,x,y),('s',x,h-y,w-2*x,y),('se',w-x,h-y,x,y)]:out.alpha_composite(p[k].resize((ww,hh),Image.Resampling.NEAREST),(xx,yy))
    return out

def preview(dest,w=1366,h=768):
    im=Image.open(G/'background.png').convert('RGBA').resize((w,h),Image.Resampling.LANCZOS);x=int(w*.24);y=int(h*.33);ww=int(w*.52)
    # Preview names are examples only; no entries are written into grub.cfg.
    for i,(title,ico) in enumerate([('ARGUS OS (default)','kali'),('Advanced options for Kali GNU/Linux','linux'),('System setup (UEFI)','uefi')]):
        yy=y+i*51;im.alpha_composite(stitch('select' if i==0 else 'item',ww,42),(x,yy));im.alpha_composite(Image.open(G/f'icons/{ico}.png').resize((25,25)),(x+14,yy+8));text(im,(x+55,yy+10),title,17,'#f4e3d1' if i==0 else '#e0d5ca')
    im.convert('RGB').save(dest)
if __name__=='__main__':build();preview(ROOT/'previews/EMBER-grub.png')
