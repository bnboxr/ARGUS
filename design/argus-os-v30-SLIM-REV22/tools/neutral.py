#!/usr/bin/env python3
"""Targeted monochrome accent repair for an existing ARGUS REV13 installation.
No boot, auth, wallpaper, window geometry, terminal ANSI or application content changes.
"""
import argparse, datetime, os, re, shutil, subprocess, sys
from pathlib import Path

ROLES = {'ForegroundNormal':222,'ForegroundInactive':135,'ForegroundActive':242,
         'ForegroundLink':185,'ForegroundVisited':145,'ForegroundNegative':190,
         'ForegroundNeutral':174,'ForegroundPositive':180,'DecorationFocus':170,'DecorationHover':210}
GROUPS = ['Window','View','Button','Selection','Tooltip','Header','Complementary']
BG = {'Window':(6,20),'View':(6,20),'Button':(32,25),'Selection':(54,44),
      'Tooltip':(22,33),'Header':(6,20),'Complementary':(6,20)}

def rgb(s):
    s=s.strip()
    if re.fullmatch(r'#[0-9a-fA-F]{6}',s): return tuple(int(s[i:i+2],16) for i in (1,3,5))
    if re.fullmatch(r'\d{1,3},\s*\d{1,3},\s*\d{1,3}(?:,\s*\d{1,3})?',s):
        t=tuple(map(int,s.split(',')[:3])); return t if max(t)<=255 else None
    return None

def neutral(n): return f'{n},{n},{n}'
def colored(s):
    t=rgb(s); return t is not None and max(t)-min(t)>2

def run(prefix,*args,check=True):
    p=subprocess.run([*prefix,*map(str,args)],text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE,
                     env={**os.environ,'LC_ALL':'C.UTF-8'})
    if check and p.returncode: raise RuntimeError(f'{args[0]}: {p.stderr.strip() or p.stdout.strip()}')
    return p

class Config:
    def __init__(self, path, prefix=()): self.path=path; self.prefix=prefix
    def read(self,g,k): return run(self.prefix,'kreadconfig6','--file',self.path,'--group',g,'--key',k).stdout.strip()
    def write(self,g,k,v): run(self.prefix,'kwriteconfig6','--file',self.path,'--group',g,'--key',k,v)
    def backup(self):
        if run(self.prefix,'test','-e',self.path,check=False).returncode==0:
            if run(self.prefix,'test','-L',self.path,check=False).returncode==0: raise RuntimeError('Refusing symlink '+str(self.path))
            if run(self.prefix,'test','-f',self.path,check=False).returncode: raise RuntimeError('Not regular file '+str(self.path))
            stamp=datetime.datetime.now().strftime('%Y%m%d-%H%M%S-%f')
            dst=str(self.path)+'.argus-before-'+stamp
            run(self.prefix,'cp','-p','--',self.path,dst); print('Backup:',dst)
        else: run(self.prefix,'mkdir','-p','--',self.path.parent)

def repair(c,apply,greeter=False):
    print('\n===',c.path,'===')
    edits=[]
    for g,k,v in [('General','AccentColor','170,170,170'),('General','accentColorFromWallpaper','false')]:
        old=c.read(g,k)
        if old!=v: edits.append((g,k,old,v))
    for name in GROUPS:
        g='Colors:'+name
        for key,n in ROLES.items():
            old=c.read(g,key)
            if colored(old) or (greeter and not old): edits.append((g,key,old,neutral(n)))
        for i,key in enumerate(('BackgroundNormal','BackgroundAlternate')):
            old=c.read(g,key)
            if colored(old) or (greeter and not old):
                if greeter or name in ('Selection','Header'):
                    edits.append((g,key,old,neutral(BG[name][i])))
                else: print('BACKGROUND LEFT UNCHANGED:',g,key,old)
    for key,n in [('activeBackground',6),('inactiveBackground',6),('activeForeground',218),('inactiveForeground',133),('activeBlend',0),('inactiveBlend',0)]:
        old=c.read('WM',key)
        if colored(old) or (greeter and not old): edits.append(('WM',key,old,neutral(n)))
    for g,k,old,new in edits: print(f'[{g}] {k}: {old or "(unset)"} -> {new}')
    if apply and edits:
        c.backup()
        for g,k,old,new in edits: c.write(g,k,new)
        for g,k,old,new in edits:
            if c.read(g,k)!=new: raise RuntimeError(f'Verification failed [{g}] {k}')
    print(('Applied and verified' if apply else 'Planned'),len(edits),'palette entries')

def scan_legacy(home):
    base=home/'.local/share/plasma/look-and-feel/org.obsidian.desktop/contents'
    print('\n=== Legacy QML explicit blue/cyan values (read only) ===')
    count=0
    for p in sorted(base.rglob('*.qml')):
        if p.is_symlink() or p.stat().st_size>2_000_000: continue
        for i,line in enumerate(p.read_text(errors='replace').splitlines(),1):
            for token in re.findall(r'#[0-9a-fA-F]{6}(?![0-9a-fA-F])',line):
                r,g,b=rgb(token)
                if max(g,b)-r>14 and max(g,b)-min(r,g,b)>20:
                    print(f'{p.relative_to(base)}:{i}: {token}');count+=1;break
            if count>=80: print('Output limited to 80 matches');return
    print('Matches:',count,'(not proof that a component is currently rendered)')

def main():
    ap=argparse.ArgumentParser(description=__doc__);ap.add_argument('action',choices=['inspect','apply']);ap.add_argument('--sddm',action='store_true',help='also inspect/repair the SDDM account palette using sudo');a=ap.parse_args()
    if os.geteuid()==0: raise RuntimeError('Run as normal Plasma user, not sudo.')
    for cmd in ('kreadconfig6','kwriteconfig6'):
        if not shutil.which(cmd): raise RuntimeError('Missing '+cmd)
    home=Path.home();cfg=Path(os.environ.get('XDG_CONFIG_HOME',home/'.config'))/'kdeglobals'
    repair(Config(cfg),a.action=='apply');scan_legacy(home)
    if a.sddm:
        p=run((),'getent','passwd','sddm').stdout.strip().split(':')
        if len(p)!=7 or not p[5].startswith('/'):raise RuntimeError('SDDM account not found')
        # Invoke only fixed commands as the unprivileged greeter account.
        repair(Config(Path(p[5])/'.config/kdeglobals',('sudo','-H','-u','sddm','--')),a.action=='apply',True)
    print('\nNo theme selector, authentication, wallpaper, GRUB, Plymouth, ANSI colors or app background changed. Re-login only after testing installed SDDM.')
if __name__=='__main__':
    try: main()
    except Exception as e: print('ERROR:',e,file=sys.stderr);sys.exit(1)
