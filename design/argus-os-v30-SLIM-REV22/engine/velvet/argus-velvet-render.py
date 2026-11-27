"""ARGUS Velvet / Particle: 64 fps seamless wallpaper renderer.
Requires numpy, opencv-python, Pillow and ffmpeg. Run beside the two texture PNGs.
"""
from pathlib import Path
import subprocess
import numpy as np
import cv2
from PIL import Image
ROOT=Path(__file__).resolve().parent
W,H,FPS,SECONDS=1920,1080,64,8
N=FPS*SECONDS
rng=np.random.default_rng(7064)
cv2.setNumThreads(1)
def load(name):
    return np.asarray(Image.open(ROOT/name).convert('L').resize((W,H),Image.Resampling.LANCZOS),dtype=np.float32)
base=.68*load('velvet_black_minimalist_wallpaper.png')+.32*load('velvet_graphite_texture.png')
xg,yg=np.meshgrid(np.linspace(0,1,120,dtype=np.float32),np.linspace(0,1,68,dtype=np.float32))
P=780
x=rng.uniform(0,W,P); y=rng.uniform(0,H,P)
phase=rng.uniform(0,2*np.pi,P); phase2=rng.uniform(0,2*np.pi,P)
ax=rng.uniform(4,36,P); ay=rng.uniform(3,21,P)
radius=rng.uniform(.32,1.12,P); radius[:22]=rng.uniform(1.1,1.65,22)
bright=rng.uniform(17,62,P); bright[:22]=rng.uniform(65,103,22)
args=['ffmpeg','-hide_banner','-loglevel','error','-y','-f','rawvideo','-pixel_format','gray','-video_size',f'{W}x{H}','-framerate',str(FPS),'-i','-','-an','-c:v','libx264','-preset','fast','-crf','16','-pix_fmt','yuv420p','-movflags','+faststart','-threads','4',str(ROOT/'ARGUS-VELVET-PARTICLE-64FPS.mp4')]
p=subprocess.Popen(args,stdin=subprocess.PIPE)
for i in range(N):
    t=2*np.pi*i/N
    cx=.48+.20*np.cos(t); cy=.45+.15*np.sin(t)
    wave=4.0*np.exp(-((xg-cx)**2/.11+(yg-cy)**2/.19))
    wave+=1.7*(.5+.5*np.sin(6*xg-5*yg+t))
    frame=np.clip(base+cv2.resize(wave,(W,H),interpolation=cv2.INTER_LINEAR),0,255).astype(np.uint8)
    px=x+ax*np.sin(t+phase)+7*np.sin(2*t+phase2)
    py=y+ay*np.cos(t+phase2)+5*np.sin(t+phase)
    lum=bright*(.60+.40*(.5+.5*np.sin(t+phase2)))
    for k in range(P):
        xx,yy=px[k],py[k]
        if not (2<xx<W-2 and 2<yy<H-2): continue
        fade=min(1.,xx/32,(W-xx)/32,yy/32,(H-yy)/32)
        col=int(12+lum[k]*fade)
        cv2.circle(frame,(round(xx*16),round(yy*16)),round(radius[k]*16),col,-1,cv2.LINE_AA,4)
    if i==0:
        Image.fromarray(frame).convert('RGB').save(ROOT/'ARGUS-VELVET-GRUB-static.png')
    p.stdin.write(frame.tobytes())
p.stdin.close()
if p.wait(): raise SystemExit('ffmpeg failed')
