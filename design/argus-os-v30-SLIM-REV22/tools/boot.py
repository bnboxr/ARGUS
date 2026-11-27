#!/usr/bin/env python3
"""Obsidian 30 Plymouth + SDDM: stage-only by default, explicit opt-in and rollback.
GRUB, Plasma panels and KWin are intentionally outside the write set.
"""
import argparse, hashlib, json, os, re, shutil, subprocess, sys, tempfile, stat
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TESTROOT = os.environ.get('OBSIDIAN_V30_TESTROOT')
PREFIX = Path(TESTROOT) if TESTROOT else Path('/')
STATE = PREFIX/'var/lib/obsidian-forge-30/postgrub-state.json'
SDDM = PREFIX/'usr/share/sddm/themes/obsidian-forge-30'
PLY = PREFIX/'usr/share/plymouth/themes/obsidian-forge-30'
SNIPPET = PREFIX/'etc/sddm.conf'
SDDM_BACKUP = STATE.parent/'sddm.conf.before'
SOURCES = {'sddm': ROOT/'assets/sddm/obsidian-forge-30', 'plymouth':ROOT/'assets/plymouth/obsidian-forge-30'}
TARGETS = {'sddm': SDDM, 'plymouth': PLY}
SDDM_CONTENT = '[Theme]\nCurrent=obsidian-forge-30\n'

def ensure_root():
    if not TESTROOT and os.geteuid() != 0:
        raise RuntimeError('Use sudo only for installation of system themes')

def tree_hash(folder):
    h = hashlib.sha256()
    if not folder.is_dir(): raise RuntimeError('Missing directory: '+str(folder))
    for f in sorted(folder.rglob('*')):
        if f.is_symlink(): raise RuntimeError('Unexpected symlink: '+str(f))
        if f.is_file():
            h.update(str(f.relative_to(folder)).encode())
            h.update(hashlib.sha256(f.read_bytes()).digest())
    return h.hexdigest()

def run(*cmd):
    if TESTROOT:
        if cmd[0] == 'plymouth-set-default-theme' and len(cmd) == 1:
            p=PREFIX/'etc/plymouth-mock-selection'
            return p.read_text().strip() if p.exists() else 'text'
        if cmd[0] == 'plymouth-set-default-theme' and cmd[1]=='-R':
            p=PREFIX/'etc/plymouth-mock-selection';p.parent.mkdir(parents=True,exist_ok=True);p.write_text(cmd[2]);return ''
        return ''
    p = subprocess.run(cmd,capture_output=True,text=True,timeout=180)
    if p.returncode: raise RuntimeError('Command failed: '+' '.join(cmd)+'; '+(p.stderr or p.stdout).strip())
    return p.stdout.strip()

def state_get():
    if not STATE.exists(): raise RuntimeError('No stage state. Run stage first')
    return json.loads(STATE.read_text())

def state_save(s):
    STATE.parent.mkdir(parents=True,exist_ok=True)
    tmp=STATE.with_suffix('.tmp')
    tmp.write_text(json.dumps(s,indent=2,ensure_ascii=False)+'\n')
    os.replace(tmp,STATE)

def check():
    for kind,source in SOURCES.items():
        tree_hash(source)
        if TARGETS[kind].exists():
            raise RuntimeError('Refusing to overwrite '+str(TARGETS[kind]))
    if STATE.exists():raise RuntimeError('Already staged; use verify instead of re-staging')
    print('PREFLIGHT OK: 2 unique themes; no GRUB/KWin/panels changes')

def stage():
    ensure_root();check()
    state={'staged':{},'active':{'plymouth':False,'sddm':False},'original_plymouth':None}
    done=[]
    try:
        for kind,source in SOURCES.items():
            target=TARGETS[kind];target.parent.mkdir(parents=True,exist_ok=True)
            shutil.copytree(source,target,symlinks=False)
            done.append(target);state['staged'][kind]=tree_hash(target)
        state_save(state)
        print('STAGED: Plymouth30 + SDDM30 assets only. GRUB unchanged by this operation.')
    except BaseException:
        for d in reversed(done):shutil.rmtree(d,ignore_errors=True)
        raise

