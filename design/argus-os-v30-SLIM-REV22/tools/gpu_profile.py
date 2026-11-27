#!/usr/bin/env python3
"""ARGUS REV9 Broadwell video profile, scoped to Plasma session and SDDM greeter."""
import argparse, os, re, shutil, subprocess, sys, tempfile
from pathlib import Path
ROOT=Path(__file__).resolve().parents[1]
VIDEO=ROOT/'assets/live-wallpaper/org.argus.velvet/contents/ui/velvet.mp4'
SDDM_VIDEO=Path('/usr/share/sddm/themes/obsidian-forge-30/velvet.mp4')
VAR='QT_FFMPEG_DECODING_HW_DEVICE_TYPES'
MARK='ARGUS REV9 managed video profile'
DEVICE='/dev/dri/renderD128'

def execute(args, driver=None, user=None, timeout=30):
    env=os.environ.copy();env.pop('LIBVA_DRIVER_NAME',None)
    if driver:env['LIBVA_DRIVER_NAME']=driver
    if user:
        args=['runuser','-u',user,'--','env','-u','LIBVA_DRIVER_NAME']+(['LIBVA_DRIVER_NAME='+driver] if driver else [])+args
    try:return subprocess.run(args,env=env,capture_output=True,text=True,timeout=timeout,check=False)
    except (OSError,subprocess.TimeoutExpired) as exc:
        print('Probe unavailable:',exc,file=sys.stderr);return None

def choose(video, mode='auto', user=None):
    if mode=='software':return '',None
    if not Path(DEVICE).exists() or not shutil.which('vainfo') or not shutil.which('ffmpeg'):
        if mode=='vaapi':raise RuntimeError('VA-API requires render node, vainfo and ffmpeg')
        return '',None
    for driver in (None,'i965'):
        info=execute(['vainfo','--display','drm','--device',DEVICE],driver,user)
        if not info or info.returncode or not re.search(r'VAProfileH264(?:ConstrainedBaseline|Baseline)\s*:\s*VAEntrypointVLD',info.stdout+info.stderr):continue
        # Force hardware frames and download; silent software fallback cannot pass this probe.
        dec=execute(['ffmpeg','-nostdin','-hide_banner','-v','error','-xerror','-hwaccel','vaapi','-hwaccel_device',DEVICE,'-hwaccel_output_format','vaapi','-i',str(video),'-frames:v','16','-vf','hwdownload,format=nv12','-f','null','-'],driver,user)
        if dec and dec.returncode==0:return 'vaapi',driver
    if mode=='vaapi':raise RuntimeError('VA-API decode probe failed; choose auto or software')
    return '',None

def profile_text(backend,driver):
    # Only the Plasma login environment, not /etc/environment, shell rc, or driver settings.
    text='# '+MARK+'\nexport '+VAR+"='"+(backend or ',')+"'\n"
    if driver:text+="export LIBVA_DRIVER_NAME='"+driver+"'\n"
    return text

def atomic_managed(path,text):
    if path.is_symlink() or (path.exists() and not path.is_file()):raise RuntimeError('Unsafe target: '+str(path))
    if path.exists():
        old=path.read_text()
        if not old.startswith('# '+MARK+'\n'):raise RuntimeError('Existing unmanaged configuration: '+str(path))
        if old==text:return
        backup=Path(tempfile.mkdtemp(prefix='argus-profile-backup-',dir=path.parent));shutil.copy2(path,backup/path.name);print('Previous profile:',backup)
    path.parent.mkdir(parents=True,exist_ok=True)
    fd,tmp=tempfile.mkstemp(prefix='.argus-profile-',dir=path.parent)
    try:
        with os.fdopen(fd,'w') as out:out.write(text);out.flush();os.fsync(out.fileno())
        os.chmod(tmp,0o644);os.replace(tmp,path)
    finally:
        if os.path.exists(tmp):os.unlink(tmp)

