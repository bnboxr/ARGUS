# ARGUS REV13 — ORBIT SILVER

Actualizare directă peste REV12, cu sursele și resursele proiectului complet. Geometria BOXCUT, split-ul dinamic, opacitatea 55%, paleta și conținutul aplicațiilor se păstrează.

- ARGUS Terminal 0.5.4: două reflexii argintii opuse pe contur, perioadă 9 s; timer 33 ms pe carcasa principală și 40 ms pe split-ul activ. Ctrl+Shift+M dezactivează/activează mișcarea. Carcasele inactive au lumină statică. Redesenarea cerută este limitată la periferie. Nu există garanție de FPS efectiv.
- SDDM: OrbitEdge.qml desenează reflexia numai peste cardul de autentificare. Nu modifică inputul, parolele, apelul SDDM sau sesiunea. Test obligatoriu înainte de instalarea boot.
- Plymouth: o carcasă BOXCUT cu 64 cadre de reflexie pe contur, la aproximativ 7 cadre/s dacă motorul rulează la 50Hz, plus particulele originale de progres. Eticheta INITIALIZING există numai după intrarea în Plymouth și în prima parte a progresului; mesajele reale și prompturile rămân vizibile. Nu se schimbă consola GRUB/kernel sau parametrii kernelului.
- GRUB: reflexia este statică, selecțiile compacte și intrările neschimbate. Preview Python nu reprezintă captură live.
- Aurorae (Dolphin și alte ferestre decorate de KWin), dock/topbar Plasma: reflexii statice pe margini; stările active/inactive au intensități diferite în Aurorae. KSvg/Aurorae nu oferă prin simpla temă SVG un ceas pentru animația continuă. O implementare animată nativă pentru aceste suprafețe necesită o extensie separată KWin/Plasma, netestată și neintrodusă în REV13. Lock Screen păstrează greeterul KDE și Velvet animat; cardul nativ de deblocare nu primește OrbitEdge.
- Fundalul Velvet și video H.264 optimizat 64 FPS sunt neschimbate. Nu se schimbă paleta Kvantum, avatarul, blurul Wayland sau alte setări.

## Instalare (utilizator normal, din directorul extras)

```
bash install.sh rev13 --apply
x-terminal-emulator --version
bash install.sh preview-sddm
```

Verifică SDDM, fără a introduce parola în test. Doar dacă tema este afișată corect:

```
bash install.sh rev13-boot --confirm
sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30
```

Nu reporni dacă verificarea GRUB, regenerarea initramfs sau previzualizarea instalată eșuează. Nu se restartează automat SDDM sau Plasma. Deschide o fereastră ARGUS nouă; temele SVG pot necesita reautentificare după verificarea SDDM. Instalatorul cere stare înregistrată V30 și refuză resurse modificate în afara instalatorului. Păstrează copiile de siguranță existente.

## Validare

Testele Python și verificarea arhivei sunt teste statice/simulări. Mediul de dezvoltare nu are Qt6/KF6 de pe Kali; compilarea C++, QML live, randarea Plymouth/GRUB și FPS efectivi trebuie verificate pe calculatorul țintă.
