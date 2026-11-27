#!/usr/bin/env python3
"""REV15 cosmetic QML overlays for the installed Plasma 6.7 shell.
Original authentication, panel containment, input handling and system services are unchanged.
"""
import argparse, hashlib, json, os, re, shutil, stat, subprocess, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
ASSETS=ROOT/'orbit-shell/qml'
SHELL=Path('/usr/share/plasma/shells/org.kde.plasma.desktop/contents')
STATE=Path('/var/lib/argus-orbit-rev15')
MARK='// ARGUS REV15 cosmetic overlay:'
SPECS={'panel':('views/Panel.qml','    Keys.onEscapePressed: {','floatingTranslucentItem'),
       'lock':('lockscreen/LockScreenUi.qml','        DropShadow {\n            id: clockShadow','lockScreenRoot.uiVisible')}
def sha(data):return hashlib.sha256(data).hexdigest()
def transformed(source,kind):
    _,anchor,required=SPECS[kind]
    if MARK in source:raise RuntimeError('Already patched; use status')
    if source.count(anchor)!=1 or required not in source or 'import QtQuick' not in source:
        raise RuntimeError('Unsupported upstream QML structure; refusing to modify '+kind)
    if kind=='lock' and not all(x in source for x in ('id: mainBlock','mainBlock.mainPasswordBox','id: lockScreenRoot')):
        raise RuntimeError('Unsupported native authentication layout')
    insert=(ASSETS/(kind+'.insert')).read_text()
    return source.replace(anchor,insert+anchor,1)
def atomic(path,data,mode=0o644):
    fd,tmp=tempfile.mkstemp(prefix='.argus-orbit-',dir=path.parent)
    try:
        with os.fdopen(fd,'wb') as f:f.write(data);f.flush();os.fsync(f.fileno())
        os.chmod(tmp,mode);os.replace(tmp,path)
    finally:
        if os.path.exists(tmp):os.unlink(tmp)
def check_file(p):
    if p.is_symlink() or not p.is_file() or p.stat().st_uid!=0:raise RuntimeError('Expected regular root-owned file: '+str(p))
def formatter():
    for p in [shutil.which('qmlformat'),'/usr/lib/qt6/bin/qmlformat','/usr/lib/x86_64-linux-gnu/qt6/bin/qmlformat']:
        if p and Path(p).is_file():return p
    raise RuntimeError('qmlformat missing: install qt6-declarative-dev-tools')
def syntax(data,fmt):
    with tempfile.TemporaryDirectory() as t:
        p=Path(t)/'Check.qml';p.write_bytes(data)
        proc=subprocess.run([fmt,str(p)],capture_output=True,text=True,timeout=30)
        if proc.returncode:raise RuntimeError('QML syntax: '+proc.stderr)
