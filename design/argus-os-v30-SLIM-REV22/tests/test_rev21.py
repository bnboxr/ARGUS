import sys, unittest, tempfile, subprocess
from pathlib import Path
from unittest.mock import patch
R=Path(__file__).resolve().parents[1];sys.path.insert(0,str(R/'tools'))
import ember_nav as nav
import ember_palette as palette
class FakeConfig:
 path='test'
 def __init__(self,values):self.values=dict(values);self.backups=0
 def read(self,g,k):return self.values.get((g,k),'')
 def write(self,g,k,v):self.values[g,k]=v
 def backup(self):self.backups+=1
class FinalPolish(unittest.TestCase):
 def test_nav_rev20_to_current_and_reject_foreign(self):
  with tempfile.TemporaryDirectory() as d:
   d=Path(d);src=d/'src';dest=d/'installed';src.mkdir();dest.mkdir();(dest/'old').write_text('rev20');(src/'new').write_text('rev21')
   with patch.object(nav,'SRC',src),patch.object(nav,'DEST',dest),patch.object(nav,'REV20_SHA',nav.digest(dest)),patch.object(nav.Path,'home',return_value=d):
    nav.install();self.assertEqual(nav.digest(dest),nav.digest(src));nav.install();(dest/'new').write_text('foreign');self.assertRaises(RuntimeError,nav.install)
 def test_palette_repair_preserves_app_content(self):
  orig={('Colors:View','BackgroundNormal'):'5,25,29',('Colors:Window','BackgroundNormal'):'10,20,30',('WM','activeBackground'):'0,40,50',('Colors:Selection','BackgroundNormal'):'0,40,50'}
  c=FakeConfig(orig);palette.apply(c)
  self.assertEqual(c.read('Colors:View','BackgroundNormal'),'5,25,29');self.assertEqual(c.read('Colors:Window','BackgroundNormal'),'10,20,30');self.assertEqual(c.read('WM','activeBackground'),'6,6,6');self.assertEqual(c.read('Colors:Selection','BackgroundNormal'),'91,34,4');self.assertEqual(c.backups,1)
  palette.apply(c);self.assertEqual(c.backups,1)
  g=FakeConfig(orig);palette.apply(g,greeter=True);self.assertEqual(g.read('Colors:View','BackgroundNormal'),'6,6,6')
 def test_split_animation_cancel_and_menu(self):
  h=(R/'terminal/src/quad.h').read_text();m=(R/'terminal/src/main.cpp').read_text()
  self.assertIn('splitMotion.setDuration(180)',h);self.assertIn('stopSplitMotion();\n        if(i<0||i>=4',h);self.assertIn('stopSplitMotion();adjust(node,p)',h);self.assertIn('animatedNode=nullptr',h)
  self.assertIn('class EmberMenu : public QMenu',m);self.assertIn('EmberMenu::sub(menu,',m);self.assertIn('setMask(QRegion(cutPath',m)
 def test_login_auth_preserved_and_no_progress_bar(self):
  s=(R/'assets/sddm/obsidian-forge-30/Main.qml').read_text();f=(R/'assets/sddm/obsidian-forge-30/Facet.qml').read_text();p=(R/'assets/plymouth/obsidian-forge-30/obsidian-forge-30.script').read_text()
  self.assertIn('sddm.login(user.text.trim(),secret.text,sessions.currentIndex)',s);self.assertIn('materialOpacity:.92',s);self.assertIn('material.addColorStop(0,upper)',f);self.assertIn('Plymouth.SetBootProgressFunction(progress_callback)',p);self.assertNotIn('progress_bar',p)
 def test_installer_and_asset_integrity(self):
  subprocess.run(['bash','-n',str(R/'install.sh')],check=True)
  s=(R/'install.sh').read_text();self.assertIn('rev21-all)',s);self.assertIn('rev21-audit)',s)
if __name__=='__main__':unittest.main()
