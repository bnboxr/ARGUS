import unittest,sys,tempfile,shutil,hashlib,subprocess
from pathlib import Path
from unittest.mock import patch
R=Path(__file__).resolve().parents[1];sys.path.insert(0,str(R/'tools'))
import ember_nav as nav
class Signature(unittest.TestCase):
 def test_unique_pins(self):
  self.assertEqual(nav.unique_pins(['preferred://filemanager','preferred://terminal','applications:obsidian-argus.desktop','applications:org.kde.konsole.desktop','preferred://filemanager','preferred://browser']),['preferred://filemanager','applications:obsidian-argus.desktop','preferred://browser'])
 def test_upgrade_nav_and_reject_foreign(self):
  with tempfile.TemporaryDirectory() as t:
   t=Path(t);src=t/'src';dest=t/'installed';src.mkdir();dest.mkdir();(dest/'old').write_text('old');(src/'new').write_text('new');old=nav.digest(dest)
   with patch.object(nav,'SRC',src),patch.object(nav,'DEST',dest),patch.object(nav,'REV18_SHA',old),patch.object(nav.Path,'home',return_value=t):
    nav.install();self.assertEqual(nav.digest(dest),nav.digest(src));self.assertEqual(len(list((t/'.local/state/argus-ember19').glob('nav-before-*'))),1)
    (dest/'new').write_text('foreign');self.assertRaises(RuntimeError,nav.install)
 def test_ui_wiring(self):
  s=(R/'terminal/src/main.cpp').read_text();self.assertIn('telemetry->setForeground(options.foreground)',s);self.assertIn('QScrollBar::handle:vertical:hover',s);self.assertIn('options.fps,options.inactive',s)
  q=(R/'assets/plasmoids/org.argus.embernav/contents/ui/main.qml').read_text();self.assertIn('model.IsActive',q);self.assertIn('model.AppId',q);self.assertNotIn('lastLaunch',q)
  for p in ('assets/sddm/obsidian-forge-30/OrbitEdge.qml','orbit-shell/qml/ArgusOrbitEdge.qml'):
   s=(R/p).read_text();self.assertIn('rgba(255,239,197,',s);self.assertIn('enabled: false',s)
 def test_install(self):
  subprocess.run(['bash','-n',str(R/'install.sh')],check=True)
  subprocess.run(['bash','-n',str(R/'orbit-shell/install-native.sh')],check=True)
  s=(R/'install.sh').read_text();self.assertIn('rev19-all)',s);self.assertIn('SDDM preview correct?',s);self.assertIn('Lock preview correct?',s)
  self.assertIn('10fb0d212f6f5ba69f839674ba4ae5019a3100e10a145bd814556ccc6c249b90',(R/'tools/velvet.py').read_text())
if __name__=='__main__':unittest.main()
