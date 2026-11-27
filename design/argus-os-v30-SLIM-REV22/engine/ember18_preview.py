"""Offline renderer of the actual REV18 layout/assets; demo text/telemetry annotated."""
from pathlib import Path
from PIL import Image,ImageDraw,ImageFont
import numpy as np, math, io, sys
import cairosvg
from ember18_frame import luminous_frame
ROOT=Path(__file__).resolve().parents[1]; A=ROOT/'assets'; W,H=1366,768
im=Image.open(A/'wallpaper/obsidian-forge-30.png').convert('RGBA').resize((W,H))
im.alpha_composite(Image.open(A/'live-wallpaper/org.argus.velvet/contents/ui/ember-frame.png').convert('RGBA'))
F='/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf';B=F.replace('.ttf','-Bold.ttf')
def txt(x,y,s,size=12,color='#d7d7d7',bold=False,anchor=None):
 ImageDraw.Draw(im).text((x,y),s,font=ImageFont.truetype(B if bold else F,size),fill=color,anchor=anchor)
def icon(p,x,y,w,h):
 im.alpha_composite(Image.open(io.BytesIO(cairosvg.svg2png(url=str(p),output_width=w,output_height=h))).convert('RGBA'),(x,y))
def pts(x,y,w,h,c):return [(x+c,y),(x+w-c,y),(x+w,y+c),(x+w,y+h-c),(x+w-c,y+h),(x+c,y+h),(x,y+h-c),(x,y+c)]
def frame(x,y,w,h,c,alpha=140,phase=.065,glow=1):
 layer=Image.new('RGBA',(w,h));ImageDraw.Draw(layer).polygon(pts(0,0,w-1,h-1,c),fill=(6,6,6,alpha));layer.alpha_composite(luminous_frame(w,h,c,phase,160,glow));im.alpha_composite(layer,(x,y))
def small(x,y,w,h,active=False):
 d=ImageDraw.Draw(im);d.polygon(pts(x,y,w,h,7),fill='#271304' if active else '#131313',outline='#ff7900' if active else '#61412b');
 if active:d.line((x+8,y+1,x+w-8,y+1),fill='#ffb146',width=2)
logo=A/'sddm/obsidian-forge-30/argus-a.svg'; apps=A/'icons/ObsidianForge30/scalable/apps'
# Actual panel height options, navigation plasmoid text; native system tray placement is illustrative.
frame(3,3,1360,40,10,140,.065,.85);icon(logo,12,9,25,25);txt(46,15,'ARGUS OS //',12,'#eeeeee');
for i,n in enumerate(['TERMINAL','FILES','NETWORK','SYSTEM','LABS']):
 xx=198+i*94;txt(xx,15,n,12,'#ff9837' if i==0 else '#d7d7d7');
 if i==0:ImageDraw.Draw(im).line((xx,35,xx+66,35),fill='#ff7900',width=1)
txt(1340,15,'14:45',12,anchor='ra')
# Native default sizing in 1366x768 work area, 0.55 alpha.
x,y,w,h=93,102,1180,570;frame(x,y,w,h,18,140,.37,1.8)
d=ImageDraw.Draw(im);d.polygon([(x+22,y+9),(x+410,y+9),(x+452,y+51),(x+22,y+51)],fill='#171310',outline='#70462e');icon(logo,x+35,y+14,37,37);txt(x+84,y+22,'A // ARGUS',16,'#f4efeb',True)
for i in range(12):d.line((x+294+i*7,y+38,x+308+i*7,y+24),fill='#593016')
txt(x+w-38,y+23,'−   □   ×',15,'#eeeeee',anchor='ra')
for i,(n,tw) in enumerate([('SHELL',116),('ANALYSIS',148),('OPS',116)]):
 xx=x+22+sum([116,148,116][:i])+4*i;small(xx,y+57,tw,34,i==0);txt(xx+10,y+67,'>_',13,'#ffac4c' if i==0 else '#a9a9a9');txt(xx+30,y+67,n,13,'#ffe9d5' if i==0 else '#cccccc',i==0);txt(xx+tw-19,y+67,'×',12,'#ff8118' if i==0 else '#8c8c8c')
