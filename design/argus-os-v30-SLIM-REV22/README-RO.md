# REV13 — ORBIT SILVER

Pentru actualizarea curentă peste REV12, vezi **README-REV13-RO.md**. Comenzile vechi sunt istorice.

# ARGUS OS V30 — REV12 UNIFIED / DYNAMIC SPLIT

**Începe cu [README-REV12-RO.md](README-REV12-RO.md).** Instrucțiunile REV9–REV11 de mai jos sunt istorice. Terminalul 0.5.3 pornește cu o singură sesiune; QUAD este opțional.

---

# ARGUS OS V30 — REV10 IDENTITY FIX

**Pentru instalarea actuală REV9: urmează mai întâi [README-REV10-RO.md](README-REV10-RO.md).** Secțiunea de mai jos este documentația istorică REV9; nu reinstala terminalul sau boot-ul deja funcțional.

# ARGUS OS V30 — REV9 FINAL UNIFIED / BROADWELL

Ediție consolidată peste REV8, pentru Intel HD Graphics 5500 / 1366×768 @ 60 Hz / Wayland / KWin 6.7.4 / Qt 6.11.2 / KF6 6.30.0. Nu este ISO, distribuție sau upgrade de kernel. ID-urile tehnice rămân compatibile. Designul, carcasele, paleta, QUAD și boot-ul REV8 sunt păstrate.

## Instalare directă peste REV8 (procedură prioritară)

1. Instalează dependențele fără upgrade complet de sistem:

```bash
sudo apt install libkf6windowsystem-dev vainfo i965-va-driver ffmpeg wayland-utils qml6-module-qtmultimedia
```

   Toolchain-ul Qt6/QTermWidget din REV7 trebuie să fie deja instalat. Pentru build sunt necesare KF6WindowSystem >= 6.30 și Qt6; compilarea se oprește explicit dacă lipsește biblioteca de blur. Nu forțăm schimbarea driverelor Mesa/i915.
2. Din directorul `argus-os-v30-SLIM-REV9`, ca utilizator normal:

```bash
bash install.sh final --apply
```

   Actualizează terminalul, alternativa de sistem, resursele desktop, pluginul live, lockscreen-ul și profilul grafic al sesiunii. Nu reinstalează panourile și nu schimbă fundalurile interioare. Pluginul poate fi actualizat numai dacă fișierele existente sunt identice cu REV8 sau REV9; altfel se oprește fără suprascriere. Nu se repornește Plasma automat. Profilul este aplicat la următoarea autentificare. Afectează și celelalte aplicații Qt Multimedia din sesiunea Plasma; `LIBVA_DRIVER_NAME=i965` este stabilit numai dacă proba cu driverul implicit eșuează și i965 trece proba. Nu se modifică `/etc/environment`.
3. Testează SDDM fără să introduci parola reală:

```bash
bash install.sh preview-sddm
```

   Proba hardware testează `vainfo` și decodarea reală a 16 cadre VA-API. Dacă nu trece proba, folosește software H.264 și exclude Vulkan. Nu garantează backendul Qt sau fluiditatea finală. Pentru a testa software explicit: `bash install.sh preview-sddm --mode software`.
4. După ce preview-ul este corect, actualizează SDDM și verifică boot-ul:

```bash
bash install.sh final-boot --confirm
```

   GRUB și Plymouth sunt identice cu REV8; nu este necesară regenerarea initramfs pentru trecerea REV8 → REV9. Nu se repornește display managerul. Profilul SDDM este probat separat sub utilizatorul `sddm`, folosind fișierul video instalat. Dacă nu are acces la render node în acel moment, se alege software. Dacă există deja `GreeterEnvironment` într-o altă configurație SDDM, instalatorul se oprește fără să suprascrie acea setare; trebuie îmbinate manual variabilele, nu șterse setările existente. Verifică tema instalată cu mediul corespunzător profilului înainte de logout:

