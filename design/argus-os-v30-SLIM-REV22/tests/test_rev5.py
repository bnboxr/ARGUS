import unittest,sys,json,subprocess,xml.etree.ElementTree as ET, tempfile
from pathlib import Path
from PIL import Image
R=Path(__file__).resolve().parents[1];sys.path[:0]=[str(R/'tools'),str(R/'engine')]
import panels_slim as p
from argus_brand import svg,raster

def widget(i,t,index,shortcut='',launchers='',icon='old'):
    return dict(id=i,type=t,index=index,shortcut=shortcut,icon=icon,launchers=launchers)
def panels():
    b=dict(screen=0,height=44,alignment='left',lengthMode='fill',floating=False,opacity='translucent',hiding='none')
    return [dict(b,id=2,location='bottom',widgets=[widget(1,'org.kde.plasma.icontasks',0,launchers=['applications:org.kde.dolphin.desktop','applications:org.kde.konsole.desktop']),widget(2,'org.kde.plasma.showdesktop',1),widget(3,'org.kde.plasma.kickoff',2)]),dict(b,id=23,location='top',widgets=[widget(10,'org.kde.plasma.kickoff',0,'Alt+F1'),widget(11,'org.kde.plasma.systemtray',1),widget(12,'org.obsidian.brand',2),widget(13,'org.kde.plasma.kickoff',3),widget(14,'org.kde.plasma.kickoff',4),widget(15,'org.kde.plasma.digitalclock',5)])]
class Rev5(unittest.TestCase):
    def test_single_top_launcher_and_pins(self):
        b,t=p.plan(panels());self.assertEqual([w['id'] for w in t['remove']],[13,14,12]);self.assertEqual(t['keep']['id'],10);self.assertEqual(b['pins'][0]['new'],['applications:org.kde.dolphin.desktop',p.ARGUS]);self.assertEqual((b['height'],b['lengthMode'],t['height'],t['lengthMode']),(38,'fit',30,'fill'))
    def test_conflict(self):
        r=panels();r[1]['widgets'][3]['shortcut']='Meta+X';self.assertRaises(RuntimeError,p.plan,r);r=panels();r[0]['id']=9;self.assertRaises(RuntimeError,p.plan,r)
    def test_brand_consistent(self):
        a=R/'assets/icons/ObsidianForge30/scalable/apps';self.assertEqual((a/'start-here-kde.svg').read_text(),svg());self.assertEqual((a/'obsidian-argus.svg').read_text(),(R/'terminal/assets/argus-glass.svg').read_text());self.assertNotEqual((a/'obsidian-argus.svg').read_text(),svg());self.assertEqual((R/'assets/sddm/obsidian-forge-30/argus-a.svg').read_text(),svg());self.assertEqual(raster(64).getpixel((0,0))[3],0);self.assertIn('argus-a.svg',(R/'assets/sddm/obsidian-forge-30/Main.qml').read_text());self.assertIn('drawArgusMark',(R/'terminal/src/ember_chrome.h').read_text())
    def test_panel_atlas(self):
        for prefix in ('','translucent/','solid/','opaque/'):
            path=R/'assets/plasma/obsidian-forge-30'/prefix/'widgets/panel-background.svg';ids={x.get('id'):x for x in ET.parse(path).getroot() if x.get('id')};self.assertIn('floating-mask-center',ids);self.assertEqual(ids['floating-topleft'][0].get('width'),'12');self.assertEqual(ids['floating-center'][-1].get('opacity'), '0.55' if prefix in ('','translucent/') else '1.0')
    def test_js_parse(self):
        import shutil
        if not shutil.which('node'):self.skipTest('node missing')
        with tempfile.TemporaryDirectory() as d:
            f=Path(d)/'p.js';f.write_text(p.apply_script(p.plan(panels()),'/tmp/A.svg'));self.assertEqual(subprocess.run(['node','--check',str(f)]).returncode,0)
    def test_js_mock(self):
        import shutil
        if not shutil.which('node'):self.skipTest('node missing')
        rows=panels();data=json.dumps(rows);script=p.apply_script(p.plan(rows),'/tmp/A.svg');harness=r'''const rows=DATA; const print=console.log;
const ps=rows.map(r=>{let ws=r.widgets.map(w=>Object.assign({},w,{globalShortcut:w.shortcut,readConfig(k){return this[k]},writeConfig(k,v){this[k]=v},reloadConfig(){},remove(){ws=ws.filter(v=>v!==this)}}));return Object.assign({},r,{widgets(){return ws},widgetById(id){return ws.find(w=>w.id===id)}})});
function panels(){return ps} function panelById(id){return ps.find(x=>x.id===id)}
'''.replace('DATA',data)+script+'; if(ps[1].widgets().map(w=>w.id).join(",")!=="10,11,15")process.exit(2); if(ps[0].widgets()[0].launchers!=="applications:org.kde.dolphin.desktop,applications:obsidian-argus.desktop")process.exit(3); if(ps[1].height!==30||ps[0].lengthMode!=="fit")process.exit(4);';r=subprocess.run(['node','-e',harness],capture_output=True,text=True);self.assertEqual(r.returncode,0,r.stderr+r.stdout);self.assertIn('"ok":true',r.stdout)
if __name__=='__main__':unittest.main()
