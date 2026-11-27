#!/usr/bin/env python3
"""Obsidian GRUB V30.2: reconcile conflicting GRUB_THEME definitions transactionally.

For Kali/Debian GRUB only. Requires *already staged* V30 graphical theme.
Writes only the GRUB_THEME definitions in /etc/default/grub and /etc/default/grub.d/*.cfg.
Backups are kept in /var/lib/obsidian-grub30-v302. Never runs grub-install.
"""
from __future__ import annotations
import argparse
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

THEME = '/boot/grub/themes/obsidian-black-grub-30/theme.txt'
TOKEN = 'OBSIDIAN-GRUB-V30.2'
START = '# OBSIDIAN-V30.2: selected V30 theme, backups in /var/lib/obsidian-grub30-v302'
ASSIGN = f'GRUB_THEME="{THEME}"'
# Only simple standalone assignment lines are eligible for automatic changes.
ACTIVE = re.compile(r'^(?P<line>[ \t]*(?:export[ \t]+)?GRUB_THEME[ \t]*=[^\r\n]*)(?P<eol>\r?\n|$)', re.M)
DYNAMIC = re.compile(r'\$\(|`|\\\s*$|;|&&|\|\|')
TERM = re.compile(r'^[ \t]*(?:export[ \t]+)?GRUB_TERMINAL(?:_OUTPUT)?[ \t]*=[ \t]*["\']?console["\']?(?:[ \t]*#.*)?$', re.M)
NAME = 'obsidian-black-grub-30'


def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def write_atomic(path: Path, data: bytes) -> None:
    if not path.is_file() or path.is_symlink():
        raise RuntimeError(f'Nu modific obiect neobișnuit: {path}')
    s = path.stat()
    fd, t = tempfile.mkstemp(prefix='.obsidian-v302-', dir=str(path.parent))
    try:
        with os.fdopen(fd, 'wb') as fp:
            fp.write(data)
            fp.flush(); os.fsync(fp.fileno())
        os.chmod(t, stat.S_IMODE(s.st_mode))
        if os.geteuid() == 0:
            os.chown(t, s.st_uid, s.st_gid)
        os.replace(t, path)
    finally:
        if os.path.exists(t): os.unlink(t)


def validate_line(line: str, path: Path):
    # Avoid interpreting shell expressions or multi-command assignments.
    if DYNAMIC.search(line):
        raise RuntimeError(f'GRUB_THEME este expresie shell în {path}: {line.strip()}')
    v = line.split('=', 1)[1].strip()
    if not v or '\x00' in v:
        raise RuntimeError(f'GRUB_THEME invalid în {path}')
    # Allowed: simple single/double-quoted strings or unquoted path, optional # comment
    if not re.fullmatch(r'''(?:(?:"[^"$`\\]*")|(?:'[^']*')|(?:[/A-Za-z0-9_.+:-]+))(?:[ \t]+#.*)?''', v):
        raise RuntimeError(f'GRUB_THEME complex în {path}: {line.strip()}')


def disable_assignments(data: bytes, path: Path) -> tuple[bytes, int]:
    text = data.decode('utf8')
    n = 0
    def transform(m):
        nonlocal n
        line, eol = m.group('line'), m.group('eol')
        validate_line(line, path)
        n += 1
        return '# OBSIDIAN-V30.2 disabled original: ' + line.lstrip(' \t') + eol
    return ACTIVE.sub(transform, text).encode('utf8'), n


