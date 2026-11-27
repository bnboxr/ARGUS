import unittest, sys
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(ROOT/'engine'))
from slim_surface import sheet, RGB, OPACITY, CUT, EDGE, HEADER
class SlimRev3(unittest.TestCase):
 def test_shared_material(self):
  im=sheet(760,220,'OBSIDIAN','BOOT')
  self.assertEqual((RGB,OPACITY,CUT,EDGE,HEADER),(6,.55,18,1,30))
  self.assertEqual(im.getpixel((380,90)),(6,6,6,140))
  self.assertEqual(im.getpixel((0,0))[3],0)
  self.assertTrue(all(r==g==b for r,g,b,a in im.getdata()))
 def test_plymouth_wordmark_progress(self):
  p=ROOT/'assets/plymouth/obsidian-forge-30'; im=Image.open(p/'particle-80.png')
  self.assertEqual(im.size,(1200,320));self.assertEqual(im.mode,'RGBA')
  self.assertEqual(im.getpixel((0,0))[3],0)
  q=(p/'obsidian-forge-30.script').read_text();self.assertIn('Plymouth.SetBootProgressFunction',q)
  self.assertIn('Plymouth.SetDisplayPasswordFunction',q)
 def test_common_backdrop(self):
  a=ROOT/'assets'; p=a/'plymouth/obsidian-forge-30/background.png';s=a/'sddm/obsidian-forge-30/background.png';w=a/'wallpaper/obsidian-forge-30.png'
  self.assertEqual(s.read_bytes(),w.read_bytes());self.assertNotEqual(p.read_bytes(),s.read_bytes())
  with Image.open(p) as bp, Image.open(w) as wp:self.assertEqual(bp.size,wp.size)
 def test_sddm_single_card(self):
  q=(ROOT/'assets/sddm/obsidian-forge-30/Main.qml').read_text()
  self.assertEqual(q.count('materialOpacity:.55'),1)
  self.assertIn('argus-wordmark.svg',q);self.assertIn('sddm.login(',q)
  self.assertEqual(q.count('materialOpacity:.92'),3) # separate opaque input controls, one glass card
 def test_grub_selection_light_only(self):
  p=ROOT/'grub/obsidian-os-v30-GRUB-SLIM/grub/obsidian-black-grub-30/select_c.png';r,g,b,a=Image.open(p).convert('RGBA').getpixel((0,0));self.assertEqual((r,g,b,a),(67,24,4,158))
if __name__=='__main__':unittest.main()
