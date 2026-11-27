import unittest,json,subprocess,sys
from pathlib import Path
from PIL import Image
R=Path(__file__).resolve().parents[1]
class Reference(unittest.TestCase):
 def test_real_layout(self):
  m=(R/'terminal/src/main.cpp').read_text();c=(R/'terminal/src/ember_chrome.h').read_text();g=(R/'terminal/src/glass.cpp').read_text()
  for key in ('titleRow->addWidget(new EmberTitle','shellLayout->addWidget(stack,1)','shellLayout->addWidget(wave)','body->addWidget(shellPlate,3)','body->addWidget(telemetry,2)','setCloseAction','--ember-layout','openConceptTabs()','w->split(source,t,orientation)'):self.assertIn(key,m)
  self.assertIn('WA_TransparentForMouseEvents',c);self.assertIn('startSystemMove()',c);self.assertIn('closeAction',g);self.assertIn('mouseReleaseEvent',g)
 def test_actual_telemetry(self):
  t=(R/'terminal/src/telemetry.h').read_text()
  for key in ('/proc/stat','/proc/meminfo','/proc/loadavg','procs_running','procs_blocked','LOCAL METRICS ATTACHED','BLOCKED TASKS','tick.stop()'):self.assertIn(key,t)
  self.assertNotIn('QProcess',t);self.assertNotIn('SCAN / NET',t)
 def test_navigation(self):
  p=R/'assets/plasmoids/org.argus.embernav';m=json.loads((p/'metadata.json').read_text());s=(p/'contents/ui/main.qml').read_text();self.assertEqual(m['KPackageStructure'],'Plasma/Applet')
  for key in ('PlasmoidItem','preferredRepresentation: fullRepresentation','TERMINAL','FILES','NETWORK','SYSTEM','LABS','launch.connectSource(modelData.command)'):self.assertIn(key,s)
  self.assertIn('Expected one top/bottom panel',(R/'tools/ember_nav.py').read_text())
 def test_wallpaper(self):
  p=R/'assets/live-wallpaper/org.argus.velvet/contents/ui';self.assertIn('ember-frame.png',(p/'main.qml').read_text());self.assertEqual((p/'main.qml').read_text().count('VelvetBackground'),1)
  with Image.open(p/'ember-frame.png') as im:self.assertEqual(im.size,(1366,768));self.assertEqual(im.getpixel((683,384))[3],0)
  self.assertEqual((p/'velvet.mp4').read_bytes(),(R/'assets/sddm/obsidian-forge-30/velvet.mp4').read_bytes())
  self.assertIn('REV17_PLUGIN_SHA',(R/'tools/velvet.py').read_text())
 def test_install(self):
  subprocess.run(['bash','-n',str(R/'install.sh')],check=True)
  s=(R/'install.sh').read_text();self.assertIn('bash install.sh rev17 --apply',s);self.assertIn('python3 tools/ember_nav.py activate --confirm',s);self.assertIn('rev18-boot) bash install.sh rev17-boot',s)
if __name__=='__main__':unittest.main()
