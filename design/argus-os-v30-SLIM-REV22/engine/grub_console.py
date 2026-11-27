"""Generate static BOXCUT nine-slice for GRUB's graphical console."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter
ROOT=Path(__file__).resolve().parents[1]
DEST=ROOT/'grub/obsidian-os-v30-GRUB-SLIM/grub/obsidian-black-grub-30'

def generate(dest=DEST):
    # 24 px fixed corners, 1 px stretchable sides. Matte interior, no cyan.
    s=24; n=2*s+1; z=4
    mask=Image.new('L',(n*z,n*z)); d=ImageDraw.Draw(mask)
    c=10*z; m=n*z-1
    d.polygon([(c,0),(m-c,0),(m,c),(m,m-c),(m-c,m),(c,m),(0,m-c),(0,c)],fill=255)
    inner=Image.new('L',mask.size); di=ImageDraw.Draw(inner); e=4; k=c
    di.polygon([(k,e),(m-k,e),(m-e,k),(m-e,m-k),(m-k,m-e),(k,m-e),(e,m-k),(e,k)],fill=255)
    base=Image.new('RGBA',mask.size,(8,8,8,0));base.putalpha(mask)
    rim=Image.new('RGBA',mask.size,(151,151,151,0));rim.putalpha(mask)
    body=Image.new('RGBA',mask.size,(8,8,8,0));body.putalpha(inner)
    rim.alpha_composite(body);base=rim.resize((n,n),Image.Resampling.LANCZOS)
    regions={'nw':(0,0,s,s),'n':(s,0,s+1,s),'ne':(s+1,0,n,s),'w':(0,s,s,s+1),'c':(s,s,s+1,s+1),'e':(s+1,s,n,s+1),'sw':(0,s+1,s,n),'s':(s,s+1,s+1,n),'se':(s+1,s+1,n,n)}
    for key,box in regions.items():base.crop(box).save(dest/f'console_{key}.png')
if __name__=='__main__':generate()
