import unittest, tempfile, os, subprocess
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
class Terminal(unittest.TestCase):
 def test_native_defaults(self):
  source=(ROOT/'terminal/src/main.cpp').read_text()
  self.assertIn('opacityPercent=55',source); self.assertIn('"percent","55"',source)
  self.assertIn('QPainter::CompositionMode_Source',source);self.assertIn('setTerminalOpacity(sheetAlpha()/255.0)',source)
  self.assertIn('QTermWidget(0,stack)',source);self.assertIn('startShellProgram()',source)
  self.assertIn('t->setArgs(initialCommand.mid(1))',source)
  self.assertNotIn('setWindowOpacity(',source)
 def test_install_sets_default_and_restore(self):
  with tempfile.TemporaryDirectory() as d:
   cfg=Path(d)/'.config/kdeglobals';cfg.parent.mkdir();old='[General]\nTerminalService=org.kde.konsole.desktop\n';cfg.write_text(old)
   env=dict(os.environ,OBSIDIAN_TEST_MODE='1',OBSIDIAN_TEST_HOME=d)
   def run(action):
    p=subprocess.run(['python3',str(ROOT/'tools/desktop.py'),action],env=env,capture_output=True,text=True);self.assertEqual(p.returncode,0,p.stdout+p.stderr)
   run('apply');self.assertIn('TerminalService=obsidian-argus.desktop',cfg.read_text());run('verify');run('restore');self.assertEqual(cfg.read_text(),old)
 def test_shell_installers_parse(self):
  for p in [ROOT/'install.sh',ROOT/'terminal/install.sh']:
   self.assertEqual(subprocess.run(['bash','-n',str(p)]).returncode,0)
if __name__=='__main__':unittest.main()
