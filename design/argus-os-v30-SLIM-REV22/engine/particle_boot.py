"""Deterministic, supersampled silver dust assembling the shared ARGUS stencil.
Generator only: early boot uses pre-rendered RGBA frames, no numpy/Python.
"""
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw
from argus_brand import word_raster, raster
ROOT = Path(__file__).resolve().parents[1]
FRAME_COUNT = 81
W,H = 1200,320
N=18000

def final_mark():
    out=Image.new('RGBA',(W,H));a=raster(230)
    out.alpha_composite(a,((W-a.width)//2,12))
    word=word_raster(330,230)
    out.alpha_composite(word,((W-word.width)//2,246))
    color=Image.new('RGBA',(W,H),(255,112,16,0));color.putalpha(out.getchannel('A'));return color

def generate(folder=None, preview=None, resume=False):
    folder=Path(folder or ROOT/'assets/plymouth/obsidian-forge-30')
    folder.mkdir(parents=True,exist_ok=True)
    for f in folder.glob('track-*.png'): f.unlink()
    if not resume:
        for f in folder.glob('particle-*.png'): f.unlink()
    old=folder/'logo.png'
    if old.exists():old.unlink()
    rng=np.random.default_rng(0xA2675)
    logo=final_mark()
    ox=(W-logo.width)//2;oy=(H-logo.height)//2
    mask=np.asarray(logo.getchannel('A'))
    yy,xx=np.nonzero(mask>180)
    choice=rng.integers(0,len(xx),N)
    tx=xx[choice]+ox+rng.random(N);ty=yy[choice]+oy+rng.random(N)
    # Swirling point cloud concentrated around the monogram and wordmark, not a square grid.
    startx=W/2+(W/2-12)*np.tanh((tx-W/2+rng.normal(0,125,N))/(W/2-12))
    starty=H/2+(H/2-10)*np.tanh((ty-H/2+rng.normal(0,65,N))/(H/2-10))
    phase=rng.uniform(0,2*np.pi,N)
    rank=rng.uniform(0,.69,N)
    radius=rng.uniform(.28,.88,N)
    brightness=rng.integers(125,245,N)
    ss=2
    for f in range(FRAME_COUNT):
        dest=folder/f'particle-{f:02}.png'
        if resume and dest.exists():
            try:
                with Image.open(dest) as existing: existing.verify()
                continue
            except (OSError,SyntaxError): pass
        p=f/(FRAME_COUNT-1)
        local=np.clip((p-rank)/.31,0,1)
        smooth=local*local*(3-2*local)
        # Small curved flights end exactly inside the vector shape.
        bend=np.sin(np.pi*local)
        x=startx*(1-smooth)+tx*smooth+np.cos(phase)*22*bend
        y=starty*(1-smooth)+ty*smooth+np.sin(phase)*18*bend
        image=Image.new('RGBA',(W*ss,H*ss));d=ImageDraw.Draw(image)
        # Unassembled fragments are dim, approaching fragments become brighter.
        a=np.clip(26+190*smooth+35*bend,0,255).astype(int)
        for k in range(N):
            r=radius[k]*ss; px=x[k]*ss;py=y[k]*ss;v=int(brightness[k]);alpha=int(a[k])
            d.ellipse((px-r,py-r,px+r,py+r),fill=(v,v,v,alpha))
        image=image.resize((W,H),Image.Resampling.LANCZOS)
        # Last phase fuses the fragments into a crisp antialiased stencil.
        fusion=max(0,min(1,(p-.80)/.20));fusion=fusion*fusion*(3-2*fusion)
        if fusion:
            image.putalpha(image.getchannel('A').point(lambda v:round(v*(1-fusion))))
            layer=logo.copy();layer.putalpha(logo.getchannel('A').point(lambda v:round(v*fusion)))
            image.alpha_composite(layer,(ox,oy))
        # All fragments share silver ink; encode intensity through alpha. Quantize
        # only opacity to 64 levels; retain smooth subpixel edges.
        rgba=np.asarray(image,dtype=np.uint16)
        alpha=np.minimum(255,(rgba[:,:,0]*rgba[:,:,3]+115)//230)
        alpha=((alpha+2)//4*4).clip(0,255).astype(np.uint8)
        image=Image.new('RGBA',(W,H),(255,112,16,0));image.putalpha(Image.fromarray(alpha,'L'))
        if f==FRAME_COUNT-1:
            image=Image.new('RGBA',(W,H));image.alpha_composite(logo,(ox,oy))
        image.save(folder/f'particle-{f:02}.png',compress_level=5)
    if preview:
        bg=Image.open(folder/'background.png').convert('RGBA').resize((800,450),Image.Resampling.LANCZOS)
        frames=[]
        for f in range(0,FRAME_COUNT,2):
            im=bg.copy();part=Image.open(folder/f'particle-{f:02}.png').resize((600,160),Image.Resampling.LANCZOS)
            im.alpha_composite(part,((800-600)//2,(450-160)//2));frames.append(im.convert('L').convert('P'))
        frames[0].save(preview,save_all=True,append_images=frames[1:],duration=[75]*(len(frames)-1)+[900],loop=0,disposal=1,optimize=True)
if __name__=='__main__':
    import argparse
    ap=argparse.ArgumentParser();ap.add_argument('--preview',type=Path);ap.add_argument('--resume',action='store_true');args=ap.parse_args();generate(preview=args.preview,resume=args.resume)
