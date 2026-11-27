import unittest,subprocess
from pathlib import Path
R=Path(__file__).resolve().parents[1]
M=(R/'terminal/src/main.cpp').read_text();Q=(R/'terminal/src/quad.h').read_text();C=(R/'terminal/src/control.h').read_text();G=(R/'terminal/src/glass.cpp').read_text()
class Rev16(unittest.TestCase):
 def test_dialog_wiring_and_runtime(self):
  for token in ('ControlDialog d(controlOptions()','applyControl(d.result)','options.save(p)','configureSurface()','configureTerm(t,historyChanged)','setTerminalOpacity','setKeyboardCursorShape','setConfirmMultilinePaste(options.pasteGuard)'):self.assertIn(token,M)
  for token in ('ControlPreview','QColorDialog','QFontDialog','Orbit cycle (seconds)','Maximum FPS','Letter spacing','QDialogButtonBox::Cancel'):self.assertIn(token,C)
  self.assertIn('timer->setInterval(qRound(1000.0/fps))',G)
 def test_live_split_and_reparent(self):
  for token in ('attachSession(t,select);t->startShellProgram()','destination->attachSession(t);','QObject::disconnect(t,nullptr,this,nullptr)','w->split(source,target,orientation)','restoreFocus()','swapPanes(term,target)'):self.assertIn(token,M)
  for token in ('std::unique_ptr<Node>','focusOnly','setPaneMotion','hideHandles','lock(bool on)','layoutDescription'):self.assertIn(token,Q)
  body=M.split('void detachPane(',1)[1].split('void mergePane(',1)[0];self.assertNotIn('startShellProgram',body)
 def test_recording_and_broadcast_guards(self):
  for token in ('QIODevice::NewOnly','QFileDevice::ReadOwner|QFileDevice::WriteOwner','QTermWidget::receivedData','QMessageBox::Yes|QMessageBox::Cancel','if(writable(t)&&!text.isEmpty())','recipients.append','REC %1'):self.assertIn(token,M)
  self.assertIn('not screen-capture protection',M)
 def test_workspace_import_does_not_execute_commands(self):
  body=M.split('void workspaceFile(',1)[1].split('void layoutPreset(',1)[0]
  for token in ('layoutLeaves(o)','n>4','firstDirectory(o)','buildLayout(x,o)'):self.assertIn(token,body)
  self.assertNotIn('sendText',body);self.assertNotIn('startDetached',body)
 def test_profile_and_shortcuts(self):
  for token in ('QTemporaryFile temp','QSaveFile out(path)','Duplicate shortcut; no changes applied','setKey(key)','Edit ANSI palette','Ctrl+Shift+P'):self.assertIn(token,M)
 def test_installer(self):
  subprocess.run(['bash','-n',str(R/'install.sh')],check=True)
  s=(R/'install.sh').read_text();b=s.split('  rev16)',1)[1].split('  rev16-all)',1)[0]
  self.assertIn('terminal/install.sh',b);self.assertNotIn('update-initramfs',b);self.assertNotIn('orbit-lock',b)
  self.assertIn('rev15 --apply',s.split('  rev16-all)',1)[1].split('  rev16-boot)',1)[0]);self.assertIn('setApplicationVersion("0.6.5")',M)
if __name__=='__main__':unittest.main()
