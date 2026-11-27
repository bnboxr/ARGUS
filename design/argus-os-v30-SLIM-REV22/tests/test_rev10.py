import importlib.util, unittest
from pathlib import Path
from PIL import Image, ImageChops
R=Path(__file__).resolve().parents[1]
s=importlib.util.spec_from_file_location('identity',R/'tools/identity.py'); m=importlib.util.module_from_spec(s);s.loader.exec_module(m)
class Rev10(unittest.TestCase):
    def test_avatar_ember(self):
        with Image.open(m.AVATAR) as im:
            self.assertEqual(im.size,(512,512)); r,g,b=im.convert('RGB').split();self.assertIsNotNone(ImageChops.difference(r,g).getbbox());self.assertTrue(all(r>=g>=b for r,g,b in im.convert("RGB").getdata()))
    def test_logout_guard_only_standalone(self):
        pre='\n'*78;self.assertIn('typeof flow.requestPaint',m.guard(pre+'  flow.requestPaint()\n'))
        self.assertIsNone(m.guard(pre+'onClicked: flow.requestPaint()\n'));self.assertIsNone(m.guard(pre+'authenticator.respond(password)\n'))
    def test_black_fallback(self):
        for d in ['assets/live-wallpaper/org.argus.velvet/contents/ui','assets/sddm/obsidian-forge-30']:
            self.assertIn('Rectangle { anchors.fill: parent; color: "#050505" }',(R/d/'VelvetBackground.qml').read_text())
            self.assertIn('KeepLastFrame',(R/d/'VelvetVideo.qml').read_text())
    def test_sddm_neutral_palette(self):
        t=(R/'assets/sddm/obsidian-forge-30/Main.qml').read_text();self.assertIn('palette.accent: "#ff7900"',t);self.assertIn('sddm.login(user.text.trim(),secret.text,sessions.currentIndex)',t)
    def test_sddm_qt6_palette_import(self):
        t=(R/'assets/sddm/obsidian-forge-30/Main.qml').read_text()
        self.assertIn('import QtQuick\n',t)
        self.assertIn('import QtQuick.Layouts\n',t)
        self.assertNotIn('import QtQuick 2.',t)
        self.assertIn('palette.window: "#090909"',t)