def sddm_conf(backend,driver):
    # Qt 6.11 distinguishes an empty but set environment variable from an unset one.
    entries=[VAR+'='+backend]
    if driver:entries.append('LIBVA_DRIVER_NAME='+driver)
    return '# '+MARK+'\n[General]\nGreeterEnvironment='+','.join(entries)+'\n'

def sddm_conflicts(root=Path('/'), own=None):
    paths=[]
    for d in ('usr/lib/sddm/sddm.conf.d','etc/sddm.conf.d'):
        paths.extend(sorted((root/d).glob('*.conf')))
    paths.append(root/'etc/sddm.conf')
    result=[]
    for p in paths:
        if p==own or not p.is_file():continue
        section='General'
        for line in p.read_text().splitlines():
            m=re.match(r'^\s*\[([^]]+)\]\s*$',line)
            if m:section=m.group(1)
            elif section=='General' and re.match(r'^\s*GreeterEnvironment\s*=',line):result.append(p);break
    return result

def describe(backend,driver):return ('VA-API (decode probe passed, driver '+(driver or 'automatic')+')' if backend else 'software H.264 (no Vulkan / VDPAU)')

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('action',choices=['user','sddm','preview','probe','inspect']);p.add_argument('--mode',choices=['auto','vaapi','software'],default='auto');p.add_argument('--confirm',action='store_true');p.add_argument('--installed',action='store_true',help='Preview the installed SDDM theme, not source');a=p.parse_args()
    if a.installed and a.action!='preview':raise RuntimeError('--installed is only for preview')
    if (a.action=='sddm') != (os.geteuid()==0):raise RuntimeError('Only sddm action uses sudo; run other actions as normal user')
    if a.action=='inspect':
        print('Session:',os.environ.get('XDG_SESSION_TYPE','unknown'));print('Current',VAR,repr(os.environ.get(VAR)))
        for cmd in (['dpkg-query','-W','libkf6windowsystem6'],['wayland-info']):
            r=execute(cmd)
            if r and r.returncode==0:
                print(r.stdout if cmd[0]=='dpkg-query' else '\n'.join(l for l in r.stdout.splitlines() if re.search('background_effect|blur_manager',l)))
        return
    if a.action=='sddm':
        if not a.confirm:raise RuntimeError('Use --confirm after previewing SDDM')
        path=Path('/etc/sddm.conf.d/90-argus-video.conf')
        conflicts=sddm_conflicts(own=path)
        if conflicts:raise RuntimeError('Existing GreeterEnvironment; no override written. Merge manually in: '+', '.join(map(str,conflicts)))
        if not SDDM_VIDEO.is_file():raise RuntimeError('Upgrade SDDM assets first')
        backend,driver=choose(SDDM_VIDEO,a.mode,'sddm');atomic_managed(path,sddm_conf(backend,driver));print('SDDM profile:',describe(backend,driver));return
    backend,driver=choose(SDDM_VIDEO if a.installed else VIDEO,a.mode)
    print('ARGUS profile:',describe(backend,driver),flush=True)
    if a.action=='probe':return
    if a.action=='user':
        path=Path.home()/'.config/plasma-workspace/env/90-argus-video.sh';atomic_managed(path,profile_text(backend,driver));print('Plasma profile:',path,'(takes effect at next login; inherited by Qt media apps in session)');return
    env=os.environ.copy();env[VAR]=backend or ','
    if driver:env['LIBVA_DRIVER_NAME']=driver
    else:env.pop('LIBVA_DRIVER_NAME',None)
    print('Preview only; do not enter real password.',flush=True)
    sys.exit(subprocess.run(['sddm-greeter-qt6','--test-mode','--theme',str(SDDM_VIDEO.parent if a.installed else ROOT/'assets/sddm/obsidian-forge-30')],env=env).returncode)
if __name__=='__main__':
    try:main()
    except Exception as e:print('ERROR:',e,file=sys.stderr);sys.exit(1)