def verify():
    s=state_get()
    for kind,h in s['staged'].items():
        if tree_hash(TARGETS[kind]) != h: raise RuntimeError('Stage hash mismatch: '+kind)
    active_sddm = effective_sddm() == 'obsidian-forge-30'
    if s['active']['sddm'] and not active_sddm: raise RuntimeError('SDDM state/config mismatch')
    current = run('plymouth-set-default-theme') if TESTROOT or shutil.which('plymouth-set-default-theme') else 'unavailable'
    if s['active']['plymouth'] and current!='obsidian-forge-30':raise RuntimeError('Plymouth selection changed')
    print('VERIFIED: staged assets; script-state SDDM=',s['active']['sddm'],'Plymouth=',current)
    print('This is not a live greeter, Plymouth animation or lockscreen rendering test.')

def inspect():
    print('OBSIDIAN V30 POST-GRUB / read-only')
    for k,t in TARGETS.items():print(k, 'source=',SOURCES[k].is_dir(),'installed=',t.is_dir())
    print('state=',STATE.exists(),'local sddm config=',SNIPPET.exists())
    print('grub not modified by this kit')
    print('effective SDDM theme:',effective_sddm())
    print('plymouth util=',shutil.which('plymouth-set-default-theme'))
    print('sddm Qt6 greeter=',shutil.which('sddm-greeter-qt6'))

def theme_current(raw):
    section=''; value=None
    for line in raw.splitlines():
        if re.match(r'^\s*\[.*\]\s*$',line): section=line.strip()[1:-1]
        elif section=='Theme' and re.match(r'^\s*Current\s*=',line):value=line.split('=',1)[1].strip()
    return value

def effective_sddm():
    value=None
    for directory in (PREFIX/'usr/lib/sddm/sddm.conf.d',PREFIX/'etc/sddm.conf.d'):
        for f in sorted(directory.glob('*.conf')):
            v=theme_current(f.read_text(errors='strict'))
            if v is not None:value=v
    if SNIPPET.is_file():
        v=theme_current(SNIPPET.read_text())
        if v is not None:value=v
    return value

def set_theme(raw):
    # Update only Current in the highest-precedence local file; preserve other groups.
    lines=raw.splitlines(keepends=True);sections=[]
    for i,line in enumerate(lines):
        if re.match(r'^\s*\[Theme\]\s*$',line):sections.append(i)
    if len(sections)>1:raise RuntimeError('Duplicate [Theme] sections; inspect manually')
    if not sections:return raw+('\n' if raw and not raw.endswith('\n') else '')+'\n[Theme]\nCurrent=obsidian-forge-30\n'
    start=sections[0];end=next((i for i in range(start+1,len(lines)) if re.match(r'^\s*\[.*\]\s*$',lines[i])),len(lines))
    found=[i for i in range(start+1,end) if re.match(r'^\s*Current\s*=',lines[i])]
    if len(found)>1:raise RuntimeError('Multiple Current keys in local SDDM config')
    if found:lines[found[0]]='Current=obsidian-forge-30\n'
    else:
        if not lines[start].endswith('\n'):lines[start]+='\n'
        lines.insert(start+1,'Current=obsidian-forge-30\n')
    return ''.join(lines)

def atomic_write(p,raw,mode=0o644):
    if p.is_symlink() or (p.exists() and not p.is_file()):raise RuntimeError('Unsafe config target '+str(p))
    p.parent.mkdir(parents=True,exist_ok=True)
    fd,tmp=tempfile.mkstemp(prefix='.obsidian-',dir=p.parent)
    try:
        with os.fdopen(fd,'wb') as f:f.write(raw);f.flush();os.fsync(f.fileno())
        os.chmod(tmp,mode);os.replace(tmp,p)
    finally:
        if os.path.exists(tmp):os.unlink(tmp)

def enable_sddm(confirm):
    ensure_root();verify()
    if confirm!='ENABLE-SDDM-V30':raise RuntimeError('Explicit confirmation required, after greeter test')
    s=state_get()
    if s['active']['sddm']:raise RuntimeError('Already enabled')
    if not TESTROOT and not shutil.which('sddm-greeter-qt6'):raise RuntimeError('Qt6 SDDM greeter unavailable')
    if SNIPPET.is_symlink():raise RuntimeError('Unexpected symlink '+str(SNIPPET))
    existed=SNIPPET.is_file();before=SNIPPET.read_bytes() if existed else b'';mode=stat.S_IMODE(SNIPPET.stat().st_mode) if existed else 0o644
    after=set_theme(before.decode('utf-8')).encode('utf-8');atomic_write(SDDM_BACKUP,before,0o600)
    s['sddm_original']={'existed':existed,'mode':mode,'after_sha':hashlib.sha256(after).hexdigest()};s['sddm_phase']='prepared';state_save(s)
    try:
        atomic_write(SNIPPET,after,mode)
        if effective_sddm()!='obsidian-forge-30':raise RuntimeError('Effective selector did not change')
        s['active']['sddm']=True;s['sddm_phase']='active';state_save(s)
    except BaseException:
        if existed:atomic_write(SNIPPET,before,mode)
        else:SNIPPET.unlink(missing_ok=True)
        s['active']['sddm']=False;s['sddm_phase']='rolled-back';state_save(s);raise
    print('ENABLED: local SDDM [Theme] Current=obsidian-forge-30. Previous file saved; no service restarted.')

