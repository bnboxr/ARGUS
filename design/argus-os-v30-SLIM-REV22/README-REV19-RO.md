# ARGUS OS — REV19 EMBER SIGNATURE

Actualizare consolidată a proiectului V30 (instalare înregistrată). Terminal 0.6.4. Nu este o distribuție ISO și nu adaugă aplicații noi: rămân terminalul ARGUS, Dolphin, Plasma, SDDM, Plymouth și GRUB. Tema cursorului este un set de resurse, nu un program separat.

## Retușuri
- Reflexii ORBIT pe contururile existente: miez cald aproape alb, halou portocaliu mai precis în decorația KDecoration3 și suprapunerile QML pentru panel/lock/login. Loginul intră gradual în 260 ms. Nu se modifică autentificarea.
- Hover 120 ms pe butoanele terminalului, scrollbar subțire cu indicator luminos la hover, paletă explicită Qt și dialoguri retușate; fontul/culoarea textului de monitorizare urmează preferința Foreground din terminal. Meniurile rămân QMenu native cu stilul EMBER, nu noi popup-uri frameless.
- Reflexia terminalului și particulele footerului respectă profilul FPS și preferința pentru ferestre inactive; randările sunt oprite când fereastra este minimizată. Profilurile ECO/Balanced/Ultra rămân disponibile; limita fizică a monitorului este 60 Hz.
- Appletul existent folosește TasksModel pentru evidențierea aplicației active (nu ultima apăsare). Network nu se marchează activ pe baza oricărui System Settings, deoarece KCM-urile împart ID-ul ferestrei. Necesită modulul taskmanager Plasma 6; API-ul trebuie verificat live. Deduplicare a pinurilor identice din fiecare task manager și a aliasurilor terminalului, fără a elimina alte widgeturi. Dacă indexul widgetului este -1, mută navigarea în Edit Panel; nu edităm fișierul appletsrc în timp ce Plasma rulează.
- Cursor ARGUS Ember: săgeată, I-beam și crosshair în patru dimensiuni, celelalte roluri moștenesc Breeze.
- Actualizare cu backup pentru appletul exact REV18 și pentru pluginul nativ ARGUS existent, fără schimbarea automată a decorației active. Se păstrează verificările hash pentru resurse, suportul GPU, blurul Wayland și setările utilizatorului.
- GRUB/console după Enter și Plymouth păstrate binar identic cu REV18; fundalul video 64 FPS, 512 cadre, 1366×768 rămâne identic. Mesajele kernelului înainte de Plymouth nu sunt ascunse, iar geometria BOXCUT și interiorul Dolphin nu sunt modificate.

## Instalare
Pentru o instalare V30 existentă, în directorul extras, ca utilizator normal, într-o sesiune Plasma:

```
bash install.sh rev19-all --apply
```

Comanda unificată instalează partea de utilizator, compilează decorația nativă și pregătește panelurile. Cere confirmare pentru overlay-ul lock și testul lui, apoi pentru previzualizarea SDDM înainte de boot. Oprește-te dacă apar erori. Selectează **ARGUS Orbit Ember** în Window Decorations după previzualizare; este posibil să fie necesară reautentificarea după testele de lock și SDDM. Verifică și SDDM instalat înainte de logout/reboot:

```
sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30
```

Etapele individuale (dacă o etapă trebuie reluată):

```
bash install.sh rev19 --apply
bash install.sh rev19-shell --confirm
bash install.sh orbit-lock --confirm
# testează kscreenlocker_greet --testing, fără parola reală
bash install.sh preview-sddm
# numai după test reușit:
bash install.sh rev19-boot --confirm
```

Terminal: `x-terminal-emulator --version` (0.6.4), `x-terminal-emulator --ember-layout`. Comanda obișnuită rămâne o singură sesiune cu split la cerere.

Audit read-only: `bash install.sh rev19-audit | tee ~/Downloads/ARGUS-AUDIT-REV19.txt`. Raportează configurația, procesele CPU/RSS (eșantion aproximativ o secundă) și GPU busy dacă driverul oferă contor; nu inventează FPS sau consum GPU.

## Validare și limite
- 117 teste automate principale + 13 teste GRUB au trecut; 32 de încărcări libXcursor au trecut. Testele sunt în principal statice și de simulare. Qt6, QTermWidget, KDecoration3 și runtime KDE nu sunt instalate în mediul de construcție offline: compilarea C++, validarea runtime QML, afișarea efectivă și performanța pe Intel HD 5500 rămân de testat pe sistemul țintă.
- `previews/SIGNATURE-*.png` reprezintă compoziții offline ale resurselor, nu capturi reale. Randarea desktopului include exemple de telemetrie. Lock și Dolphin folosesc o reprezentare ilustrativă a UI native. Nu există promisiune de identitate pixel-cu-pixel.
- Nu există aplicație globală de control. Nu s-au implementat deschiderea/închiderea tuturor ferestrelor prin asamblare geometrică, animațiile tuturor spliturilor cu redimensionare continuă, magnification al dockului, deduplicarea între paneluri distincte, reordonarea forțată a widgeturilor cu index -1 sau rescrierea tuturor interfețelor de notificare/autentificare. Tranzițiile native KWin rămân intacte. Nu se înlocuiește conținutul aplicațiilor ori PAM. Aplicațiile cu decorații proprii pot ignora KDecoration3. Cursorii speciali (resize/wait etc.) folosesc fallback Breeze. GRUB rămâne static.
