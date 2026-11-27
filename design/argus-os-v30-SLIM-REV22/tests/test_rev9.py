import importlib.util, os, shutil, tempfile, unittest, subprocess, json
from pathlib import Path
from unittest.mock import patch
from types import SimpleNamespace
R=Path(__file__).resolve().parents[1]
def load(name,path):
    spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
G=load('gpu_profile',R/'tools/gpu_profile.py')
class Rev9(unittest.TestCase):
    def test_blur_queues_without_capability(self):
        s=(R/'terminal/src/main.cpp').read_text(); c=(R/'terminal/CMakeLists.txt').read_text()
        self.assertIn('find_package(KF6WindowSystem 6.30 REQUIRED)',c)
        self.assertIn('const bool wanted=blurEnabled&&opacityPercent<100;',s)
        self.assertNotIn('opacityPercent<100&&available',s)
        self.assertIn('windowHandle()->isExposed()',s)
        self.assertIn('event->type()==QEvent::Expose',s)
    def test_hardware_probe_rejects_missing_profile_and_failing_decode(self):
        def run(args, driver=None,user=None,timeout=30):
            if args[0]=='vainfo':return SimpleNamespace(returncode=0,stdout='VAProfileH264ConstrainedBaseline : VAEntrypointVLD',stderr='')
            return SimpleNamespace(returncode=1,stdout='',stderr='no hardware')
        with patch.object(G.Path,'exists',return_value=True),patch.object(G.shutil,'which',return_value='/usr/bin/tool'),patch.object(G,'execute',side_effect=run):
            self.assertEqual(G.choose(G.VIDEO),('',None))
            with self.assertRaises(RuntimeError):G.choose(G.VIDEO,'vaapi')
    def test_i965_selected_only_after_actual_decode(self):
        def run(args,driver=None,user=None,timeout=30):
            if args[0]=='vainfo':return SimpleNamespace(returncode=0,stdout='VAProfileH264ConstrainedBaseline : VAEntrypointVLD' if driver=='i965' else 'VAProfileVP9Profile0 : VAEntrypointVLD',stderr='')
            self.assertIn('hwdownload,format=nv12',args);self.assertEqual(driver,'i965');return SimpleNamespace(returncode=0,stdout='',stderr='')
        with patch.object(G.Path,'exists',return_value=True),patch.object(G.shutil,'which',return_value='/usr/bin/tool'),patch.object(G,'execute',side_effect=run):self.assertEqual(G.choose(G.VIDEO),('vaapi','i965'))
    def test_profile_strings_and_unmanaged_conflict(self):
        self.assertIn("QT_FFMPEG_DECODING_HW_DEVICE_TYPES=','",G.profile_text('',None))
        self.assertIn('GreeterEnvironment=QT_FFMPEG_DECODING_HW_DEVICE_TYPES=vaapi,LIBVA_DRIVER_NAME=i965',G.sddm_conf('vaapi','i965'))
        with tempfile.TemporaryDirectory() as t:
            root=Path(t);p=root/'etc/sddm.conf';p.parent.mkdir();p.write_text('[General]\nGreeterEnvironment=QT_IM_MODULE=maliit\n')
            self.assertEqual(G.sddm_conflicts(root),[p]);before=p.read_bytes()
            with self.assertRaises(RuntimeError):G.atomic_managed(p,G.sddm_conf('',None))
            self.assertEqual(p.read_bytes(),before)
    def test_managed_idempotence(self):
        with tempfile.TemporaryDirectory() as t:
            p=Path(t)/'profile';G.atomic_managed(p,G.profile_text('vaapi','i965'));G.atomic_managed(p,G.profile_text('vaapi','i965'));self.assertEqual(len(list(Path(t).iterdir())),1)
            G.atomic_managed(p,G.profile_text('',None));self.assertEqual(len(list(Path(t).iterdir())),2)
    def test_native_video_profile_and_frames(self):
        if not shutil.which('ffprobe'):self.skipTest('ffprobe unavailable')
        d=json.loads(subprocess.check_output(['ffprobe','-v','error','-select_streams','v:0','-show_entries','stream=width,height,profile,avg_frame_rate,nb_frames,pix_fmt','-of','json',str(G.VIDEO)]))['streams'][0]
        self.assertEqual((d['width'],d['height'],d['profile'],d['avg_frame_rate'],d['nb_frames'],d['pix_fmt']),(1366,768,'Constrained Baseline','64/1','512','yuv420p'))
    def test_wallpaper_transaction(self):
        import sys;sys.path.insert(0,str(R/'tools'))
        v=load('velvet_rev9_test',R/'tools/velvet.py')
        with tempfile.TemporaryDirectory() as t:
            d=Path(t);src=d/'src';src.mkdir();(src/'file').write_text('new');dest=d/'dest';dest.mkdir();(dest/'file').write_text('old');old=v.digest(dest)
            with patch.multiple(v,SOURCE=src,DEST=dest,STATE=d/'state',REV8_PLUGIN_SHA=old):
                v.install();self.assertEqual(v.digest(dest),v.digest(src));v.install()
                backups=list((d/'state').glob('rev9-plugin-*/plugin'));self.assertEqual(len(backups),1);self.assertEqual(v.digest(backups[0]),old)
                (dest/'file').write_text('modified');self.assertRaises(RuntimeError,v.install)
if __name__=='__main__':unittest.main()
