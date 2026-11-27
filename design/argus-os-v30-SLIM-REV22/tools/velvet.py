#!/usr/bin/env python3
"""Install the user-scoped Plasma wallpaper; select live/static without changing app interiors."""
import argparse, hashlib, json, os, shutil, subprocess, sys, tempfile
from pathlib import Path
from panels_fixed import transport
ROOT=Path(__file__).resolve().parents[1]
HOME=Path.home(); PLUGIN='org.argus.velvet'
SOURCE=ROOT/'assets/live-wallpaper'/PLUGIN
DEST=HOME/'.local/share/plasma/wallpapers'/PLUGIN
WALL=HOME/'.local/share/wallpapers/obsidian-forge-30.png'
STATE=HOME/'.local/state/argus-velvet-rev8'
REV17_PLUGIN_SHA='39ad0909a57211ce81e0623552dc384e831799b1e0175d115c722d6266fddb69'
REV8_PLUGIN_SHA='374cad972b588496d855ead0ca0ef000c664979628c8adf7b6d795bd921fb98f'
REV9_PLUGIN_SHA='69b33c187728604eea2edf083df5b57b9df7dbb086fca121680f4ce9d0b44c3e'
QUERY='''(function(){try{var rows=desktops().map(function(d){return {id:Number(d.id),plugin:String(d.wallpaperPlugin)};});print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true,rows:rows}));}catch(e){print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)}));}})()'''

def digest(p):
    h=hashlib.sha256()
    for f in sorted(p.rglob('*')):
        if f.is_symlink():raise RuntimeError('Symlink in package: '+str(f))
        if f.is_file():h.update(str(f.relative_to(p)).encode());h.update(hashlib.sha256(f.read_bytes()).digest())
    return h.hexdigest()

def run(*cmd):
    return subprocess.run(cmd,check=True,capture_output=True,text=True,timeout=40).stdout.strip()

def snapshot():return transport(QUERY)['rows']

def install():
    if DEST.is_symlink():raise RuntimeError('Wallpaper destination is a symlink')
    previous=None
    if DEST.exists():
        if not DEST.is_dir():raise RuntimeError('Unexpected wallpaper destination: '+str(DEST))
        previous=digest(DEST)
        if previous==digest(SOURCE):print('Wallpaper plugin already installed');return
        if previous not in ("10fb0d212f6f5ba69f839674ba4ae5019a3100e10a145bd814556ccc6c249b90", REV17_PLUGIN_SHA, REV8_PLUGIN_SHA, REV9_PLUGIN_SHA, "27713508d81f555405f68d47ce9b0ce160e9ee69fd2469856e433f1d781c9198"):raise RuntimeError('Unrecognized wallpaper package, refusing overwrite: '+str(DEST))
    DEST.parent.mkdir(parents=True,exist_ok=True)
    STATE.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='.argus-velvet-',dir=DEST.parent) as temp:
        stage=Path(temp)/'plugin';shutil.copytree(SOURCE,stage)
        if digest(stage)!=digest(SOURCE):raise RuntimeError('Wallpaper copy mismatch')
        old=Path(temp)/'old'
        try:
            if previous is not None:
                if digest(DEST)!=previous:raise RuntimeError('Wallpaper changed during upgrade')
                backup=Path(tempfile.mkdtemp(prefix='rev9-plugin-',dir=STATE))/'plugin';shutil.copytree(DEST,backup)
                if digest(backup)!=previous:raise RuntimeError('Wallpaper backup mismatch')
                DEST.rename(old)
                print('Previous wallpaper plugin:',backup)
            stage.rename(DEST)
            if digest(DEST)!=digest(SOURCE):raise RuntimeError('Installed wallpaper mismatch')
        except BaseException:
            if old.exists():
                if DEST.exists():shutil.rmtree(DEST)
                old.rename(DEST)
            raise
    print('Installed ARGUS Living Black Velvet:',DEST)

