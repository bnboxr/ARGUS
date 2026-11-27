import unittest
from pathlib import Path
from PIL import Image
R=Path(__file__).resolve().parents[1]
class Rev11(unittest.TestCase):
    def test_quad_is_opt_in_and_single_command(self):
        s=(R/'terminal/src/main.cpp').read_text()
        self.assertIn('parser.isSet(quadMode)&&command.isEmpty()',s)
        self.assertIn('parser.isSet(quadMode)&&parser.isSet(singleMode)',s)
        self.assertIn('showSplitMenu();',s)
        self.assertIn('if(startQuad&&!empty)toggleQuad();',s)
    def test_grub_compact_and_slices(self):
        d=R/'grub/obsidian-os-v30-GRUB-SLIM/grub/obsidian-black-grub-30'
        s=(d/'theme.txt').read_text()
        for k in ['left = 24%','width = 52%','item_height = 42','item_padding = 10','item_spacing = 9']: self.assertIn(k,s)
        with Image.open(d/'select_nw.png') as im:self.assertEqual(im.size,(12,10))
        with Image.open(d/'select_c.png') as im:self.assertEqual(im.getpixel((0,0)),(67,24,4,158))
    def test_revision_wires_only_two_components(self):
        s=(R/'install.sh').read_text().split('  rev12)',1)[1].split('  rev12-all)',1)[0]
        for k in ['terminal/install.sh','terminal/register-system.sh','upgrade-rev11.py grub --apply','grub-script-check']:self.assertIn(k,s)
        for k in ['update-initramfs','upgrade-rev11.py boot','upgrade-rev11.py desktop']:self.assertNotIn(k,s)
