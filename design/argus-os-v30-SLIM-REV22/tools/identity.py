#!/usr/bin/env python3
"""User-scoped REV10 avatar and narrowly guarded legacy logout cosmetic repair."""
import argparse, os, re, shutil, stat, subprocess, sys, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
HOME=Path.home()
AVATAR=ROOT/'assets/identity/avatar.png'
FACE=HOME/'.face'
LINK=HOME/'.face.icon'
LOGOUT=HOME/'.local/share/plasma/look-and-feel/org.obsidian.desktop/contents/logout/Logout.qml'
STATE=HOME/'.local/state/argus-identity-rev10'

def safe_user_file(p):
    st=p.lstat()
    if not stat.S_ISREG(st.st_mode) or st.st_uid!=os.getuid():
        raise RuntimeError('Not a regular user-owned file: '+str(p))
    if p.resolve()!=p.absolute():raise RuntimeError('Symlink in path: '+str(p))

def atomic(p,data):
    safe_user_file(p)
    fd,name=tempfile.mkstemp(prefix='.argus-rev10-',dir=p.parent)
    try:
        with os.fdopen(fd,'wb') as f:
            f.write(data); f.flush(); os.fsync(f.fileno())
        os.chmod(name,stat.S_IMODE(p.stat().st_mode)); os.replace(name,p)
    finally:
        if os.path.exists(name):os.unlink(name)

def backup(p):
    STATE.mkdir(parents=True,exist_ok=True)
    dst=Path(tempfile.mkdtemp(prefix='before-',dir=STATE))/p.name
    shutil.copy2(p,dst); print('Backup:',dst); return dst

def avatar(apply):
    safe_user_file(FACE)
    if not LINK.is_symlink() or LINK.resolve()!=FACE.resolve():
        raise RuntimeError('Unexpected .face.icon; use System Settings > Users instead')
    if FACE.read_bytes()==AVATAR.read_bytes():print('Avatar already ARGUS');return
    print('Avatar to replace:',FACE)
    if apply:
        backup(FACE); atomic(FACE,AVATAR.read_bytes()); print('Avatar ARGUS installed. .face.icon and AccountsService path unchanged.')

def guard(text):
    # Repair only an unambiguous, standalone cosmetic requestPaint invocation.
    # Do not rewrite signals, auth handlers or other expressions.
    lines=text.splitlines(keepends=True)
    if len(lines)<79:return None
    line=lines[78]
    m=re.fullmatch(r'([ \t]*)([A-Za-z_][A-Za-z_0-9]*)\.requestPaint\(\);?[ \t]*(\r?\n)?',line)
    if not m:return None
    indent,obj,nl=m.groups(); lines[78]=f'{indent}if ({obj} && typeof {obj}.requestPaint === "function") {obj}.requestPaint();'+(nl or '')
    return ''.join(lines)

def logout(apply):
    if not LOGOUT.exists():print('Legacy logout not present');return
    safe_user_file(LOGOUT); text=LOGOUT.read_text(); new=guard(text)
    if new is None:
        print('Legacy logout: no automatic edit; line 79 is not an isolated call (or already fixed).')
        for i,line in enumerate(text.splitlines(),1):
            if 72<=i<=85:print(f'{i}: {line}')
        return
    print('Legacy logout: guard isolated requestPaint call at line 79.')
    if apply:backup(LOGOUT);atomic(LOGOUT,new.encode());print('Legacy logout cosmetic guard installed.')

def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('action',choices=['inspect','apply']); a=p.parse_args()
    if os.geteuid()==0:raise RuntimeError('Run as normal Plasma user, not sudo')
    avatar(a.action=='apply'); logout(a.action=='apply')
if __name__=='__main__':
    try:main()
    except Exception as e:print('ERROR:',e,file=sys.stderr);sys.exit(1)
