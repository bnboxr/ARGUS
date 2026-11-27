#!/usr/bin/env python3
"""Fix ONLY the visibility of the two inventoried Plasma 6 panels.

No new panels, no panel deletion, no widgets or launchers replaced.
Targets the confirmed ID 2 (bottom) and ID 23 (top) on screen 0.
Keeps a backup and permits restoring the exact previous hide modes.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

PREFIX='OBSIDIAN_PANEL_VISIBILITY='
TARGETS={2:('bottom',0),23:('top',0)}
PANEL_STATE=Path.home()/'.local/state/obsidian-panel-visibility-v1/state.json'
APPLET_CONFIG=Path.home()/'.config/plasma-org.kde.plasma.desktop-appletsrc'

# These functions request Plasma's live state. A saved appletsrc file alone can be stale.
LIVE=r'''(function(){
try {
 var a=panels().map(function(p){return {
  id:Number(p.id),screen:Number(p.screen),location:String(p.location).toLowerCase(),
  hiding:String(p.hiding).toLowerCase(),height:Number(p.height),length:Number(p.length),
  widgetTypes:p.widgets().map(function(w){return String(w.type);})
 };});
 print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true,panels:a}));
}catch(e){ print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)})); }
})()'''


def transport(script:str)->dict:
    if not shutil.which('qdbus6'):
        raise RuntimeError('Lipsește qdbus6; rulează în sesiunea Plasma 6, nu cu sudo')
    if os.environ.get('SUDO_USER'):
        raise RuntimeError('Nu executa scriptul de panouri cu sudo')
    r=subprocess.run(['qdbus6','org.kde.plasmashell','/PlasmaShell',
                      'org.kde.PlasmaShell.evaluateScript',script],capture_output=True,text=True,timeout=35)
    if r.returncode!=0:
        raise RuntimeError('Plasma D-Bus a eșuat: '+(r.stderr or r.stdout).strip()[:450])
    if PREFIX not in r.stdout:
        raise RuntimeError('Plasma nu a răspuns cu JSON: '+repr(r.stdout[:350]))
    raw=r.stdout.split(PREFIX,1)[1].splitlines()[0]
    try: obj=json.loads(raw)
    except ValueError as e: raise RuntimeError('Răspuns JSON invalid') from e
    if obj.get('ok') is not True:raise RuntimeError('Plasma: '+str(obj.get('error','eroare necunoscută')))
    return obj


def live():return transport(LIVE)['panels']


def validate(panels:list[dict]):
    found={}
    for id_,(location,screen) in TARGETS.items():
        matches=[p for p in panels if p.get('id')==id_]
        if len(matches)!=1:raise RuntimeError(f'ID {id_} lipsește sau este duplicat; nu ating panourile')
        p=matches[0]
        if p.get('location')!=location or p.get('screen')!=screen:
            raise RuntimeError(f'ID {id_} are altă poziție/monitor; opresc modificarea')
        if p.get('hiding') not in ('none','autohide'):
            raise RuntimeError(f'ID {id_} are hide={p.get("hiding")}, neașteptat; opresc modificarea')
        found[id_]=p
    for id_,(location,screen) in TARGETS.items():
        others=[p for p in panels if p['screen']==screen and p['location']==location and p['id']!=id_]
        if others:raise RuntimeError(f'Sunt panouri suplimentare pe {location} / monitor {screen}; execută inventarul')
    return found


def mutate(expect:dict[int,str],new:dict[int,str]):
    """Check state and apply both changes inside one Plasma JS call; restore on JS exception."""
    payload=[{'id':id_,'expect':expect[id_],'new':new[id_],
              'location':TARGETS[id_][0],'screen':TARGETS[id_][1]} for id_ in TARGETS]
    js=r'''(function(){var changes=PAYLOAD;
 var touched=[];
 try {
  var all=panels();
  changes.forEach(function(c){
   var p=panelById(c.id);
   if(!p || String(p.location).toLowerCase()!=c.location || Number(p.screen)!=c.screen
       || String(p.hiding).toLowerCase()!=c.expect) throw 'Panel '+c.id+' changed since inspection';
   if(all.filter(function(x){return Number(x.screen)==c.screen && String(x.location).toLowerCase()==c.location;}).length!==1)
      throw 'Duplicate panel on '+c.location;
  });
  changes.forEach(function(c){
    if(c.expect!=c.new){var p=panelById(c.id);p.hiding=c.new;touched.push(c);}
  });
  var result=changes.map(function(c){return {id:c.id,hiding:String(panelById(c.id).hiding).toLowerCase()};});
  if(result.some(function(r,i){return r.hiding!=changes[i].new;}))throw 'Panel hiding did not persist';
  print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:true,results:result}));
 }catch(e){
  for(var i=touched.length-1;i>=0;i--){try{panelById(touched[i].id).hiding=touched[i].expect;}catch(x){}}
  print('OBSIDIAN_PANEL_VISIBILITY='+JSON.stringify({ok:false,error:String(e)}));
 }
})()'''.replace('PAYLOAD',json.dumps(payload,separators=(',',':')))
    return transport(js)


def digest(data:bytes)->str:return hashlib.sha256(data).hexdigest()


def save_state(p:Path,data:dict):
    p.parent.mkdir(parents=True,exist_ok=True)
    fd,tmp=tempfile.mkstemp(prefix='state-',dir=p.parent)
    try:
        with os.fdopen(fd,'w') as f:
            json.dump(data,f,ensure_ascii=False,indent=2);f.write('\n');f.flush();os.fsync(f.fileno())
        os.chmod(tmp,0o600)
        os.replace(tmp,p)
    finally:
        if os.path.exists(tmp):os.unlink(tmp)


class Fix:
    def __init__(self,state=PANEL_STATE,applet=APPLET_CONFIG,snapshot=live,edit=mutate):
        self.state=Path(state);self.applet=Path(applet);self.snapshot=snapshot;self.edit=edit

    def check(self):
        if self.state.exists():
            raise RuntimeError('Există o aplicare anterioară; folosește verify/restore')
        if not self.applet.is_file() or self.applet.is_symlink():
            raise RuntimeError(f'Configurație Plasma lipsă sau link neașteptat: {self.applet}')
        found=validate(self.snapshot())
        print('PREFLIGHT: exact panourile 2 jos și 23 sus; fără dubluri pe aceste margini')
        for id_ in TARGETS:
            p=found[id_]
            print(f'  ID {id_}: hide={p["hiding"]}, înălțime {p["height"]} px, widgeturi: {len(p["widgetTypes"])}')
        return found

    def apply(self):
        found=self.check()
        before={id_:found[id_]['hiding'] for id_ in TARGETS}
        after={id_:'none' for id_ in TARGETS}
        if before==after:
            print('Panourile sunt deja fixe; nu modific nimic')
            return
        raw=self.applet.read_bytes()
        self.state.parent.mkdir(parents=True,exist_ok=True)
        back=self.state.parent/'plasma-appletsrc.before'
        if back.exists():raise RuntimeError('Backup anterior deja prezent, verifică manual starea')
        fd,tmp=tempfile.mkstemp(prefix='backup-',dir=self.state.parent)
        try:
            with os.fdopen(fd,'wb') as f:f.write(raw);f.flush();os.fsync(f.fileno())
            os.chmod(tmp,0o600);os.replace(tmp,back)
        finally:
            if os.path.exists(tmp):os.unlink(tmp)
        state={'phase':'prepared','before':before,'after':after,'backup':str(back),'sha256':digest(raw)}
        save_state(self.state,state)
        try:
            self.edit(before,after)
            verify=validate(self.snapshot())
            if any(verify[k]['hiding']!='none' for k in TARGETS):
                raise RuntimeError('Plasma nu a păstrat setările de vizibilitate')
        except Exception as e:
            state['phase']='needs-review';state['error']=str(e);save_state(self.state,state)
            # state stays for safe recovery; no delete of panels or configuration.
            raise RuntimeError(f'Nu s-a confirmat aplicarea: {e}; stare păstrată pentru restaurare') from e
        state['phase']='applied';save_state(self.state,state)
        print('APLICAT: două panouri fixe (ID 2 jos + ID 23 sus). Niciun panou/widget nou.')

    def verify(self):
        if not self.state.is_file():
            raise RuntimeError('Nu există stare de aplicare; rulează check')
        s=json.loads(self.state.read_text())
        if s['phase']!='applied':raise RuntimeError('Starea necesită verificare: '+s['phase'])
        found=validate(self.snapshot())
        for k in TARGETS:
            if found[k]['hiding']!='none':
                raise RuntimeError(f'Panoul {k} a fost modificat după aplicare')
        print('VERIFICAT: ID 2 și 23 sunt fixe și nu sunt duplicate active pe aceleași margini')
        print('Dimensiunea și grafica iconurilor nu au fost modificate')

    def restore(self):
        if not self.state.is_file():raise RuntimeError('Nu există stare pentru restaurare')
        s=json.loads(self.state.read_text())
        # Don't undo later user changes; manual recovery possible using the backup.
        now=validate(self.snapshot())
        current={k:now[k]['hiding'] for k in TARGETS}
        after={int(k):v for k,v in s['after'].items()}
        before={int(k):v for k,v in s['before'].items()}
        if s['phase']=='applied':
            if current!=after:
                raise RuntimeError('Panourile au fost modificate între timp; nu le suprascriu')
        elif s['phase']=='needs-review':
            if any(current[k] not in (before[k],after[k]) for k in TARGETS):
                raise RuntimeError('Stare neașteptată după eroare; nu suprascriu')
        else:
            raise RuntimeError('Stare de restaurare neacceptată: '+s['phase'])
        self.edit(current,before)
        verified=validate(self.snapshot())
        if any(verified[k]['hiding']!=before[k] for k in TARGETS):
            raise RuntimeError('Restaurare incompletă; verifică backupul '+s['backup'])
        s['phase']='restored';save_state(self.state,s)
        print('RESTAURAT: modurile anterioare de ascundere. Backup Plasma păstrat:',s['backup'])


def main(argv=None):
    ap=argparse.ArgumentParser(description=__doc__)
    ap.add_argument('action',choices=['inspect','check','apply','verify','restore'])
    args=ap.parse_args(argv)
    try:
        if args.action=='inspect':
            a=validate(live())
            for k in TARGETS:
                p=a[k];print('ID',k,p['location'],'hiding=',p['hiding'],'widgets=',p['widgetTypes'])
        else:
            f=Fix()
            getattr(f,args.action)()
        return 0
    except Exception as e:
        print('ERROR:',e,file=sys.stderr)
        return 1

if __name__=='__main__':sys.exit(main())
