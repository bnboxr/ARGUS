# REV8 — verificare locală
- 64 teste desktop/boot și 13 GRUB, toate trecute; testele vechi au fost adaptate doar pentru fundal comun și noul script upgrade. Testul pentru contururi fără dungi repetate a rămas activ.
- ffprobe: 1920x1080, 64/1 fps, 512 cadre. Fișierul video este cel aprobat, fără re-encoding.
- Tema GRUB V25 de rezervă, terminalul C++ QUAD, Kvantum, culorile, iconurile și configurațiile client au fost păstrate.
- Teste reale Qt/QML, playback, KWin, lock screen, Plymouth, reboot NU au fost efectuate. Decorația este SVG Aurorae, nu motorul C++ ARGUS injectat în aplicații. Video poate folosi mai multe instanțe pe ecrane multiple.
