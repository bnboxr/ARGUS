#!/usr/bin/env python3
"""Arrange existing widgets without deleting/recreating them. Live API first; guarded stopped-shell fallback."""
import argparse, json, os, re, shutil, stat, subprocess, tempfile, time
from pathlib import Path
from panels_slim import snapshot
from panels_fixed import transport
CFG=Path(os.getenv('XDG_CONFIG_HOME',Path.home()/'.config'))/'plasma-org.kde.plasma.desktop-appletsrc'
SERVICE='plasma-plasmashell.service'
NAV='org.argus.embernav'
LEFT={'org.kde.plasma.kickoff','org.kde.plasma.kicker','org.kde.plasma.kickerdash','org.kde.plasma.pager'}
RIGHT={'org.kde.plasma.marginsseparator','org.kde.plasma.systemtray','org.kde.plasma.digitalclock'}
SPACER='org.kde.plasma.panelspacer'
def target_order(row,order):
    types={w['id']:w['type'] for w in row['widgets']}
    if len(types)!=len(row['widgets']) or len(order)!=len(types) or set(order)!=set(types):raise RuntimeError('AppletOrder differs from live widget inventory')
    if row['location']=='top':
        if list(types.values()).count(NAV)!=1:raise RuntimeError('Expected exactly one navigation widget')
        # Unknown widgets are preserved, with stable relative order, on the left side of the tray.
        def rank(i):
            t=types[i]
            if t in LEFT:return 0
            if t==NAV:return 1
            if t==SPACER:return 3
            if t in RIGHT:return 4+['org.kde.plasma.marginsseparator','org.kde.plasma.systemtray','org.kde.plasma.digitalclock'].index(t)
            return 2
    else:
        def rank(i):
            t=types[i]
            return 0 if t in ('org.kde.plasma.icontasks','org.kde.plasma.taskmanager') else 2 if t in LEFT else 1
    return sorted(order,key=rank)
def panels(rows):
    result=[]
    for loc in ('top','bottom'):
        r=[x for x in rows if x['location']==loc and x['screen']==0]
        if len(r)!=1:raise RuntimeError('Expected exactly one '+loc+' panel on screen 0')
        result.append(r[0])
    return result
def indexed(row):
    w=row['widgets']; idx=[x['index'] for x in w]
    if sorted(idx)!=list(range(len(w))):return None
    return [x['id'] for x in sorted(w,key=lambda x:x['index'])]
def live_reorder(rows):
    orders=[indexed(r) for r in rows]
    if any(o is None for o in orders):return False
    plan=[{'id':r['id'],'old':o,'new':target_order(r,o)} for r,o in zip(rows,orders)]
    if all(x['old']==x['new'] for x in plan):return True
    script='''(function(){try{var plan=PLAN;for(var c of plan){var p=panelById(c.id);if(!p)throw 'Missing panel';var old=p.widgets().slice().sort((a,b)=>a.index-b.index).map(w=>Number(w.id));if(JSON.stringify(old)!==JSON.stringify(c.old))throw 'Panel changed';}for(var c of plan){var p=panelById(c.id);for(var i=0;i<c.new.length;i++){var w=p.widgetById(c.new[i]);if(w.index!==i)w.index=i;}}print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true}));}catch(e){print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)}));}})()'''.replace('PLAN',json.dumps(plan))
    state=Path.home()/'.local/state/argus-ember22';state.mkdir(parents=True,exist_ok=True)
    backup=Path(tempfile.mkdtemp(prefix='live-order-',dir=state));(backup/'before.json').write_text(json.dumps(plan,indent=2))
    if CFG.is_file() and not CFG.is_symlink():shutil.copy2(CFG,backup/'appletsrc.before')
    print('Live panel backup:',backup)
    transport(script)
    for _ in range(5):
        now=panels(snapshot())
        if all(indexed(r)==c['new'] for r,c in zip(now,plan)):return True
        time.sleep(.3)
    return False
