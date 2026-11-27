# REV4 — verificare

- 6 teste noi de regresie: OK (verificare statică QML/C++, actualizare SDDM simulată cu selecții și hash-uri păstrate, configurație KDE/XDG simulată, bash syntax).
- 10 teste boot și 3 teste terminal existente: OK.
- Qt6/QTermWidget lipsesc din mediul de lucru: compilare și randare nevalidate. QML nu a fost rulat printr-un motor Qt în acest mediu; previzualizarea SDDM pe Kali este obligatorie înainte de activare.
- GRUB, Plymouth, tema grafică ARGUS (glass.cpp, glass.h), culorile și resursele desktop nu au fost modificate față de REV3.
- Alternativa Debian și scurtătura globală nu au fost verificate live.
- `docs/test-v30.log` conține testele istorice REV3, nu rezultate noi REV4.