def switch(live):
    if live:install()
    if not WALL.is_file():raise RuntimeError('First run upgrade desktop --apply')
    before=snapshot()
    if not before:raise RuntimeError('No desktop containment found')
    STATE.mkdir(parents=True,exist_ok=True)
    backup=Path(tempfile.mkdtemp(prefix='desktop-',dir=STATE));(backup/'plugins.json').write_text(json.dumps(before,indent=2))
    cfg=HOME/'.config/plasma-org.kde.plasma.desktop-appletsrc'
    if cfg.is_file():shutil.copy2(cfg,backup/'appletsrc.before')
    plugin=PLUGIN if live else 'org.kde.image'; uri=WALL.as_uri()
    script='''(function(){var previous=BEFORE, target=TARGET, uri=URI, done=[];try{var all=desktops();for(var i=0;i<previous.length;i++){var d=desktopById(previous[i].id);if(!d||String(d.wallpaperPlugin)!==previous[i].plugin)throw 'Desktop changed';}for(var j=0;j<previous.length;j++){var d=desktopById(previous[j].id);done.push(j);d.wallpaperPlugin=target;if(target==='org.kde.image'){d.currentConfigGroup=['Wallpaper','org.kde.image','General'];d.writeConfig('Image',uri);}d.reloadConfig();if(String(d.wallpaperPlugin)!==target)throw 'Wallpaper selection rejected';}print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true}));}catch(e){for(var k=done.length-1;k>=0;k--){var old=previous[done[k]];var d=desktopById(old.id);if(d){d.wallpaperPlugin=old.plugin;d.reloadConfig();}}print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)}));}})()'''.replace('BEFORE',json.dumps(before)).replace('TARGET',json.dumps(plugin)).replace('URI',json.dumps(uri))
    transport(script)
    if any(x['plugin']!=plugin for x in snapshot()):raise RuntimeError('Selection not confirmed; inspect Plasma wallpaper settings')
    print('Wallpaper selected:',plugin,'; backup:',backup)
    print('Selection verified; actual playback/refresh requires visual check.')

def lock(live):
    import lock as k
    if live:
        if not DEST.is_dir() or digest(DEST)!=digest(SOURCE):raise RuntimeError('Install and test desktop wallpaper first')
        if not any(x['plugin']==PLUGIN for x in snapshot()):raise RuntimeError('Test live wallpaper on desktop first')
    k.verify(); cfg=k.CFG; state=k.STATE
    if cfg.is_symlink() or state.is_symlink():raise RuntimeError('Unsafe lock configuration')
    original=cfg.read_bytes(); original_state=state.read_bytes(); data=json.loads(original_state)
    backup=Path(tempfile.mkdtemp(prefix='velvet-lock-',dir=state.parent));shutil.copy2(cfg,backup/'kscreenlockerrc');shutil.copy2(state,backup/'state.json')
    try:
        run('kwriteconfig6','--file',str(cfg),'--group','Greeter','--key','WallpaperPlugin',PLUGIN if live else 'org.kde.image')
        expected=PLUGIN if live else 'org.kde.image'
        if run('kreadconfig6','--file',str(cfg),'--group','Greeter','--key','WallpaperPlugin')!=expected:raise RuntimeError('Lock plugin selection not confirmed')
        data['config_hash']=k.sha(cfg)
        fd,name=tempfile.mkstemp(prefix='.velvet-',dir=state.parent)
        with os.fdopen(fd,'w') as out:json.dump(data,out,indent=2);out.write('\n')
        os.replace(name,state);k.verify()
    except BaseException:
        cfg.write_bytes(original);state.write_bytes(original_state);raise
    print('Lock wallpaper selected:',expected,'; backup:',backup,'; authentication code untouched.')

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('action',choices=['install','desktop-live','desktop-static','lock-live','lock-static','inspect']);p.add_argument('--confirm',action='store_true');a=p.parse_args()
    if os.geteuid()==0:raise RuntimeError('Run as normal Plasma user, not sudo')
    if a.action=='inspect':
        print('Plugin installed:',DEST.is_dir());print(json.dumps(snapshot(),indent=2));print('Lock:',run('kreadconfig6','--file','kscreenlockerrc','--group','Greeter','--key','WallpaperPlugin'));return
    if a.action=='install':install();return
    if a.action.startswith('desktop-'):switch(a.action.endswith('live'));return
    if a.action=='lock-live' and not a.confirm:raise RuntimeError('Test live desktop first; use lock-live --confirm')
    lock(a.action.endswith('live'))
if __name__=='__main__':
    try:main()
    except Exception as e:print('ERROR:',e,file=sys.stderr);sys.exit(1)
