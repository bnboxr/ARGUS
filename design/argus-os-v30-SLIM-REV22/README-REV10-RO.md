# ARGUS REV10 — identity / greeter cosmetic fix
Pentru sistemul deja actualizat la REV9, pe baza auditului din 25 noiembrie 2026.

1. `bash install.sh identity inspect` — avatar și linia 79 din vechiul Logout.qml.
2. `bash install.sh rev10 --apply` — schimbă avatarul, actualizează pluginul Velvet și păstrează selecția live pentru desktop/lock. Dacă vechiul apel requestPaint nu e izolat la linia 79, nu modifică logout; afișează contextul necesar unei corecturi precise.
3. `bash install.sh preview-sddm` — test fără autentificare reală.
4. `bash install.sh rev10-boot --confirm` — numai după previzualizare; actualizare SDDM verificată prin hash, fără schimbarea selecției, a GRUB sau Plymouth. Nu reporni serviciul SDDM din sesiune.
5. `sddm-greeter-qt6 --test-mode --theme /usr/share/sddm/themes/obsidian-forge-30` — testul temei instalate, fără parolă.

Lock screen păstrează interfața de autentificare KDE. Fundalul poate fi estompat de WallpaperFader când se afișează parola. Testează fără blocarea sesiunii: `greeter=$(find /usr/lib -type f -name kscreenlocker_greet -print -quit); test -n "$greeter" && timeout 45s "$greeter" --testing`. Nu introduce parola în previzualizare. Dacă video nu este vizibil, `bash install.sh velvet lock-static` selectează fundalul Velvet static pentru lock (desktopul rămâne animat). `bash install.sh velvet lock-live --confirm` reactivează animația după test.

Nu se modifică PAM, autentificarea, parolele, driverele, fundalurile interioare ale aplicațiilor, terminalul, GRUB sau Plymouth. Fișierele vechi SDDM din conf.d nu sunt șterse deoarece jurnalul confirmă selecția efectivă corectă din /etc/sddm.conf. Splash KDE este dezactivat conform auditului și rămâne astfel. Nu se garantează aspectul live până la testul local.
