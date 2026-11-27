import importlib.util, unittest, subprocess
from pathlib import Path
from PIL import Image
R=Path(__file__).resolve().parents[1]
def load(name,path):
 s=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(s);s.loader.exec_module(m);return m
G=load('console',R/'tools/grub_console.py');N=load('neutral',R/'tools/neutral.py')
class Rev14(unittest.TestCase):
 def test_console_assets(self):
  d=R/'grub/obsidian-os-v30-GRUB-SLIM/grub/obsidian-black-grub-30';t=(d/'theme.txt').read_text()
  self.assertIn('terminal-box: "console_*.png"',t);self.assertIn('item_height = 42',t)
  for k in ['nw','n','ne','w','c','e','sw','s','se']:
   with Image.open(d/f'console_{k}.png') as im:
    self.assertEqual(im.mode,'RGBA');self.assertTrue(all(r>=g>=b for r,g,b,a in im.getdata()))
 def test_candidate_strict(self):
  old='set theme=/boot/grub/themes/obsidian-black-grub-30/theme.txt\nmenuentry test {\n linux /vmlinuz quiet splash\n initrd /initrd\n}\n'
  block='### BEGIN /etc/grub.d/09_argus_console ###\nset color_normal=light-gray/black\nset color_highlight=white/black\n### END /etc/grub.d/09_argus_console ###\n'
  new=old.replace('menuentry',block+'menuentry',1);G.validate(old,new)
  for bad in (new.replace('quiet splash','nomodeset'),new.replace('initrd /initrd','initrd /other'),new.replace('set theme=','set timeout=2\nset theme=')):
   with self.assertRaises(RuntimeError):G.validate(old,bad)
 def test_hook_shell(self):
  result=subprocess.run(['sh'],input=G.BODY,capture_output=True,check=True).stdout.decode();self.assertIn('set color_normal=light-gray/black',result);self.assertNotIn('gfxpayload',result)
 def test_neutral_helpers(self):
  self.assertTrue(N.colored('#007a88'));self.assertFalse(N.colored('170,170,170'));self.assertEqual(N.neutral(6),'6,6,6')
 def test_installer(self):
  text=(R/'install.sh').read_text();u=text.split('  rev14)',1)[1].split('  rev14-boot)',1)[0];b=text.split('  rev14-boot)',1)[1].split('  neutral)',1)[0]
  for k in ['terminal/install.sh','tools/neutral.py apply','tools/identity.py apply','tools/velvet.py desktop-live']:self.assertIn(k,u)
  for k in ['tools/grub_console.py apply','tools/neutral.py apply --sddm','update-initramfs -u -k all']:self.assertIn(k,b)
if __name__=='__main__':unittest.main()
