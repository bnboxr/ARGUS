"""Static adapter of ARGUS SLIM: one sheet, 1 px edge, one optical beam.
Used for offline boot assets. All values are grayscale; no fake live controls.
"""
from PIL import Image, ImageDraw, ImageFont, ImageOps, ImageFilter
import numpy as np
from pathlib import Path
import random
from argus_brand import stamp, word_stamp

RGB=6
OPACITY=.55
CUT=18
EDGE=1
HEADER=30

def polygon(x,y,w,h,c=CUT):
    c=min(c,w//2,h//2)
    return [(x+c,y),(x+w-1-c,y),(x+w-1,y+c),(x+w-1,y+h-1-c),(x+w-1-c,y+h-1),(x+c,y+h-1),(x,y+h-1-c),(x,y+c)]

def font(size,bold=False):
    p=Path('/usr/share/fonts/truetype/dejavu')/('DejaVuSansMono-Bold.ttf' if bold else 'DejaVuSansMono.ttf')
    return ImageFont.truetype(str(p),size) if p.exists() else ImageFont.load_default()

def backdrop(source, size=(1920,1080)):
    im=ImageOps.fit(ImageOps.grayscale(Image.open(source)),size,Image.Resampling.LANCZOS)
    return Image.blend(im,Image.new('L',size,RGB),.18).convert('RGB')

def sheet(w,h,label, status='', transparent=True, engrave=True):
    """Return a standalone ARGB pane with constant substrate alpha and sparse highlights."""
    pts=polygon(0,0,w,h)
    mask=Image.new('L',(w,h)); ImageDraw.Draw(mask).polygon(pts,fill=255)
    im=Image.new('RGBA',(w,h),(RGB,RGB,RGB,round(255*OPACITY)))
    im.putalpha(mask.point(lambda v: round(v*OPACITY)))
    # Match the broad low-alpha specular beam of the C++ terminal.
    yy,xx=np.ogrid[:h,:w]; t=.7*xx/max(1,w-1)+.3*yy/max(1,h-1)
    shine=np.interp(t,[0,.50,.65,.73,.79,.85,1],[0,0,0,15,6,0,0]).astype('uint8')
    rgba=np.zeros((h,w,4),dtype='uint8');rgba[:,:,:3]=255;rgba[:,:,3]=np.minimum(shine,np.asarray(mask))
    im.alpha_composite(Image.fromarray(rgba,'RGBA'))
    # Sparse scratches in two localized groups, as in ARGUS.
    rng=random.Random(0xA2675); detail=Image.new('RGBA',(w,h)); d=ImageDraw.Draw(detail)
    for i in range(45):
        right=i<28; x=((.86 if right else .10)+(rng.random()-.5)*.11)*w
        y=((.62 if right else .78)+(rng.random()-.5)*.16)*h
        length=(.002+rng.random()**2*.025)*w
        d.line((x,y,x+length,y-length*(.6+rng.random()*.9)),fill=(255,255,255,8+i%12),width=1)
    im.alpha_composite(detail); d=ImageDraw.Draw(im,'RGBA')
    d.line(pts+[pts[0]],fill=(170,170,170,235),width=EDGE)
    # Same compact tab, terminal glyph and two diagonal bars. Labels are contextual.
    f=font(16,True); tf=font(12); tabw=160 if label=='ARGUS' else max(124, int(d.textlength(label,font=f))+55)
    tab=polygon(12,9,tabw,HEADER,7)
    d.line(tab+[tab[0]],fill=(225,225,225,175),width=1)
    stamp(im,19,12,23)
    for x in (40,46):d.line((x,29,x+6,19),fill=(232,232,232,245),width=2)
    if label=='ARGUS': word_stamp(im,61,18,86)
    else: d.text((61,24),label,font=f,anchor='lm',fill=(232,232,232,245))
    end=w-22
    if status:
        d.text((end,24),status,font=tf,anchor='rm',fill=(205,205,205,255));end-=int(d.textlength(status,font=tf))+16
    if end>tabw+65:
        d.line((tabw+20,24,end-38,24),fill=(170,170,170,145),width=1)
        for j in range(3):x=end-30+j*10;d.line((x,28,x+7,20),fill=(225,225,225,145),width=1)
    if engrave:
        for j in range(3):x=w-53+j*10;d.line((x,h-7,x+7,h-12),fill=(225,225,225,115),width=1)
    # Ensure details don't introduce pixels outside the actual chamfered sheet.
    im.putalpha(Image.fromarray(np.minimum(np.asarray(im.getchannel('A')),np.asarray(mask))))
    return im

def bake(bg,pane,xy,blur=16):
    """Simulate glass without a compositor by blurring ONLY the covered scene."""
    bg=bg.convert('RGBA'); x,y=xy; w,h=pane.size
    m=Image.new('L',pane.size);ImageDraw.Draw(m).polygon(polygon(0,0,w,h),fill=255)
    blurred=bg.filter(ImageFilter.GaussianBlur(blur)).crop((x,y,x+w,y+h))
    bg.paste(blurred,(x,y),m);bg.alpha_composite(pane,(x,y));return bg
