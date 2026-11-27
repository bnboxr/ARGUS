import unittest
from pathlib import Path
R=Path(__file__).resolve().parents[1]
class Rev12(unittest.TestCase):
    def test_single_default_and_split_tree(self):
        s=(R/'terminal/src/main.cpp').read_text(); q=(R/'terminal/src/quad.h').read_text()
        for token in ['setApplicationVersion("0.6.5")','const bool startQuad=parser.isSet(quadMode)&&command.isEmpty();','newTab(false,source,cwd)','w->split(source,t,orientation)','syncSplitTabs();activate(t);','w->count()>=4']:
            self.assertIn(token,s)
        for token in ['branch->a=std::move(*leaf)','branch->b=std::make_unique<Node>(free)','prune(root,i)','n=std::move(survivor)','center->hide()']:
            self.assertIn(token,q)
    def test_consolidation(self):
        s=(R/'install.sh').read_text(); body=s.split('  rev12-all)',1)[1].split('  rev11)',1)[0]
        for token in ['rev12 --apply','upgrade-rev11.py desktop --apply','identity.py apply','velvet.py desktop-live','velvet.py lock-live --confirm','gpu_profile.py user']:
            self.assertIn(token,body)
        self.assertNotIn('upgrade-rev10.py boot --apply',body)
        self.assertIn('upgrade-rev10.py boot --apply',s.split('  final-boot)',1)[1].split('  stage-grub)',1)[0])
