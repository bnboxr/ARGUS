# ARGUS REV11 — QUAD implicit / GRUB compact

Actualizare peste REV9/REV10/REV10.1 cu starea V30 deja înregistrată. Nu este necesară reinstalarea temelor desktop, SDDM ori Plymouth. Verifică separat dacă SDDM REV10.1 funcționează înainte de restart.

```bash
bash install.sh rev11 --apply
```

Instalatorul compilează ARGUS 0.5.2, actualizează lansatorul KDE și alternativa Debian, apoi schimbă numai resursele GRUB înregistrate. Nu editează intrările GRUB, kernel arguments, configurația de autentificare ori initramfs. Dacă starea hash nu corespunde, se oprește. Nu rulează reboot.

Închide ferestrele vechi numai după ce ai salvat lucrul; lansează `x-terminal-emulator` într-o fereastră nouă. QUAD este acum implicit pentru sesiuni interactive. `--single` pornește o sesiune; `-e comanda` pornește o sesiune implicit pentru compatibilitate. `--quad` forțează patru. Butonul cu patru celule lângă + și Ctrl+Shift+Q comută. Patru sesiuni independente: SLASH / HEX / BOXCUT / ELITE. Trage separatoarele de sus/jos pentru lățimi separate, separatorul central orizontal pentru înălțimi, rombul pentru ambele axe. Click dreapta → Workspace pentru formă și resetare. Trecerea la taburi păstrează sesiunile. Închiderea unei sesiuni din QUAD revine la taburi, fără a închide celelalte sesiuni. Un tab suplimentar poate fi afișat separat; butonul QUAD revine la cele patru.

GRUB: lățime meniu 38% (44% înainte), înălțime 34 (48 înainte), padding 9 (20 înainte), spațiu 7 (10 înainte), teșitură 7 (10 înainte). Fundal identic.

Testele statice nu înlocuiesc compilarea Qt6/KF6 6.30 pe Kali, drag-ul efectiv și randarea GRUB. Previzualizările sunt simulări.
