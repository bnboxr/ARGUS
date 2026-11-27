"""Build a small Xcursor theme; all other cursor roles inherit Breeze."""
from pathlib import Path
from PIL import Image, ImageDraw
import struct, numpy as np
ROOT=Path(__file__).resolve().parents[1]; OUT=ROOT/'assets/cursors/ArgusEmber'; (OUT/'cursors').mkdir(parents=True,exist_ok=True)
(OUT/'index.theme').write_text('[Icon Theme]\nName=ARGUS Ember\nComment=Black graphite and orange pointer; other roles inherit Breeze\nInherits=breeze_cursors\n')
TYPE=0xfffd0002
# Draw oversampled shape with contrasting neutral inner line, then premultiply ARGB.
def render(size,kind):
 n=128;im=Image.new('RGBA',(n,n));d=ImageDraw.Draw(im);orange='#ff8a18';black='#080808';light='#fff0da'
 if kind=='arrow':
  pts=[(12,9),(12,96),(32,75),(50,110),(65,102),(47,68),(80,68)];d.polygon(pts,fill=black);d.line(pts+[pts[0]],fill=orange,width=7,joint='curve');d.line([(12,11),(12,92)],fill=light,width=3);hot=(12,9)
 elif kind=='ibeam':
  d.line([(36,15),(92,15)],fill=black,width=16);d.line([(64,15),(64,113)],fill=black,width=16);d.line([(36,113),(92,113)],fill=black,width=16)
  for q in [[(36,15),(92,15)],[(64,15),(64,113)],[(36,113),(92,113)]]:d.line(q,fill=orange,width=7)
  hot=(64,64)
 else:
  for q in [[(64,14),(64,114)],[(14,64),(114,64)]]:d.line(q,fill=black,width=16);d.line(q,fill=orange,width=7)
  d.rectangle((57,57,71,71),fill=light);hot=(64,64)
 im=im.resize((size,size),Image.Resampling.LANCZOS);x,y=(round(v*size/128) for v in hot);return im,x,y
def write(name,kind):
 sizes=[24,32,48,64];parts=[];pos=16+12*len(sizes);toc=[]
 for sz in sizes:
  im,x,y=render(sz,kind);a=np.array(im,dtype=np.uint32);alpha=a[:,:,3];r,g,b=[(a[:,:,i]*alpha+127)//255 for i in range(3)];pixels=(alpha<<24)|(r<<16)|(g<<8)|b
  chunk=struct.pack('<9I',36,TYPE,sz,1,sz,sz,x,y,0)+pixels.astype('<u4').tobytes();toc.append(struct.pack('<3I',TYPE,sz,pos));parts.append(chunk);pos+=len(chunk)
 (OUT/'cursors'/name).write_bytes(struct.pack('<4I',0x72756358,16,1,len(sizes))+b''.join(toc+parts))
for name,kind in [('left_ptr','arrow'),('default','arrow'),('arrow','arrow'),('text','ibeam'),('xterm','ibeam'),('ibeam','ibeam'),('crosshair','cross'),('cross','cross')]:write(name,kind)
