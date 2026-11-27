"""Offline resource montage; intentionally not a screenshot of Qt/KWin/GRUB."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFont
import subprocess, sys, io
import cairosvg
from ember18_frame import luminous_frame
ROOT=Path(__file__).resolve().parents[1]; A=ROOT/'assets'; P=ROOT/'previews'; P.mkdir(exist_ok=True)
W,H=1366,768
F='/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf'; B=F.replace('.ttf','-Bold.ttf')
S=A/'sddm/obsidian-forge-30'; BO=A/'plymouth/obsidian-forge-30'; G=ROOT/'grub/obsidian-os-v30-GRUB-SLIM/grub/obsidian-black-grub-30'
def bg(path=A/'wallpaper/obsidian-forge-30.png'):
 return Image.open(path).convert('RGBA').resize((W,H),Image.Resampling.LANCZOS)
def label(im,x,y,text,size=16,color='#dddddd',bold=False,anchor=None):
 ImageDraw.Draw(im).text((x,y),text,font=ImageFont.truetype(B if bold else F,size),fill=color,anchor=anchor)
def svg(im,path,x,y,w,h):
 im.alpha_composite(Image.open(io.BytesIO(cairosvg.svg2png(url=str(path),output_width=w,output_height=h))).convert('RGBA'),(x,y))
def frame(im,x,y,w,h,c=18,alpha=140,phase=.08):
 lay=Image.new('RGBA',(w,h));d=ImageDraw.Draw(lay);d.polygon([(c,0),(w-c-1,0),(w-1,c),(w-1,h-c-1),(w-c-1,h-1),(c,h-1),(0,h-c-1),(0,c)],fill=(6,6,6,alpha));lay.alpha_composite(luminous_frame(w,h,c,phase,155,1.35));im.alpha_composite(lay,(x,y))
def facet(im,x,y,w,h,c=6,edge='#414141',fill='#101010'):
 d=ImageDraw.Draw(im);d.polygon([(x+c,y),(x+w-c,y),(x+w,y+c),(x+w,y+h-c),(x+w-c,y+h),(x+c,y+h),(x,y+h-c),(x,y+c)],fill=fill,outline=edge)
def center(im,p,scale=1):
 a=Image.open(p).convert('RGBA');a=a.resize((max(1,round(a.width*scale)),max(1,round(a.height*scale))),Image.Resampling.LANCZOS);im.alpha_composite(a,((W-a.width)//2,(H-a.height)//2))
def save(im,name):
 p=P/('SIGNATURE-'+name+'.png');im.convert('RGB').save(p);return p
# GRUB is unchanged; existing offline rendering uses actual theme resources.
gr=P/'EMBER-grub.png'
# Console box assembled from actual GRUB 9-slice; example message is labeled outside montage.
im=bg(G/'background.png');x,y,w,h=round(W*.15),round(H*.18),round(W*.7),round(H*.64)
parts={k:Image.open(G/f'console_{k}.png').convert('RGBA') for k in ('nw','n','ne','w','c','e','sw','s','se')};l=parts['nw'].width;r=parts['ne'].width;t=parts['nw'].height;b=parts['sw'].height
for k,xx,yy,ww,hh in [('nw',x,y,l,t),('n',x+l,y,w-l-r,t),('ne',x+w-r,y,r,t),('w',x,y+t,l,h-t-b),('c',x+l,y+t,w-l-r,h-t-b),('e',x+w-r,y+t,r,h-t-b),('sw',x,y+h-b,l,b),('s',x+l,y+h-b,w-l-r,b),('se',x+w-r,y+h-b,r,b)]:
 im.alpha_composite(parts[k].resize((ww,hh)),(xx,yy))
label(im,x+28,y+28,'Loading Linux ...',18,'#cccccc');label(im,x+28,y+55,'Loading initial ramdisk ...',18,'#cccccc');console=save(im,'console')
# Exact boot PNG layers, same 1600x900 scale as script. Text sample only.
boot=[]
for idx in [0,80]:
 im=bg(BO/'background.png');scale=min(W/1600,H/900)
 center(im,BO/'orbit-plate.png',scale);center(im,BO/f'orbit-{0 if idx==0 else 32:02}.png',scale);center(im,BO/f'particle-{idx:02}.png',scale)
 if idx==0:label(im,W//2,round((H-480*scale)/2+24*scale),'ARGUS // INITIALIZING',17,'#ff7900',True,'ma')
 boot.append(save(im,'plymouth-'+str(idx)))
# SDDM offline layout; the actual QML labels and dimensions, authentication isn't simulated.
im=bg(S/'background.png');x,y=(W-458)//2,(H-486)//2;im.alpha_composite(Image.open(S/'ember-wave.png').convert('RGBA'),(0,H-128));frame(im,x,y,458,486,18,140,.09);svg(im,S/'argus-a.svg',W//2-30,y+25,60,60);svg(im,S/'argus-wordmark.svg',W//2-60,y+88,120,16);label(im,W//2,y+118,'Sign in',22,'#eeeeee',True,'ma');label(im,W//2,y+145,'Secure desktop session',12,'#9d9d9d',False,'ma')
for yy,cap,val in [(171,'USER','Username'),(237,'PASSWORD','Password'),(303,'','Plasma (Wayland)')]:
 label(im,x+24,y+yy,cap,12,'#aaaaaa');facet(im,x+26,y+yy+17,406,36,6,'#794015','#15100c');label(im,x+35,y+yy+28,val,13,'#bcbcbc')
facet(im,x+26,y+372,406,41,7,"#ac4e08",'#301505');label(im,W//2,y+383,'Sign in  ›',15,'#ffb146',True,'ma');label(im,W//2,y+452,'Restart       Power off',13,'#aaaaaa',False,'ma');login=save(im,'sddm')
# Native lock UI retained: approximate its arrangement around the actual overlay and avatar.
im=bg(A/'lock/obsidian-lock-wallpaper.png');frame(im,26,26,W-52,H-52,18,0,.16);label(im,W//2,211,'04:24',50,'#eeeeee',True,'ma');label(im,W//2,270,'ARGUS / LOCKED',15,'#bbbbbb',False,'ma');svg(im,S/'argus-a.svg',W//2-30,304,60,60);label(im,W//2,382,'ARGUS',14,'#dddddd',False,'ma');facet(im,W//2-145,408,290,36,4,"#a44900");label(im,W//2-125,419,'Password',13,'#aaaaaa');label(im,W//2,488,'Sleep     Hibernate     Switch User',13,'#cccccc',False,'ma');im.alpha_composite(Image.open(S/'ember-wave.png').convert('RGBA').resize((W-52,50)),(26,H-76));lock=save(im,'lock')
# Reuse established terminal/desktop renderer (actual assets). Update label and tighten white-hot accents.
terminal=P/'SIGNATURE-desktop.png';subprocess.run([sys.executable,str(ROOT/'engine/ember18_preview.py'),str(terminal)],check=True)
# Dolphin decoration visual: only outside border/title is drawn; neutral placeholder interior explicitly marked.
im=bg();x,y,w,h=204,124,958,520;frame(im,x,y,w,h,7,140,.34);d=ImageDraw.Draw(im);d.rectangle((x+8,y+27,x+w-9,y+h-9),fill='#101010');label(im,x+16,y+8,'Home — Dolphin',13);label(im,x+w-14,y+8,'−  □  ×',13,anchor='ra');d.rectangle((x+8,y+27,x+198,y+h-9),fill='#181818');label(im,x+22,y+50,'Places',15,'#cccccc',True)
for i,n in enumerate(['Home','Desktop','Documents','Downloads','Pictures','Music','Videos']):label(im,x+23,y+86+i*37,n,15)
for i,n in enumerate(['Documents','Downloads','Pictures','Music','Videos','Projects']):
 xx=x+250+i%3*220;yy=y+100+i//3*165;svg(im,A/'icons/ObsidianForge30/scalable/places'/('folder-'+n.lower()+'.svg' if n in ('Documents','Downloads','Pictures','Music','Videos') else 'folder.svg'),xx+35,yy,60,60);label(im,xx+65,yy+72,n,13,anchor='ma')
label(im,x+w//2,y+h-30,'INTERIOR: ILLUSTRATIVE / NOT CHANGED',12,'#888888',False,'ma');dolphin=save(im,'dolphin')
# Context menu from implemented labels and palette, not a real popup screenshot.
im=bg();ImageDraw.Draw(im).rectangle((372,90,994,680),fill="#101010",outline="#a44900");label(im,405,116,'ARGUS // CONTROL CENTER',23,'#ffb146',True);d=ImageDraw.Draw(im);d.line((405,154,960,154),fill='#743a15')
for i,n in enumerate(['Copy / Paste / Find','Split / Workspace','Session Management','Profiles / Performance','Command Palette','ARGUS Preferences / Control Center','About ARGUS']):
 yy=181+i*59
 if i==5:d.rectangle((397,yy-9,965,yy+33),fill='#472006',outline='#a44900')
 label(im,415,yy,n,17,'#ffbd76' if i==5 else '#dedede');label(im,948,yy,'›',16,'#ff7900',anchor='ra')
menu=save(im,'control')
# 9 views, full resolution originals kept in the archive.
rows=[('01  GRUB / static',gr),('02  GRUB / console',console),('03  PLYMOUTH / initial',boot[0]),('04  PLYMOUTH / final',boot[1]),('05  SDDM / login',login),('06  LOCK / native UI',lock),('07  DESKTOP + DOCK + TERMINAL',terminal),('08  DOLPHIN / exterior',dolphin),('09  CONTROL CENTER',menu)]
thumb=(683,384);gap=22;pad=28;cw=3*thumb[0]+4*gap;ch=102+3*(thumb[1]+48)+gap;out=Image.new('RGB',(cw,ch),'#090909');label(out,pad,20,'ARGUS OS // EMBER REFERENCE / REV22',32,'#ff9b38',True);label(out,pad,64,'OFFLINE RESOURCE RENDER / NOT LIVE KDE SCREENSHOTS',17,'#bdbdbd')
for i,(n,p) in enumerate(rows):
 xx=gap+(i%3)*(thumb[0]+gap);yy=102+(i//3)*(thumb[1]+48);v=Image.open(p).convert('RGB').resize(thumb,Image.Resampling.LANCZOS);out.paste(v,(xx,yy));label(out,xx,yy+thumb[1]+10,n,18,'#e6b28d',True)
out.save(sys.argv[1] if len(sys.argv)>1 else str(P/'SIGNATURE-all.png'))
