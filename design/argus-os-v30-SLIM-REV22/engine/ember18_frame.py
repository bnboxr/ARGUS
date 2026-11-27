"""Transparent static desktop frame. Live Velvet video remains underneath."""
from pathlib import Path
import numpy as np
from PIL import Image
from orbit_edge import fields
ROOT=Path(__file__).resolve().parents[1]
def luminous_frame(w,h,c,phase=.07,base_alpha=125,glow=1.0):
    d,a=fields(w,h,c);inside=np.clip(d+.75,0,1);distance=np.maximum(0,d)
    angle=np.abs((a-phase+.25)%.5-.25)
    streak=np.exp(-angle**2/.0028);hot=np.exp(-angle**2/.00009)
    result=Image.new('RGBA',(w,h),(0,0,0,0))
    for rgb,alpha in [((128,57,13),base_alpha*np.exp(-distance**2/.9)),((255,77,0),glow*(100*streak*np.exp(-distance**2/250)+160*hot*np.exp(-distance**2/300))),((255,125,20),glow*255*streak*np.exp(-distance**2/3)),((255,239,197),glow*255*hot*np.exp(-distance**2/1.8))]:
        layer=Image.new('RGBA',(w,h),rgb);layer.putalpha(Image.fromarray(np.uint8(np.clip(inside*alpha,0,255))));result.alpha_composite(layer)
    return result
if __name__=='__main__':
    p=ROOT/'assets/live-wallpaper/org.argus.velvet/contents/ui/ember-frame.png';im=Image.new('RGBA',(1366,768));im.alpha_composite(luminous_frame(1340,704,30,.37,165,1.55),(13,49));im.save(p)
