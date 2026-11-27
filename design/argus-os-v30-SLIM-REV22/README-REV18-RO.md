# ARGUS OS — REV18 EMBER REFERENCE

Arhivă completă pentru actualizarea unei instalări V30 înregistrate (REV17 sau o revizie anterioară compatibilă). Terminal 0.6.3. Nu este un ISO sau o distribuție separată. Nu șterge preferințele sau fișierele utilizatorului.

## Ce este nou
- Antet independent în aceeași carcasă BOXCUT, taburi SHELL / ANALYSIS / OPS cu X funcțional, butoanele originale de fereastră, reflexie fluorescentă cu miez luminos pe muchie.
- Zona shell are un contur interior și un footer cu unde de microparticule. Footerul ocupă 45 px separat, nu acoperă textul terminalului; se poate ascunde din meniul contextual Session Management. Reflexia și unda respectă toggle-ul de animație. Defaultul este o singură sesiune, spliturile se creează la cerere. `--ember-layout` deschide explicit 3 taburi normale, nu 3 ferestre sau splituri impuse.
- Telemetrie reală SYSTEM / TASKS / LOG, CPU, memorie, root FS, load, numărul de procese runnable/blocked și evenimente locale de telemetrie. Nu sunt scanări, procese sau loguri inventate. Valorile din imaginea offline sunt demonstrative.
- Rama exterioară desktopului este o resursă transparentă peste unicul video Velvet. Video-ul de 64 FPS rămâne identic REV17. Pluginul este folosit și la lock screen; testarea lock este necesară. Dockul păstrează icon tasks, iar iconița terminalului este >_ pentru diferențierea de lansatorul A.
- Applet Plasma 6 `ARGUS Ember Navigation`, cu acțiuni fixe spre terminal, Dolphin, configurarea rețelei, Plasma System Monitor și Kate. Ultimul element apăsat este evidențiat, nu reprezintă detectarea ferestrei active. Necesită componenta Plasma5Support și aplicațiile indicate. Nu schimbă autentificarea sau lista reală de task-uri. Configurarea automată a poziției widgetului nu este disponibilă fiabil pe KWin/Plasma 6.7 din cauza indexului -1; repoziționează în Edit Panel dacă apare la final.

## Actualizare
În directorul extras, ca utilizator normal:

```
bash install.sh rev18 --apply
x-terminal-emulator --version
x-terminal-emulator --ember-layout
```

Comanda include actualizarea REV17 (desktop, avatar, paletă, terminal și plugin wallpaper). Dacă starea instalării este neconformă, nu forța suprascrierea. Dacă dorești numai terminalul: `bash install.sh terminal && bash terminal/register-system.sh --confirm`.

În sesiunea Plasma, activează appletul și înălțimile 40/50 px:

```
bash install.sh rev18-panel --confirm
```

Dacă scriptul nu îl poate adăuga, caută `ARGUS Ember Navigation` în Add Widgets și adaugă-l manual pe bara superioară. Mută-l înainte de separator/tray, fără a elimina widgeturile sistemului. Dock și topbar rămân Plasma nativ, nu o imagine. Reautentificarea poate fi necesară pentru actualizarea cache-ului, după verificarea lock și SDDM.

Dacă ai aplicat deja `rev17-shell` și `rev17-boot`, acestea nu trebuie reaplicate: codul KDecoration3, suprapunerile panel/lock, GRUB, Plymouth și SDDM sunt păstrate identic. Altfel urmează README-REV17-RO.md, cu `rev18-shell --confirm`, `preview-sddm` și numai după test `rev18-boot --confirm`. Selectează decorația ARGUS Orbit Ember. Nu reporni dacă preview/instalare boot eșuează. Testează lock screen cu greeterul în modul testing înainte de blocare.

## Limite
Previzualizarea `engine/ember18_preview.py` este o randare offline folosind resurse reale și geometria noului layout. Nu este o captură Qt/KWin; așezarea indicatorilor de sistem și a dockului diferă în funcție de widgeturile existente. Conceptul nu poate fi copiat pixel cu pixel fără înlocuirea întregului shell Plasma. SDK-ul Qt6 și KDecoration3 lipsește aici; compilarea, redarea și acțiunile appletului trebuie validate pe Kali. Nu se ascund erori kernel și nu sunt introduse comenzi demonstrative în shell. Preferințele salvate pot suprascrie opacitatea/fontul implicit.
