import importlib.util, unittest, tempfile, json
from pathlib import Path
R=Path(__file__).resolve().parents[1]
spec=importlib.util.spec_from_file_location('orbit_shell',R/'tools/orbit_shell.py'); S=importlib.util.module_from_spec(spec);spec.loader.exec_module(S)
class Rev15(unittest.TestCase):
 def test_panel_insert_exact(self):
  source='import QtQuick\nItem {\n    id: root\n    Item { id: floatingTranslucentItem }\n    Keys.onEscapePressed: {\n        root.parent.focus = false\n    }\n}\n'
  actual=S.transformed(source,'panel'); self.assertIn('ArgusOrbitEdge',actual)
  self.assertEqual(actual.replace((S.ASSETS/'panel.insert').read_text(),''),source)
 def test_lock_insert_preserves_auth(self):
  source='import QtQuick\nItem {\n    MouseArea {\n        id: lockScreenRoot\n        property bool uiVisible: false\n        WallpaperFader { state: lockScreenRoot.uiVisible ? "on" : "off"; property var passwordField: mainBlock.mainPasswordBox }\n        DropShadow {\n            id: clockShadow\n        }\n        MainBlock { id: mainBlock; onPasswordResult: password => { authenticator.respond(password) } }\n    }\n}\n'
  actual=S.transformed(source,'lock');self.assertEqual(actual.replace((S.ASSETS/'lock.insert').read_text(),''),source)
  self.assertIn('authenticator.respond(password)',actual)
 def test_refuses_unknown_or_double_patch(self):
  for kind in S.SPECS:
   with self.assertRaises(RuntimeError):S.transformed('import QtQuick\nItem {}',kind)
   with self.assertRaises(RuntimeError):S.transformed(S.MARK,kind)
 def test_qml_noninteractive(self):
  q=(S.ASSETS/'ArgusOrbitEdge.qml').read_text();self.assertIn('enabled: false',q);self.assertIn('9000',q);self.assertNotIn('MouseArea',q)
  for kind in S.SPECS:self.assertNotIn('authenticator',(S.ASSETS/(kind+'.insert')).read_text())
 def test_native_metadata_and_abi(self):
  d=R/'orbit-shell/native';meta=json.loads((d/'orbit.json').read_text());self.assertEqual(meta['KPlugin']['Id'],'org.argus.ember');self.assertFalse(meta['KPlugin']['EnabledByDefault'])
  c=(d/'orbit.cpp').read_text();self.assertIn('QConicalGradient',c);self.assertIn('shape.subtracted(clientPath)',c);self.assertIn('clock.elapsed()%9000',c);self.assertIn('timer.stop()',c)
  self.assertIn('KDecoration3::KDecoration',(d/'CMakeLists.txt').read_text())
 def test_installer_stages(self):
  s=(R/'install.sh').read_text().split('  rev15)',1)[1].split('  rev14)',1)[0];self.assertIn('rev14 --apply',s);self.assertIn('install-native.sh --confirm',s);self.assertIn('orbit-panel)',s);self.assertIn('orbit-lock)',s)
if __name__=='__main__':unittest.main()
