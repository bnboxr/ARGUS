import sys, unittest, subprocess
from pathlib import Path
from PIL import Image
R=Path(__file__).resolve().parents[1];sys.path.insert(0,str(R/'engine'))
from particle_boot import final_mark
from ember20_boot import stitch
G=R/'grub/obsidian-os-v30-GRUB-SLIM/grub/obsidian-black-grub-30';P=R/'assets/plymouth/obsidian-forge-30';S=R/'assets/sddm/obsidian-forge-30'
class Reference(unittest.TestCase):
 def test_grub_real_runtime_menu(self):
  t=(G/'theme.txt').read_text();self.assertIn('item_pixmap_style = "item_*.png"',t);self.assertIn('selected_item_pixmap_style = "select_*.png"',t);self.assertIn('terminal-box: "console_*.png"',t);self.assertIn('icon_width = 25',t)
  self.assertNotIn('progress_bar',t);self.assertNotIn('menuentry',t)
  for prefix in ['item','select','console']:self.assertEqual(stitch(prefix,710,60).size,(710,60))
  self.assertEqual(Image.open(G/'background.png').size,(1920,1080))
 def test_particle_progress_only(self):
  self.assertEqual(len(list(P.glob('particle-*.png'))),81)
  with Image.open(P/'particle-80.png') as im:
   self.assertEqual(im.getchannel('A').tobytes(),final_mark().getchannel('A').tobytes())
   self.assertTrue(any(r>g>b and a>200 for r,g,b,a in im.getdata()))
  s=(P/'obsidian-forge-30.script').read_text();self.assertIn('Plymouth.SetBootProgressFunction(progress_callback)',s);self.assertNotIn('progress_bar',s);self.assertNotIn('track-',s)
 def test_login_ui_and_lock(self):
  t=(S/'Main.qml').read_text();self.assertIn('source:"ember-wave.png"',t);self.assertIn('width:60*root.density',t);self.assertIn('sddm.login(user.text.trim(),secret.text,sessions.currentIndex)',t)
  self.assertIn('waveEnabled: true',(R/'orbit-shell/qml/lock.insert').read_text());self.assertIn('property bool waveEnabled: false',(R/'orbit-shell/qml/ArgusOrbitEdge.qml').read_text())
 def test_installer(self):
  s=(R/'install.sh').read_text();self.assertIn('rev20-all)',s);subprocess.run(['bash','-n',str(R/'install.sh')],check=True)
