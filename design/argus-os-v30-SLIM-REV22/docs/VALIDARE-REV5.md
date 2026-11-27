# Validare REV5

- 51 teste Python desktop/terminal/boot (inclusiv 6 teste REV5: monogramă, SVG, preflight panouri, simulare JS și syntax check).
- 13 teste GRUB în simulare.
- Nu există sesiune Plasma/KWin/SDDM sau toolchain Qt6 în mediul de lucru: compilarea C++ și randarea live trebuie verificate pe Kali. Nu afirmăm că dockul și bara sunt deja modificate pe calculator.
- `panels apply --confirm` presupune ID 2 (bottom), ID 23 (top), screen 0; se oprește dacă structura diferă. Backups disk + live snapshot. În caz de eroare după o mutație, starea poate fi parțială: nu restaura fișierele peste Plasma activ, inspectează și păstrează backupul.
- GRUB V25 de recuperare neschimbat. REV4 hotfix QML păstrat. Nu se modifică fișierele de boot în timpul construirii arhivei.
