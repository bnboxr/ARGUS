#!/usr/bin/env python3
"""Install ARGUS cursor assets, never replace an unrelated existing theme."""
from pathlib import Path
import os,shutil,tempfile,subprocess
from velvet import digest
ROOT=Path(__file__).resolve().parents[1];SOURCE=ROOT/'assets/cursors/ArgusEmber'
def apply():
 if os.geteuid()==0:raise RuntimeError('Normal Plasma user required')
 dest=Path.home()/'.local/share/icons/ArgusEmber'
 if dest.is_symlink():raise RuntimeError('Unsafe cursor destination')
 if dest.exists():
  if digest(dest)!=digest(SOURCE):raise RuntimeError('Existing cursor theme differs; no overwrite')
 else:
  dest.parent.mkdir(parents=True,exist_ok=True)
  with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
   stage=Path(tmp)/dest.name;shutil.copytree(SOURCE,stage);stage.rename(dest)
 cmd=shutil.which('plasma-apply-cursortheme')
 if not cmd:print('Cursor staged; select ARGUS Ember in System Settings > Cursors');return
 subprocess.run([cmd,'ArgusEmber'],check=True)
 print('ARGUS Ember cursor selected; fallback roles use Breeze. Relogin if a client caches the cursor.')
if __name__=='__main__':apply()
