"""REV13 silver orbit. Render grayscale optical layers, no geometry or client changes."""
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw
import xml.etree.ElementTree as ET
ROOT=Path(__file__).resolve().parents[1]
NS='{http://www.w3.org/2000/svg}'

def fields(w,h,c):
    y,x=np.ogrid[:h,:w]; X=np.abs(x-(w-1)/2);Y=np.abs(y-(h-1)/2)
    ax=(w-1)/2;ay=(h-1)/2
    dist=np.minimum(np.minimum(ax-X,ay-Y),(ax+ay-c-X-Y)/np.sqrt(2))
    angle=np.arctan2(y-(h-1)/2,x-(w-1)/2)/(2*np.pi)+.25
    return dist,angle

def glint(dist,angle,phase):
    d=np.abs((angle-phase+.25)% .5-.25)
    strength=np.exp(-d*d/.0028)
    # Inward halo, thin silver core; never alters exterior shape.
    inward=np.maximum(0,dist)
    opacity=(1.0*np.exp(-inward*inward/2.5)+.58*np.exp(-inward*inward/20)+.30*np.exp(-inward*inward/180))*strength
    opacity*=np.clip(dist+.65,0,1)
    im=Image.new('RGBA',dist.shape[::-1],(255,119,0,0));im.putalpha(Image.fromarray(np.uint8(np.clip(opacity*255,0,255))))
    core=Image.new('RGBA',im.size,(255,236,198,0));core.putalpha(Image.fromarray(np.uint8(np.clip(np.exp(-d*d/.00012)*np.exp(-inward*inward/1.7)*np.clip(dist+.65,0,1)*255,0,255))));im.alpha_composite(core)
    return im

def plate(w,h,c):
    d,a=fields(w,h,c)
    alpha=np.clip(d+.65,0,1)
    base=Image.new('RGBA',(w,h),(6,6,6,0));base.putalpha(Image.fromarray(np.uint8(alpha*140)))
    edge=Image.new('RGBA',(w,h),(208,84,0,0));edge.putalpha(Image.fromarray(np.uint8(alpha*np.exp(-np.maximum(0,d)**2/.8)*180)))
    base.alpha_composite(edge);return base

def boot_assets():
    p=ROOT/'assets/plymouth/obsidian-forge-30'; w,h,c=1340,480,18
    plate(w,h,c).save(p/'orbit-plate.png')
    d,a=fields(w,h,c)
    for i in range(64):
        glint(d,a,i/64).save(p/f'orbit-{i:02}.png',compress_level=3)

def static_grub(im, x=442,y=388,w=1036,h=486):
    im=im.convert('RGBA');d,a=fields(w,h,18);im.alpha_composite(glint(d,a,.92),(x,y));return im

def svg_glints(path):
    # KSvg/Aurorae FrameSvg is a static nine-slice. Preserve all IDs, masks,
    # margins and fills; vary only the outer 1px horizontal stroke gradients.
    ET.register_namespace('',NS[1:-1]);tree=ET.parse(path);root=tree.getroot();defs=root.find(NS+'defs')
    if defs is None:return
    for g in root.findall(NS+'g'):
        gid=g.get('id','')
        if 'mask' in gid or 'hint' in gid or not (gid in ('top','bottom','floating-top','floating-bottom') or gid.startswith('decoration') and gid.endswith(('-top','-bottom'))):continue
        for child in g.findall(NS+'rect'):
            if child.get('height')!='1' or not child.get('fill','').startswith('url(#'):continue
            ident='orbit-'+gid
            base=child.get('fill')[5:-1]
            old=next((e for e in defs if e.get('id')==base),None)
            color=old[0].get('stop-color','#777777') if old is not None and len(old) else '#777777'
            bright='#b5b5b5' if 'inactive' in gid else '#e1e1e1'
            stops=[(0,color),(.07,bright),(.15,bright),(.31,color),(1,color)] if gid.endswith('top') else [(0,color),(.69,color),(.85,bright),(.93,bright),(1,color)]
            grad=ET.SubElement(defs,NS+'linearGradient',{'id':ident,'x1':'0','y1':'0','x2':'1','y2':'0'})
            for off,col in stops:ET.SubElement(grad,NS+'stop',{'offset':str(off),'stop-color':col})
            child.set('fill','url(#'+ident+')')
    tree.write(path,encoding='unicode')

if __name__=='__main__':
    boot_assets()
    svg_glints(ROOT/'assets/aurorae/ObsidianForge30/decoration.svg')
    for f in (ROOT/'assets/plasma/obsidian-forge-30').rglob('*.svg'):
        if f.name in ('panel-background.svg','background.svg','tooltip.svg'):svg_glints(f)
