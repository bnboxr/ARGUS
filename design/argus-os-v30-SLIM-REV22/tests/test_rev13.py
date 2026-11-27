import unittest,zipfile,hashlib,xml.etree.ElementTree as ET
from pathlib import Path
from PIL import Image,ImageChops
R=Path(__file__).resolve().parents[1];A=R/'assets';P=A/'plymouth/obsidian-forge-30';S=A/'sddm/obsidian-forge-30'
class Rev13(unittest.TestCase):
    def test_boot_motion_and_shapes(self):
        frames=sorted(P.glob('orbit-[0-9][0-9].png'));self.assertEqual(len(frames),64)
        with Image.open(frames[0]) as a, Image.open(frames[16]) as b:
            self.assertEqual(a.size,(1340,480));self.assertEqual(a.getpixel((0,0))[3],0)
            self.assertNotEqual(a.getchannel('A').tobytes(),b.getchannel('A').tobytes())
            self.assertEqual(a.getpixel((670,240))[3],0)
        s=(P/'obsidian-forge-30.script').read_text()
        for x in ['orbit_refresh();','Plymouth.SetBootProgressFunction(progress_callback)','Plymouth.SetDisplayPasswordFunction','Plymouth.SetMessageFunction','ARGUS // INITIALIZING']:self.assertIn(x,s)
        self.assertEqual(len(list(P.glob('particle-*.png'))),81)
    def test_terminal_wiring(self):
        c=(R/'terminal/src/glass.cpp').read_text();q=(R/'terminal/src/quad.h').read_text();m=(R/'terminal/src/main.cpp').read_text()
        for token in ['QConicalGradient','paintOrbit(p,shape,r,t/seconds','update(ring)','setInterval(17)']:self.assertIn(token,c)
        self.assertIn('paintOrbit(p,path,r,motion&&(active||inactive)?',q);self.assertIn('w->setMotion(motionEnabled)',m)
        self.assertIn('parser.isSet(quadMode)&&command.isEmpty()',m)
        self.assertIn('setApplicationVersion("0.6.5")',m)
    def test_login_overlay_only(self):
        m=(S/'Main.qml').read_text();o=(S/'OrbitEdge.qml').read_text()
        self.assertIn('OrbitEdge { anchors.fill: parent; bevel:18 }',m)
        self.assertIn('sddm.login(user.text.trim(),secret.text,sessions.currentIndex)',m)
        for x in ['enabled: false','interval: 33','Math.atan2','ctx.clip()']:self.assertIn(x,o)
    def test_static_native_shell(self):
        a=A/'aurorae/ObsidianForge30/decoration.svg';p=A/'plasma/obsidian-forge-30/widgets/panel-background.svg'
        for f in (a,p):
            self.assertIn('orbit-',f.read_text());ET.parse(f)
            self.assertNotIn('<animate',f.read_text())
    def test_installer_rebuilds_initrd(self):
        t=(R/'install.sh').read_text();b=t.split('  rev13-boot)',1)[1].split('  rev12)',1)[0]
        for k in ['upgrade-rev13.py grub --apply','upgrade-rev13.py boot --apply','sudo python3 tools/boot.py verify','sudo update-initramfs -u -k all']:self.assertIn(k,b)
if __name__=='__main__':unittest.main()
