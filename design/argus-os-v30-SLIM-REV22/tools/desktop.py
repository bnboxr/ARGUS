#!/usr/bin/env python3
"""User-scope V30 KDE installer, with an exact snapshot and conflict-aware rollback."""
import argparse,hashlib,json,os,shutil,subprocess,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
A=ROOT/'assets'
HOME=Path(os.environ.get('OBSIDIAN_TEST_HOME',str(Path.home()))).expanduser()
STATE=HOME/'.local/state/obsidian-forge-30/desktop.json'
BACKUP=HOME/'.local/state/obsidian-forge-30/backup'
DRY=os.environ.get('OBSIDIAN_TEST_MODE')=='1'
ASSETS=[
 ('aurorae/ObsidianForge30', '.local/share/aurorae/themes/ObsidianForge30'),
 ('plasma/obsidian-forge-30','.local/share/plasma/desktoptheme/obsidian-forge-30'),
 ('icons/ObsidianForge30','.local/share/icons/ObsidianForge30'),
 ('color-schemes/ObsidianForge30.colors','.local/share/color-schemes/ObsidianForge30.colors'),
 ('konsole/ObsidianForge30.colorscheme','.local/share/konsole/ObsidianForge30.colorscheme'),
 ('konsole/ObsidianForge30.profile','.local/share/konsole/ObsidianForge30.profile'),
 ('kvantum/ObsidianForge30','.config/Kvantum/ObsidianForge30'),
 ('wallpaper/obsidian-forge-30.png','.local/share/wallpapers/obsidian-forge-30.png'),
 ]
CSS_DEST=HOME/'.local/share/obsidian-forge-30/konsole'
CONFIGS=[HOME/'.config/kdeglobals',HOME/'.config/kwinrc',HOME/'.config/plasmarc',HOME/'.config/konsolerc',HOME/'.config/Kvantum/kvantum.kvconfig']

def digest(file):return hashlib.sha256(file.read_bytes()).hexdigest()

def tree_hash(path):
    if path.is_file():return digest(path)
    h=hashlib.sha256()
    for p in sorted(path.rglob('*')):
        if p.is_symlink():raise RuntimeError('Symlink inside theme directory: '+str(p))
        if p.is_file():h.update(str(p.relative_to(path)).encode());h.update(bytes.fromhex(digest(p)))
    return h.hexdigest()

def run(*cmd):
    if DRY:return
    p=subprocess.run(cmd,capture_output=True,text=True,timeout=35)
    if p.returncode:raise RuntimeError(str(cmd)+' -> '+p.stderr.strip())

def kconf(file,group,key,value):
    if DRY:
        # Deliberately minimal simulator for isolated tests.
        file.parent.mkdir(parents=True,exist_ok=True)
        text=file.read_text() if file.exists() else ''
        import re
        hd='['+group+']'
        if hd not in text:text+='\n'+hd+'\n'
        beg=text.index(hd)+len(hd);end=text.find('\n[',beg);end=len(text) if end<0 else end
        chunk=text[beg:end]
        chunk=re.sub(r'(?m)^'+re.escape(key)+r'=.*\n?','',chunk)
        text=text[:beg]+chunk+'\n'+key+'='+value+'\n'+text[end:]
        file.write_text(text)
    else:run('kwriteconfig6','--file',str(file),'--group',group,'--key',key,str(value))

def check():
    if os.geteuid()==0 and not DRY:raise RuntimeError('Run desktop installer as your normal KDE user, NOT sudo')
    if not DRY and not (HOME/'.local/opt/obsidian-argus-30/bin/argus-glass').is_file():raise RuntimeError('Build native ARGUS first: bash install.sh terminal')
    if STATE.exists():raise RuntimeError('V30 already installed or partially applied; inspect/restore before rerun')
    if not DRY:
        for cmd in ['kwriteconfig6','kreadconfig6','plasma-apply-colorscheme']:
            if not shutil.which(cmd):raise RuntimeError('Missing Plasma 6 command: '+cmd)
    for rel,dest in ASSETS:
        if not (A/rel).exists():raise RuntimeError('Missing package asset '+rel)
        if (HOME/dest).exists():raise RuntimeError('Unique destination already exists: '+str(HOME/dest))
    if CSS_DEST.exists():raise RuntimeError('Obsidian V30 tab directory already exists; not overwriting')
    print('PREFLIGHT OK: V30 will add only unique assets and snapshot current user configurations')