```bash
QT_FFMPEG_DECODING_HW_DEVICE_TYPES=, sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30
```

   Aceasta testează fallback-ul software; dacă profilul SDDM a ales VA-API, testează și cu `LIBVA_DRIVER_NAME=i965 QT_FFMPEG_DECODING_HW_DEVICE_TYPES=vaapi` (omite LIBVA dacă driverul este automat). Nu reporni/deconecta dacă apar erori de instalare sau de randare. După ce toate verificările sunt în regulă, salvează lucrul și reconectează-te sau repornește.
5. Testează noul terminal:

```bash
x-terminal-emulator --version
x-terminal-emulator --quad --opacity 55
bash install.sh gpu inspect
```

   Versiune 0.5.1. Cererea de blur este înregistrată fără să aștepte răspunsul asincron `isEffectAvailable`, iar KF6 6.30 gestionează noul protocol `ext-background-effect-v1` și regiunile. Cererea nu este dovadă că KWin aplică blur. Dacă rămâne indisponibil, verifică `wayland-info`, versiunea KF6, `QT_DEBUG_PLUGINS=1` și, ca probă alternativă (nu setare implicită), `QT_QPA_PLATFORM=xcb x-terminal-emulator --quad --opacity 55` dacă XWayland funcționează. Nu activăm blur pentru ferestre opace și nu adăugăm un al doilea protocol de blur.

## Profil grafic și diagnostic

- `bash install.sh gpu probe`: probă fără modificări.
- `bash install.sh gpu user --mode software`: fallback software pentru sesiunea Plasma la autentificarea următoare.
- `sudo python3 tools/gpu_profile.py sddm --mode software --confirm`: fallback software pentru SDDM, după preview și verificarea configurațiilor existente.
- `bash install.sh velvet desktop-static` / `bash install.sh velvet lock-static`: imagine statică identică cu REV8.
- Video H.264 Constrained Baseline, 1366×768, yuv420p, 64 FPS, 512 cadre, 8 secunde. Monitorul 60 Hz afișează cel mult 60 de cadre distincte/s; Plymouth este în continuare limitat de motorul său, GRUB static. Optimizarea reduce numărul de pixeli decodați cu ~49,4%, nu garantează consum GPU mai mic cu același procent.
- 84 teste automate trecute (71 + 13 GRUB); testele sunt statice/unitare/simulări. ffprobe confirmă parametrii video; nu avem mediul Qt6/KDE sau placa HD 5500 pentru compilarea ori testarea live. Validarea vizuală rămâne la utilizator.

---

# Istoric REV8 și ediții anterioare

Instrucțiunile de mai jos sunt istorice; pentru sistemul deja pe REV8 folosește procedura REV9 de sus.

# ARGUS OS V30 — SLIM 55 / REV8 — LIVING VELVET

Actualizare peste REV6/REV7, fără reinstalarea desktopului sau a configurației de boot. Păstrează toate ID-urile tehnice, backupurile, iconurile, paleta și motorul QUAD. Nu este o distribuție nouă.

## Procedura REV8 (prioritară față de instrucțiunile istorice de mai jos)

1. Dacă modulul video Qt6 nu este instalat, instalează-l pentru animația Plasma/SDDM:
   `sudo apt install qml6-module-qtmultimedia`
   Fără backend video compatibil, este disponibil fundalul static. Nu este necesar să reinstalezi Qt/C++.
2. În directorul `argus-os-v30-SLIM-REV8`, ca utilizator normal:

```bash
bash install.sh upgrade desktop && bash install.sh upgrade desktop --apply
bash install.sh velvet desktop-live
```

   Pluginul Plasma `org.argus.velvet` selectează același MP4 fără sunet, 1920×1080, 512 cadre la 64 fps, în buclă. Dacă selecția D-Bus este respinsă, selectează manual ARGUS Living Black Velvet în setările wallpaper-ului Plasma. Dacă nu se animă, verifică backendul Qt Multimedia. Pentru fallback: `bash install.sh velvet desktop-static`. Fiecare ecran/containment poate avea propria instanță a playerului; nu există player în Dolphin, dock sau terminal. Rata reală depinde de refresh și decodare. Nu promitem economie de GPU fără măsurare.
