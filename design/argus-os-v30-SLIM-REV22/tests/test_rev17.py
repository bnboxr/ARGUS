import unittest,re,subprocess,xml.etree.ElementTree as ET,json,sys
from pathlib import Path
from PIL import Image
R=Path(__file__).resolve().parents[1]
class Ember(unittest.TestCase):
 def test_native_theme_wiring(self):
  m=(R/'terminal/src/main.cpp').read_text();g=(R/'terminal/src/glass.cpp').read_text();t=(R/'terminal/src/telemetry.h').read_text()
  for key in ['TelemetryPanel','Ctrl+Shift+I','telemetryVisible','Toggle live system panel','0.6.5']:self.assertIn(key,m)
  for key in ['/proc/stat','/proc/meminfo','/proc/loadavg','QStorageInfo::root()','tick.stop()']:self.assertIn(key,t)
  self.assertNotIn('QProcess',t);self.assertIn('QConicalGradient',g);self.assertIn('layer==2?218:90',g)
 def test_source_assets(self):
  for p in (R/'assets').rglob('*.svg'):ET.parse(p)
  for p in ('assets/plymouth/obsidian-forge-30/orbit-00.png','assets/plymouth/obsidian-forge-30/particle-80.png'):
   with Image.open(R/p) as im:self.assertTrue(any(r>g>b and a>128 for r,g,b,a in im.convert('RGBA').getdata()))
  for p in ('assets/sddm/obsidian-forge-30/OrbitEdge.qml','orbit-shell/qml/ArgusOrbitEdge.qml'):
   s=(R/p).read_text();self.assertIn('rgba(255,90,0,',s);self.assertIn('enabled: false',s)
 def test_boot_and_activation(self):
  s=(R/'install.sh').read_text();u=s.split('  rev17)',1)[1].split('  rev17-shell)',1)[0];b=s.split('  rev17-boot)',1)[1].split('  rev16)',1)[0]
  self.assertIn('tools/ember_palette.py',u);self.assertIn('velvet.py desktop-live',u);self.assertNotIn('tools/neutral.py apply',u+b);self.assertIn('grub-script-check',b);self.assertIn('update-initramfs',b)
  self.assertIn('org.argus.ember', (R/'orbit-shell/native/orbit.json').read_text())
  subprocess.run(['bash','-n',str(R/'install.sh')],check=True)
 def test_video_same(self):
  a=R/'assets/sddm/obsidian-forge-30/velvet.mp4';b=R/'assets/live-wallpaper/org.argus.velvet/contents/ui/velvet.mp4';self.assertEqual(a.read_bytes(),b.read_bytes())
 def test_no_interior_changes(self):
  # Renderer does not paint client content; original neutral backgrounds remain.
  s=(R/'orbit-shell/native/orbit.cpp').read_text();self.assertIn('shape.subtracted(clientPath)',s)
  p=(R/'assets/color-schemes/ObsidianForge30.colors').read_text();self.assertIn('[Colors:View]\nBackgroundNormal=6,6,6\nBackgroundAlternate=20,20,20',p)
if __name__=='__main__':unittest.main()
