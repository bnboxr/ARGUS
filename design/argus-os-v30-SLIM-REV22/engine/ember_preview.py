"""Offline rendering of REV17 chrome from real asset SVGs, wallpaper and BOXCUT geometry.
Not a Qt/KWin screenshot; telemetry numbers are example values only.
"""
from pathlib import Path
import io, math, sys
from PIL import Image,ImageDraw,ImageFont
import numpy as np
import cairosvg
from orbit_edge import fields
R=Path(__file__).resolve().parents[1]
A=R/'assets'; W,H=1366,768
im=Image.open(A/'wallpaper/obsidian-forge-30.png').convert('RGBA').resize((W,H),Image.Resampling.LANCZOS)
F='/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf'; B='/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf'
def txt(x,y,s,size=13,fill='#d9d9d9',bold=False):
 ImageDraw.Draw(im).text((x,y),s,font=ImageFont.truetype(B if bold else F,size),fill=fill)
def asset(path,x,y,w,h):
 data=cairosvg.svg2png(url=str(path),output_width=w,output_height=h); im.alpha_composite(Image.open(io.BytesIO(data)).convert('RGBA'),(x,y))
def frame(x,y,w,h,c,alpha=140,phase=.10,active=True):
 d,a=fields(w,h,c);m=np.clip(d+.65,0,1);base=Image.new('RGBA',(w,h),(6,6,6));base.putalpha(Image.fromarray(np.uint8(m*alpha)));im.alpha_composite(base,(x,y))
 dist=np.maximum(0,d); delta=np.abs((a-phase+.25)% .5-.25);v=np.exp(-delta*delta/.0028)*(1 if active else .32)
 # Same three orbit widths as terminal/src/glass.cpp; image renderer uses gaussian coverage.
 for rgb,width,strength in [((255,90,0),12.5,.24),((255,90,0),4,.55),((255,177,70),1,1)]:
  opacity=np.clip(np.exp(-.5*(dist/max(.4,width/2))**2)*v*strength*m,0,1)
  layer=Image.new('RGBA',(w,h),rgb);layer.putalpha(Image.fromarray(np.uint8(opacity*255)));im.alpha_composite(layer,(x,y))
 edge=Image.new('RGBA',(w,h),(210,89,0));edge.putalpha(Image.fromarray(np.uint8(np.clip(np.exp(-dist**2/.75)*m*(145 if active else 65),0,255))));im.alpha_composite(edge,(x,y))
 # hot glint over the resting border
 hot=Image.new('RGBA',(w,h),(255,170,64));hot.putalpha(Image.fromarray(np.uint8(np.clip(np.exp(-dist**2/1.2)*m*v*220,0,255))));im.alpha_composite(hot,(x,y))
def small(x,y,w,h,c=7,active=False):
 p=[(x+c,y),(x+w-c,y),(x+w,y+c),(x+w,y+h-c),(x+w-c,y+h),(x+c,y+h),(x,y+h-c),(x,y+c)]
 ImageDraw.Draw(im).polygon(p,fill='#231205' if active else '#101010',outline='#ff7900' if active else '#5a3820',width=1)
apps=A/'icons/ObsidianForge30/scalable/apps'; logo=A/'sddm/obsidian-forge-30/argus-a.svg'; word=A/'sddm/obsidian-forge-30/argus-wordmark.svg'
# Real panel sizes from panels_slim.py. No mock menu links or invented system widgets.
frame(3,2,W-6,30,8,140,.07);asset(logo,10,5,24,24);txt(45,10,'01 / 02',11,'#bcbcbc');txt(W-160,9,'eDP-1   14:45',12)
# Native terminal main window and optional system telemetry panel, actual sizes/controls.
x,y,w,h=87,113,1192,526
frame(x,y,w,h,18,140,.105)
small(x+17,y+8,124,30,7,True);asset(logo,x+23,y+12,21,21);txt(x+48,y+14,'//',14,'#ff7900',True);asset(word,x+66,y+18,68,9)
small(x+146,y+8,32,30);txt(x+156,y+12,'+',20);small(x+183,y+8,32,30);txt(x+192,y+15,'▦',15)
ImageDraw.Draw(im).line((x+221,y+23,x+w-120,y+23),fill='#964104',width=1)
small(x+w-109,y+8,92,30);txt(x+w-100,y+14,'−  □  ×',15)
# Split workspace showing actual BOXCUT pane bounds and live panel labels.
left=x+17;top=y+50;cw=w-34-270-8;ch=h-67
txt(left+6,top+6,'┌──(argus@ARGUS)-[~]',15,'#ff9b38',True);txt(left+6,top+30,'└─$ ',15);txt(left+45,top+30,'▌',15,'#ff7900')
# right hand telemetry uses real menu labels from telemetry.h; demo only
rx=left+cw+8;rw=270
frame(rx,top,rw,ch,9,0,.34,False);txt(rx+12,top+12,'// SYSTEM / LIVE',13,'#ff9d45',True)
for i,(name,value) in enumerate([('CPU / TOTAL',27),('MEMORY / USED',48),('ROOT FS / USED',36)]):
 yy=top+46+i*65;txt(rx+12,yy,name,12);d=ImageDraw.Draw(im);d.rectangle((rx+12,yy+21,rx+rw-12,yy+39),fill='#171717',outline='#6b350e');d.rectangle((rx+13,yy+22,rx+13+int((rw-26)*value/100),yy+38),fill='#ff7900');txt(rx+rw-54,yy+23,f'{value}%',11,'#eeeeee')
txt(rx+12,top+245,'LOAD  0.42 / 0.31 / 0.28',11);txt(rx+12,top+ch-29,'DEMO / PREVIEW',11,'#999999')
# dock from installed icons and 38px design
frame((W-316)//2,H-41,316,38,8,140,.10);xx=(W-316)//2+12
for i,n in enumerate(['obsidian-argus.svg','dolphin.svg','web-browser.svg','kate.svg','systemsettings.svg','obsidian-os.svg']):
 if i==0:small(xx-2,H-38,39,32,5,True)
 asset(apps/n,xx+5,H-34,24,24);xx+=50
# honest discreet preview annotation outside windows
ImageDraw.Draw(im).text((W-15,H-58),'REV17 / OFFLINE RENDER · DEMO TELEMETRY',anchor='ra',font=ImageFont.truetype(F,10),fill='#777777')
im.convert('RGB').save(sys.argv[1] if len(sys.argv)>1 else 'EMBER-preview.png')