def apply():
    check()
    BACKUP.mkdir(parents=True,exist_ok=True)
    orig={};installed=[]
    for idx,f in enumerate(CONFIGS):
        rel=str(f.relative_to(HOME))
        present=f.exists()
        orig[rel]={'existed':present}
        if present:
            dest=BACKUP/f'{idx}.bak';shutil.copy2(f,dest)
            orig[rel]['sha_before']=digest(f)
    state={'files':orig,'assets':[], 'post':{},'phase':'prepared'}
    STATE.write_text(json.dumps(state,indent=2))
    try:
        for rel,dest in ASSETS:
            src=A/rel;target=HOME/dest;target.parent.mkdir(parents=True,exist_ok=True)
            if src.is_dir():shutil.copytree(src,target,symlinks=False)
            else:shutil.copy2(src,target)
            installed.append(target);state['assets'].append({'path':str(target.relative_to(HOME)),'hash':tree_hash(target)})
            STATE.write_text(json.dumps(state,indent=2))
        CSS_DEST.mkdir(parents=True,exist_ok=False)
        for name in ['tab-active.png','tab-hover.png','tab-idle.png']:
            shutil.copy2(A/'konsole'/name,CSS_DEST/name)
        template=(A/'konsole/tabs.css.in').read_text()
        css=template
        for s in ['active','hover','idle']:
            css=css.replace('{'+s+'}',str(CSS_DEST/f'tab-{s}.png'))
        (CSS_DEST/'tabs.css').write_text(css)
        state['assets'].append({'path':str(CSS_DEST.relative_to(HOME)),'hash':tree_hash(CSS_DEST)})
        STATE.write_text(json.dumps(state,indent=2))
        # Not just a colorscheme name: KDE utility expands palette into kdeglobals.
        if not DRY:
            run('plasma-apply-colorscheme','ObsidianForge30')
        kconf(HOME/'.config/kdeglobals','General','ColorScheme','ObsidianForge30')
        kconf(HOME/'.config/kdeglobals','General','TerminalApplication',str(HOME/'.local/opt/obsidian-argus-30/bin/argus-glass'))
        kconf(HOME/'.config/kdeglobals','General','TerminalService','obsidian-argus.desktop')
        kconf(HOME/'.config/kdeglobals','General','AccentColor','170,170,170')
        kconf(HOME/'.config/kdeglobals','General','accentColorFromWallpaper','false')
        kconf(HOME/'.config/kdeglobals','Icons','Theme','ObsidianForge30')
        kconf(HOME/'.config/kdeglobals','KDE','widgetStyle','kvantum')
        kconf(HOME/'.config/Kvantum/kvantum.kvconfig','General','theme','ObsidianForge30')
        kconf(HOME/'.config/plasmarc','Theme','name','obsidian-forge-30')
        kconf(HOME/'.config/kwinrc','org.kde.kdecoration2','library','org.kde.kwin.aurorae')
        kconf(HOME/'.config/kwinrc','org.kde.kdecoration2','theme','__aurorae__svg__ObsidianForge30')
        kconf(HOME/'.config/kwinrc','Plugins','kwin4_effect_obsidianchamferEnabled','false')
        kconf(HOME/'.config/kwinrc','Plugins','blurEnabled','true')
        kconf(HOME/'.config/konsolerc','General','DefaultProfile','ObsidianForge30.profile')
        kconf(HOME/'.config/konsolerc','TabBar','TabBarUseUserStyleSheet','true')
        kconf(HOME/'.config/konsolerc','TabBar','TabBarUserStyleSheetFile',(CSS_DEST/'tabs.css').as_uri())
        kconf(HOME/'.config/konsolerc','TabBar','TabBarPosition','Top')
        kconf(HOME/'.config/konsolerc','TabBar','ExpandTabWidth','false')
        kconf(HOME/'.config/konsolerc','TabBar','NewTabButton','true')
        kconf(HOME/'.config/konsolerc','TabBar','SearchTabsButton','ShowSearchTabsButton')
        kconf(HOME/'.config/konsolerc','TabBar','CloseTabButton','OnEachTab')
        kconf(HOME/'.config/konsolerc','SplitView','SplitViewVisibility','ShowSplitHeaderWhenNeeded')
        kconf(HOME/'.config/konsolerc','TabBar','TabBarVisibility','AlwaysShowTabBar')
        kconf(HOME/'.config/konsolerc','KonsoleWindow','ShowMenuBarByDefault','false')
        if not DRY:
            try:
                run('plasma-apply-desktoptheme','obsidian-forge-30')
                run('qdbus6','org.kde.KWin','/KWin','reconfigure')
            except Exception as e:print('NOTE: log out/in to load KWin:',e)
        for f in CONFIGS:
            if f.exists():state['post'][str(f.relative_to(HOME))]=digest(f)
        state['phase']='applied'
        STATE.write_text(json.dumps(state,indent=2))
        print('V30 DESKTOP APPLIED: glass surface alpha + blur requested + Aurorae + Plasma + Kvantum + ARGUS default + Konsole fallback')
        print('Existing wallpaper and existing two panels are deliberately preserved. Wallpaper asset is installed for optional manual selection.')
        print('Log out/in and open a native ARGUS and Dolphin; FILE VERIFICATION IS NOT A PIXEL RENDER TEST')
    except Exception as e:
        print('APPLY FAILURE:',e,file=sys.stderr)
        # Force-recover only assets and configs owned by our transaction.
        restore(force=True)
        raise