class Installer:
    def __init__(self, root: Path = Path('/'), testing=False, generator=None):
        self.root=Path(root); self.testing=testing; self.generator=generator
        self.main=self.root/'etc/default/grub'
        self.drop=self.root/'etc/default/grub.d'
        self.cfg=self.root/'boot/grub/grub.cfg'
        self.theme=self.root/THEME.lstrip('/')
        self.state=self.root/'var/lib/obsidian-grub30-v302/state.json'
        self.state_dir=self.state.parent

    def require_root(self):
        if not self.testing and os.geteuid()!=0:
            raise RuntimeError('Rulați cu sudo: configurația GRUB este protejată')

    def inputs(self):
        paths = [self.main] + sorted(self.drop.glob('*.cfg')) if self.drop.is_dir() else [self.main]
        for p in [*paths,self.cfg,self.theme]:
            if not p.is_file() or p.is_symlink():
                raise RuntimeError(f'Lipsește sau este link: {p}')
        return paths

    def changes(self):
        paths=self.inputs()
        originals={str(p.relative_to(self.root)):p.read_bytes() for p in paths}
        patches={}; reasons=[]
        for p in paths:
            key=str(p.relative_to(self.root)); raw=originals[key]
            if TERM.search(raw.decode('utf8')):
                raise RuntimeError(f'{p} forțează terminal text (console); nu modific automat')
            changed,count=disable_assignments(raw,p)
            if count:reasons.append((key,count))
            if p == self.main:
                eol='\r\n' if b'\r\n' in raw else '\n'
                # Re-enable the intended graphic theme in the main file *after* clearing overrides.
                new_text=changed.decode('utf8').rstrip('\r\n')+eol+START+eol+ASSIGN+eol
                changed=new_text.encode('utf8')
            if changed!=raw: patches[key]=changed
        if not self.theme.read_text(errors='replace').strip():
            raise RuntimeError('theme.txt V30 este gol')
        return originals,patches,reasons

    def inspect(self):
        print('OBSIDIAN GRUB V30.2 — inspect (fără modificări)')
        print('Temă staged:',self.theme.is_file())
        print('Config GRUB:',self.cfg.is_file(), 'citibil:',os.access(self.cfg,os.R_OK))
        print('Stare V30.2:',self.state.is_file())
        candidates=[self.main]+sorted(self.drop.glob('*.cfg')) if self.drop.is_dir() else [self.main]
        for p in candidates:
            try:
                src=p.read_text()
                matches=ACTIVE.findall(src)
                if matches:print('Definiții GRUB_THEME:',p,len(matches))
            except PermissionError:
                print('Protejat:',p)
        if self.cfg.is_file():
            try: print('GRUB_THEME V30 în grub.cfg:',self.selected(self.cfg.read_text(errors='replace')))
            except PermissionError: print('grub.cfg protejat; pentru diagnostic complet: sudo ... inspect')
        print('Nicio modificare efectuată')

    def preflight(self):
        self.require_root()
        if self.state.exists():
            raise RuntimeError('Există stare V30.2: folosește verify/restore, nu reaplica')
        originals, patches, reasons=self.changes()
        if not patches: raise RuntimeError('Nu sunt necesare modificări')
        if not self.testing and (not shutil.which('grub-mkconfig') or not shutil.which('update-grub')):
            raise RuntimeError('Lipsesc grub-mkconfig/update-grub')
        print('PREFLIGHT OK: tema V30 staged; vor fi salvate configurațiile originale')
        for k,n in reasons:print(f'  {k}: {n} definiții vor fi neutralizate cu backup')
        print('  /etc/default/grub: selecția V30 va fi scrisă')
        print('  /boot/grub/grub.cfg: backup înainte de regenerare')
        return originals, patches

    def run(self, operation):
        if self.generator:
            return self.generator(operation,self)
        if operation=='preview':cmd=['grub-mkconfig']
        elif operation=='update':cmd=['update-grub']
        else:raise ValueError(operation)
        result=subprocess.run(cmd,capture_output=True,text=True,timeout=240)
        if result.returncode:
            raise RuntimeError(f'{cmd[0]} a eșuat: '+(result.stderr+'\n'+result.stdout)[-1800:])
        return result.stdout

    @staticmethod
    def selected(config: str):
        return any(NAME in ln and re.search(r'\b(?:set|export)[ \t]+theme\s*=',ln) for ln in config.splitlines() if not ln.lstrip().startswith('#'))

    @classmethod
    def confirm_menu(cls,config: str):
        if not cls.selected(config):
            raise RuntimeError('GRUB generat nu selectează tema V30; nu repornim cu această configurație')
        if not re.search(r'^\s*menuentry\s+',config,re.M):
            raise RuntimeError('Lipsesc intrările de boot din grub.cfg')

    def snapshot(self, originals, patches):
        self.state_dir.mkdir(parents=True,exist_ok=False)
        back=self.state_dir/'backup';back.mkdir(mode=0o700)
        tracked={}
        for i,(key,data) in enumerate(originals.items()):
            f=back/f'config-{i:03d}.bin';f.write_bytes(data);f.chmod(0o600)
            tracked[key]={'backup':str(f.relative_to(self.state_dir)),'before':sha(data),
                          'after':sha(patches.get(key,data)),'changed':key in patches}
        cfg_orig=self.cfg.read_bytes();g=back/'grub.cfg.bin';g.write_bytes(cfg_orig);g.chmod(0o600)
        state={'phase':'prepared','files':tracked,'cfg_before':sha(cfg_orig),
               'cfg_backup':str(g.relative_to(self.state_dir)), 'theme':THEME}
        self.save_state(state)
        return state

    def save_state(self,state):
        data=(json.dumps(state,indent=2,ensure_ascii=False,sort_keys=True)+'\n').encode()
        p=self.state
        tmp=p.with_suffix('.tmp');tmp.write_bytes(data);tmp.chmod(0o600);os.replace(tmp,p)

    def read_state(self):
        if not self.state.is_file(): raise RuntimeError('Nu există activare V30.2')
        return json.loads(self.state.read_text())

    def rollback(self,state, touched, cfg_touched=False):
        errors=[]
        for key in reversed(touched):
            try:
                entry=state['files'][key]
                target=self.root/key
                if sha(target.read_bytes())!=entry['after']:
                    # Only replace content we wrote, or content known to be original.
                    if sha(target.read_bytes())!=entry['before']:
                        raise RuntimeError(f'Fișier modificat între timp, nu suprascriu: {target}')
                data=(self.state_dir/entry['backup']).read_bytes()
                write_atomic(target,data)
            except Exception as e:errors.append(str(e))
        if cfg_touched:
            try:
                cfgdata=(self.state_dir/state['cfg_backup']).read_bytes()
                write_atomic(self.cfg,cfgdata)
            except Exception as e:errors.append(str(e))
        return errors

    def enable(self,confirm):
        if confirm!=TOKEN:raise RuntimeError(f'Confirmare necesară: --confirm {TOKEN}')
        originals,patches=self.preflight()
        state=self.snapshot(originals,patches)
        touched=[]; cfg_touched=False
        try:
            for key,content in patches.items():
                write_atomic(self.root/key,content);touched.append(key)
            # Shell validation, then generate in memory before writing grub.cfg.
            for key in patches:
                p=self.root/key
                result=subprocess.run(['sh','-n',str(p)],capture_output=True,text=True)
                if result.returncode:raise RuntimeError(f'Syntaxă shell invalidă {p}: {result.stderr[-800:]}')
            generated=self.run('preview')
            self.confirm_menu(generated)
            cfg_touched=True
            self.run('update')
            self.confirm_menu(self.cfg.read_text(errors='replace'))
            state['phase']='enabled';state['cfg_after']=sha(self.cfg.read_bytes());self.save_state(state)
            print('ACTIVAT: GRUB V30 este selectat în grub.cfg, iar meniul conține intrări de boot')
            print('Aspectul trebuie verificat la repornire; această verificare nu simulează firmware-ul')
        except Exception as exc:
            problems=self.rollback(state,touched,cfg_touched)
            state['phase']='failed-restored' if not problems else 'needs-recovery'
            state['rollback_errors']=problems;self.save_state(state)
            raise RuntimeError(f'Activare eșuată: {exc}; recuperare: '+('OK' if not problems else '; '.join(problems)))

    def verify(self):
        self.require_root()
        s=self.read_state()
        if s['phase']!='enabled':raise RuntimeError(f'V30.2 nu e activ: {s["phase"]}')
        for key,info in s['files'].items():
            if sha((self.root/key).read_bytes())!=info['after']:
                raise RuntimeError(f'Config GRUB editat ulterior: {key}')
        self.confirm_menu(self.cfg.read_text(errors='replace'))
        print('GRUB V30.2 VERIFIED: selecție activă în grub.cfg și configurații intacte')

    def restore(self,confirm):
        self.require_root()
        if confirm!='RESTORE-OBSIDIAN-GRUB-V30.2':
            raise RuntimeError('Confirmare necesară: --confirm RESTORE-OBSIDIAN-GRUB-V30.2')
        s=self.read_state()
        if s['phase']!='enabled':raise RuntimeError(f'Nu restaurez starea: {s["phase"]}')
        for key,info in s['files'].items():
            if sha((self.root/key).read_bytes())!=info['after']:
                raise RuntimeError(f'Fișier GRUB modificat ulterior, îl las intact: {key}')
        if s.get('cfg_after') and sha(self.cfg.read_bytes())!=s['cfg_after']:
            raise RuntimeError('grub.cfg a fost modificat după activare; opresc restaurarea automată')
        current={key:(self.root/key).read_bytes() for key,info in s['files'].items() if info['changed']}
        cfg_current=self.cfg.read_bytes()
        touched=[]
        try:
            for key,info in s['files'].items():
                if info['changed']:
                    original=(self.state_dir/info['backup']).read_bytes()
                    if sha(original)!=info['before']:
                        raise RuntimeError(f'Backup invalid: {key}')
                    write_atomic(self.root/key,original); touched.append(key)
            self.run('update')
            if not re.search(r'^\s*menuentry\s+',self.cfg.read_text(errors='replace'),re.M):
                raise RuntimeError('Restaurarea nu a generat niciun menuentry')
        except Exception as e:
            problems=[]
            for key in reversed(touched):
                try:write_atomic(self.root/key,current[key])
                except Exception as ee:problems.append(str(ee))
            try:write_atomic(self.cfg,cfg_current)
            except Exception as ee:problems.append(str(ee))
            raise RuntimeError('Restaurarea a eșuat; configurația de dinaintea restaurării a fost '
                               + ('repusă' if not problems else 'doar parțial repusă: '+str(problems))
                               + '. Nu reporni până la clarificare. '+str(e))
        s['phase']='restored';self.save_state(s)
        print('RESTORED: toate fișierele originale au fost puse la loc și GRUB regenerat')


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action',choices=['inspect','check','enable','verify','restore'])
    parser.add_argument('--confirm',default='')
    args=parser.parse_args()
    i=Installer()
    try:
        if args.action=='inspect':i.inspect()
        if args.action=='check':i.preflight()
        if args.action=='enable':i.enable(args.confirm)
        if args.action=='verify':i.verify()
        if args.action=='restore':i.restore(args.confirm)
    except Exception as e:
        print('ERROR:',e,file=sys.stderr);return 1
    return 0

if __name__=='__main__':sys.exit(main())
