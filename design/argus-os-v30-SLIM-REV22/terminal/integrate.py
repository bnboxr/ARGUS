#!/usr/bin/env python3
"""User-level KDE/XDG native terminal integration; do not run with sudo."""
import argparse, os, re, shutil, subprocess, tempfile
from pathlib import Path

ENTRY='obsidian-argus.desktop'

def prefer(content):
    # Preserve other preferences, directives and comments; remove duplicate/exclusion of our ID.
    lines=[line for line in content.splitlines() if line.strip() not in (ENTRY,'-'+ENTRY,'+'+ENTRY)]
    return ENTRY+'\n'+''.join(line+'\n' for line in lines)

def put(path, text, backup, mode=0o644):
    if path.is_symlink() or (path.exists() and not path.is_file()): raise RuntimeError('Refusing unsafe path: '+str(path))
    path.parent.mkdir(parents=True,exist_ok=True)
    if path.exists() and path.read_text()==text:
        os.chmod(path,mode);return
    if path.exists():
        shutil.copy2(path, backup / (str(path).replace('/','_')+'.before'))
    fd, tmp = tempfile.mkstemp(prefix='.argus-',dir=path.parent)
    try:
        with os.fdopen(fd,'w') as f: f.write(text)
        os.chmod(tmp,mode);os.replace(tmp,path)
    finally:
        if os.path.exists(tmp):os.unlink(tmp)

def execute(*args):
    return subprocess.run(args,check=True,text=True,capture_output=True).stdout.strip()

def main():
    parser=argparse.ArgumentParser(description=__doc__);parser.add_argument('action',choices=['apply','verify']);args=parser.parse_args()
    if os.geteuid()==0:raise RuntimeError('Run as normal Plasma user')
    home=Path.home(); cfg=Path(os.environ.get('XDG_CONFIG_HOME',str(home/'.config')));data=Path(os.environ.get('XDG_DATA_HOME',str(home/'.local/share')))
    binary=home/'.local/opt/obsidian-argus-30/bin/argus-glass'
    if not binary.is_file() or not os.access(binary,os.X_OK):raise RuntimeError('Install terminal first')
    if not (data/'applications'/ENTRY).is_file():raise RuntimeError('Missing desktop entry')
    config=cfg/'kdeglobals'
    values={'TerminalApplication':str(binary),'TerminalService':ENTRY}
    names={'xdg-terminals.list','kde-xdg-terminals.list'}
    for name in os.environ.get('XDG_CURRENT_DESKTOP','').lower().split(':'):
        if re.fullmatch(r'[a-z0-9_-]+',name):names.add(name+'-xdg-terminals.list')
    lists=[cfg/name for name in sorted(names)]
    service=data/'kio/servicemenus/obsidian-argus-here.desktop'
    # Desktop Exec field uses double quotes; escape backslashes, quotes, percent and shell metacharacters per spec.
    def quoted(p):return '"'+str(p).replace('\\','\\\\\\\\').replace('"','\\\\"').replace('$','\\\\$').replace('`','\\\\`').replace('%','%%')+'"'
    contents='''[Desktop Entry]
Type=Service
MimeType=inode/directory;
Actions=OpenArgusHere;
X-KDE-Priority=TopLevel

[Desktop Action OpenArgusHere]
Name=Open ARGUS Terminal Here
Name[ro]=Deschide terminalul ARGUS aici
Icon=obsidian-argus
Exec='''+quoted(binary)+''' --workdir %f
'''
    if args.action=='apply':
        backup_root=home/'.local/state/obsidian-argus-integration';backup_root.mkdir(parents=True,exist_ok=True)
        backup=Path(tempfile.mkdtemp(prefix='rev4-',dir=backup_root))
        if config.exists():shutil.copy2(config,backup/'kdeglobals.before')
        for key,value in values.items():
            old=execute('kreadconfig6','--file',str(config),'--group','General','--key',key)
            if old!=value:execute('kwriteconfig6','--file',str(config),'--group','General','--key',key,value)
        for file in lists:
            put(file,prefer(file.read_text() if file.exists() else ''),backup)
        put(service,contents,backup,0o755)
        if shutil.which('kbuildsycoca6'):execute('kbuildsycoca6')
        print('Integration backups:',backup)
    for key,value in values.items():
        actual=execute('kreadconfig6','--file',str(config),'--group','General','--key',key)
        if actual!=value:raise RuntimeError(f'{key}: {actual} (expected {value})')
        print(key+': '+actual)
    for f in lists:
        if not f.is_file() or prefer(f.read_text())!=f.read_text():raise RuntimeError('Not preferred: '+str(f))
    if not service.is_file() or service.read_text()!=contents or not os.access(service,os.X_OK):raise RuntimeError('Missing Dolphin service menu')
    if shutil.which('xdg-terminal-exec'):
        print('XDG terminal selection:',execute('xdg-terminal-exec','--print-id'))
    print('KDE/XDG files and Dolphin action verified; global hotkey and live launch must be checked in Plasma.')

if __name__=='__main__':main()
