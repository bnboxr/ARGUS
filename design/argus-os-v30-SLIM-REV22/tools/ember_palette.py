#!/usr/bin/env python3
"""Apply only accent roles; leave app interiors and authentication untouched."""
import argparse,os,sys
from pathlib import Path
from neutral import Config,run,GROUPS,colored,neutral,ROLES,BG

def apply(c,greeter=False):
    edits=[('General','AccentColor','255,119,0'),('General','accentColorFromWallpaper','false')]
    for group in GROUPS:
        g='Colors:'+group
        for key,v in [('DecorationFocus','255,119,0'),('DecorationHover','255,155,63'),('ForegroundLink','255,145,45')]:edits.append((g,key,v))
        for key,n in ROLES.items():
            if key in ('DecorationFocus','DecorationHover','ForegroundLink'):continue
            old=c.read(g,key)
            if colored(old):edits.append((g,key,neutral(n)))
        if group=='Selection':
            edits.extend([(g,'BackgroundNormal','91,34,4'),(g,'BackgroundAlternate','65,26,4')])
        elif group=='Header' or greeter:
            for key,n in zip(('BackgroundNormal','BackgroundAlternate'),BG[group]):
                if colored(c.read(g,key)) or (greeter and not c.read(g,key)):edits.append((g,key,neutral(n)))
    for key,n in [('activeBackground',6),('inactiveBackground',6),('activeForeground',218),('inactiveForeground',133),('activeBlend',0),('inactiveBlend',0)]:
        if colored(c.read('WM',key)) or (greeter and not c.read('WM',key)):edits.append(('WM',key,neutral(n)))
    edits=[(g,k,v) for g,k,v in edits if c.read(g,k)!=v]
    if edits:
        c.backup()
        for g,k,v in edits:c.write(g,k,v)
        for g,k,v in edits:
            if c.read(g,k)!=v:raise RuntimeError('Accent verification failed: '+g+'/'+k)
    print('EMBER accents verified:',c.path,len(edits),'changes; view/window backgrounds preserved')
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--sddm',action='store_true');args=p.parse_args()
    if os.geteuid()==0:raise SystemExit('Run as normal user')
    apply(Config(Path(os.environ.get('XDG_CONFIG_HOME',Path.home()/'.config'))/'kdeglobals'))
    if args.sddm:
        info=run((),'getent','passwd','sddm').stdout.strip().split(':')
        if len(info)!=7 or not info[5].startswith('/'):raise SystemExit('SDDM account not found')
        apply(Config(Path(info[5])/'.config/kdeglobals',('sudo','-H','-u','sddm','--')),greeter=True)
