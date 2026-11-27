import importlib.util, tempfile, json, unittest
from pathlib import Path

spec=importlib.util.spec_from_file_location('panels_fixed',Path(__file__).resolve().parents[1]/'tools/panels_fixed.py')
pf=importlib.util.module_from_spec(spec);spec.loader.exec_module(pf)


def panel(k,loc,hiding='autohide',screen=0):
    return {'id':k,'location':loc,'hiding':hiding,'screen':screen,
            'height':44,'length':400,'widgetTypes':['org.kde.plasma.icontasks']}

class FakePlasma:
    def __init__(self):self.panels=[panel(2,'bottom'),panel(23,'top')]
    def snapshot(self):return [dict(p) for p in self.panels]
    def edit(self,before,after):
        live=pf.validate(self.panels)
        for k in pf.TARGETS:
            if live[k]['hiding']!=before[k]:raise RuntimeError('changed concurrently')
        for k in pf.TARGETS:live[k]['hiding']=after[k]

class Tests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        root=Path(self.tmp.name)
        self.applet=root/'plasma-appletsrc';self.applet.write_text('original applets data')
        self.state=root/'state'/'state.json';self.plasma=FakePlasma()
        self.fix=pf.Fix(self.state,self.applet,self.plasma.snapshot,self.plasma.edit)
    def tearDown(self):self.tmp.cleanup()
    def test_apply_verify_restore(self):
        self.fix.check();self.fix.apply();self.fix.verify()
        self.assertEqual([p['hiding'] for p in self.plasma.panels],['none','none'])
        saved=json.loads(self.state.read_text())
        self.assertEqual(saved['phase'],'applied')
        self.assertEqual((self.state.parent/'plasma-appletsrc.before').read_text(),'original applets data')
        self.fix.restore()
        self.assertEqual([p['hiding'] for p in self.plasma.panels],['autohide','autohide'])
    def test_no_duplication(self):
        self.plasma.panels.append(panel(47,'bottom'))
        with self.assertRaises(RuntimeError):self.fix.check()
        self.assertFalse(self.state.exists())
    def test_renamed_id_refused(self):
        self.plasma.panels[0]['id']=70
        with self.assertRaises(RuntimeError):self.fix.apply()
    def test_subsequent_user_change_refused_restore(self):
        self.fix.apply();self.plasma.panels[0]['hiding']='autohide'
        with self.assertRaises(RuntimeError):self.fix.restore()
    def test_partial_failure_recovery(self):
        def failing(b,a):
            self.plasma.panels[0]['hiding']='none'
            raise RuntimeError('simulated DBus failure')
        self.fix.edit=failing
        with self.assertRaises(RuntimeError):self.fix.apply()
        self.assertEqual(json.loads(self.state.read_text())['phase'],'needs-review')
        self.fix.edit=self.plasma.edit
        self.fix.restore()
        self.assertEqual([p['hiding'] for p in self.plasma.panels],['autohide','autohide'])

if __name__=='__main__':unittest.main()