xx=x+22+392;small(xx,y+57,34,34);txt(xx+10,y+65,'+',19);small(xx+39,y+57,34,34);txt(xx+48,y+65,'▦',17);d.line((xx+79,y+74,x+w-24,y+74),fill='#804106')
left=x+22;top=y+96;cw=682;ch=h-118;rx=left+cw;rw=w-44-cw
# outlines, no additional opaque backdrop
frame(left,top,cw,ch,12,0,.04,.55);frame(rx,top,rw,ch,9,0,.35,.35)
# Real shell prompt example: no fabricated boot log, no injected commands.
txt(left+14,top+15,'┌──(argus@ARGUS)-[~]',15,'#ffb146',True);txt(left+14,top+39,'└─$ ',15);txt(left+55,top+39,'▌',15,'#ff7900')
# Same independent wave strip as EmberWave; drawn below the text area.
wave_layer=Image.new('RGBA',(W,H)); wd=ImageDraw.Draw(wave_layer)
for row in range(7):
 points=[]
 for j in range(0,cw-20,5):
  u=j/(cw-20); yy=top+ch-8-4-row*3.1-(9+row*.7)*math.sin(u*9+row*.24)*(.35+.65*u);points.append((left+10+j,yy));
  if j%10==0:wd.ellipse((left+10+j-.6,yy-.6,left+10+j+.6,yy+.6),fill=(255,106,0,25+row*5))
 wd.line(points,fill=(255,113,0,135 if row==6 else 24+row*3),width=1)
im.alpha_composite(wave_layer)
for i in range(5):d.line((left+cw-65+i*8,top+ch-48,left+cw-57+i*8,top+ch-54),fill='#ff7900',width=2)
# Three sections with actual telemetry labels and clearly example data.
def head(y,label):txt(rx+18,y,label,13,'#ffad60',True);d.line((rx+18,y+21,rx+rw-18,y+21),fill='#65300d')
head(top+13,'// SYSTEM / LIVE');icon(logo,rx+rw-77,top+47,48,48)
for i,(n,v) in enumerate([('CORE',27),('MEM',48),('DISK',36)]):
 yy=top+48+i*22;txt(rx+18,yy,n,11);d.rectangle((rx+66,yy+2,rx+rw-92,yy+14),fill='#1c1713');d.rectangle((rx+66,yy+2,rx+66+int((rw-158)*v/100),yy+14),fill='#ff7900');txt(rx+rw-97,yy,f'{v}%',10,anchor='ra')
txt(rx+18,top+122,'LOAD  0.42 / 0.31 / 0.28',11);head(top+155,'// TASKS / LINUX')
for i,n in enumerate(['RUNNABLE   2','BLOCKED    0','SCHEDULER  2/311']):txt(rx+18,top+189+i*19,n,12)
head(top+ch-115,'// LOG / TELEMETRY');txt(rx+18,top+ch-81,'[14:45:00] LOCAL METRICS ATTACHED',11);txt(rx+18,top+ch-63,'[14:45:00] BLOCKED TASKS 0',11);txt(rx+18,top+ch-28,'LOCAL / 14:45:01',11,'#a5a5a5')
# Existing dock launcher icons, enlarged to 50 px panel height.
frame(496,H-54,374,50,10,140,.055,1);names=['obsidian-argus.svg','dolphin.svg','web-browser.svg','kate.svg','systemsettings.svg','obsidian-os.svg']
for i,n in enumerate(names):
 xx=509+i*58;small(xx,H-48,47,38,i==0);icon(apps/n,xx+10,H-42,27,27)
txt(W-16,H-64,'REV20 / OFFLINE RENDER · DEMO TELEMETRY',10,'#888888',anchor='ra');im.convert('RGB').save(sys.argv[1] if len(sys.argv)>1 else 'REV18-preview.png')