3. Reîncarcă decorațiile din System Settings → Colors & Themes → Window Decorations → ARGUS SLIM 30. În Border Size alege Theme's default. Pentru reconfigurare: `qdbus6 org.kde.KWin /KWin reconfigure`. Dacă vechiul SVG rămâne în cache, reconectează-te după ce SDDM este validat. Nu rescriem paleta, Kvantum, fundalul clientului sau setările de transparență ale terminalului. Ferestrele cu chrome propriu (Chromium/GTK etc.) pot să nu folosească Aurorae; nu forțăm reguli de ferestre și nu injectăm cod în aplicații. Conturul este 1 px în resursele SVG, grosimea de layout 8 px pentru teșituri și resize; butoanele sunt desenate ca segmente alăturate pentru ordinea standard minimize/maximize/close. Nu garantăm o copie pixel-perfect a ramei C++ a terminalului.
4. Lock screen: după ce ai testat pluginul pe desktop, `bash install.sh velvet lock-live --confirm`. Se schimbă numai selecția wallpaperului, cu backup și actualizarea hashului de stare, fără a modifica autentificarea. Verifică dacă pluginul este acceptat în configurația lockerului tău. În caz de incompatibilitate, `bash install.sh velvet lock-static` (din TTY autentificat, dacă e nevoie); selectează apoi wallpaperul static în KDE. Nu închide sesiunea dacă greeterul are erori.
5. Preview SDDM: `bash install.sh preview-sddm`. Închide testul dacă este corect; nu introduce parola reală.

```bash
sudo python3 tools/upgrade-rev8.py grub && sudo python3 tools/upgrade-rev8.py boot
sudo python3 tools/upgrade-rev8.py grub --apply && sudo python3 tools/upgrade-rev8.py boot --apply
sudo python3 tools/boot.py verify
sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
sudo grub-script-check /boot/grub/grub.cfg
```

   Retestează tema instalată cu `sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30`. Verifică `sudo plymouth-set-default-theme`; numai dacă afișează `obsidian-forge-30`, execută `sudo update-initramfs -u -k all`. Nu reporni dacă oricare verificare eșuează. GRUB rămâne static, cu resurse noi în aceeași cale. Plymouth folosește 96 sprite-uri fine animate și 81 cadre de formare a logo-ului REV7, fără bară. Motorul de script Plymouth nu are 64 fps garantat (max. ~50 callbacks/s); animația nu este video. Logo-ul păstrează progresul estimat real și mesajele de boot.
6. Terminalul REV7 nu necesită recompilare dacă a fost instalat. Dacă ai încă REV6, rulează `bash install.sh terminal && bash terminal/register-system.sh --confirm`. Dacă blurul KWin lipsește, fundalul terminalului poate afișa alpha fără blur. Acest pachet nu forțează compositorul.

## Validare

77 teste Python (64 desktop/boot + 13 GRUB) trecute; ffprobe confirmă 64 fps. Fișierele interioare Kvantum, Konsole, paleta și sursele terminalului identice cu REV7. Testele nu sunt teste live Qt, KDE, Plymouth sau SDDM. Verifică în sesiunea ta înainte de reboot. Vezi `docs/VALIDARE-REV8.md`. Comenzile REV8 de mai sus înlocuiesc procedurile de actualizare REV7/REV6 de mai jos; păstrate numai ca documentație istorică și recuperare.

---

# Istoric REV7 (nu reprezintă procedura REV8)

# ARGUS OS V30 — SLIM 55 / REV7 — QUAD / PARTICLE

