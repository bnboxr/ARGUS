#!/usr/bin/env python3
"""Install a user-scoped Plasma launcher; add only on explicit confirmation."""
import argparse, os, shutil, json, subprocess, tempfile
from pathlib import Path
from panels_fixed import transport
from panels_slim import snapshot
from velvet import digest
ROOT=Path(__file__).resolve().parents[1]; ID='org.argus.embernav'
SRC=ROOT/'assets/plasmoids'/ID; DEST=Path.home()/'.local/share/plasma/plasmoids'/ID

REV18_SHA='7c3555c3b7fddc184dc31014de431655123f295d021916f2a3452e2faeeca1cf'
REV20_SHA='23df395ba30f21351b17326ebf2a1f00fe07204a7a0867c3fa63d3ccc0b1a15a'
def install():
    if DEST.is_symlink():raise RuntimeError('Unsafe applet destination')
    previous=None
    if DEST.exists():
        if not DEST.is_dir():raise RuntimeError('Invalid applet destination')
        previous=digest(DEST)
        if previous==digest(SRC):return
        if previous not in (REV18_SHA, REV20_SHA):raise RuntimeError('Unrecognized applet, refusing overwrite')
    DEST.parent.mkdir(parents=True,exist_ok=True)
    state=Path.home()/'.local/state/argus-ember19';state.mkdir(parents=True,exist_ok=True)
    with tempfile.TemporaryDirectory(dir=DEST.parent) as tmp:
        target=Path(tmp)/ID;shutil.copytree(SRC,target);old=Path(tmp)/'old'
        if digest(target)!=digest(SRC):raise RuntimeError('Applet staging mismatch')
        try:
            if previous is not None:
                if digest(DEST)!=previous:raise RuntimeError('Applet changed concurrently')
                backup=Path(tempfile.mkdtemp(prefix='nav-before-',dir=state))/ID
                shutil.copytree(DEST,backup)
                if digest(backup)!=previous:raise RuntimeError('Applet backup mismatch')
                DEST.rename(old)
            target.rename(DEST)
            if digest(DEST)!=digest(SRC):raise RuntimeError('Applet install mismatch')
        except BaseException:
            if old.exists():
                if DEST.exists():shutil.rmtree(DEST)
                old.rename(DEST)
            elif previous is None and DEST.exists():shutil.rmtree(DEST)
            raise
    print('Applet installed:',DEST)

def unique_pins(seq):
    aliases={'applications:org.kde.konsole.desktop','applications:konsole.desktop','preferred://terminal','applications:obsidian-argus.desktop'}
    result=[]
    for item in seq:
        item='applications:obsidian-argus.desktop' if item in aliases else item
        if item and item not in result:result.append(item)
    return result

def activate():
    rows=snapshot();top=[r for r in rows if r['location']=='top' and r['screen']==0];bottom=[r for r in rows if r['location']=='bottom' and r['screen']==0]
    if len(top)!=1 or len(bottom)!=1:raise RuntimeError('Expected one top/bottom panel on screen 0')
    top,bottom=top[0],bottom[0]
    state=Path.home()/'.local/state/argus-ember18';state.mkdir(parents=True,exist_ok=True)
    b=Path(tempfile.mkdtemp(prefix='panels-',dir=state));(b/'before.json').write_text(json.dumps(rows,indent=2));cfg=Path.home()/'.config/plasma-org.kde.plasma.desktop-appletsrc'
    if cfg.is_file():shutil.copy2(cfg,b/'appletsrc.before')
    pins=[]
    for w in bottom['widgets']:
        if w['type'] not in ('org.kde.plasma.icontasks','org.kde.plasma.taskmanager'):continue
        old=w['launchers'];old=old if isinstance(old,list) else old.split(',') if old else []
        new=unique_pins(old)
        if old!=new:pins.append({'id':w['id'],'old':old,'new':new})
    plan={'top':top,'bottom':bottom,'id':ID,'pins':pins}
    script='''(function(){try{var v=PLAN;var t=panelById(v.top.id),b=panelById(v.bottom.id);if(!t||!b)throw 'Missing panel';var sig=function(w){return Number(w.id)+':'+String(w.type)};if(JSON.stringify(t.widgets().map(sig).sort())!==JSON.stringify(v.top.widgets.map(sig).sort())||JSON.stringify(b.widgets().map(sig).sort())!==JSON.stringify(v.bottom.widgets.map(sig).sort()))throw 'Panels changed';if(t.widgets().filter(function(w){return String(w.type)===v.id}).length===0){var n=t.addWidget(v.id);if(!n)throw 'Could not add applet';}v.pins.forEach(function(x){var w=b.widgetById(x.id);w.currentConfigGroup=['General'];var l=w.readConfig('launchers','');l=Array.isArray(l)?l.map(String):String(l).split(',');if(JSON.stringify(l)!==JSON.stringify(x.old))throw 'Dock pins changed';});v.pins.forEach(function(x){var w=b.widgetById(x.id);w.currentConfigGroup=['General'];w.writeConfig('launchers',x.new.join(','));w.reloadConfig();});t.height=40;b.height=50;print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true}));}catch(e){print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)}));}})()'''.replace('PLAN',json.dumps(plan))
    transport(script)
    current=snapshot();t=next(r for r in current if r['id']==top['id']);d=next(r for r in current if r['id']==bottom['id'])
    if t['height']!=40 or d['height']!=50 or len([w for w in t['widgets'] if w['type']==ID])!=1:raise RuntimeError('Panel activation not confirmed; backup '+str(b))
    for x in pins:
        w=next(w for w in d['widgets'] if w['id']==x['id']);actual=w['launchers'];actual=actual if isinstance(actual,list) else actual.split(',')
        if actual!=x['new']:raise RuntimeError('Dock pin verification failed; backup '+str(b))
    print('Ember navigation active. Move it before system tray in Edit Panel if appended. Backup:',b)

def main():
    a=argparse.ArgumentParser(description=__doc__);a.add_argument('action',choices=['install','activate']);a.add_argument('--confirm',action='store_true');v=a.parse_args()
    if os.geteuid()==0:raise RuntimeError('Run as normal user')
    install()
    if v.action=='activate':
        if not v.confirm:raise RuntimeError('Explicit --confirm required')
        activate()
if __name__=='__main__':main()
