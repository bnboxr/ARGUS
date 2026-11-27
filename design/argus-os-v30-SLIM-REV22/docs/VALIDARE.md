# Validare REV3

- 39 teste desktop, boot, terminal și material; 13 teste GRUB: toate trecute.
- Terminalul integrat și GRUB V25: fișiere identice byte-cu-byte cu REV2.
- SDDM/Plymouth/GRUB: autentificarea și activarea au rămas în instalatoarele originale cu confirmare și rollback. Testele rulează pe configurații simulate.
- Nu există validare Qt6, QML live, KDE/KWin, SDDM real, Plymouth real sau boot GRUB pe acest mediu. Transparența 55% este nominală; GRUB nu are compositor, iar Plymouth și SDDM folosesc fundaluri statice.
- Aplicațiile cu chrome propriu, fallback-urile opace și lockerul KDE nu pot fi transformate integral prin această temă. Lockerul are wallpaper dedicat, nu modificări ale autentificării.
