#!/usr/bin/env python3
"""REV5 live Plasma migration. Preserve panels and unrelated widgets; remove only redundant branding/launchers."""
import argparse,json,os,shutil,sys,tempfile,time
from pathlib import Path
from panels_fixed import transport,TARGETS
LAUNCHERS={'org.kde.plasma.kickoff','org.kde.plasma.kicker','org.kde.plasma.kickerdash'}
OLD_BRAND='org.obsidian.brand'
TASKS={'org.kde.plasma.icontasks','org.kde.plasma.taskmanager'}
OLD_TERMINAL={'applications:org.kde.konsole.desktop','applications:konsole.desktop','preferred://terminal'}
ARGUS='applications:obsidian-argus.desktop'
QUERY=r'''(function(){try{var all=panels().map(function(p){return {id:Number(p.id),screen:Number(p.screen),location:String(p.location).toLowerCase(),height:Number(p.height),alignment:String(p.alignment),lengthMode:String(p.lengthMode),floating:typeof p.floating==='boolean'?p.floating:null,opacity:String(p.opacity),hiding:String(p.hiding),widgets:p.widgets().map(function(w){w.currentConfigGroup=['General'];var l=w.readConfig('launchers','');return {id:Number(w.id),index:Number(w.index),type:String(w.type),icon:String(w.readConfig('icon','')),shortcut:String(w.globalShortcut||''),launchers:Array.isArray(l)?l.map(String):String(l)};})};});print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true,panels:all}));}catch(e){print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)}));}})()'''

def snapshot():return transport(QUERY)['panels']
def plan(rows):
    result=[]
    for pid,(edge,screen) in TARGETS.items():
        matching=[r for r in rows if r['location']==edge and r['screen']==screen]
        if len(matching)!=1 or matching[0]['id']!=pid:raise RuntimeError(f'Unexpected panel layout on {edge}; no mutation')
        r=matching[0]
        if r['floating'] is None or r['lengthMode'] not in ('fit','fill','custom') or r['opacity'] not in ('adaptive','opaque','translucent'):raise RuntimeError('Panel scripting API lacks required properties; configure floating/length in Plasma edit mode')
        ws=sorted(r['widgets'],key=lambda w:(w['index'],w['id']))
        launch=[w for w in ws if w['type'] in LAUNCHERS]
        if edge=='top' and not launch:raise RuntimeError('No top launcher to retain; no mutation')
        # Keep the leftmost launcher unless another carries the only keyboard shortcut.
        if edge=='top' and len(launch)>1:
            with_keys=[w for w in launch if w['shortcut']]
            keep=with_keys[0] if len(with_keys)==1 else launch[0]
            remove=[w for w in launch if w['id']!=keep['id']]
            # Do not silently discard separately assigned shortcuts.
            if any(w['shortcut'] and w['shortcut']!=keep['shortcut'] for w in remove):raise RuntimeError('Duplicate launchers have different shortcuts; remove the unwanted widget manually')
        else:keep=launch[0] if launch else None;remove=[]
        # The top A launcher replaces the legacy standalone branding widget.
        if edge=='top':remove += [w for w in ws if w['type']==OLD_BRAND and not w['shortcut']]
        pins=[]
        for w in ws:
            if w['type'] not in TASKS:continue
            old=w['launchers'];seq=old if isinstance(old,list) else old.split(',') if old else []
            if not any(x in OLD_TERMINAL for x in seq):continue
            new=[];seen=False
            for x in seq:
                if x in OLD_TERMINAL or x==ARGUS:
                    if not seen:new.append(ARGUS);seen=True
                else:new.append(x)
            pins.append({'id':w['id'],'type':w['type'],'old':seq,'new':new})
        result.append({'id':pid,'edge':edge,'screen':screen,'before':r,'height':30 if edge=='top' else 38,'lengthMode':'fill' if edge=='top' else 'fit','keep':keep,'remove':remove,'pins':pins,'brand':[w for w in launch if w not in remove]})
    return result

