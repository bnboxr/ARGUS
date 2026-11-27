#!/usr/bin/env python3
"""Read-only targeted audit. No environment dump, no private files."""
import os, shutil, subprocess, sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
def run(*cmd):
    if not shutil.which(cmd[0]):print('Unavailable:',cmd[0]);return
    try:
        p=subprocess.run(cmd,capture_output=True,text=True,timeout=20)
        print((p.stdout or p.stderr).strip() or '(empty)')
    except Exception as e:print('Audit unavailable:',e)
print('OBSIDIAN V30 / read-only live configuration')
print('Session:',os.environ.get('XDG_SESSION_TYPE','unknown'))
for name in ('QT_STYLE_OVERRIDE','QT_QPA_PLATFORMTHEME'):
    print(name,os.environ.get(name,'(not set)'))
for cmd in ('plasmashell','konsole','dolphin'):run(cmd,'--version')
for f,g,k in [('kdeglobals','General','ColorScheme'),('kdeglobals','General','TerminalApplication'),('kdeglobals','General','TerminalService'),('kdeglobals','KDE','widgetStyle'),('Kvantum/kvantum.kvconfig','General','theme'),('plasmarc','Theme','name'),('kwinrc','org.kde.kdecoration2','theme'),('konsolerc','General','DefaultProfile'),('konsolerc','TabBar','TabBarUserStyleSheetFile'),('kscreenlockerrc','Greeter','WallpaperPlugin')]:
    print(f'{f} [{g}] {k}:',end=' ');run('kreadconfig6','--file',str(Path.home()/'.config'/f),'--group',g,'--key',k)
print('Panouri:');run(sys.executable,str(ROOT/'tools/panels_fixed.py'),'inspect')
print('Plymouth:');run('plymouth-set-default-theme')
print('SDDM:');run(sys.executable,str(ROOT/'tools/boot.py'),'inspect')
print('GRUB: V30 SLIM and original V25.2 included; verify selected theme separately. No visual claims.')
