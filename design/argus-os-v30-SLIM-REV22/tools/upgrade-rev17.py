#!/usr/bin/env python3
"""Upgrade registered V30 resources to REV17 without restoring pre-V30 configuration."""
import argparse, copy, hashlib, importlib.util, json, os, shutil, sys, tempfile, time
from pathlib import Path


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def safe(p):
    if p.is_symlink() or not p.exists():
        raise RuntimeError(f'Missing or symlink: {p}')
    if p.is_dir():
        for x in p.rglob('*'):
            if x.is_symlink() or not (x.is_file() or x.is_dir()):
                raise RuntimeError(f'Unsafe asset: {x}')
    elif not p.is_file():
        raise RuntimeError(f'Unsafe asset: {p}')


def read_state(path):
    safe(path)
    if not path.is_file(): raise RuntimeError(f'Not a state file: {path}')
    return json.loads(path.read_text())


def write_atomic(path, data):
    fd, name = tempfile.mkstemp(prefix='.rev17-', dir=path.parent)
    try:
        with os.fdopen(fd, 'wb') as f:
            f.write(data); f.flush(); os.fsync(f.fileno())
        shutil.copystat(path, name)
        os.replace(name, path)
    finally:
        if os.path.exists(name): os.unlink(name)


def clone(src, dst):
    safe(src)
    if src.is_dir(): shutil.copytree(src, dst)
    else: shutil.copy2(src, dst)


def remove(p):
    if p.is_dir() and not p.is_symlink(): shutil.rmtree(p)
    else: p.unlink(missing_ok=True)


def transact(label, state_path, state, pairs, apply, verify=None):
    # Pairs are (source, destination, original fingerprint, fingerprint function).
    safe(state_path)
    original = state_path.read_bytes()
    changed = []
    for src, dst, recorded, fingerprint in pairs:
        safe(src); safe(dst)
        if fingerprint(dst) != recorded:
            raise RuntimeError(f'Conflict: installed asset differs from recorded hash: {dst}')
        wanted = fingerprint(src)
        if wanted != recorded: changed.append((src, dst, recorded, fingerprint, wanted))
    print(f'{label}: {len(changed)} asset groups need upgrade', flush=True)
    for _, dst, _, _, _ in changed: print('  ', dst)
    if not apply or not changed: return
    backup = Path(tempfile.mkdtemp(prefix='rev17-backup-', dir=state_path.parent))
    (backup/'state.before.json').write_bytes(original)
    (backup/'manifest.json').write_text(json.dumps([str(x[1]) for x in changed], indent=2))
    work = []
    try:
        for i,(src,dst,recorded,fp,wanted) in enumerate(changed):
            clone(dst, backup/f'asset-{i}')
            if fp(backup/f'asset-{i}') != recorded: raise RuntimeError('Backup mismatch')
            scratch = Path(tempfile.mkdtemp(prefix='.rev17-', dir=dst.parent))
            item = (dst, scratch, fp, recorded, wanted)
            work.append(item)
            clone(src, scratch/'new')
            if fp(scratch/'new') != wanted: raise RuntimeError('Staged copy mismatch')
        if state_path.read_bytes() != original: raise RuntimeError('State changed during upgrade')
        for dst, scratch, fp, recorded, wanted in work:
            if fp(dst) != recorded: raise RuntimeError(f'Asset changed during upgrade: {dst}')
            os.rename(dst, scratch/'old')
            os.rename(scratch/'new', dst)
            if fp(dst) != wanted: raise RuntimeError(f'Installed copy mismatch: {dst}')
        write_atomic(state_path, (json.dumps(state, indent=2)+'\n').encode())
        if verify: verify()
    except BaseException:
        for dst, scratch, fp, recorded, wanted in reversed(work):
            if (scratch/'old').exists():
                remove(dst); os.rename(scratch/'old', dst)
        if state_path.read_bytes() != original: write_atomic(state_path, original)
        raise
    finally:
        for _, scratch, *_ in work: shutil.rmtree(scratch, ignore_errors=True)
    print(f'{label}: REV17 upgraded. Previous assets/state: {backup}', flush=True)