def apply_script(p,icon):
    payload=json.dumps({'panels':p,'icon':str(icon)},ensure_ascii=True,separators=(',',':'))
    return r'''(function(){var v=PAYLOAD;var done=[];try{
      var all=panels();
      v.panels.forEach(function(c){var p=panelById(c.id),b=c.before;
        if(!p || Number(p.screen)!==c.screen || String(p.location).toLowerCase()!==c.edge || all.filter(function(a){return Number(a.screen)===c.screen&&String(a.location).toLowerCase()===c.edge;}).length!==1)throw 'Panel changed: '+c.id;
        if(Number(p.height)!==b.height||String(p.alignment)!==b.alignment||String(p.lengthMode)!==b.lengthMode||p.floating!==b.floating||String(p.opacity)!==b.opacity||String(p.hiding)!==b.hiding)throw 'Panel settings changed: '+c.id;
        var sig=function(w){return Number(w.id)+':'+String(w.type);};
        if(JSON.stringify(p.widgets().map(sig).sort())!==JSON.stringify(b.widgets.map(sig).sort()))throw 'Widgets changed: '+c.id;
        c.pins.forEach(function(x){var w=p.widgetById(x.id);w.currentConfigGroup=['General'];var l=w.readConfig('launchers','');l=Array.isArray(l)?l.map(String):String(l).split(',');if(JSON.stringify(l)!==JSON.stringify(x.old))throw 'Dock pins changed';});
      });
      v.panels.forEach(function(c){var p=panelById(c.id);done.push(c.id);
        p.height=c.height;p.alignment='center';p.lengthMode=c.lengthMode;p.floating=true;p.opacity='translucent';p.hiding='none';
        if(Number(p.height)!==c.height||String(p.lengthMode)!==c.lengthMode||p.floating!==true||String(p.opacity)!=='translucent')throw 'Geometry rejected by Plasma: '+c.id;
        c.brand.forEach(function(x){var w=p.widgetById(x.id);w.currentConfigGroup=['General'];w.writeConfig('icon',v.icon);if(String(w.type)==='org.kde.plasma.kickoff')w.writeConfig('useCustomButtonImage',false);w.reloadConfig();});
        c.pins.forEach(function(x){var w=p.widgetById(x.id);w.currentConfigGroup=['General'];w.writeConfig('launchers',x.new.join(','));w.reloadConfig();});
      });
      // Removal is last; no panel object is ever removed. Only pre-inventoried IDs.
      v.panels.forEach(function(c){var p=panelById(c.id);c.remove.forEach(function(x){var w=p.widgetById(x.id);if(!w||String(w.type)!==x.type)throw 'Widget changed: '+x.id;w.remove();});});
      print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true,touched:done}));
    }catch(e){print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)+'; touched='+done.join(',')}));}})()'''.replace('PAYLOAD',payload)

def verify(rows,icon,expected=None):
    p=plan(rows)
    for c in p:
        r=c['before']
        if (r['height'],r['alignment'],r['lengthMode'],r['floating'],r['opacity'],r['hiding'])!=(c['height'],'center',c['lengthMode'],True,'translucent','none'):raise RuntimeError('Geometry or opacity not confirmed for '+c['edge'])
        if c['edge']=='top' and len([w for w in r['widgets'] if w['type'] in LAUNCHERS])!=1:raise RuntimeError('Top launcher duplicates remain')
        if any(w['icon']!=str(icon) for w in r['widgets'] if w['type'] in LAUNCHERS):raise RuntimeError('A icon not confirmed')
        if c['pins']:raise RuntimeError('Old Konsole dock pin remains')
        if expected:
            before=next(x for x in expected if x['id']==c['id']);removed={w['id'] for w in before['remove']}
            wanted={w['id'] for w in before['before']['widgets']}-removed
            if {w['id'] for w in r['widgets']}!=wanted:raise RuntimeError('Unexpected widget change')
    print('VERIFIED: slim panel geometry, one top launcher, A icons, preserved widget IDs. Not a pixel test.')

def main():
    a=argparse.ArgumentParser(description=__doc__);a.add_argument('action',choices=['inspect','apply','verify']);a.add_argument('--confirm',action='store_true');args=a.parse_args()
    if os.geteuid()==0 or os.environ.get('SUDO_USER'):raise RuntimeError('Run as normal Plasma user, no sudo')
    h=Path.home();icon=h/'.local/share/icons/ObsidianForge30/scalable/apps/obsidian-os.svg'
    rows=snapshot()
    if args.action=='verify':verify(rows,icon);return
    p=plan(rows)
    for c in p:print(c['edge'],c['id'],'height',c['height'],'length',c['lengthMode'],'keep',[w['id'] for w in c['brand']],'remove',[(w['id'],w['type']) for w in c['remove']],'replace pins',[w['id'] for w in c['pins']])
    if args.action=='inspect':print('CHECK ONLY: nothing changed');return
    if not args.confirm:raise RuntimeError('Use apply --confirm to remove the explicitly listed redundant widgets')
    if not icon.is_file():raise RuntimeError('Upgrade desktop assets first (A icon missing)')
    # No raw edits to Plasma live config; store snapshots and disk backups for offline recovery.
    parent=h/'.local/state/obsidian-forge-30/panels-rev5';parent.mkdir(parents=True,exist_ok=True)
    back=Path(tempfile.mkdtemp(prefix='before-',dir=parent));print('Panel backup:',back,flush=True)
    for name in ('plasma-org.kde.plasma.desktop-appletsrc','plasmashellrc'):
        f=h/'.config'/name
        if f.is_file() and not f.is_symlink():shutil.copy2(f,back/name)
    (back/'live.json').write_text(json.dumps(rows,indent=2));(back/'plan.json').write_text(json.dumps(p,indent=2))
    try:
        transport(apply_script(p,icon))
        for i in range(10):
            time.sleep(.5)
            try:verify(snapshot(),icon,p);break
            except RuntimeError:
                if i==9:raise
    except Exception:
        print('Panel change incomplete; backup preserved. Do not overwrite a running Plasma configuration. Inspect before retry.',file=sys.stderr);raise
    print('Panel layout updated without adding panels.')
if __name__=='__main__':
    try:main()
    except Exception as e:print('ERROR:',e,file=sys.stderr);sys.exit(1)
