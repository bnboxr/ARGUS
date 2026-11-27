#!/usr/bin/env python3
"""Run: python3 -m unittest discover -s tests -v"""
import hashlib, json, tempfile, unittest
from pathlib import Path
from PIL import Image
import numpy as np
import sys
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'tools'))
from grub25 import GrubTheme, NAME, SRC

class TestGrubForge(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.root=Path(self.tmp.name)
        (self.root/'boot/grub').mkdir(parents=True)
        (self.root/'etc/default/grub').parent.mkdir(parents=True,exist_ok=True)
        (self.root/'etc/default/grub').write_text('GRUB_TIMEOUT=5\nGRUB_DEFAULT=0\n')
        (self.root/'boot/grub/grub.cfg').write_text('### ORIGINAL BOOT ENTRIES\n')
        def fake_update():
            old=(self.root/'boot/grub/grub.cfg')
            conf=(self.root/'etc/default/grub.d/99-obsidian-grub25.cfg')
            old.write_text('### ORIGINAL BOOT ENTRIES\n' + ('set theme=/boot/grub/themes/'+NAME+'/theme.txt\n' if conf.exists() else ''))
        self.g=GrubTheme(self.root,True,fake_update)
    def tearDown(self):self.tmp.cleanup()

    def test_assets_and_monochrome(self):
        self.g.check_assets()
        with Image.open(SRC/'background.png') as img:
            a=np.asarray(img.convert('RGB'))
        self.assertTrue(np.array_equal(a[:,:,0],a[:,:,1]))
        self.assertTrue(np.array_equal(a[:,:,1],a[:,:,2]))
        self.assertEqual((a.shape[1],a.shape[0]),(1920,1080))

    def test_9_slice_edges_no_tile_stripes(self):
        from PIL import Image
        P={k:Image.open(SRC/f'select_{k}.png').convert('RGBA') for k in ('nw','n','ne','w','c','e','sw','s','se')}
        for k in ('n','s'):self.assertEqual(P[k].width,1)
        for k in ('w','e'):self.assertEqual(P[k].height,1)
        self.assertEqual(P['c'].size,(1,1))
        self.assertEqual(P['nw'].size,P['ne'].size)
        # grayscale for color pixels even where transparent
        for im in P.values():
            a=np.asarray(im)
            self.assertTrue(np.array_equal(a[:,:,0],a[:,:,1]))
            self.assertTrue(np.array_equal(a[:,:,1],a[:,:,2]))

    def test_stage_validate_rollback(self):
        self.g.check();self.g.stage();self.g.verify()
        with self.assertRaises(RuntimeError):self.g.stage()
        (self.g.dest/'select_ne.png').write_bytes(b'bad')
        with self.assertRaisesRegex(RuntimeError,'changed'):self.g.verify()
        with self.assertRaises(RuntimeError):self.g.unstage('UNSTAGE-GRUB-V25')

    def test_enable_requires_explicit_optin_and_restore(self):
        self.g.stage()
        with self.assertRaises(RuntimeError):self.g.enable('wrong')
        self.assertFalse(self.g.snippet.exists())
        self.g.enable('ENABLE-GRUB-V25')
        self.g.verify()
        self.assertIn(NAME,self.g.grubcfg.read_text())
        self.assertEqual((self.root/'etc/default/grub').read_text(),'GRUB_TIMEOUT=5\nGRUB_DEFAULT=0\n')
        with self.assertRaises(RuntimeError):self.g.unstage('UNSTAGE-GRUB-V25')
        self.g.restore('RESTORE-GRUB-V25')
        self.assertNotIn(NAME,self.g.grubcfg.read_text())
        self.g.unstage('UNSTAGE-GRUB-V25')
        self.assertFalse(self.g.dest.exists())

    def test_activate_failure_rolls_back(self):
        def bad():raise RuntimeError('fake mkconfig error')
        self.g.run_command=bad
        self.g.stage()
        with self.assertRaises(RuntimeError):self.g.enable('ENABLE-GRUB-V25')
        self.assertFalse(self.g.snippet.exists())
        self.assertIn('ORIGINAL BOOT ENTRIES',self.g.grubcfg.read_text())
        self.assertFalse(self.g.read_state()['enabled'])

    def test_modified_activation_snippet_refused(self):
        self.g.stage();self.g.enable('ENABLE-GRUB-V25')
        self.g.snippet.write_text('modified\n')
        with self.assertRaises(RuntimeError):self.g.restore('RESTORE-GRUB-V25')

    def test_source_does_not_modify_old_grub_theme(self):
        self.assertNotIn('obsidian-forge-24',str(self.g.dest))
        self.assertFalse(self.g.state.exists())
        self.assertGreater((SRC/'background.png').stat().st_size,100000)

if __name__=='__main__':unittest.main()