def desktop(root, apply):
    d = load('desktop', root/'tools/desktop.py')
    l = load('lock', root/'tools/lock.py')
    if not d.STATE.exists(): raise RuntimeError('No registered V30 desktop; use bash install.sh desktop instead, if no conflicting assets exist.')
    d.verify()
    s = read_state(d.STATE); new = copy.deepcopy(s)
    expected = {str((d.HOME/dest).relative_to(d.HOME)): d.A/rel for rel,dest in d.ASSETS}
    css_key = str(d.CSS_DEST.relative_to(d.HOME))
    with tempfile.TemporaryDirectory(prefix='rev17-css-') as temp:
        css = Path(temp)/'css'; css.mkdir()
        for name in ['tab-active.png','tab-hover.png','tab-idle.png']:
            shutil.copy2(d.A/'konsole'/name, css/name)
        text=(d.A/'konsole/tabs.css.in').read_text()
        for key in ['active','hover','idle']: text=text.replace('{'+key+'}',str(d.CSS_DEST/f'tab-{key}.png'))
        (css/'tabs.css').write_text(text)
        expected[css_key]=css
        if set(expected) != {x['path'] for x in s['assets']}: raise RuntimeError('Partial/unrecognized desktop state; no automatic overwrite')
        pairs=[]
        for x in new['assets']:
            src=expected[x['path']]; dst=d.HOME/x['path']
            pairs.append((src,dst,x['hash'],d.tree_hash)); x['hash']=d.tree_hash(src)
        transact('Desktop',d.STATE,new,pairs,apply,d.verify)
    if l.STATE.exists():
        l.verify(); s=read_state(l.STATE); new=copy.deepcopy(s); new['target_hash']=l.sha(l.SRC)
        transact('Lock wallpaper',l.STATE,new,[(l.SRC,l.TARGET,s['target_hash'],l.sha)],apply,l.verify)
    else:
        print('Lock: no registered state; use python3 tools/lock.py apply if wanted and no existing target.')
    print('Desktop palette expanded in kdeglobals is not reset by this upgrade. Re-select the theme if necessary; original backup remains.')
    print('Log out/in after checking SDDM if it was upgraded. Panel modes and user settings are unchanged.')


def grub(root, apply):
    m=load('grub25',root/'grub/obsidian-os-v30-GRUB-SLIM/tools/grub25.py'); g=m.GrubTheme()
    g.check_assets(); s=g.verify(); new=copy.deepcopy(s); new['assets']=g.contents()
    transact('GRUB',g.state,new,[(m.SRC,g.dest,s['assets'],g.hashes)],apply,g.verify)
    print('GRUB theme selection and grub.cfg untouched. If not already active, use the REV17 README activation steps.')


def boot(root, apply):
    b=load('boot',root/'tools/boot.py'); b.verify(); s=read_state(b.STATE); new=copy.deepcopy(s)
    if set(s['staged'])!=set(b.SOURCES): raise RuntimeError('Partial/unrecognized boot state')
    pairs=[]
    for kind,src in b.SOURCES.items():
        pairs.append((src,b.TARGETS[kind],s['staged'][kind],b.tree_hash)); new['staged'][kind]=b.tree_hash(src)
    transact('SDDM/Plymouth',b.STATE,new,pairs,apply,b.verify)
    print('SDDM selection unchanged; test greeter before logout. Plymouth: if already selected, rebuild initramfs separately after checking theme. Do not reboot if rebuilding fails.')


def main():
    p=argparse.ArgumentParser(description=__doc__); p.add_argument('scope',choices=['desktop','grub','boot']); p.add_argument('--root',type=Path,default=Path.cwd()); p.add_argument('--apply',action='store_true'); a=p.parse_args()
    root=a.root.resolve()
    if not (root/'tests/test_slim_rev3.py').is_file(): raise RuntimeError('Use the REV17 extracted directory as --root')
    if (a.scope=='desktop') == (os.geteuid()==0): raise RuntimeError('Desktop: normal user; grub/boot: sudo')
    if any(k in os.environ for k in ['OBSIDIAN_TEST_HOME','OBSIDIAN_TEST_MODE','OBSIDIAN_V30_TESTROOT']): raise RuntimeError('Test environment variables set')
    globals()[a.scope](root,a.apply)
    if not a.apply: print('CHECK ONLY: no installed file was changed. Add --apply to upgrade.')

if __name__=='__main__':
    try: main()
    except Exception as e: print('ERROR:',e,file=sys.stderr); sys.exit(1)