def restore_sddm(confirm):
    ensure_root()
    if confirm!='RESTORE-SDDM-V30':raise RuntimeError('Explicit restore confirmation required')
    s=state_get();old=s.get('sddm_original')
    if not s['active']['sddm'] or not old:raise RuntimeError('SDDM not activated by V30')
    if not SNIPPET.is_file() or hashlib.sha256(SNIPPET.read_bytes()).hexdigest()!=old['after_sha']:raise RuntimeError('SDDM changed since apply; inspect backup')
    if old['existed']:atomic_write(SNIPPET,SDDM_BACKUP.read_bytes(),old['mode'])
    else:SNIPPET.unlink()
    s['active']['sddm']=False;s['sddm_phase']='restored';state_save(s)
    print('RESTORED: original local SDDM config')

def enable_plymouth(confirm):
    ensure_root();verify()
    if confirm!='ENABLE-PLYMOUTH-V30':raise RuntimeError('Explicit confirmation required')
    s=state_get()
    if s['active']['plymouth']:raise RuntimeError('Plymouth already enabled')
    if not TESTROOT and not shutil.which('plymouth-set-default-theme'):
        raise RuntimeError('Plymouth theme utility missing')
    old=run('plymouth-set-default-theme')
    if not old or old=='obsidian-forge-30':raise RuntimeError('Invalid previous Plymouth theme')
    s['original_plymouth']=old;s['plymouth_phase']='prepared';state_save(s)
    try:
        run('plymouth-set-default-theme','-R','obsidian-forge-30')
        if run('plymouth-set-default-theme')!='obsidian-forge-30':raise RuntimeError('Plymouth selection not applied')
    except BaseException:
        try:run('plymouth-set-default-theme','-R',old)
        except Exception as e:raise RuntimeError('Activation and rollback failed; inspect initramfs manually: '+str(e))
        raise
    s['original_plymouth']=old;s['active']['plymouth']=True;s['plymouth_phase']='active';state_save(s)
    print('ENABLED Plymouth V30; previous theme saved:',old)

def restore_plymouth(confirm):
    ensure_root()
    if confirm!='RESTORE-PLYMOUTH-V30':raise RuntimeError('Explicit restore confirmation required')
    s=state_get();old=s['original_plymouth']
    if not s['active']['plymouth'] or not old:raise RuntimeError('No V30 Plymouth activation recorded')
    if run('plymouth-set-default-theme')!='obsidian-forge-30':raise RuntimeError('Plymouth modified externally; stop')
    run('plymouth-set-default-theme','-R',old)
    s['active']['plymouth']=False;state_save(s)
    print('RESTORED: Plymouth theme',old)

def unstage(confirm):
    ensure_root()
    if confirm!='UNSTAGE-V30':raise RuntimeError('Explicit confirmation required')
    s=state_get()
    if any(s['active'].values()):raise RuntimeError('Restore active themes first')
    for kind,h in s['staged'].items():
        if tree_hash(TARGETS[kind])!=h:raise RuntimeError('Staged assets changed: '+kind)
    for kind in s['staged']:shutil.rmtree(TARGETS[kind])
    STATE.unlink();print('Unstaged V30 assets; GRUB V25 unchanged')

if __name__=='__main__':
    ap=argparse.ArgumentParser()
    ap.add_argument('action',choices=['inspect','check','stage','verify','enable-sddm','restore-sddm','enable-plymouth','restore-plymouth','unstage'])
    ap.add_argument('--confirm',default='')
    x=ap.parse_args()
    try:
        {'inspect':inspect,'check':check,'stage':stage,'verify':verify,
         'enable-sddm':lambda:enable_sddm(x.confirm),
         'restore-sddm':lambda:restore_sddm(x.confirm),
         'enable-plymouth':lambda:enable_plymouth(x.confirm),
         'restore-plymouth':lambda:restore_plymouth(x.confirm),
         'unstage':lambda:unstage(x.confirm)}[x.action]()
    except Exception as e:
        print('ERROR:',str(e),file=sys.stderr);sys.exit(1)
