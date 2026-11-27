#!/usr/bin/env python3
"""Stage and enable the ARGUS KWin transition; verify D-Bus and recover prior effect settings on failure."""
import argparse, os, subprocess, tempfile, shutil
from pathlib import Path
from velvet import digest
ID='org.argus.embertransition'
SRC=Path(__file__).resolve().parents[1]/'assets/kwin-effects'/ID
DEST=Path(os.getenv('XDG_DATA_HOME',Path.home()/'.local/share'))/'kwin/effects'/ID
KEYS=(ID+'Enabled','scaleEnabled','fadeEnabled','glideEnabled')
def run(*args):
    return subprocess.run(args,check=True,text=True,capture_output=True,timeout=30).stdout.strip()
def dbus(*args):return run('qdbus6','org.kde.KWin','/Effects',*args)
def loaded():return dbus('org.kde.kwin.Effects.loadedEffects').split()
def write(key,val):
    cmd=['kwriteconfig6','--file','kwinrc','--group','Plugins','--key',key]
    run(*cmd,*(['--delete'] if val=='' else [val]))
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('action',choices=['inspect','apply']);p.add_argument('--confirm',action='store_true');a=p.parse_args()
    if os.geteuid()==0:raise RuntimeError('Run as Plasma user')
    if a.action=='inspect':print('Package:',DEST.is_dir(),'Effect loaded:',ID in loaded());return
    if not a.confirm:raise RuntimeError('--confirm required')
    old=loaded(); prior={k:run('kreadconfig6','--file','kwinrc','--group','Plugins','--key',k) for k in KEYS}
    if DEST.is_symlink() or (DEST.exists() and (not DEST.is_dir() or digest(DEST)!=digest(SRC))):raise RuntimeError('Unmanaged effect package; refusing overwrite')
    if not DEST.exists():
        DEST.parent.mkdir(parents=True,exist_ok=True)
        with tempfile.TemporaryDirectory(dir=DEST.parent) as d:
            t=Path(d)/ID;shutil.copytree(SRC,t);t.rename(DEST)
    state=Path.home()/'.local/state/argus-ember22';state.mkdir(parents=True,exist_ok=True)
    import json
    b=Path(tempfile.mkdtemp(prefix='effect-',dir=state));(b/'before.json').write_text(json.dumps(prior,indent=2))
    try:
        for k in KEYS:write(k,'true' if k==KEYS[0] else 'false')
        for name in ('scale','fade','glide'):
            if name in loaded():dbus('org.kde.kwin.Effects.unloadEffect',name)
        run('qdbus6','org.kde.KWin','/KWin','reconfigure')
        if ID not in loaded():dbus('org.kde.kwin.Effects.loadEffect',ID)
        if ID not in loaded() or any(x in loaded() for x in ('scale','fade','glide')):raise RuntimeError('Effect activation not verified')
    except BaseException:
        for k,v in prior.items():write(k,v)
        if ID not in old and ID in loaded():dbus('org.kde.kwin.Effects.unloadEffect',ID)
        run('qdbus6','org.kde.KWin','/KWin','reconfigure')
        for name in ('scale','fade','glide'):
            if name in old and name not in loaded():dbus('org.kde.kwin.Effects.loadEffect',name)
        raise
    print('ARGUS transition loaded; prior settings:',b,'; visual test required')
if __name__=='__main__':main()
