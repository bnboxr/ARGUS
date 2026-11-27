import sys, unittest, tempfile, os, importlib.util
from pathlib import Path
from unittest.mock import patch
from PIL import Image
R=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(R/'engine'))
from argus_brand import word_raster
from particle_boot import FRAME_COUNT,W,H,final_mark

def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m

class Rev7(unittest.TestCase):
    def test_final_exact_monogram_wordmark(self):
        p=R/'assets/plymouth/obsidian-forge-30';last=Image.open(p/'particle-80.png').convert('RGBA')
        expected=final_mark()
        self.assertEqual(last.getchannel("A").tobytes(),expected.getchannel("A").tobytes()); self.assertTrue(any(r>g>b and a>200 for r,g,b,a in last.getdata()))
        self.assertEqual(len(list(p.glob('particle-*.png'))),FRAME_COUNT)
        self.assertFalse((p/'logo.png').exists())
        self.assertLess(sum(f.stat().st_size for f in p.glob('particle-*.png')),15*1024*1024)
    def test_progress_not_loop(self):
        s=(R/'assets/plymouth/obsidian-forge-30/obsidian-forge-30.script').read_text()
        for token in ('progress_callback(duration, progress)','Math.Clamp(progress,0,1)','Plymouth.SetBootProgressFunction(progress_callback)','Plymouth.SetDisplayPasswordFunction','Plymouth.SetDisplayQuestionFunction','Plymouth.SetMessageFunction'):
            self.assertIn(token,s)
        for token in ('track-','frame_counter','scan_sprite','progress_bar'):
            self.assertNotIn(token,s)
    def test_quad_wiring_static(self):
        s=(R/'terminal/src/main.cpp').read_text();q=(R/'terminal/src/quad.h').read_text()
        # REV12 supersedes the fixed four-pane workspace with a binary split tree.
        for token in ('splitPane(current(),Qt::Horizontal)','splitPane(current(),Qt::Vertical)','w->split(source,t,orientation)','w->release(w->indexOf(t))','Ctrl+Shift+Q','QCommandLineOption quadMode','Pane shape'):
            self.assertIn(token,s)
        for token in ('SLASH','HEX','BOXCUT','ELITE','std::unique_ptr<Node> a,b','prune(root,i)','adjust(root.get(),p)','grabMouse()','center->setGeometry(p.x()-8,p.y()-8,16,16)'):
            self.assertIn(token,q)
        self.assertNotIn('fillPath',q)
    def test_boot_upgrade_preserves_selection(self):
        with tempfile.TemporaryDirectory() as td, patch.dict(os.environ,{'OBSIDIAN_V30_TESTROOT':td}):
            b=load('boot_rev7_test',R/'tools/boot.py');b.stage();b.enable_sddm('ENABLE-SDDM-V30');b.enable_plymouth('ENABLE-PLYMOUTH-V30')
            p=b.PLY/'particle-00.png';p.unlink();s=b.state_get();s['staged']['plymouth']=b.tree_hash(b.PLY);b.state_save(s)
            login=b.SNIPPET.read_bytes();sddm=b.tree_hash(b.SDDM);u=load('upgrade_rev7_test',R/'tools/upgrade-rev7.py')
            u.boot(R,False);self.assertFalse(p.exists());u.boot(R,True);self.assertTrue(p.exists());b.verify()
            self.assertEqual(b.tree_hash(b.SDDM),sddm);self.assertEqual(b.SNIPPET.read_bytes(),login);self.assertEqual(b.state_get()['active'],{'plymouth':True,'sddm':True})
            self.assertFalse((Path(td)/'boot/grub/grub.cfg').exists())
if __name__=='__main__':unittest.main()
