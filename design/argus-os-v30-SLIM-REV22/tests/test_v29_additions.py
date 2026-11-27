import configparser, unittest, re, xml.etree.ElementTree as ET
from pathlib import Path
from PIL import Image
from test_glass import render
ROOT=Path(__file__).resolve().parents[1]; A=ROOT/'assets'
class V30(unittest.TestCase):
 def test_frame_no_horizontal_periodic_highlight(self):
  p=A/'aurorae/ObsidianForge30/decoration.svg'
  for name in ['decoration-top','decoration-bottom','decoration-inactive-top']:
   im=render(p,name)
   for y in range(im.height):
    vals=[im.getpixel((x,y)) for x in range(1,im.width-1)]
    # Only the 1px edge may carry the static orbit glint, never the material.
    if y not in (0,im.height-1):self.assertEqual(len(set(vals)),1,(name,y))
    else:self.assertTrue(all(r>=g>=b for r,g,b,a in vals),(name,y))
 def test_css_preserves_caps_and_native_width(self):
  css=(A/'konsole/tabs.css.in').read_text()
  self.assertIn('border-width:3px 22px 1px 22px',css)
  self.assertIn('ExpandTabWidth\',\'false\'',(ROOT/'tools/desktop.py').read_text())
  for p in (A/'konsole').glob('tab-*.png'):
   im=Image.open(p).convert('RGBA');self.assertEqual(im.size,(220,40));self.assertEqual(im.getpixel((1,1))[3],0);self.assertGreater(im.getpixel((110,20))[3],135)
 def test_kvantum_sections_match_drawn_ids(self):
  p=A/'kvantum/ObsidianForge30';c=configparser.ConfigParser(interpolation=None);c.read(p/'ObsidianForge30.kvconfig')
  ids={x.get('id') for x in ET.parse(p/'ObsidianForge30.svg').iter()}
  for name in ['Toolbar','ScrollbarSlider','GroupBox','RadioButton','CheckBox','ProgressbarContents','DockTitle']:
   self.assertIn(name,c)
   k=c[name]['interior.element'];self.assertIn(k+'-normal',ids);self.assertIn(k+'-focused',ids)
 def test_plymouth_particle_progress(self):
  p=A/'plymouth/obsidian-forge-30';files=sorted(p.glob('particle-*.png'));self.assertEqual(len(files),81)
  self.assertFalse(list(p.glob('track-*.png')))
  for f in files:
   with Image.open(f) as im:self.assertEqual(im.size,(1200,320));self.assertEqual(im.mode,'RGBA')
  q=(p/'obsidian-forge-30.script').read_text();self.assertIn('Plymouth.SetBootProgressFunction(progress_callback)',q);self.assertIn('question_sprite.SetZ(200)',q)
 def test_lock_wallpaper_shared_velvet(self):
  p=A/'lock/obsidian-lock-wallpaper.png';q=A/'wallpaper/obsidian-forge-30.png'
  self.assertEqual(p.read_bytes(),q.read_bytes())
if __name__=='__main__':unittest.main()
