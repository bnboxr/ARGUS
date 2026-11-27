# ARGUS OS — REV17 EMBER / ORBIT ORANGE

Arhivă consolidată peste REV16.1. Terminal 0.6.2. Acest upgrade presupune o instalare V30 înregistrată anterior; nu este o distribuție Linux sau un ISO bootabil. Nu mută ID-urile V30 existente. Toate datele și preferințele utilizatorului sunt păstrate; instalatoarele verifică hash-urile și salvează fișierele înlocuite. Nu rula comenzi REV14/neutral după EMBER pentru că vor reaplica accente gri.

## Instalare pe sistemul existent

1. Într-o sesiune Plasma ca utilizator obișnuit:
   `bash install.sh rev17 --apply`
   Instalează terminalul, resursele desktop, accentele și avatarul, fundalul video și selectează pluginul pentru desktop/lock. Dacă verificarea stării instalate eșuează, nu forța copierea; păstrează logul.
2. Deschide un terminal nou: `x-terminal-emulator --version` (0.6.2). Ctrl+Shift+I comută panoul de telemetrie. Ctrl+Shift+D/E deschid split la cerere. Panoul de telemetrie nu este un shell; datele sunt CPU total, memorie, spațiu pe partiția root și load average din Linux, actualizate la 1 s.
3. Pentru carcasele native animate (numai KWin 6.7.x):
   `sudo apt install libkdecorations3-dev libkf6coreaddons-dev qt6-base-dev qt6-declarative-dev-tools cmake g++`
   `bash install.sh rev17-shell --confirm`
   Selectează **ARGUS Orbit Ember** din System Settings > Window Decorations, verifică Dolphin. Este un ID nou pentru a evita suprascrierea binarului Silver existent. Suprapunerea panel QML este actualizată numai după verificarea fișierelor gestionate. Pentru lock: `bash install.sh orbit-lock --confirm`, apoi testează greeterul prin `kscreenlocker_greet --testing` din calea instalată înainte de blocarea reală. Nu introduce parola în test. Dacă structura QML a distribuției diferă, scriptul refuză modificarea.
4. `bash install.sh preview-sddm` — verifică fundalul, selectarea sesiunii și câmpurile; închide previzualizarea. Nu introduce parola reală în test. Doar dacă nu apar erori/fallback: `bash install.sh rev17-boot --confirm`. Verifică și tema instalată cu `sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30`. Nu reporni dacă actualizarea initramfs sau testul greeter eșuează.
5. `bash install.sh audit-full` — diagnosticare. Reloghează-te numai după testele de mai sus; Plasma poate păstra cache-ul resurselor grafice vechi până la relogare.

## Aspect și limitări

- Black Velvet păstrat, particule calde prin recolorarea luminozității peste pragul 22. Video verificat: 1366x768, 64 FPS, 512 cadre, H.264 Constrained Baseline. Monitorul de 60 Hz nu afișează 64 de cadre distincte. Fără reactivarea Vulkan.
- Portocaliu #FF7900, glow cu două reflexii rotative; BOXCUT și opacitatea configurabilă (55% implicit) păstrate. Preferințele deja salvate au prioritate. Paleta ANSI implicită e caldă, dar schemele personalizate sunt păstrate. Fundalurile interioare Dolphin/Kvantum sunt neschimbate, iar accentele KDE sunt portocalii. Aplicațiile externe cu propriul stil pot să nu preia tema.
- GRUB rămâne static. Consola grafică are ramă EMBER, text alb/gri; ieșirea timpurie firmware/kernel nu este controlată de GRUB sau Plymouth. Plymouth păstrează progresul real și prompturile de boot.
- Panoul lateral al terminalului afișează doar date reale de sistem; nu există liste fictive de task-uri/log-uri și nu injectează comenzi. Vizibilitatea se salvează. Geometry, split, Control Center, profile, SSH, snippets, recording și celelalte funcții REV16.1 sunt păstrate.
- `engine/ember_preview.py` generează o previzualizare offline (Pillow, numpy, CairoSVG). Folosește resursele reale și geometria/paleta codului. Telemetria și ceasul în imagine sunt demonstrative; imaginea NU este o captură din binarul Qt/KWin. Conceptul inițial are elemente grafice suplimentare care nu există în shell; nu pretindem copiere pixel-perfect. Tema QML și pluginul nativ trebuie validate în sesiunea Kali. SDK-ul Qt6/KDecoration3 lipsește în mediul de generare; nu s-a realizat compilarea nativă.
