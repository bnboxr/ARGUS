import unittest,sys,io,tempfile,json
from pathlib import Path
from unittest.mock import patch
from PIL import Image
import cairosvg,xml.etree.ElementTree as ET
ROOT=Path(__file__).resolve().parents[1];A=ROOT/'assets';sys.path.insert(0,str(ROOT/'tools'));import panel_glass as pg
NS='{http://www.w3.org/2000/svg}'
def render(file,part):
 r=ET.parse(file).getroot();e=next(e for e in r if e.get('id')==part);b=e[0];w,h=int(b.get('width')),int(b.get('height'));e.attrib.pop('transform',None);s=ET.Element(NS+'svg',{'width':str(w),'height':str(h),'viewBox':f'0 0 {w} {h}'});s.append(r.find(NS+'defs'));s.append(e);return Image.open(io.BytesIO(cairosvg.svg2png(bytestring=ET.tostring(s)))).convert('RGBA')
class Glass(unittest.TestCase):
 def test_aurorae_real_alpha_and_mask(self):
  f=A/'aurorae/ObsidianForge30/decoration.svg'
  im=render(f,'decoration-top');self.assertTrue(139<=im.getpixel((100,15))[3]<=141)
  self.assertEqual(render(f,'decoration-opaque-top').getpixel((100,15))[3],255)
  self.assertEqual(render(f,'mask-top').getpixel((100,15)),(0,0,0,255))
  self.assertEqual(render(f,'mask-topleft').getpixel((0,0))[3],0)
 def test_panel_opacity_and_fallback(self):
  d=A/'plasma/obsidian-forge-30';f='widgets/panel-background.svg'
  for variant in ('','translucent/'):
   for part in ('center','floating-center'):
    r,g,b,a=render(d/(variant+f),part).getpixel((100,12));self.assertEqual(r,g);self.assertEqual(g,b);self.assertTrue(139<=a<=141)
  for variant in ('solid/','opaque/'):
   self.assertEqual(render(d/(variant+f),'center').getpixel((100,12))[3],255)
 def test_kvantum_and_sddm_material(self):
  t=(A/'kvantum/ObsidianForge30/ObsidianForge30.kvconfig').read_text();self.assertIn('translucent_windows=true',t);self.assertIn('reduce_window_opacity=45',t);self.assertIn('blurring=true',t);self.assertIn('opaque=argus-glass,',t)
  q=(A/'sddm/obsidian-forge-30/Facet.qml').read_text();self.assertIn('ctx.globalAlpha=materialOpacity;ctx.fill();ctx.globalAlpha=1;',q)
  self.assertIn('materialOpacity:.55',(A/'sddm/obsidian-forge-30/Main.qml').read_text())
 def test_panel_mode_only(self):
  with tempfile.TemporaryDirectory() as td:
   state=Path(td)/'state.json';vals={'2':'adaptive','23':'opaque'}
   def change(old,new):self.assertEqual(old,vals);vals.update(new)
   with patch.object(pg,'STATE',state),patch.object(pg,'live',side_effect=lambda:dict(vals)),patch.object(pg,'mutate',side_effect=change):
    pg.apply();pg.verify();pg.apply();self.assertEqual(vals,{'2':'translucent','23':'translucent'});pg.restore();self.assertEqual(vals,{'2':'adaptive','23':'opaque'});self.assertFalse(state.exists())
 def test_panel_rejects_changed_opacity(self):
  with tempfile.TemporaryDirectory() as td:
   state=Path(td)/'state.json';state.write_text(json.dumps({'before':{'2':'adaptive','23':'opaque'},'after':{'2':'translucent','23':'translucent'}}))
   with patch.object(pg,'STATE',state),patch.object(pg,'live',return_value={'2':'opaque','23':'translucent'}),patch.object(pg,'mutate') as m:
    with self.assertRaises(RuntimeError):pg.restore()
    m.assert_not_called()
if __name__=='__main__':unittest.main()
