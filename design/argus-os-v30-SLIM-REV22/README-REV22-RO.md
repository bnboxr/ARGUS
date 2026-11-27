# ARGUS OS REV22 EMBER — finisaj consolidat

Pachet complet de surse și resurse, pentru un sistem ARGUS V30 deja înregistrat. Nu este ISO și nu instalează Kali de la zero. Nicio aplicație nouă. Din directorul extras, în sesiunea Plasma, utilizator normal:

    bash install.sh rev22-all --apply

Dacă REV21 este complet instalat (inclusiv boot și decorația nativă), este suficient:

    bash install.sh rev22-update --apply

Nu folosi sudo pentru comanda principală. Instalatorul solicită sudo pentru operațiile de sistem necesare, verifică hashurile și cere confirmări vizuale. Testul lock este în mod `--testing`, nu introduce parola reală. Dacă previzualizarea eșuează, nu bloca sesiunea sau reporni. Pentru full install se păstrează confirmările pentru SDDM. Selectează ARGUS Orbit Ember în Window Decorations dacă nu este deja activă.

## Ultimele trei lucrări

- KWin: efect local `org.argus.embertransition` (API JavaScript al compositorului, fără shader experimental). Intrare 240 ms și ieșire 180 ms, scalare pe două axe și opacitate cu easing cubic. Respectă viteza globală a animațiilor. Exclude lock screen, desktop, dock, popup-uri, fullscreen și greeter; nu schimbă geometria reală sau conținutul aplicației. Înlocuiește efectele concurente Scale/Fade/Glide, verifică încărcarea D-Bus și păstrează setările precedente. Nu este o animație independentă a fiecărei linii de pe contur. Efectul se poate dezactiva din Desktop Effects.
- Plasma: ordonare automată a widgeturilor existente. Top: launcher/pager, navigare EMBER, widgeturi suplimentare, spacer, separator, tray, ceas. Dock: task manager, alte widgeturi, launcher. Nu șterge appleturi. Încearcă API-ul live și verifică ordinea. Dacă indexurile sunt -1, numai după confirmare oprește serviciul de utilizator plasmashell, verifică lista exactă de ID-uri, scrie exclusiv AppletOrder (backup) și repornește serviciul, nu întreaga sesiune. Dacă serviciul/configurația nu corespund, se oprește. Pe versiuni care nu expun indexuri valide, confirmă persistența în fișier și inventarul live, nu poziția fizică pe ecran.
- Lock Screen: ramă BOXCUT aproape fullscreen, reflexie și undă animată, contur separat pentru câmpul nativ al parolei. Suprapunerile nu primesc input; autentificarea KDE, parolele, butoanele, accesibilitatea, MFA și keyboard handling sunt păstrate. Nu înlocuiește complet widgeturile native ale greeterului. Overlay-ul verifică structura QML și hashurile, rulează qmlformat pe calculator înainte de scriere. Necesită previzualizare. Oprire de siguranță dacă sursa QML diferă de structura suportată.

GRUB static, Plymouth fără bară de progres, SDDM, terminal 0.6.5, split, Control Center, fundalul animat de 64 FPS și interiorul aplicațiilor rămân nemodificate față de REV21. Fără alte concepte și fără modificări ale intrărilor de boot.

Audit: `bash install.sh rev22-audit`. Etapele de finisare pot fi relansate cu `bash install.sh rev22-finish --confirm` după verificarea lock overlay.

## Validare și limitări
131 teste principale și 13 teste GRUB au trecut; suplimentar, testul JavaScript simulat al efectului KWin și bash -n au trecut. Logurile sunt în docs. Compilarea nativă nu a putut fi efectuată: Qt6Config.cmake lipsește din mediul de lucru. qmlformat/KWin/Plasma live nu sunt disponibile aici. Nu este garantată fidelitatea pixel cu pixel, randarea pe Kali, sau un FPS real peste rata fizică a monitorului. Preview-urile sunt randări offline, nu capturi live. Notificările și widgeturile KDE păstrează designul nativ cu resursele EMBER existente; aplicațiile cu propriile decorații pot arăta diferit. Firmware-ul și mesajele kernelului anterioare Plymouth nu pot prelua carcasa GRUB. Validarea vizuală rămâne necesară.

Referințe API: https://develop.kde.org/docs/plasma/kwin/api/ ; https://develop.kde.org/docs/plasma/scripting/api/ ; https://raw.githubusercontent.com/KDE/plasma-desktop/Plasma/6.7/desktoppackage/contents/lockscreen/LockScreenUi.qml ; https://raw.githubusercontent.com/KDE/plasma-workspace/Plasma/6.7/shell/scripting/widget.cpp .
