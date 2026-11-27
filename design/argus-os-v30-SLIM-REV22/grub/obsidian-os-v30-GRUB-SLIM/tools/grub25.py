#!/usr/bin/env python3
"""Conservative GRUB2 visual-only installer. No automatic activation."""
from __future__ import annotations
import argparse, hashlib, json, os, shutil, subprocess, sys
from pathlib import Path

BASE = Path(__file__).resolve().parents[1]
SRC = BASE / 'grub' / 'obsidian-black-grub-30'
NAME = 'obsidian-black-grub-30'
SNIPPET_TEXT = '[never-used]'  # intentionally not sourced as a shell command

class GrubTheme:
    def __init__(self, root=Path('/'), testing=False, command_runner=None):
        self.root=Path(root)
        self.testing=testing
        self.run_command=command_runner or self._run
        self.dest=self.root/'boot/grub/themes'/NAME
        self.state=self.root/'var/lib/obsidian-grub30/state.json'
        self.snippet=self.root/'etc/default/grub.d/99-obsidian-grub30.cfg'
        self.grubcfg=self.root/'boot/grub/grub.cfg'

    def _run(self):
        proc=subprocess.run([shutil.which('update-grub') or '/usr/sbin/update-grub'],capture_output=True,text=True,timeout=180)
        if proc.returncode:
            raise RuntimeError('update-grub failed: '+(proc.stderr or proc.stdout).strip()[:800])
        return proc.stdout

    def root_required(self):
        if not self.testing and os.geteuid()!=0:
            raise RuntimeError('Stage/enable/restore must be run with sudo')

    @staticmethod
    def hashes(path:Path):
        if not path.is_dir() or path.is_symlink():raise RuntimeError('Invalid directory: '+str(path))
        result={}
        for f in sorted(path.rglob('*')):
            if f.is_symlink():raise RuntimeError('Symlink refused: '+str(f))
            if f.is_file():result[str(f.relative_to(path))]=hashlib.sha256(f.read_bytes()).hexdigest()
        return result

    def contents(self):
        return self.hashes(SRC)

    def read_state(self):
        if not self.state.is_file():raise RuntimeError('No staged V30 GRUB theme/state')
        return json.loads(self.state.read_text())

    def write_state(self,data):
        self.state.parent.mkdir(parents=True,exist_ok=True)
        tmp=self.state.with_suffix('.tmp')
        fd=os.open(tmp,os.O_WRONLY|os.O_CREAT|os.O_EXCL,0o600)
        with os.fdopen(fd,'w') as f:
            json.dump(data,f,indent=2,sort_keys=True);f.write('\n')
            f.flush();os.fsync(f.fileno())
        os.replace(tmp,self.state)

    def check_assets(self):
        files=self.contents()
        mandatory={'background.png','theme.txt'} | {'select_'+x+'.png' for x in ('nw','n','ne','w','c','e','sw','s','se')}
        if not mandatory.issubset(files):raise RuntimeError('Missing assets '+str(mandatory-set(files)))
        from PIL import Image
        with Image.open(SRC/'background.png') as bg:
            if bg.size!=(1920,1080):raise RuntimeError('Wrong background dimensions')
        for n in mandatory-{'theme.txt'}:
            with Image.open(SRC/n) as p:p.verify()
        theme=(SRC/'theme.txt').read_text()
        for required in ['desktop-image: "background.png"','selected_item_pixmap_style = "select_*.png"','+ boot_menu {']:
            if required not in theme:raise RuntimeError('Bad theme.txt')
        return files

    def inspect(self):
        print('OBSIDIAN GRUB V30 / READ-ONLY')
        print('Assets valid:',len(self.check_assets()),'files')
        print('Target:',self.dest,'exists:',self.dest.exists())
        print('State:',self.state.exists())
        print('Snippet exists:',self.snippet.exists())
        print('GRUB installed:',self.grubcfg.exists(), 'update-grub:',bool(shutil.which('update-grub')))
        if self.state.exists():
            d=self.read_state(); print('Recorded stage:',bool(d.get('assets')),'enabled:',d.get('enabled'))
        print('No boot setting was modified by inspect')

    def check(self):
        self.check_assets()
        if self.dest.exists() or self.dest.is_symlink() or self.state.exists():
            raise RuntimeError('V30 target/state already exists; use verify or inspect')
        if not (self.root/'boot/grub').is_dir():
            raise RuntimeError('No /boot/grub directory, unsupported bootloader layout')
        print('PREFLIGHT OK: stage can copy GRUB resources, without activating theme')

    def stage(self):
        self.root_required();self.check()
        self.dest.parent.mkdir(parents=True,exist_ok=True)
        try:
            shutil.copytree(SRC,self.dest,symlinks=False)
            src_hash=self.contents()
            if self.hashes(self.dest)!=src_hash:raise RuntimeError('Copy mismatch')
            self.write_state({'assets':src_hash,'enabled':False})
        except Exception:
            if self.dest.exists() and self.dest.is_dir() and not self.dest.is_symlink():shutil.rmtree(self.dest)
            raise
        print('STAGED GRUB V30: files installed, boot configuration unchanged')

    def verify(self):
        s=self.read_state()
        if self.hashes(self.dest)!=s['assets']:
            raise RuntimeError('Staged GRUB assets changed; abort activation/removal')
        enabled=s['enabled']
        if enabled and (not self.snippet.is_file() or self.snippet.read_text()!=self.expected_snippet()):
            raise RuntimeError('Activation snippet missing or modified')
        print('FILES VERIFIED; enabled according to installer state:',enabled)
        print('Real GRUB screen still requires a boot-time check')
        return s

    @staticmethod
    def expected_snippet():
        return '# Obsidian Black V30 — remove to restore old GRUB theme\nGRUB_THEME="/boot/grub/themes/obsidian-black-grub-30/theme.txt"\n'

    def enable(self,token):
        self.root_required()
        if token!='ENABLE-GRUB-V30':raise RuntimeError('Explicit --confirm ENABLE-GRUB-V30 required')
        state=self.verify()
        if state['enabled']:raise RuntimeError('Already enabled')
        if not self.grubcfg.is_file() or not (self.root/'etc/default/grub').is_file():
            raise RuntimeError('Not a conventional Debian/Kali GRUB installation; manual check required')
        if self.snippet.exists():raise RuntimeError('Snippet already exists; refusing overwrite')
        if not self.testing and not shutil.which('update-grub'):raise RuntimeError('update-grub not installed')
        # Keep configuration simple and don't inject commands in boot entries.
        self.snippet.parent.mkdir(parents=True,exist_ok=True)
        backup=self.state.parent/'grub.cfg.before-enable'
        shutil.copy2(self.grubcfg,backup)
        self.snippet.write_text(self.expected_snippet())
        try:
            self.run_command()
            # GNU GRUB generator includes the chosen file path in grub.cfg
            if NAME not in self.grubcfg.read_text(errors='replace'):
                raise RuntimeError('Generated grub.cfg does not reference V30; GRUB_THEME may be ignored')
        except Exception as exc:
            self.snippet.unlink(missing_ok=True)
            try:
                self.run_command()
            except Exception:
                shutil.copy2(backup,self.grubcfg)
            raise RuntimeError('Enable failed and activation snippet removed: '+str(exc))
        state['enabled']=True;self.write_state(state)
        print('ENABLED V30 GRUB theme only. Verify visually at next reboot.')

    def restore(self,token):
        self.root_required()
        if token!='RESTORE-GRUB-V30':raise RuntimeError('Explicit --confirm RESTORE-GRUB-V30 required')
        state=self.verify()
        if not state['enabled']:
            print('GRUB V30 not enabled, nothing to restore');return
        # Never delete a user-modified config.
        if self.snippet.read_text()!=self.expected_snippet():raise RuntimeError('Snippet modified; manual restore required')
        old=self.snippet.read_text()
        self.snippet.unlink()
        try:self.run_command()
        except Exception as exc:
            self.snippet.write_text(old)
            raise RuntimeError('Failed regenerate after snippet removal; original snippet restored: '+str(exc))
        state['enabled']=False;self.write_state(state)
        print('RESTORED: removed V30 selection and regenerated original GRUB configuration')

    def unstage(self,token):
        self.root_required()
        if token!='UNSTAGE-GRUB-V30':raise RuntimeError('Explicit --confirm UNSTAGE-GRUB-V30 required')
        s=self.verify()
        if s['enabled']:raise RuntimeError('Restore GRUB selection before removing files')
        if self.snippet.exists():raise RuntimeError('Theme snippet remains; refusing deletion')
        # Other configs could still reference this path; check /etc/default/grub and snippets.
        files=list((self.root/'etc/default/grub.d').glob('*.cfg')) if (self.root/'etc/default/grub.d').exists() else []
        files += [self.root/'etc/default/grub']
        for f in files:
            if f.is_file() and NAME in f.read_text(errors='replace'):raise RuntimeError('Theme referenced by '+str(f))
        shutil.rmtree(self.dest)
        self.state.unlink()
        print('V30 GRUB assets removed. Boot entries and other themes untouched.')


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument('action',choices=['inspect','check','stage','verify','enable','restore','unstage'])
    p.add_argument('--confirm',default='')
    args=p.parse_args()
    g=GrubTheme()
    try:
        if args.action=='inspect':g.inspect()
        elif args.action=='check':g.check()
        elif args.action=='stage':g.stage()
        elif args.action=='verify':g.verify()
        elif args.action=='enable':g.enable(args.confirm)
        elif args.action=='restore':g.restore(args.confirm)
        elif args.action=='unstage':g.unstage(args.confirm)
    except Exception as exc:
        print('ERROR:',exc,file=sys.stderr);return 1
    return 0

if __name__=='__main__':sys.exit(main())
