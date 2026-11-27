import sys, unittest, xml.etree.ElementTree as ET
from pathlib import Path
from PIL import Image
R=Path(__file__).resolve().parents[1]
sys.path.insert(0,str(R/'engine'))
from argus_brand import word_svg, word_raster, WORD_W, WORD_H
class Rev6Brand(unittest.TestCase):
    def test_vector_shared(self):
        svg=word_svg(); self.assertEqual((R/'terminal/assets/argus-wordmark.svg').read_text(),svg)
        self.assertEqual((R/'assets/sddm/obsidian-forge-30/argus-wordmark.svg').read_text(),svg)
        self.assertEqual(ET.fromstring(svg).attrib['viewBox'],f'0 0 {WORD_W} {WORD_H}')
        self.assertIn('drawArgusWordmark', (R/'terminal/src/argus_brand.h').read_text())
    def test_stencil(self):
        im=word_raster(WORD_W*4); alpha=im.getchannel('A')
        self.assertEqual(alpha.crop((0,58,im.width,59)).getextrema(),(0,0))
        self.assertGreater(alpha.getextrema()[1],200)
    def test_display_names_and_ids(self):
        q=(R/'assets/sddm/obsidian-forge-30/Main.qml').read_text();self.assertIn('argus-wordmark.svg',q);self.assertNotIn('// OBSIDIAN',q)
        s=(R/'assets/sddm/obsidian-forge-30/metadata.desktop').read_text();self.assertIn('Name=ARGUS EMBER 30',s);self.assertIn('Theme-Id=obsidian-forge-30',s)
        p=(R/'assets/plasma/obsidian-forge-30/metadata.json').read_text();self.assertIn('"Id": "obsidian-forge-30"',p);self.assertIn('"Name": "ARGUS EMBER 30"',p)
    def test_generated_labels(self):
        self.assertIn("sheet(pw,ph,'ARGUS'",(R/'grub/obsidian-os-v30-GRUB-SLIM/generator/build.py').read_text())
        self.assertIn("from particle_boot import generate",(R/'engine/material.py').read_text())
        self.assertIn('tools/upgrade-rev9.py',(R/'install.sh').read_text())
if __name__=='__main__':unittest.main()
