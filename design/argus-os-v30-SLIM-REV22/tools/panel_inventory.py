#!/usr/bin/env python3
"""Read-only inventory of all live Plasma 6 panels, including auto-hidden duplicates.

Does not write Plasma configuration, does not create/remove/resize panels, does not
request administrative privileges. Uses KDE's Plasma scripting D-Bus interface.
"""
from __future__ import annotations
import argparse
import collections
import json
import shutil
import subprocess
import sys
from pathlib import Path

HOME = Path.home()
V21 = HOME / '.local/state/obsidian-reference-21/layout/state.json'
V24 = HOME / '.local/state/obsidian-forge-24/panels.json'

# Output only enumerated safe fields, without launching or modifying any applet.
JS = r'''(function(){
  try {
    var xs=panels().map(function(p){
      var widgets=[];
      try { widgets=p.widgets().map(function(w){ return {id:Number(w.id),type:String(w.type)}; }); }
      catch(e) { widgets=[{id:-1,type:"[widget inspection unavailable]"}]; }
      return {
        id:Number(p.id),screen:Number(p.screen),location:String(p.location),
        hiding:String(p.hiding),height:Number(p.height),length:Number(p.length),
        lengthMode:String(p.lengthMode),alignment:String(p.alignment),
        widgets:widgets
      };
    });
    print('OBSIDIAN_PANEL_INVENTORY='+JSON.stringify({ok:true,panels:xs}));
  }catch(e){print('OBSIDIAN_PANEL_INVENTORY='+JSON.stringify({ok:false,error:String(e)}));}
})()'''


def live_panels():
    if not shutil.which('qdbus6'):
        raise RuntimeError('Lipsește qdbus6; rulează în sesiunea KDE Plasma 6.')
    cmd = ['qdbus6', 'org.kde.plasmashell', '/PlasmaShell', 'org.kde.PlasmaShell.evaluateScript', JS]
    completed = subprocess.run(cmd, capture_output=True, text=True, timeout=35, check=False)
    if completed.returncode:
        raise RuntimeError('D-Bus / Plasma: ' + (completed.stderr or completed.stdout).strip())
    marker='OBSIDIAN_PANEL_INVENTORY='
    output=completed.stdout
    if marker not in output:
        raise RuntimeError('Plasma nu a returnat inventarul. Răspuns: '+repr(output[:250]))
    raw=output.split(marker,1)[1].splitlines()[0]
    data=json.loads(raw)
    if not data.get('ok'):
        raise RuntimeError('Plasma scripting: '+str(data.get('error')))
    panels=data.get('panels')
    if not isinstance(panels,list): raise RuntimeError('Răspuns invalid, lipsește lista panels')
    return panels


def read_state(path):
    if not path.is_file():return None
    try:
        value=json.loads(path.read_text(encoding='utf-8'))
        if not isinstance(value,dict):return {'error':'Stare JSON nevalidă'}
        return value
    except Exception as e:return {'error':type(e).__name__+': '+str(e)}


def markers(p, v21, v24):
    ident=p['id']; result=[]
    for title, data in [('V21',v21),('V24',v24)]:
        if not data or 'error' in data:continue
        new=data.get('new') or []
        try: new_ids=[int(x) for x in new]
        except (ValueError,TypeError):new_ids=[]
        if ident in new_ids:result.append(title+'-CREAT')
        original=data.get('old') or data.get('before',{}).get('panels',[])
        if isinstance(original,list):
            old_ids=[]
            for x in original:
                try:old_ids.append(int(x['id'] if isinstance(x,dict) else x))
                except (TypeError,ValueError,KeyError):pass
            if ident in old_ids:result.append(title+'-PREEXISTENT')
    return result


def report(panels, v21, v24):
    print('OBSIDIAN — INVENTAR PANOURI PLASMA 6 (NUMAI CITIRE)')
    print('Panouri active în sesiunea Plasma: %d' % len(panels))
    print('NOTĂ: „autohide” și „dodgewindows” înseamnă că panoul EXISTĂ încă.\n')
    groups=collections.defaultdict(list)
    for p in sorted(panels,key=lambda p:(p['screen'],p['location'],p['id'])):
        key=(p['screen'],p['location'].lower())
        groups[key].append(p)
        label=', '.join(markers(p,v21,v24)) or 'origine necunoscută'
        print('ID {id} | monitor {screen} | {location} | hide={hiding} | '
              'length={lengthMode}:{length}px | height={height}px | {label}'.format(**p,label=label))
        for w in p.get('widgets',[]):
            print('    widget {id}: {type}'.format(**w))
    print('\nPOSIBILE SUPRAPUNERI (același monitor + aceeași margine):')
    repeated=False
    for (screen,loc), grp in sorted(groups.items()):
        if len(grp)>1:
            repeated=True
            ids=', '.join(f"{p['id']}({p['hiding']})" for p in grp)
            print(f'  monitor {screen} / {loc}: {ids}')
    if not repeated:print('  Nu sunt două panouri pe exact aceeași margine și monitor.')
    print('\nSTĂRI V21/V24:')
    for title,obj,path in [('V21',v21,V21),('V24',v24,V24)]:
        if obj is None:print(' ',title,'nu există')
        elif 'error' in obj:print(' ',title,'eroare:',obj['error'])
        else: print(' ',title,'urmărit:',str(path),'new=',obj.get('new'),'legacy_hidden=',obj.get('legacy_hidden'))
    print('\nNU s-a modificat nimic. Nu șterge panouri doar pe baza ID-urilor istorice.')


def main():
    arg=argparse.ArgumentParser(description=__doc__)
    arg.add_argument('--json',action='store_true',help='Raport structurat pentru analiză; nu modifică nimic')
    opts=arg.parse_args()
    try:
        panels=live_panels();v21=read_state(V21);v24=read_state(V24)
        if opts.json: print(json.dumps({'panels':panels,'v21':v21,'v24':v24},ensure_ascii=False,indent=2))
        else:report(panels,v21,v24)
    except Exception as e:
        print('EROARE:',e,file=sys.stderr)
        return 1
    return 0

if __name__=='__main__':sys.exit(main())
