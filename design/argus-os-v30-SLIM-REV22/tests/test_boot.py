import os, subprocess, tempfile, unittest, json, zipfile, hashlib
from pathlib import Path
from PIL import Image
ROOT=Path(__file__).resolve().parents[1]
TOOL=ROOT/'tools/boot.py'

class TestV30(unittest.TestCase):
 def run_cmd(self, root,*args,ok=True):
  e=dict(os.environ,OBSIDIAN_V30_TESTROOT=str(root))
  p=subprocess.run(['python3',str(TOOL),*args],capture_output=True,text=True,env=e)
  if ok:self.assertEqual(p.returncode,0,p.stdout+'\n'+p.stderr)
  else:self.assertNotEqual(p.returncode,0,p.stdout+'\n'+p.stderr)
  return p
 def test_graphics_are_neutral_or_ember(self):
  for p in list((ROOT/'assets/plymouth').rglob('*.png'))+list((ROOT/'assets/sddm').rglob('*.png'))+list((ROOT/'assets/lock').rglob('*.png')):
   im=Image.open(p).convert('RGB').resize((40,30),Image.Resampling.NEAREST)
   self.assertTrue(all(r>=g>=b for r,g,b in im.getdata()),str(p))
 def test_qml_has_actual_login(self):
  q=(ROOT/'assets/sddm/obsidian-forge-30/Main.qml').read_text()
  for t in ['sddm.login(','sessionModel','onLoginFailed','sddm.reboot()','sddm.powerOff()']:
   self.assertIn(t,q)
 def test_plymouth_has_progress_and_password_prompt(self):
  q=(ROOT/'assets/plymouth/obsidian-forge-30/obsidian-forge-30.script').read_text()
  for t in ['Plymouth.SetRefreshFunction','Plymouth.SetDisplayPasswordFunction','Plymouth.SetDisplayQuestionFunction','Plymouth.SetBootProgressFunction']:
   self.assertIn(t,q)
 def test_stage_and_unstage(self):
  with tempfile.TemporaryDirectory() as td:
   root=Path(td)
   self.run_cmd(root,'check');self.run_cmd(root,'stage');self.run_cmd(root,'verify')
   self.assertFalse((root/'boot/grub/grub.cfg').exists())
   self.assertFalse((root/'etc/sddm.conf.d/zzzz-obsidian-forge-30.conf').exists())
   self.run_cmd(root,'stage',ok=False)
   self.run_cmd(root,'unstage','--confirm','UNSTAGE-V30')
   self.assertFalse((root/'usr/share/sddm/themes/obsidian-forge-30').exists())
 def test_sddm_selection_and_restore(self):
  with tempfile.TemporaryDirectory() as td:
   root=Path(td);self.run_cmd(root,'stage')
   self.run_cmd(root,'enable-sddm',ok=False)
   self.run_cmd(root,'enable-sddm','--confirm','ENABLE-SDDM-V30')
   self.run_cmd(root,'verify')
   self.run_cmd(root,'restore-sddm','--confirm','RESTORE-SDDM-V30')
   self.run_cmd(root,'verify')
 def test_sddm_precedence_preserves_vendor_config(self):
  with tempfile.TemporaryDirectory() as td:
   root=Path(td);self.run_cmd(root,'stage')
   path=root/'etc/sddm.conf.d/other.conf';path.parent.mkdir(parents=True,exist_ok=True);path.write_text('[Theme]\nCurrent=old\n')
   self.run_cmd(root,'enable-sddm','--confirm','ENABLE-SDDM-V30')
   self.assertEqual(path.read_text(),'[Theme]\nCurrent=old\n')
   self.assertIn('Current=obsidian-forge-30',(root/'etc/sddm.conf').read_text())
   self.run_cmd(root,'restore-sddm','--confirm','RESTORE-SDDM-V30')
   self.assertFalse((root/'etc/sddm.conf').exists())
 def test_plymouth_activation_restore(self):
  with tempfile.TemporaryDirectory() as td:
   root=Path(td);self.run_cmd(root,'stage')
   self.run_cmd(root,'enable-plymouth','--confirm','ENABLE-PLYMOUTH-V30')
   self.run_cmd(root,'verify')
   self.assertEqual((root/'etc/plymouth-mock-selection').read_text(),'obsidian-forge-30')
   self.run_cmd(root,'unstage','--confirm','UNSTAGE-V30',ok=False)
   self.run_cmd(root,'restore-plymouth','--confirm','RESTORE-PLYMOUTH-V30')
   self.assertEqual((root/'etc/plymouth-mock-selection').read_text(),'text')
   self.run_cmd(root,'unstage','--confirm','UNSTAGE-V30')
 def test_detect_tamper(self):
  with tempfile.TemporaryDirectory() as td:
   root=Path(td);self.run_cmd(root,'stage')
   (root/'usr/share/sddm/themes/obsidian-forge-30/theme.conf').write_text('edited')
   self.run_cmd(root,'verify',ok=False)
   self.run_cmd(root,'unstage','--confirm','UNSTAGE-V30',ok=False)
 def test_existing_theme_refusal(self):
  with tempfile.TemporaryDirectory() as td:
   root=Path(td);p=root/'usr/share/sddm/themes/obsidian-forge-30';p.mkdir(parents=True)
   self.run_cmd(root,'check',ok=False)
 def test_installer_has_no_grub_modification(self):
  code=TOOL.read_text()
  self.assertNotIn('update-grub',code)
  self.assertNotIn('grub-mkconfig',code)
  self.assertNotIn('GRUB_THEME=',code)

if __name__=='__main__':unittest.main(verbosity=2)
