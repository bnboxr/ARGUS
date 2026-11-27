import importlib.util
from pathlib import Path
import tempfile
import unittest

s=importlib.util.spec_from_file_location('grub252',Path(__file__).resolve().parents[1]/'tools/grub252.py')
g=importlib.util.module_from_spec(s);s.loader.exec_module(g)

class Test(unittest.TestCase):
    def setUp(self):
        self.dir=tempfile.TemporaryDirectory()
        self.r=Path(self.dir.name)
        self.main=self.r/'etc/default/grub';self.main.parent.mkdir(parents=True)
        self.main.write_text('GRUB_TIMEOUT=5\nGRUB_THEME="/usr/share/grub/themes/old/theme.txt"\n')
        self.drop=self.r/'etc/default/grub.d';self.drop.mkdir()
        for name in ['kali-themes.cfg','zz-obsidian-theme.cfg','zzzz-obsidian-graphite-v9.cfg','zzzz-obsidian-unified.cfg']:
            (self.drop/name).write_text('GRUB_THEME="/boot/grub/themes/old/theme.txt"\nFOO=bar\n')
        self.theme=self.r/g.THEME.lstrip('/');self.theme.parent.mkdir(parents=True);self.theme.write_text('theme')
        self.cfg=self.r/'boot/grub/grub.cfg';self.cfg.parent.mkdir(parents=True,exist_ok=True);self.cfg.write_text('menuentry "Kali" { linux /vmlinuz; }\n')
        self.orig={str(p):p.read_bytes() for p in [self.main,*self.drop.glob('*.cfg'),self.cfg]}
        self.update_error=False
        def generate(mode,instance):
            if self.update_error:raise RuntimeError('fake grub-mkconfig failure')
            selected=g.ASSIGN.encode() in self.main.read_bytes()
            overrides=sum(len(g.ACTIVE.findall(p.read_text())) for p in self.drop.glob('*.cfg'))
            txt='menuentry "Kali" { linux /vmlinuz; }\n'
            if selected and not overrides:txt+='set theme=/boot/grub/themes/obsidian-black-grub-25/theme.txt\n'
            if mode=='update':self.cfg.write_text(txt)
            return txt
        self.i=g.Installer(self.r,testing=True,generator=generate)
    def tearDown(self):self.dir.cleanup()
    def test_enable_restore(self):
        self.i.preflight();self.i.enable(g.TOKEN);self.i.verify()
        self.assertTrue(g.ASSIGN in self.main.read_text())
        for p in self.drop.glob('*.cfg'):
            self.assertNotIn('\nGRUB_THEME=',p.read_text())
        self.i.restore('RESTORE-OBSIDIAN-GRUB-V25.2')
        for name,data in self.orig.items():
            # backup has original file contents; regenerated grub.cfg has a valid entry
            self.assertEqual(Path(name).read_bytes(),data)
    def test_rollback_on_preview_failure(self):
        self.update_error=True
        with self.assertRaises(RuntimeError):self.i.enable(g.TOKEN)
        for name,data in self.orig.items():self.assertEqual(Path(name).read_bytes(),data)
    def test_unsafe_theme_expression_refused(self):
        (self.drop/'kali-themes.cfg').write_text('GRUB_THEME=$(some-func)\n')
        with self.assertRaises(RuntimeError):self.i.preflight()
    def test_console_refused(self):
        (self.drop/'kali-themes.cfg').write_text('GRUB_TERMINAL_OUTPUT=console\nGRUB_THEME="x"\n')
        with self.assertRaises(RuntimeError):self.i.preflight()
    def test_verify_detects_tamper(self):
        self.i.enable(g.TOKEN)
        (self.drop/'kali-themes.cfg').write_text('FOO=hacked\n')
        with self.assertRaises(RuntimeError):self.i.verify()
    def test_theme_not_selected_rollback(self):
        self.i.generator=lambda mode, instance: 'menuentry "Kali" { linux /vmlinuz; }\n'
        with self.assertRaises(RuntimeError):self.i.enable(g.TOKEN)
        for name,data in self.orig.items():self.assertEqual(Path(name).read_bytes(),data)

if __name__=='__main__':unittest.main()
