import os, tempfile, subprocess, json, unittest
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
TOOL=ROOT/'tools/lock.py'
class LockTest(unittest.TestCase):
 def test_exact_restore(self):
  with tempfile.TemporaryDirectory() as td:
   home=Path(td)/'home';home.mkdir()
   cfg=home/'.config/kscreenlockerrc';cfg.parent.mkdir();original='[Daemon]\nLockOnResume=true\n[Greeter]\nWallpaperPlugin=org.kde.image\n';cfg.write_text(original)
   bin=Path(td)/'bin';bin.mkdir()
   exe=bin/'kwriteconfig6';exe.write_text('#!/bin/sh\nprintf "\\n# test kwriteconfig6 applied" >> "$HOME/.config/kscreenlockerrc"\n');exe.chmod(0o755)
   env=dict(os.environ,HOME=str(home),PATH=str(bin)+':'+os.environ['PATH'])
   def run(*args):
    p=subprocess.run(['python3',str(TOOL),*args],env=env,capture_output=True,text=True)
    self.assertEqual(p.returncode,0,p.stdout+p.stderr)
   run('inspect');run('apply');run('verify');run('restore')
   self.assertEqual(cfg.read_text(),original)
   self.assertFalse((home/'.local/share/wallpapers/obsidian-forge-30/lock.png').exists())
if __name__=='__main__':unittest.main(verbosity=2)