def section(data,pid):
    match=list(re.finditer(r'(?m)^\[Containments\]\['+str(int(pid))+r'\]\[General\][ \t]*\r?\n',data))
    if len(match)!=1:raise RuntimeError('Missing/duplicate panel General section')
    start=match[0].end(); end=re.search(r'(?m)^\[',data[start:]); end=start+end.start() if end else len(data)
    lines=list(re.finditer(r'(?m)^AppletOrder=([0-9;]+)[ \t]*\r?$',data[start:end]))
    if len(lines)!=1:raise RuntimeError('Missing/duplicate AppletOrder')
    m=lines[0]; ids=[int(x) for x in m.group(1).split(';') if x]
    return ids,start+m.start(1),start+m.end(1)
def rewrite(data,rows):
    result=data
    for r in rows:
        old,a,b=section(result,r['id']); wanted=target_order(r,old)
        result=result[:a]+';'.join(map(str,wanted))+result[b:]
    return result
def run(*args):return subprocess.run(args,check=True,text=True,capture_output=True,timeout=40).stdout.strip()
def atomic(data):
    mode=stat.S_IMODE(CFG.stat().st_mode)
    fd,name=tempfile.mkstemp(prefix='.argus-panel-',dir=CFG.parent)
    try:
        with os.fdopen(fd,'wb') as f:f.write(data);f.flush();os.fsync(f.fileno())
        os.chmod(name,mode);os.replace(name,CFG)
    finally:
        if os.path.exists(name):os.unlink(name)
def offline(rows):
    if run('systemctl','--user','is-active',SERVICE)!='active':raise RuntimeError('Plasma systemd service not active; no offline changes')
    backup=None; changed=False; old=None; desired=None
    try:
        run('systemctl','--user','stop',SERVICE)
        # A separately launched shell must not be running either.
        if subprocess.run(['pgrep','-u',str(os.getuid()),'-x','plasmashell'],capture_output=True).returncode!=1:raise RuntimeError('Plasmashell still running')
        if CFG.is_symlink() or not CFG.is_file() or CFG.stat().st_uid!=os.getuid():raise RuntimeError('Unexpected configuration ownership')
        old=CFG.read_bytes(); desired=rewrite(old.decode('utf-8'),rows).encode('utf-8')
        state=Path.home()/'.local/state/argus-ember22';state.mkdir(parents=True,exist_ok=True)
        backup=Path(tempfile.mkdtemp(prefix='panel-order-',dir=state));(backup/'appletsrc.before').write_bytes(old)
        if old!=desired:
            if CFG.read_bytes()!=old:raise RuntimeError('Config changed concurrently')
            atomic(desired);changed=True
        if CFG.read_bytes()!=desired:raise RuntimeError('Panel order write not verified')
    except BaseException:
        if changed and CFG.read_bytes()==desired:atomic(old)
        raise
    finally:run('systemctl','--user','start',SERVICE)
    for _ in range(20):
        try:
            now=panels(snapshot()); data=CFG.read_text()
            if all(section(data,r['id'])[0]==target_order(r,section(data,r['id'])[0]) and (indexed(r) is None or indexed(r)==section(data,r['id'])[0]) for r in now):
                print('Panel order persisted; live indexes', [indexed(r) for r in now],'; backup:',backup);return
        except Exception:pass
        time.sleep(.5)
    raise RuntimeError('Panel order not verified after restart; backup '+str(backup))
def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument('action',choices=['inspect','apply']);p.add_argument('--confirm',action='store_true');p.add_argument('--allow-restart',action='store_true');a=p.parse_args()
    if os.geteuid()==0:raise RuntimeError('Run as Plasma user')
    rows=panels(snapshot()); print(json.dumps(rows,indent=2)) if a.action=='inspect' else None
    if a.action=='inspect':return
    if not a.confirm:raise RuntimeError('--confirm required')
    if live_reorder(rows):print('Verified live panel order');return
    if not a.allow_restart:raise RuntimeError('Live index API unavailable; repeat with --allow-restart to restart only plasmashell')
    offline(panels(snapshot()))
if __name__=='__main__':main()