Upgrade al proiectului V29, nu ISO și nu distribuție separată. Sursa terminalului este în `terminal/`, parte din acest proiect. Motorul QTermWidget 2.4 (Qt6) rulează shell-ul nativ, fără Konsole ca gazdă. Păstrăm Konsole ca rezervă și nu rescriem .zshrc. Nu modificăm configurația kernelului, intrările de boot, autentificarea KDE/SDDM sau partițiile.

## REV7 — actualizare minimală peste REV6

Din directorul `argus-os-v30-SLIM-REV7`, fără a reinstala desktopul:

```bash
bash install.sh terminal && bash terminal/register-system.sh --confirm
x-terminal-emulator --version
x-terminal-emulator --quad --opacity 55
```

Ctrl+Shift+Q sau click dreapta > Workspace / QUAD activează patru sesiuni. Refolosește taburile existente înainte de a deschide shell-uri noi. Ieșirea din QUAD păstrează sesiunile ca taburi; închiderea unei sesiuni din QUAD revine la taburi și nu termină celelalte. Separatorul orizontal modifică înălțimile, separatoarele verticale modifică independent lățimile celor două rânduri, rombul central modifică simultan ambele axe. Click dreapta > Workspace / QUAD > Pane shape schimbă rama sesiunii. Reset pane sizes revine la 50/50. Ctrl+Shift+1/2/3/4 selectează sesiunea. Layoutul QUAD este per fereastră, nu persistent; `--quad` îl activează la pornire. În modul QUAD dimensiunea minimă a ferestrei crește la 720x400.

Plymouth (dacă REV6 este deja staged și selectat):

```bash
sudo python3 tools/upgrade-rev7.py boot
sudo python3 tools/upgrade-rev7.py boot --apply && sudo python3 tools/boot.py verify
sudo plymouth-set-default-theme
# Numai dacă rezultatul este obsidian-forge-30:
sudo update-initramfs -u -k all
```

Verifică succesul tuturor etapelor înainte de reboot. SDDM și GRUB REV6 nu sunt modificate ca resurse în REV7. Nu se repornește automat. Plymouth folosește progres estimat, nu măsurarea exactă a serviciilor; un boot foarte rapid poate închide splash-ul înainte de ultimul cadru. Cadrele sunt generate offline de `engine/particle_boot.py` (Pillow, numpy, Shapely); la boot nu sunt necesare aceste dependențe. `--resume` este doar pentru reluarea unei generări întrerupte, nu pentru schimbări în algoritm.

Blur: `ARGUS: compositor blur unavailable (alpha only)` indică lipsa efectului raportat de KWindowSystem. Activează Blur din System Settings > Desktop Effects, dacă disponibil, și relansează. Pe Wayland backendul/compositorul decide dacă acceptă blur; nu forțăm transparență artificială sau modificări ale configurației grafice. Din auditul trimis, spacerul de sus este după ceas: mută-l manual înainte de system tray în Edit Mode. ID-urile/indexurile API nu permit confirmarea unei reordonări automate sigure în sesiunea respectivă.

## Materiale