def verify():
    if not STATE.exists():raise RuntimeError('No V30 state')
    state=json.loads(STATE.read_text());errors=[]
    for item in state['assets']:
        p=HOME/item['path']
        if not p.exists() or tree_hash(p)!=item['hash']:errors.append('Asset missing or modified '+str(p))
    if state.get('phase')!='applied':errors.append('Installation incomplete')
    if not DRY:
        expected_keys=[('kdeglobals','General','TerminalService','obsidian-argus.desktop'),('kdeglobals','General','TerminalApplication',str(HOME/'.local/opt/obsidian-argus-30/bin/argus-glass')),('kdeglobals','General','ColorScheme','ObsidianForge30'),('kdeglobals','KDE','widgetStyle','kvantum'),('plasmarc','Theme','name','obsidian-forge-30'),('kwinrc','org.kde.kdecoration2','theme','__aurorae__svg__ObsidianForge30'),('konsolerc','General','DefaultProfile','ObsidianForge30.profile'),('konsolerc','TabBar','TabBarUseUserStyleSheet','true'),('konsolerc','TabBar','ExpandTabWidth','false'),('konsolerc','TabBar','TabBarUserStyleSheetFile',(CSS_DEST/'tabs.css').as_uri()),('Kvantum/kvantum.kvconfig','General','theme','ObsidianForge30')]
        for file,group,key,value in expected_keys:
            q=subprocess.run(['kreadconfig6','--file',str(HOME/'.config'/file),'--group',group,'--key',key],capture_output=True,text=True,timeout=10)
            if file=='kwinrc' and key=='theme' and q.returncode==0:
                library=subprocess.run(['kreadconfig6','--file',str(HOME/'.config/kwinrc'),'--group',group,'--key','library'],capture_output=True,text=True,timeout=10)
                if library.returncode==0 and library.stdout.strip() in ('org.argus.orbit','org.argus.ember') and q.stdout.strip() in ('','org.argus.orbit','org.argus.ember'):
                    continue
            if q.returncode or q.stdout.strip()!=value:errors.append(f'Active key differs: {file} {group}/{key} = {q.stdout.strip()}')
    else:
        for rel,expected in state['post'].items():
            f=HOME/rel
            if not f.exists() or digest(f)!=expected:errors.append('KConfig modified after install '+str(f))
    if errors:raise RuntimeError('; '.join(errors))
    print('FILES+KCONFIG OK, not a visual test; needs screenshots from KWin/Konsole/Dolphin')

def restore(force=False):
    if not STATE.exists():raise RuntimeError('No V30 state')
    state=json.loads(STATE.read_text());conflicts=[]
    for item in state.get('assets',[]):
        p=HOME/item['path']
        if p.exists() and tree_hash(p)!=item['hash']:conflicts.append(str(p))
    for rel,expected in state.get('post',{}).items():
        f=HOME/rel
        if f.exists() and digest(f)!=expected:conflicts.append(str(f))
    if conflicts and not force:
        raise RuntimeError('Refusing to overwrite later edits. Use restore --force after reviewing changes: '+', '.join(conflicts))
    for idx,(rel,old) in enumerate(state['files'].items()):
        dest=HOME/rel
        if old['existed']:
            dest.parent.mkdir(parents=True,exist_ok=True);shutil.copy2(BACKUP/f'{idx}.bak',dest)
        else:dest.unlink(missing_ok=True)
    for item in reversed(state.get('assets',[])):
        p=HOME/item['path']
        if p.is_dir():shutil.rmtree(p)
        else:p.unlink(missing_ok=True)
    STATE.unlink();print('V30 desktop restored to pre-V30 user configurations; Plasma/KWin requires relogin')

def launch():
    if DRY:print('TEST: ARGUS native --opacity 55');return
    exe=HOME/'.local/opt/obsidian-argus-30/bin/argus-glass'
    if not exe.is_file():raise RuntimeError('Run bash install.sh terminal first')
    subprocess.Popen([str(exe),'--opacity','55','--workdir',os.getcwd()],stdin=subprocess.DEVNULL,stdout=subprocess.DEVNULL,stderr=subprocess.DEVNULL,start_new_session=True)
    print('Started native ARGUS terminal, 55% opacity')

def inspect():
    print('Home:',HOME,'session:',os.environ.get('XDG_SESSION_TYPE','unknown'))
    print('V30 installed:',STATE.exists())
    for f in CONFIGS:
        print('CONFIG',f.relative_to(HOME),f.exists())
    print('V30 asset directories present:',[str((HOME/d).exists()) for _,d in ASSETS])

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('action',choices=['check','apply','verify','restore','launch','inspect']);p.add_argument('--force',action='store_true');o=p.parse_args()
    try:locals()[o.action](**({'force':o.force} if o.action=='restore' else {}))
    except Exception as e:print('ERROR:',e,file=sys.stderr);sys.exit(1)
