import json, sys, unittest, subprocess, tempfile
from pathlib import Path
from unittest.mock import patch
R=Path(__file__).resolve().parents[1];sys.path.insert(0,str(R/'tools'))
import ember_panel_order as p
import ember_transition as e
import orbit_shell as q

def row(pid,loc,types):return {'id':pid,'location':loc,'screen':0,'widgets':[{'id':i,'type':t,'index':-1} for i,t in types]}
TOP=row(23,'top',[(3,'org.kde.plasma.kickoff'),(4,'org.kde.plasma.pager'),(6,'org.kde.plasma.marginsseparator'),(7,'org.kde.plasma.systemtray'),(19,'org.kde.plasma.digitalclock'),(26,p.SPACER),(30,p.NAV),(31,'third.party')])
BOTTOM=row(2,'bottom',[(5,'org.kde.plasma.icontasks'),(20,'org.kde.plasma.showdesktop'),(29,'org.kde.plasma.kickoff')])
CFG='[Containments][23][General]\nAppletOrder=3;4;6;7;19;26;30;31\nOther=untouched\n[Containments][2][General]\nAppletOrder=29;20;5\n[Containments][44][General]\nAppletOrder=9;8\n'
class Rev22(unittest.TestCase):
 def test_panel_order_preserves_all_ids_and_unknown_config(self):
  got=p.rewrite(CFG,[TOP,BOTTOM]);self.assertEqual(p.section(got,23)[0],[3,4,30,31,26,6,7,19]);self.assertEqual(p.section(got,2)[0],[5,20,29]);self.assertIn('Other=untouched',got);self.assertEqual(p.section(got,44)[0],[9,8]);self.assertEqual(got,p.rewrite(got,[TOP,BOTTOM]));self.assertIsNone(p.indexed(TOP))
 def test_panel_refuses_stale_duplicate_and_missing_ids(self):
  for bad in (CFG.replace('30;31','30;30'),CFG.replace('30;31','30'),CFG.replace('AppletOrder=29;20;5','Unknown=29;20;5')):
   with self.assertRaises(RuntimeError):p.rewrite(bad,[TOP,BOTTOM])
 def test_lock_is_additive(self):
  source='import QtQuick\nItem {\n    MouseArea {\n        id: lockScreenRoot\n        property bool uiVisible: false\n        property var passwordField: mainBlock.mainPasswordBox; property bool shown: lockScreenRoot.uiVisible\n        DropShadow {\n            id: clockShadow\n        }\n        MainBlock { id: mainBlock; onPasswordResult: password => { authenticator.respond(password) } }\n    }\n}\n'
  s=q.transformed(source,'lock');insert=(q.ASSETS/'lock.insert').read_text();self.assertEqual(s.replace(insert,''),source);self.assertIn('parent: mainBlock.mainPasswordBox',insert);self.assertIn('anchors.fill: parent',insert);self.assertIn('enabled: false',(q.ASSETS/'ArgusOrbitEdge.qml').read_text());self.assertNotIn('onPasswordResult',insert)
 def test_transition_metadata_and_exclusions(self):
  m=json.loads((e.SRC/'metadata.json').read_text());self.assertEqual(m['KPlugin']['Id'],e.ID);self.assertFalse(m['KPlugin']['EnabledByDefault']);self.assertEqual(m['X-KWin-Exclusive-Category'],'toplevel-open-close-animation')
  s=(e.SRC/'contents/code/main.js').read_text();self.assertIn('!w.lockScreen',s);self.assertIn('!w.popupWindow',s);self.assertIn('value2:0.78',s);self.assertNotIn('addFragmentShader',s)
 def test_installer(self):
  s=(R/'install.sh').read_text();self.assertIn('rev22-all)',s);self.assertIn('rev22-finish --confirm',s);self.assertIn('ember_panel_order.py apply --confirm --allow-restart',s);subprocess.run(['bash','-n',str(R/'install.sh')],check=True)
if __name__=='__main__':unittest.main()