- ARGUS: 55% opacitate a fundalului (45% transparență nominală); contur de 1 px, header 30 px, teșituri 18 px, un singur material, reflexie discretă și microzgârieturi din cod. Textul nu are opacitate globală redusă. Blur cerut prin KWindowSystem, disponibil în funcție de compositor. Configurația reală poate produce diferențe vizuale între terminal și ramă; nu a fost testat Qt live aici.
- Konsole fallback: 55%, margine 8 px, taburi mai scunde, păstrează paleta monocromă a V29.
- KWin/Aurorae: header de 20 px, contur simplu, 55% activ și inactiv; fallback opac și mască păstrate.
- Plasma: panouri 55%, popup-uri 55%, tooltip 96%, variante opace păstrate. Nu creează sau șterge panouri. Migrarea explicită `panels apply --confirm` ajustează geometria și elimină lansatoarele duplicate. Panourile 2 și 23 trebuie să existe conform inventarului anterior.
- Kvantum: 45% reducere configurată a opacității ferestrelor (55% nominal); ARGUS și Konsole excluse din această regulă, autentificarea de asemenea. Dolphin poate arăta diferit după backend.
- SDDM: un singur card 55%, header fără fill separat, câmpuri cu contur, fundal preestompat. Autentificarea rămâne neschimbată.
- Plymouth: 81 cadre RGBA cu 18.000 particule fine, fără bară, formarea logo-ului conectată la progresul estimat; prompturi de disc și mesaje păstrate.
- Lock: aceeași scenă monocromă, estompată, cu contur periferic SLIM. Wallpaperul desktop existent rămâne selectat.
- GRUB V30: generator comun `engine/slim_surface.py`, un singur panou BOXCUT, fundal montan și sticlă 55% precompusă în imagine (nu blur real); selecție subțire, 9-slice. GRUB V25 original este inclus separat pentru recuperare. Previzualizările din subdirectorul V30 sunt simulări ale meniului.

## REV6 — ARGUS wordmark + panouri SLIM (actualizare directă)

Numele afișat este ARGUS. Identificatorii tehnici `obsidian-forge-30`, `ObsidianForge30` și `obsidian-argus.desktop` sunt păstrați pentru compatibilitatea actualizării și a backupurilor. Numele distribuției Kali și intrările GRUB nu sunt redenumite. Wordmark-ul vectorial geometric este comun terminalului, GRUB, Plymouth, SDDM și wallpaperurilor. Pentru regenerarea logo-ului se folosesc Pillow și Shapely; pentru instalarea resurselor deja generate Shapely nu este necesar.

Identitatea este generată din `engine/argus_brand.py` (SVG, raster, geometrie C++). Tema păstrează fundalul #060606 / 55%, headerul terminalului și corecțiile REV4. A este simbolul sistemului, nu un înlocuitor pentru iconurile aplicațiilor terțe.

Pentru V30 deja instalat (REV1–REV5), nu rula din nou `desktop`, `stage-grub` sau `stage-boot`. Din directorul REV6, ca utilizator normal:

```bash
bash install.sh terminal
bash install.sh upgrade desktop
bash install.sh upgrade desktop --apply
bash install.sh panels verify
# Dacă panourile nu au fost încă migrate prin REV5, inspectează și aplică:
# bash install.sh panels inspect
# bash install.sh panels apply --confirm
```

Ultima comandă validează live geometria. Bara de sus ID 23 devine flotantă, 30 px, lățime completă; dockul ID 2 devine flotant, 38 px, centrat, fit-content. Ambele păstrează vizibilitatea permanentă, opacitate nominală 55%. Se păstrează un singur launcher sus, preferând cel cu shortcut; dublurile și vechiul widget `org.obsidian.brand` fără shortcut sunt eliminate doar prin confirmare. Launcherul de jos este păstrat și folosește A. Dacă există un pin Konsole explicit, acesta este înlocuit cu ARGUS; restul aplicațiilor și widgeturilor sunt păstrate. Dacă nu există pin, fixează ARGUS manual din meniul de aplicații. Nu modificăm tema sau iconurile aplicațiilor terțe. Configurația live și fișierele Plasma sunt salvate în `~/.local/state/obsidian-forge-30/panels-rev5/before-*`. Nu copia aceste fișiere peste o sesiune Plasma activă; la eroare inspectează întâi și păstrează backupul. Un shortcut diferit pe un launcher duplicat oprește automat eliminarea. Dacă geometria este respinsă de API, configurează-o prin Plasma Edit Mode; nu se pretinde aplicarea fără verificare.

Dacă ai înregistrat deja ARGUS ca alternativă Debian, actualizează și copia root-owned cu `bash terminal/register-system.sh --confirm`. Dacă nu, comanda este opțională.

Pentru GRUB și post-GRUB (numai dacă resursele sunt deja staged):

