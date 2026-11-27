import importlib.util, os, shutil, tempfile, unittest, json, subprocess, sys
from pathlib import Path
from unittest.mock import patch
ROOT=Path(__file__).resolve().parents[1]
def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
class Hotfix(unittest.TestCase):
    def test_no_qml_object_semicolons(self):
        q=(ROOT/'assets/sddm/obsidian-forge-30/Main.qml').read_text()
        self.assertNotIn('}; background:',q);self.assertNotIn('}; onClicked:',q)
        for token in ('sddm.login(', 'sddm.reboot()', 'sddm.powerOff()', 'onLoginFailed', 'materialOpacity:.55'):self.assertIn(token,q)
    def test_boot_upgrade_registered_hash_and_selection(self):
        with tempfile.TemporaryDirectory() as td, patch.dict(os.environ,{'OBSIDIAN_V30_TESTROOT':td}):
            b=load('boot_test',ROOT/'tools/boot.py');b.stage();b.enable_sddm('ENABLE-SDDM-V30');b.enable_plymouth('ENABLE-PLYMOUTH-V30')
            # Emulate the old registered QML with the known bad delimiter.
            q=b.SDDM/'Main.qml';q.write_text(q.read_text().replace('}\n                background:Rectangle','}; background:Rectangle',1))
            state=b.state_get();state['staged']['sddm']=b.tree_hash(b.SDDM);b.state_save(state)
            old=b.SNIPPET.read_bytes();oldply=b.tree_hash(b.PLY)
            u=load('upgrade',ROOT/'tools/upgrade-rev4.py');u.boot(ROOT,False);self.assertNotEqual(b.tree_hash(b.SDDM),b.tree_hash(b.SOURCES['sddm']))
            u.boot(ROOT,True);b.verify();self.assertEqual(b.tree_hash(b.SDDM),b.tree_hash(b.SOURCES['sddm']))
            self.assertEqual(b.SNIPPET.read_bytes(),old);self.assertEqual(b.tree_hash(b.PLY),oldply);self.assertEqual(b.state_get()['active'],{'plymouth':True,'sddm':True})
            self.assertFalse((Path(td)/'boot/grub/grub.cfg').exists());self.assertEqual(len(list(b.STATE.parent.glob('rev4-backup-*'))),1)
    def test_xdg_preference_preserved(self):
        m=load('integration',ROOT/'terminal/integrate.py');orig='# prior\nkonsole.desktop\n-obsidian-argus.desktop\n';new=m.prefer(orig)
        self.assertEqual(new,'obsidian-argus.desktop\n# prior\nkonsole.desktop\n');self.assertEqual(m.prefer(new),new)
    def test_integration_apply_verify_simulated(self):
        m=load('integration',ROOT/'terminal/integrate.py')
        with tempfile.TemporaryDirectory() as td:
            h=Path(td);cfg=h/'.config';data=h/'.local/share';binary=h/'.local/opt/obsidian-argus-30/bin/argus-glass';binary.parent.mkdir(parents=True);binary.touch();binary.chmod(0o755)
            (data/'applications').mkdir(parents=True);(data/'applications'/m.ENTRY).touch();cfg.mkdir();(cfg/'xdg-terminals.list').write_text('konsole.desktop\n')
            k={}
            def run(*args):
                if args[0]=='kreadconfig6':return k.get(args[-1],'')
                if args[0]=='kwriteconfig6':k[args[-2]]=args[-1];return ''
                raise AssertionError(args)
            with patch.object(m.Path,'home',return_value=h),patch.object(m.os,'geteuid',return_value=1000),patch.dict(os.environ,{'XDG_CONFIG_HOME':str(cfg),'XDG_DATA_HOME':str(data),'XDG_CURRENT_DESKTOP':'KDE'}),patch.object(m,'execute',side_effect=run),patch.object(m.shutil,'which',return_value=None):
                with patch.object(sys,'argv',['integrate.py','apply']):m.main()
                with patch.object(sys,'argv',['integrate.py','verify']):m.main()
            self.assertEqual(k['TerminalApplication'],str(binary));self.assertEqual(k['TerminalService'],m.ENTRY)
            self.assertEqual((cfg/'xdg-terminals.list').read_text(),m.ENTRY+'\nkonsole.desktop\n')
            action=data/'kio/servicemenus/obsidian-argus-here.desktop';self.assertIn('--workdir %f',action.read_text());self.assertTrue(os.access(action,os.X_OK))
    def test_menu_and_execution_wiring(self):
        s=(ROOT/'terminal/src/main.cpp').read_text()
        for token in ('Konsole::TerminalDisplay','QEvent::MouseButtonRelease','copyClipboard','pasteClipboard','toggleShowSearchBar','saveHistory','setTerminalFont','setHistorySize','preferences().setValue("opacity"','setAutoClose(!(serial==0','QProcess::startDetached','argv[i]=nullptr'):
            self.assertIn(token,s)
        self.assertLess(s.index('argv[i]=nullptr'),s.index('QApplication app(argc,argv)'))
        self.assertIn('"percent","55"',s)
    def test_install_scripts(self):
        for p in (ROOT/'install.sh',ROOT/'terminal/install.sh',ROOT/'terminal/register-system.sh'):self.assertEqual(subprocess.run(['bash','-n',str(p)]).returncode,0)
if __name__=='__main__':unittest.main()
