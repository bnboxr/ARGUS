#!/usr/bin/env python3
"""Wallpaper-only lock screen update. No PAM/greeter/QML authentication modification."""
from pathlib import Path
import argparse, hashlib, json, os, shutil, subprocess, sys
ROOT=Path(__file__).resolve().parents[1]
HOME=Path.home()
TARGET=HOME/'.local/share/wallpapers/obsidian-forge-30/lock.png'
SRC=ROOT/'assets/lock/obsidian-lock-wallpaper.png'
CFG=HOME/'.config/kscreenlockerrc'
STATE=HOME/'.local/state/obsidian-forge-30-lock/state.json'
BACKUP=STATE.parent/'kscreenlockerrc.backup'

def call(*args):
 p=subprocess.run(args,capture_output=True,text=True)
 if p.returncode: raise RuntimeError((p.stderr or p.stdout).strip())
 return p.stdout.strip()
def sha(p):return hashlib.sha256(p.read_bytes()).hexdigest()
def read():return json.loads(STATE.read_text())
def inspect():
 print('Lock wallpaper source=',SRC.exists(),'installed=',TARGET.exists(),'state=',STATE.exists())
 print('No changes to KDE lock screen authentication are included.')
def apply():
 if STATE.exists():raise RuntimeError('Already applied; restore before reapplying')
 if TARGET.exists():raise RuntimeError('Target wallpaper already exists: '+str(TARGET))
 if not shutil.which('kwriteconfig6'):raise RuntimeError('kwriteconfig6 not available')
 had=CFG.is_file()
 STATE.parent.mkdir(parents=True,exist_ok=True)
 if had:shutil.copy2(CFG,BACKUP)
 TARGET.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(SRC,TARGET)
 try:
  call('kwriteconfig6','--file','kscreenlockerrc','--group','Greeter','--key','WallpaperPlugin','org.kde.image')
  call('kwriteconfig6','--file','kscreenlockerrc','--group','Greeter','--group','Wallpaper','--group','org.kde.image','--group','General','--key','Image','file://'+str(TARGET))
  data={'had_config':had,'config_hash':sha(CFG),'target_hash':sha(TARGET)}
  STATE.write_text(json.dumps(data,indent=2)+'\n')
  print('LOCK WALLPAPER updated. Unlock behavior remains the default KDE implementation.')
 except Exception:
  if had:shutil.copy2(BACKUP,CFG)
  else:CFG.unlink(missing_ok=True)
  TARGET.unlink(missing_ok=True)
  raise

def verify():
 s=read()
 if sha(CFG)!=s['config_hash'] or sha(TARGET)!=s['target_hash']:
  raise RuntimeError('Configuration or wallpaper changed since apply')
 print('LOCK wallpaper configuration matches, no claim about rendered lock screen.')
def restore():
 s=read();verify()
 if s['had_config']:shutil.copy2(BACKUP,CFG)
 else:CFG.unlink(missing_ok=True)
 TARGET.unlink();STATE.unlink();BACKUP.unlink(missing_ok=True)
 print('LOCK wallpaper restored byte-for-byte')
if __name__=='__main__':
 p=argparse.ArgumentParser();p.add_argument('action',choices=['inspect','apply','verify','restore']);a=p.parse_args()
 try:{'inspect':inspect,'apply':apply,'verify':verify,'restore':restore}[a.action]()
 except Exception as e:print('ERROR:',e,file=sys.stderr);sys.exit(1)