```bash
bash install.sh preview-sddm
# Închide testul după verificare; nu introduce parola reală.
sudo python3 tools/upgrade-rev6.py grub
sudo python3 tools/upgrade-rev6.py boot
sudo python3 tools/upgrade-rev6.py grub --apply
sudo python3 tools/upgrade-rev6.py boot --apply
sudo python3 tools/boot.py verify
```

Nu se schimbă selecția GRUB/SDDM/Plymouth. Dacă Plymouth este deja activ pe `obsidian-forge-30`, regenerează imaginile pentru kernelurile instalate: `sudo update-initramfs -u -k all`. Dacă nu este selectat, folosește activarea oficială din secțiunea 4. Verifică SDDM instalat cu `sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30`. Nu reporni și nu te deconecta dacă SDDM sau initramfs eșuează. Pentru GRUB deja activ, calea temei rămâne aceeași; rulează verificările din secțiunea 3 și `sudo grub-script-check /boot/grub/grub.cfg`. Dacă nu este activ, urmează secțiunea 3. Tema firmware BIOS/UEFI nu este modificabilă prin acest pachet.

Pentru o instalare V30 nouă, rulează întâi `bash install.sh desktop`, apoi `bash install.sh panels inspect` și `bash install.sh panels apply --confirm`. Selectează wallpaperul din setările Plasma dacă vrei și monograma în fundalul desktopului (nu suprascriem wallpaperul personal). Pentru a reîncărca SVG-urile, salvează lucrul și reconectează-te după verificarea SDDM. În KDE Plasma poate exista diferență de aspect datorată compositorului și cache-ului; opacitatea de 55% se referă la material, nu la textul sau iconurile întregului panou.

## 1. Terminalul nativ, fără sudo

Instalează dependențele numai dacă lipsesc:

```bash
sudo apt install build-essential cmake pkg-config qt6-base-dev libqtermwidget-dev libutf8proc-dev libkf6windowsystem-dev
```

Din directorul `argus-os-v30-SLIM-REV7`:

```bash
bash install.sh terminal
```

Deschide **ARGUS Terminal** din meniul KDE. Pentru probă: `~/.local/bin/obsidian-terminal --opacity 55`. Schimbă opacitatea cu Ctrl+Shift+F9/F10 sau click dreapta în terminal > Settings / Appearance (setările persistă); Ctrl+Shift+M comută reflexia animată. `--workdir` și `--working-directory` acceptă directorul de lucru; `-e program argumente` rulează programul direct în primul tab (fără shell implicit). Testează această integrare pe sistemul real. Nu dezinstala Konsole.

## Traseu complet — de la GRUB la terminal

1. `bash install.sh desktop` (ca utilizator normal): ARGUS, Aurorae, Plasma, Kvantum, iconuri, lock wallpaper.
2. `bash install.sh stage-grub` și `bash install.sh stage-boot`: doar pregătirea resurselor de boot.
3. Verifică preview-ul și urmează secțiunile 3–4 pentru activarea separată GRUB, Plymouth, SDDM; nu reporni dacă verificările eșuează.
4. Selectează opțional wallpaperul instalat în setările Plasma, fără resetarea panourilor.

Nu există o comandă care să activeze automat toate componentele critice fără preflight și confirmare. Transparența GRUB este precompusă, Plymouth are alpha peste imagine statică, SDDM simulează blurul cu o imagine, iar desktopul depinde de KWin. Aplicațiile cu propriul chrome (de exemplu Chromium/GTK) nu sunt forțate să folosească decorația Qt. Lockerul KDE are doar wallpaper personalizat, nu un greeter de autentificare înlocuit.

## 2. Desktop complet și terminal implicit

Salvează lucrul. Rulează ca utilizator normal, nu sudo:

```bash
bash install.sh desktop
```

