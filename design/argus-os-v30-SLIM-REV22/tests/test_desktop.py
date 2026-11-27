import os, subprocess, tempfile, unittest, json, re, xml.etree.ElementTree as ET, io
from pathlib import Path
from PIL import Image
import cairosvg
ROOT=Path(__file__).resolve().parents[1]; A=ROOT/'assets'; SVG='{http://www.w3.org/2000/svg}'
class DesktopTests(unittest.TestCase):
 def test_install_restore(self):
  with tempfile.TemporaryDirectory() as d:
   home=Path(d); cfg=home/'.config/kdeglobals';cfg.parent.mkdir();old=b'[General]\nColorScheme=Old\n';cfg.write_bytes(old)
   env=dict(os.environ,OBSIDIAN_TEST_MODE='1',OBSIDIAN_TEST_HOME=d)
   def run(action):
    p=subprocess.run(['python3',str(ROOT/'tools/desktop.py'),action],env=env,capture_output=True,text=True);self.assertEqual(p.returncode,0,p.stdout+p.stderr)
   for action in ['check','apply','verify','restore']:run(action)
   self.assertEqual(cfg.read_bytes(),old)
   self.assertFalse((home/'.local/share/aurorae/themes/ObsidianForge30').exists())
 def test_svg_ids_unique_and_ember(self):
  for p in A.rglob('*.svg'):
   t=p.read_text();root=ET.fromstring(t);ids=[e.attrib['id'] for e in root.iter() if 'id' in e.attrib];self.assertEqual(len(ids),len(set(ids)),str(p))
   for c in re.findall(r'#[0-9a-fA-F]{6}\b',t):self.assertTrue(int(c[1:3],16)>=int(c[3:5],16)>=int(c[5:7],16),(p,c))
 def test_stretch_and_render_actual_frame_segments(self):
  for p,prefix in [(A/'aurorae/ObsidianForge30/decoration.svg','decoration-'),(A/'plasma/obsidian-forge-30/widgets/panel-background.svg','')]:
   root=ET.parse(p).getroot();groups={e.attrib.get('id'):e for e in root};self.assertIn(prefix+'hint-stretch-borders',groups)
   def render(n):
    elem=groups[prefix+n];bounds=elem[0];w,h=int(bounds.attrib['width']),int(bounds.attrib['height']);elem.attrib.pop('transform',None)
    svg=ET.Element(SVG+'svg',{'width':str(w),'height':str(h),'viewBox':f'0 0 {w} {h}'});svg.append(root.find(SVG+'defs'));svg.append(elem)
    png=cairosvg.svg2png(bytestring=ET.tostring(svg));return Image.open(io.BytesIO(png)).convert('RGBA')
   tiles={n:render(n) for n in ['topleft','top','topright','left','center','right','bottomleft','bottom','bottomright']}
   for width in [396,800,1366,1920]:
    # Reference nine-slice composition using the rendered actual SVG pieces. Not KSvg runtime.
    top=tiles['top'];l=tiles['topleft'];rr=tiles['topright'];height=top.height
    band=Image.new('RGBA',(width,height));band.paste(l,(0,0));band.paste(top.resize((width-l.width-rr.width,height),Image.Resampling.BILINEAR),(l.width,0));band.paste(rr,(width-rr.width,0))
    vals=[band.getpixel((x,height-3))[0] for x in range(l.width,width-rr.width)];self.assertLessEqual(max(vals)-min(vals),2)
    self.assertTrue(all(band.getpixel((x,height-3))[3]>=139 for x in range(l.width,width-rr.width)))
   self.assertGreater(tiles['top'].width,100)
 def test_tab_alpha_and_palette(self):
  for p in (A/'konsole').glob('*.png'):
   im=Image.open(p).convert('RGBA');self.assertEqual(im.getpixel((0,0))[3],0);self.assertEqual(im.getpixel((im.width//2,20))[3],140)
   self.assertTrue(all(r>=g>=b for r,g,b,a in im.getdata()))
  t=(A/'konsole/ObsidianForge30.colorscheme').read_text();self.assertIn('Opacity=0.55',t);self.assertIn('Blur=true',t);self.assertIn('[Background]\nColor=6,6,6',t)
 def test_desktop_does_not_create_panels(self):
  s=(ROOT/'tools/desktop.py').read_text();self.assertNotIn('new Panel',s);self.assertNotIn('addWidget',s);self.assertNotIn('layout.py apply',s)
if __name__=='__main__':unittest.main(verbosity=2)
