# ARGUS REV15 — ORBIT SHELL

Arhivă completă peste REV14. GRUB static, consola gfxterm, Plymouth, SDDM, terminal split, neutral fix, Velvet, paleta și resursele existente sunt păstrate. Nu modificăm kernelul, PAM, parolele, sau fundalul interior al aplicațiilor.

## Dependențe pentru noua decorație

```
sudo apt install libkdecorations3-dev libkf6coreaddons-dev qt6-base-dev qt6-declarative-dev-tools cmake g++
```

Pe Kali cu Plasma/KWin 6.7.x, din directorul extras, utilizator normal:

```
bash install.sh rev15 --apply
bash install.sh preview-sddm
```

Dacă SDDM funcționează, iar REV14 boot nu a fost aplicat deja:

```
bash install.sh rev15-boot --confirm
```

Testează și greeterul instalat înainte de logout. Nu reporni dacă regenerarea initramfs eșuează.

## Activează extensiile noi (separat de boot)

1. System Settings > Window Decorations: selectează **ARGUS Orbit Silver**, după previzualizare, Apply. Decorația este KDecoration3 nativă; recompilarea este pe Kali, nu în containerul de generare. Carcasa are margini 8 px, titlu 27 px, teșituri 7 px și opacitate aproximativ 55%; geometria urmează tema Aurorae, dar nu este garantat pixel-identică. Controlează numai decorația server-side; aplicațiile CSD/fullscreen nu sunt acoperite. În fereastra activă animația este ~30 actualizări/s, 9 s/ciclu; cele inactive sunt statice pentru GPU Broadwell. Terminalul are decorația lui proprie și nu se schimbă. Nu este un efect KWin shader.
2. Pentru Dock și Topbar: `bash install.sh orbit-panel --confirm`. Modificare cosmetică în Panel.qml instalat, fără schimbarea widgeturilor, geometriei, poziției sau inputului. Devine vizibil la următoarea pornire Plasma.
3. Pentru Lock Screen: `bash install.sh orbit-lock --confirm`. Adaugă doar conturul din spatele UI, fără schimbarea codului autentificării. **Testează mai întâi fără blocarea reală:**

```
greeter=$(find /usr/lib -type f -name kscreenlocker_greet -print -quit)
test -n "$greeter" && timeout 45s "$greeter" --testing
```

Nu introduce parola în test. Dacă testul arată eroare sau interfață incompletă, nu bloca/deconecta sesiunea. Recuperare de urgență, numai la nevoie: `sudo python3 tools/orbit_shell.py recover lock --confirm` (analog `panel`). Scriptul acceptă doar structura upstream Plasma 6.7.x cunoscută, verifică sintaxa cu qmlformat, păstrează fișierul original și refuză conflictele. Modificările sunt în fișierele pachetului plasma-desktop; un update KDE le poate suprascrie. Nu se face restart automat la KWin/Plasma. Pentru audit: `bash install.sh orbit-status` și `bash install.sh audit-full`.

## Limite

Compilarea KDecoration3, preview-ul din KWin, sintaxa Qt efectivă a overlayurilor și autentificarea reală nu au putut fi testate aici. Validarea QML de instalare este doar sintactică, nu o garanție că greeterul funcționează. GRUB terminal-box se aplică doar în gfxterm; mesajele firmware/kernel înainte de Plymouth nu pot avea tema GRUB. Cyan/petrol: corecția de paletă REV14 rămâne inclusă, fără modificări ANSI sau fundal interior. Dispariția completă trebuie confirmată live. Animația de fundal video rămâne 64 FPS, monitorul fizic 60 Hz. Noul contur este ~30 Hz, pentru consum redus. Nu este o reproducere pixel cu pixel a conceptului.

Surse API consultate: KDE KDecoration3 v6.7.4 (decoration.h, decoratedwindow.h, decorationbutton.h), Plasma Desktop v6.7.4 (desktoppackage/contents/views/Panel.qml și lockscreen/LockScreenUi.qml). Codul overlay este nou; fișierele KDE sunt patch-uite local, nu redistribuite în arhivă.