Compilează/instalează ARGUS, aplică temele V30 și selectează `TerminalApplication`/`TerminalService` în KDE. Backupurile desktop sunt în `~/.local/state/obsidian-forge-30/`. Păstrează V29 în directoare distincte. După testarea SDDM, deconectează-te și reconectează-te dacă este necesar. Verifică aplicația implicită din System Settings > Default Applications; scurtăturile configurate anterior explicit pentru Konsole trebuie reasociate manual la ARGUS. Nu se schimbă automat shortcuturile personalizate. Dacă preflight-ul panourilor refuză ID-uri diferite, nu forța; poți folosi terminalul independent de tema desktop.

```bash
bash install.sh audit
python3 tools/desktop.py verify
```

Dacă o etapă după desktop eșuează, inspectează componenta (nu reaplica integral): `python3 tools/panel_glass.py inspect`, `python3 tools/lock.py inspect`.

## 3. GRUB — separat, fără activare implicită

Salvează datele și pregătește un Live USB. Nu executa grub-install. Copierea noii teme nu schimbă GRUB activ:

```bash
bash install.sh stage-grub
sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py check
```

Deschide `grub/obsidian-os-v30-GRUB-SLIM/GRUB-PREVIEW-1366.png` pentru a vedea designul. Doar dacă preflight este OK și ai metodă de recuperare:

```bash
sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py enable --confirm OBSIDIAN-GRUB-V30.2
sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py verify
```

Se salvează fișierele originale GRUB și se regenerează configurația, fără schimbarea intrărilor intenționat. Dacă verificarea/rollbackul eșuează, nu reporni înainte de remediere. Nu folosi activarea veche `grub25.py enable` împreună cu `grub252.py enable`. Restaurare:

```bash
sudo python3 grub/obsidian-os-v30-GRUB-SLIM/tools/grub252.py restore --confirm RESTORE-OBSIDIAN-GRUB-V30.2
```

## 4. SDDM / Plymouth

```bash
bash install.sh stage-boot
sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30
```

Nu introduce parola reală în test-mode. După verificarea QML și cu acces la TTY/Live USB, activează separat:

```bash
sudo python3 tools/boot.py enable-sddm --confirm ENABLE-SDDM-V30
sudo python3 tools/boot.py verify
```

Plymouth regenerează initramfs la activare; verifică suportul pentru prompturile de disc criptat, dacă este cazul. Nu se adaugă quiet/splash la kernel.

```bash
sudo python3 tools/boot.py enable-plymouth --confirm ENABLE-PLYMOUTH-V30
sudo python3 tools/boot.py verify
```

Dacă regenerarea eșuează, nu reporni până la rezolvare. Restaurare din TTY dacă este necesar:

```bash
sudo python3 tools/boot.py restore-sddm --confirm RESTORE-SDDM-V30
sudo python3 tools/boot.py restore-plymouth --confirm RESTORE-PLYMOUTH-V30
```

## 5. Restaurare desktop

```bash
python3 tools/panel_glass.py restore
python3 tools/lock.py restore
python3 tools/desktop.py restore
```

Rulează doar pentru componentele aplicate. Restaurarea refuză conflictele cu editările ulterioare; nu folosi --force fără verificarea diferențelor. ARGUS rămâne instalat separat, dar defaultul KDE anterior este restaurat de desktop.py. Backupurile V29 rămân distincte.

## 6. Validare și regenerare

`python3 -m unittest discover -s tests -v`; `python3 -m unittest discover -s grub/obsidian-os-v30-GRUB-SLIM/tests -v`. Testele verifică active grafice și operații simulate, nu boot real, KDE live sau compilare Qt. Regenerare: `python3 engine/material.py` și `python3 grub/obsidian-os-v30-GRUB-SLIM/generator/build.py` (Pillow/NumPy). `SHA256SUMS.txt` validează arhiva livrată, înainte de regenerare/compilare. Nu folosi `sudo` la build-ul terminalului.

## REV16 – Control Center
Pentru ediția consolidată actuală, consultă `README-REV16-RO.md`.
