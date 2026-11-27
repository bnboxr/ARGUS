# ARGUS REV20 EMBER REFERENCE

Actualizare peste ARGUS REV19 (sistemul V30 deja instalat). Nu este o distribuție ISO sau un instalator Kali pentru un sistem gol. Nu adaugă aplicații.

## Aplicare

Din directorul extras, utilizator normal, în sesiunea Plasma:

    bash install.sh rev20-all --apply

Instalarea folosește secvența verificată REV19, cu resursele REV20. Pentru o instalare pe etape: `bash install.sh rev20 --apply`, `bash install.sh rev20-shell --confirm`, apoi selectează ARGUS Orbit Ember în Window Decorations, `bash install.sh orbit-lock --confirm` și testarea greeter-ului de blocare (`--testing`, nu introduce parola reală). `bash install.sh preview-sddm`, iar numai dacă previzualizarea este corectă: `bash install.sh rev20-boot --confirm`. Testează și tema SDDM instalată înainte de logout/reboot. Nu reporni dacă initramfs a eșuat. Nu forța suprascrierea dacă un installer raportează fișiere modificate sau incompatibilitate.

GRUB are antet, ramă dublă, selecție și rânduri inactive ca resurse native, nu intrări de boot desenate în fundal. Intrările existente și numele lor reale sunt păstrate; iconițele depind de clasele GRUB. Nu se adaugă opțiuni USB/recovery/poweroff fictive. Consola grafică GRUB are o ramă proprie; mesajele directe ale kernelului înainte de Plymouth nu pot prelua tema. Timeout-ul este text, nu bară. Plymouth are 81 cadre A + ARGUS, fără bară separată, cu progres raportat de Plymouth și suport pentru prompturile reale. SDDM: monogramă centrată, card și wave. Lock: overlay cosmetic, fără schimbarea autentificării. Desktop: ramă mai aproape de marginea ecranului. Dolphin: iconițe distincte și carcasă, fără schimbarea fundalului interior. Terminal: reflexie retușată, toate funcțiile păstrate, `x-terminal-emulator --ember-layout` pentru layoutul de referință; lansarea obișnuită păstrează o singură sesiune cu split la cerere.

Generatoare actuale: `engine/ember20_boot.py`, `engine/particle_boot.py`, `engine/orbit_edge.py` (funcția boot_assets), `engine/ember20_icons.py`, `engine/ember18_frame.py`, `engine/signature_preview.py`. Randările din previews sunt offline; nu sunt capturi live. Nu este garantată reproducerea pixel cu pixel, compilarea Qt/KWin și randarea live nu au fost testate aici. Nu se modifică intrările de boot sau parametrii kernelului, interiorul aplicațiilor sau parolele.
