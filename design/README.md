# `design/` — pachete primite de la proprietar

## `argus-os-v30-slim-rev22/`

Adăugat pe branch-ul `ARGUS` la cererea proprietarului (2026-11-20), din fișierul
`ARGUS-OS-V30-SLIM55-REV22-EMBER-FINAL-UNIFIED.tar.xz.tar` care se afla deja pe
`origin/main` al acestui repository.

**Proveniență:** sha256 al arhivei sursă
`10b65c7f70240d191ad292aa9b70bb1b708fa452496e8db8d43fd5101ddc485e`
(24 437 276 bytes, XZ). Conținutul a fost copiat fără modificări — 537 de fișiere,
38 MB. `SHA256SUMS.txt` din pachet verifică fișierele individuale.

### Ce este, exact

Un pachet de **tematizare pentru Linux/KDE Plasma** — „ARGUS OS V30 REV22 EMBER".
Se instalează peste o instalare existentă (Kali + Plasma 6.7 + KWin + SDDM) rulând
`bash install.sh rev22-all --apply`. Conține:

| Director | Conținut |
|---|---|
| `assets/plymouth/` | 151 fișiere — splash-ul de boot Plymouth (Linux) |
| `grub/` | 72 fișiere — două teme GRUB (`obsidian-os-v30-GRUB-SLIM`, `obsidian-os-v25-GRUB-FORGE`) |
| `assets/plasma/`, `assets/sddm/`, `assets/aurorae/`, `assets/kvantum/` | teme Plasma, ecran de login SDDM, decorațiuni de fereastră |
| `assets/icons/`, `assets/cursors/`, `assets/konsole/` | iconițe, cursoare, scheme de terminal |
| `assets/live-wallpaper/`, `engine/velvet/` | motor de fundal animat |
| `orbit-shell/`, `terminal/` | shell QML și sursă de terminal |
| `previews/` | randări offline ale ecranelor (EMBER-grub, SIGNATURE-*) |
| `docs/`, `tests/`, `tools/` | jurnale de validare, teste, scripturi de upgrade |

### Ce NU este

- **Nu este un update al sistemului de operare ARGUS din acest repository.** Nu
  conține bootloader UEFI, kernel, HAL, drivere sau runtime scrise de noi. Nu
  modifică `bootloader/`, `kernel/` sau `shared/`.
- **Nu se compilează și nu se bootează aici.** Componentele lui de boot — GRUB și
  Plymouth — sunt piese din lanțul de boot Linux, pe care ARGUS nu le folosește:
  ARGUS are bootloader propriu, iar un boot manager GRUB ar contrazice decizia de
  independență (GRUB este GPLv3).
- **Nu se rulează `install.sh`** în acest mediu. Instalatorul cere `sudo` și
  modifică un sistem real (SDDM, GRUB, Plymouth, fișiere din `$HOME`).

### De ce este aici

Ca **sursă vizuală** pentru fazele următoare: paleta, geometria, ecranul de boot și
limbajul grafic al familiei „Obsidian/EMBER" sunt aceleași cu referința de boot
primită de la proprietar (`shared/design/reference/boot-manager-reference-1920x1080.png`).
Fișierele utile pentru asta sunt în `previews/`, `grub/*/generator/` și `assets/`.

Orice element preluat de aici în ARGUS se **reconstruiește din cod** — nu se copiază
ca imagine pe ecran. Regula proprietarului rămâne valabilă.
