#!/usr/bin/env python3
"""Install a persistent monochrome GRUB console snippet, without editing boot entries.
Generate a candidate, validate syntax and compare entry/kernel/initrd commands before replacing grub.cfg.
Does not change gfxpayload, kernel parameters, firmware or bootloader installation.
"""
import argparse, os, re, shutil, stat, subprocess, tempfile
from pathlib import Path
HOOK=Path('/etc/grub.d/09_argus_console')
CFG=Path('/boot/grub/grub.cfg')
STATE=Path('/var/lib/obsidian-grub30')
MARK='# ARGUS REV14 monochrome console'
BODY='''#!/bin/sh
# ARGUS REV14 monochrome console
cat <<'ARGUS_EOF'
set color_normal=light-gray/black
set color_highlight=white/black
set menu_color_normal=light-gray/black
set menu_color_highlight=white/black
ARGUS_EOF
'''.encode()
CRITICAL=re.compile(r'^\s*(?:menuentry|submenu|linux(?:efi|16)?|initrd(?:efi|16)?|chainloader|multiboot2?|module2?)\s+.*$',re.M)
def boot_commands(text):return [x.strip() for x in CRITICAL.findall(text)]
def validate(old,new):
    if not boot_commands(old) or boot_commands(old)!=boot_commands(new):raise RuntimeError('Boot entries/kernel commands changed during generation; refusing to replace grub.cfg')
    if 'obsidian-black-grub-30/theme.txt' not in new:raise RuntimeError('ARGUS theme missing in generated candidate')
    for token in ('set color_normal=light-gray/black','set color_highlight=white/black'):
        if token not in new:raise RuntimeError('Missing '+token)
    # Strict comparison: generator must not change anything besides our own section.
    block=r'^### BEGIN /etc/grub\.d/09_argus_console ###\n.*?^### END /etc/grub\.d/09_argus_console ###\n?'
    clean=lambda t:re.sub(r'\n{2,}', '\n', re.sub(block,'',t,flags=re.M|re.S)).strip()
    if clean(old)!=clean(new):raise RuntimeError('Generated configuration differs beyond ARGUS console snippet; inspect before applying (no grub.cfg replacement)')
    # Report any later overrides; do not blindly rewrite distro scripts.
    tail=new.split('set color_highlight=white/black',1)[1]
    for line in tail.splitlines():
        if re.match(r'\s*set\s+(?:color_normal|color_highlight)\s*=',line) and line.strip() not in ('set color_normal=light-gray/black','set color_highlight=white/black'):
            print('NOTE: later GRUB color assignment:',line.strip())
def run(*args):subprocess.run(args,check=True,timeout=240)
def safe_file(p):
    if p.is_symlink() or not p.is_file() or p.stat().st_uid!=0:raise RuntimeError('Not regular root-owned file: '+str(p))
def atomic(p,data,mode):
    fd,tmp=tempfile.mkstemp(prefix='.argus14-',dir=p.parent)
    try:
        with os.fdopen(fd,'wb') as f:f.write(data);f.flush();os.fsync(f.fileno())
        os.chmod(tmp,mode);os.replace(tmp,p)
    finally:
        if os.path.exists(tmp):os.unlink(tmp)
def main():
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('action',choices=['inspect','apply']);a=ap.parse_args()
    if os.geteuid()!=0:raise RuntimeError('Use sudo')
    safe_file(CFG)
    old=CFG.read_bytes(); oldtext=old.decode(errors='replace')
    if HOOK.exists() or HOOK.is_symlink():
        safe_file(HOOK)
        if HOOK.read_bytes()!=BODY:raise RuntimeError('Unmanaged hook: '+str(HOOK))
        existed=True
    else:existed=False
    for line in oldtext.splitlines():
        if re.search(r'\b(?:color_normal|color_highlight|gfxpayload|terminal_output)\b',line):print(line)
    print('ARGUS console hook:', 'installed' if existed else 'not installed')
    if a.action=='inspect':return
    if not shutil.which('grub-mkconfig') or not shutil.which('grub-script-check'):raise RuntimeError('GRUB tools missing')
    if existed and '### BEGIN /etc/grub.d/09_argus_console ###' in oldtext and 'set color_normal=light-gray/black' in oldtext and 'set color_highlight=white/black' in oldtext:
        run('grub-script-check',str(CFG));print('Console settings already present');return
    if not STATE.is_dir() or STATE.is_symlink():raise RuntimeError('Expected registered V30 state directory')
    backup=Path(tempfile.mkdtemp(prefix='rev14-console-',dir=STATE));shutil.copy2(CFG,backup/'grub.cfg.before')
    mode=stat.S_IMODE(CFG.stat().st_mode)
    try:
        if not existed:atomic(HOOK,BODY,0o755)
        with tempfile.TemporaryDirectory(prefix='.argus-candidate-',dir=CFG.parent) as td:
            candidate=Path(td)/'grub.cfg';run('grub-mkconfig','-o',str(candidate));run('grub-script-check',str(candidate))
            new=candidate.read_bytes();validate(oldtext,new.decode(errors='replace'))
            if CFG.read_bytes()!=old:raise RuntimeError('grub.cfg changed concurrently')
            atomic(CFG,new,mode)
            try:run('grub-script-check',str(CFG))
            except BaseException:atomic(CFG,old,mode);raise
    except BaseException:
        if not existed and HOOK.is_file() and HOOK.read_bytes()==BODY:HOOK.unlink()
        raise
    print('Monochrome console installed; previous grub.cfg:',backup/'grub.cfg.before')
    print('Only GRUB gfxterm is themed. Early kernel/firmware output cannot use GRUB terminal-box.')
if __name__=='__main__':
    try:main()
    except Exception as e:raise SystemExit('ERROR: '+str(e))