def inspect(kind,apply=False):
    path=SHELL/SPECS[kind][0];edge=path.parent/'ArgusOrbitEdge.qml';record=STATE/(kind+'.json');backup=STATE/(kind+'.before.qml')
    check_file(path);old=path.read_bytes();expected=(ASSETS/'ArgusOrbitEdge.qml').read_bytes()
    if record.exists():
        check_file(record);check_file(backup);s=json.loads(record.read_text())
        if sha(old)==s['patched'] and edge.is_file() and not edge.is_symlink() and sha(edge.read_bytes())==s['edge']:
            check_file(edge)
            original=backup.read_bytes()
            if sha(original)!=s['original']:raise RuntimeError('Original QML backup mismatch: '+kind)
            wanted=transformed(original.decode(),kind).encode()
            if edge.read_bytes()!=expected or old!=wanted:
                print(kind+': verified previous overlay; new cosmetic resources available')
                if apply:
                    fmt=formatter();syntax(expected,fmt);syntax(wanted,fmt)
                    prior=edge.read_bytes();prior_record=record.read_bytes()
                    with tempfile.TemporaryDirectory(prefix=kind+'-update-',dir=STATE) as scratch:
                        # retain a persistent copy before changing the registered overlay
                        saved=Path(tempfile.mkdtemp(prefix=kind+'-overlay-before-',dir=STATE))
                        (saved/'edge.qml').write_bytes(prior);(saved/'shell.qml').write_bytes(old);(saved/'record.json').write_bytes(prior_record)
                        try:
                            if path.read_bytes()!=old or edge.read_bytes()!=prior:raise RuntimeError('Overlay changed concurrently')
                            atomic(edge,expected);atomic(path,wanted,s['mode'])
                            s['edge']=sha(expected);s['patched']=sha(wanted)
                            atomic(record,json.dumps(s,indent=2).encode(),0o600)
                        except BaseException:
                            atomic(edge,prior);atomic(path,old,s['mode']);atomic(record,prior_record,0o600);raise
                    print(kind+': new overlay installed; backup:',saved)
                return
            print(kind+': already installed and verified');return
        raise RuntimeError(kind+': upstream or overlay changed since installation; inspect before reinstalling')
    if edge.exists() or edge.is_symlink() or backup.exists():raise RuntimeError('Existing unmanaged overlay/backup: '+kind)
    new=transformed(old.decode(),kind).encode();print(kind+': verified insertion anchor; original SHA256 '+sha(old))
    if not apply:return
    fmt=formatter();syntax(new,fmt);syntax(expected,fmt)
    STATE.mkdir(mode=0o700,parents=True,exist_ok=True)
    if STATE.is_symlink() or STATE.stat().st_uid!=0:raise RuntimeError('Unsafe state directory')
    mode=stat.S_IMODE(path.stat().st_mode)
    atomic(backup,old,0o600)
    try:
        if path.read_bytes()!=old:raise RuntimeError('QML changed concurrently')
        atomic(edge,expected);atomic(path,new,mode)
        if path.read_bytes()!=new or edge.read_bytes()!=expected:raise RuntimeError('Installed QML differs')
        atomic(record,json.dumps({'original':sha(old),'patched':sha(new),'edge':sha(expected),'mode':mode},indent=2).encode(),0o600)
    except BaseException:
        if path.read_bytes()==new:atomic(path,old,mode)
        if edge.is_file() and not edge.is_symlink() and edge.read_bytes()==expected:edge.unlink()
        backup.unlink(missing_ok=True);raise
    print(kind+': installed cosmetic overlay; backup '+str(backup))
def recover(kind):
    path=SHELL/SPECS[kind][0];edge=path.parent/'ArgusOrbitEdge.qml';record=STATE/(kind+'.json');backup=STATE/(kind+'.before.qml')
    for p in (path,record,backup,edge):check_file(p)
    s=json.loads(record.read_text());old=backup.read_bytes()
    if sha(old)!=s['original'] or sha(path.read_bytes())!=s['patched'] or sha(edge.read_bytes())!=s['edge']:raise RuntimeError('Conflict, no files changed')
    atomic(path,old,s['mode']);edge.unlink();record.unlink();backup.unlink();print(kind+': emergency recovery complete')
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('action',choices=['inspect','apply','recover']);p.add_argument('component',choices=['panel','lock']);p.add_argument('--confirm',action='store_true');a=p.parse_args()
    if os.geteuid()!=0:raise RuntimeError('Use sudo')
    if a.action!='inspect' and not a.confirm:raise RuntimeError('Explicit --confirm required')
    if a.action=='recover':recover(a.component);return
    v=subprocess.check_output(['dpkg-query','-W','-f=${Version}','plasma-desktop'],text=True).strip()
    if not re.match(r'^(?:\d+:)?6\.7\.',v):raise RuntimeError('Only Plasma Desktop 6.7.x is supported; found '+v)
    inspect(a.component,a.action=='apply')
if __name__=='__main__':
    try:main()
    except Exception as e:raise SystemExit('ERROR: '+str(e))
