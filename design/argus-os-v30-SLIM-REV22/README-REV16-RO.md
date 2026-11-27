# ARGUS OS V30 / REV16.1 – CONTROL CENTER BUILD FIX

Hotfix: corectează redeclararea variabilei `l` în `togglePrivacy()` (C++17). Restul componentelor și comenzile de instalare REV16 rămân neschimbate. Compilarea completă Qt/KF6 nu a fost testată în mediul de livrare.

Pachet integral REV15 + terminal nativ 0.6.1. Resursele de boot și desktop, geometria BOXCUT, ORBIT SILVER, Black Velvet, split-ul dinamic și identitatea internă sunt păstrate. Nu se modifică shell rc, PAM, parola sau interiorul Dolphin.

## Instalare pe sistemul existent

```sh
bash install.sh rev16 --apply
x-terminal-emulator --version
```

Așteaptă 0.6.1, apoi deschide **o fereastră nouă**. Dacă REV15 nu a fost aplicat complet, instalează dependențele descrise în README-REV15-RO.md și rulează `bash install.sh rev16-all --apply` în locul comenzii de mai sus. După previzualizarea SDDM (`bash install.sh preview-sddm`), poți aplica `bash install.sh rev16-boot --confirm` dacă este necesar. Decorația nativă, overlay-urile panel și lock din REV15 necesită încă activarea și testarea lor separată: `bash install.sh orbit-panel --confirm`, `bash install.sh orbit-lock --confirm`, selectarea ARGUS Orbit Silver în Window Decorations. Nu aplica orbește dacă instalatorul raportează structură incompatibilă. Testează Lock Screen înainte de blocare. Nu reporni dacă partea de boot eșuează.

## Click dreapta / Control Center

- Material: culoare, opacitate 40–100%, blur KWin.
- Geometry: chamfer 4–26 px, contur 0.5–3 px; forma de bază BOXCUT rămâne.
- Animation: orbit, ciclu 2–30 s, intensitate, plafon nominal 15–64 FPS, animație și pe pane inactive. Timerul nu randează când fereastra este ascunsă/minimizată; rata reală depinde de display/compositor.
- Text/colors: font, spațiere, cursor, culoare text, scheme ANSI. Editorul ANSI separat scrie un fișier nou, nu modifică schemele distribuite. Culorile personalizate sunt locale terminalului; implicit paleta originală ANSI poate afișa culori (inclusiv cyan pentru output). O schemă ANSI monocromă poate fi selectată/editată dacă se dorește. Unele scheme numite nu au fișier accesibil pentru override; folosește un fișier .colorscheme pentru control complet.
- Behavior: scrollback, scrollbar, confirmarea paste multiline, shell executabil pentru sesiuni noi, scurtături editabile (Settings / Appearance). Etichetele scurtăturilor din meniul contextual păstrează valorile implicite; dialogul de scurtături arată maparea efectivă.
- Live preview în dialog: modificările se aplică la OK; Cancel nu schimbă fereastra.
- Profiles: GHOST (40%, limita minimă de opacitate păstrată), BLACK VELVET (55%), ORBIT SILVER (65%), STEALTH (100%); ECO/Balanced/Ultra. Import/export INI pentru aspect, nu programe executabile. Setările globale se salvează prin QSettings. Override-urile locale ale panelurilor trăiesc în sesiune.

## Workspace

Ctrl+Shift+D split dreapta, Ctrl+Shift+E split jos, Ctrl+Shift+W închide sesiunea activă, Ctrl+Shift+T tab nou, Ctrl+Shift+Q QUAD opțional, Ctrl+Shift+P paletă de comenzi. Maximum 4 sesiuni per grup. Drag vertical/orizontal, romb central în grila 2x2. Preset-urile Single/Dual/Triple/QUAD se creează în tab nou. Focus activ temporar, lock separatoare, swap, geometrie per pane, font/opacitate/schemă/reflexie locală. Detach transferă widgetul existent într-o fereastră din același proces, fără restart shell; oprește înregistrarea/privacy/watch înainte. Merge reunește taburi single existente din aceeași fereastră; separarea în taburi păstrează sesiunile. Nu este implementată reunirea între procese/ferestre independente. Save/Restore JSON salvează arborele split, raporturile, formele și directoarele; restaurează shell-uri noi, nu procesele sau output-ul vechi. Preferințele globale se salvează separat în profil.

## Session Management

Copy/Paste, Find, copie a istoricului disponibil (nu selectarea vizuală a întregului terminal), salvare output, clear confirmat, scroll to end, open cwd, open selected URL/path, linkurile QTermWidget, istoric shell prin inserarea comenzii `history` (Enter manual), snippets, manager SSH (host/user@host, fără parole), quick text și command palette, monitor PID/memorie/load, notificare foreground (poll 1 s, nu urmărește builtins/background jobs; `notify-send` opțional). Broadcast este un dialog cu destinatari selectați și confirmare, nu duplicare continuă a tastelor; textul cu newline poate executa comenzi. Recording salvează fluxul de output UTF-8 primit de emulator, nu input separat; poate conține date sensibile și secvențe de control. Fișier nou cu permisiuni owner-only, indicator REC în header. Privacy ascunde vizual conținutul local, nu este protecție screenshot sau criptare. Input lock blochează interacțiunile obișnuite din terminal și acțiunile de paste/send, nu este o graniță de securitate a procesului.

## Smoke test live (Kali)

1. Confirmă 0.6.1. Deschide terminal, click dreapta, Preferences. Modifică opacitate, reflexie, font, geometrie; Cancel trebuie să nu aplice; OK trebuie să aplice și să persiste după redeschidere.
2. Deschide split dreapta și jos; rulează `pwd` în fiecare; redimensionează, schimbă formă, focus/restore, lock/unlock, swap; verifică PID-urile înainte/după detach și merge (în aceeași fereastră pentru merge).
3. Salvează workspace și redeschide într-un tab nou. Verifică directoarele, formele și rapoartele. Nu trebuie să ruleze comenzi din fișier.
4. Verifică input lock, paste protection și privacy. Folosește text inofensiv pentru broadcast, alege explicit destinatarii. Înregistrează un `echo test`, oprește REC și verifică fișierul ca text, nu îl reda cu `cat` dacă este nesigur. Testează notify cu `sleep 15` și activează watch înainte de terminare.
5. Verifică profilurile, shortcut editor și schema ANSI personalizată. După test, păstrează BLACK VELVET 55% sau preferințele proprii.

## Limite de validare

Testele Python sunt verificări de regresie a resurselor, installerelor și conexiunilor statice ale codului. Nu demonstrează compilarea sau comportamentul interactiv C++. Mediul de livrare nu are Qt6Widgets/QTermWidget/KF6 SDK, deci compilarea și randarea live rămân de testat pe Kali. Componentele native/overlay REV15 rămân condiționate de compatibilitatea Plasma 6.7 și de verificarea live. Kernelul înainte de Plymouth nu poate prelua carcasa GRUB. Nu este o imagine ISO sau o distribuție Kali nouă.
