#!/usr/bin/env python3
"""Change only live opacity mode of the two existing panels, never their widgets or hiding."""
import argparse,json,os,sys
from pathlib import Path
from panels_fixed import transport,validate,TARGETS
STATE=Path.home()/'.local/state/obsidian-forge-30/panel-glass.json'
MODES={'adaptive','opaque','translucent'}
QUERY=r'''(function(){try{var p=panels().map(function(x){return {id:Number(x.id),screen:Number(x.screen),location:String(x.location).toLowerCase(),hiding:String(x.hiding).toLowerCase(),opacity:String(x.opacity).toLowerCase(),widgetTypes:x.widgets().map(function(w){return String(w.type);})};});print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true,panels:p}));}catch(e){print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)}));}})()'''
def live():
    p=validate(transport(QUERY)['panels'])
    for id_,row in p.items():
        if row['opacity'] not in MODES:raise RuntimeError(f'Panel {id_}: API opacity unsupported ({row["opacity"]}); use Edit Mode > Opacity > Translucent')
        if row['hiding']!='none':raise RuntimeError(f'Panel {id_} not fixed; no mutation')
    return {str(i):p[i]['opacity'] for i in TARGETS}
def mutate(old,new):
    data=[dict(id=i,location=TARGETS[i][0],screen=TARGETS[i][1],old=old[str(i)],new=new[str(i)]) for i in TARGETS]
    js=r'''(function(){var a=PAYLOAD,changed=[];try{var all=panels();a.forEach(function(c){var p=panelById(c.id);if(!p||String(p.location).toLowerCase()!=c.location||Number(p.screen)!=c.screen||String(p.hiding).toLowerCase()!='none'||String(p.opacity).toLowerCase()!=c.old||all.filter(function(x){return Number(x.screen)==c.screen&&String(x.location).toLowerCase()==c.location;}).length!==1)throw 'Panel changed: '+c.id;});a.forEach(function(c){if(c.old!=c.new){changed.push(c);panelById(c.id).opacity=c.new;}});if(a.some(function(c){return String(panelById(c.id).opacity).toLowerCase()!=c.new;}))throw 'Opacity did not persist';print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true}));}catch(e){for(var i=changed.length-1;i>=0;i--){try{panelById(changed[i].id).opacity=changed[i].old;}catch(x){}}print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)}));}})()'''.replace('PAYLOAD',json.dumps(data))
    transport(js)
def save(s):
    STATE.parent.mkdir(parents=True,exist_ok=True);tmp=STATE.with_suffix('.tmp');tmp.write_text(json.dumps(s,indent=2));os.replace(tmp,STATE)
def inspect():print('Fixed panel opacity modes:',live())
def verify():
    a=live()
    if any(x!='translucent' for x in a.values()):raise RuntimeError('Not all panels are translucent: '+str(a))
    print('Panel modes verified:',a,'; no visual verification')
def apply():
    if STATE.exists():verify();return
    old=live();new={i:'translucent' for i in old};save({'before':old,'after':new,'phase':'prepared'})
    mutate(old,new);verify();save({'before':old,'after':new,'phase':'applied'})
def restore():
    s=json.loads(STATE.read_text());actual=live()
    if actual==s['before']:STATE.unlink();return
    if actual!=s['after']:raise RuntimeError('Panel modes changed externally; refuse overwrite')
    mutate(actual,s['before'])
    if live()!=s['before']:raise RuntimeError('Restore not verified')
    STATE.unlink();print('Panel opacity restored. No panel/widget changes.')
if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('action',choices=['inspect','apply','verify','restore']);a=p.parse_args()
    try:globals()[a.action]()
    except Exception as e:print('ERROR:',e,file=sys.stderr);sys.exit(1)
