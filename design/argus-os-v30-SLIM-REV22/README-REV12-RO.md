# ARGUS REV12 — un singur ZIP complet

Consolidare REV11 + patch terminal 0.5.3. Include toate resursele REV11 (GRUB compact, Plymouth particle, SDDM Qt6 hotfix, Black Velvet, avatar, KDE, GPU și blur KF6), fără arhive sau patch-uri externe necesare. Pentru instalarea V30 existentă; nu este un ISO sau instalator Kali de la zero.

## Actualizare curentă (REV11 sau REV10.1 cu desktop și boot deja configurate)

```bash
bash install.sh rev12 --apply
```

Compilează și instalează terminalul pentru utilizator și alternativa de sistem; actualizează GRUB compact prin starea înregistrată. Dacă GRUB este deja la REV11, nu recopiază resursele. Nu atinge SDDM, Plymouth, paleta, lockscreen ori fundalul desktopului. Nu este necesară regenerarea initramfs pentru această actualizare.

## Dacă nu ai aplicat toate actualizările REV9–REV11

```bash
bash install.sh rev12-all --apply
bash install.sh preview-sddm
```

Doar dacă previzualizarea SDDM este corectă (fără parolă reală):

```bash
bash install.sh final-boot --confirm
```

Verifică și SDDM instalat înainte de logout. Actualizarea completă presupune stările V30 existente, avatarul normal ~/.face și configurația de panouri deja aplicată. Refuză suprascrierea resurselor neînregistrate sau modificate. Dacă există conflicte GPU/SDDM, se oprește. Nu repornește automat. Pentru un sistem mai vechi decât REV9, consultă documentația istorică și nu presupune că initramfs este actualizat.

## Terminal 0.5.3

Deschide o fereastră nouă: `x-terminal-emulator`. Verifică `x-terminal-emulator --version` → `0.5.3`. Implicit o sesiune. Ctrl+Shift+D împarte sesiunea activă în stânga/dreapta; Ctrl+Shift+E sus/jos. Maximum patru shell-uri pe tab, cu rame SLASH/HEX/BOXCUT/ELITE. Trage separatoarele independent; rombul central redimensionează grila 2×2 pe două axe. Ctrl+Shift+W închide numai sesiunea activă după confirmare; Ctrl+Shift+T creează tab nou; butonul grid deschide meniul split; Ctrl+Shift+Q / `--quad` oferă presetul opțional. Preferințele existente sunt păstrate. Niciun nou proces de fereastră nu este pornit pentru un split.

Testele automate sunt statice sau simulate, nu validare live Qt/KWin/SDDM. Compilarea și drag-ul trebuie verificate pe Kali. ID-urile tehnice OBSIDIAN rămân pentru compatibilitatea stărilor și a backupurilor.
