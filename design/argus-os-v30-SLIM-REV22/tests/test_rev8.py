import hashlib,json,subprocess,unittest,xml.etree.ElementTree as ET
from pathlib import Path
from PIL import Image
R=Path(__file__).resolve().parents[1]; A=R/'assets'; P=A/'plymouth/obsidian-forge-30'; S=A/'sddm/obsidian-forge-30'; W=A/'live-wallpaper/org.argus.velvet'; UI=W/'contents/ui'; N='{http://www.w3.org/2000/svg}'
class Rev8(unittest.TestCase):
    def test_common_static_frame(self):
        x=(A/'wallpaper/obsidian-forge-30.png').read_bytes()
        for p in (S/'background.png',A/'lock/obsidian-lock-wallpaper.png',UI/'background.png',R/'grub/obsidian-os-v30-GRUB-SLIM/generator/velvet-source.png'):
            self.assertEqual(hashlib.sha256(p.read_bytes()).digest(),hashlib.sha256(x).digest())
        with Image.open(UI/'background.png') as im:
            self.assertEqual(im.size,(1920,1080)); self.assertLess(im.convert('L').resize((1,1)).getpixel((0,0)),32)
    def test_video(self):
        self.assertEqual(hashlib.sha256((UI/'velvet.mp4').read_bytes()).digest(),hashlib.sha256((S/'velvet.mp4').read_bytes()).digest())
        import shutil
        if not shutil.which('ffprobe'):self.skipTest('ffprobe unavailable')
        result=json.loads(subprocess.check_output(['ffprobe','-v','error','-select_streams','v:0','-show_entries','stream=width,height,avg_frame_rate,nb_frames','-of','json',str(UI/'velvet.mp4')]))['streams'][0]
        self.assertEqual((result['width'],result['height'],result['avg_frame_rate'],result['nb_frames']),(1366,768,'64/1','512'))
    def test_native_plugin(self):
        meta=json.loads((W/'metadata.json').read_text());self.assertEqual(meta['KPackageStructure'],'Plasma/Wallpaper');self.assertEqual(meta['KPlugin']['Id'],'org.argus.velvet')
        self.assertIn('WallpaperItem',(UI/'main.qml').read_text()); self.assertIn('VelvetBackground',(S/'Main.qml').read_text())
        for n in ('VelvetVideo.qml','VelvetBackground.qml'):self.assertEqual((UI/n).read_bytes(),(S/n).read_bytes())
        self.assertIn('Loader',(UI/'VelvetBackground.qml').read_text());self.assertIn('MediaPlayer.Infinite',(UI/'VelvetVideo.qml').read_text());self.assertIn('background.png',(UI/'VelvetBackground.qml').read_text())
    def test_plymouth_dust_and_real_progress(self):
        s=(P/'obsidian-forge-30.script').read_text(); self.assertIn('dust_refresh();',s);self.assertIn('Plymouth.SetBootProgressFunction(progress_callback)',s);self.assertEqual(s.count('.sprite = Sprite('),96)
        self.assertEqual(len(list(P.glob('particle-*.png'))),81);self.assertFalse(list(P.glob('*.mp4')))
    def test_shell_client_transparent(self):
        root=ET.parse(A/'aurorae/ObsidianForge30/decoration.svg').getroot(); groups={g.get('id'):g for g in root}
        for name in ('decoration-center','decoration-inactive-center','decoration-opaque-center','decoration-opaque-inactive-center'):
            self.assertTrue(all(x.get('opacity')=='0' for x in groups[name] if x.tag==N+'rect'))
        self.assertEqual(groups['decoration-maximized-center'][-1].get('opacity'),'0.55')
        self.assertIn('argus-capsule-active-center',(A/'aurorae/ObsidianForge30/close.svg').read_text())
if __name__=='__main__':unittest.main()
