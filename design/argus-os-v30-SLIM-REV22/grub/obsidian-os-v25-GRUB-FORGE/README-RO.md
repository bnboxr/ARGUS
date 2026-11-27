# Obsidian OS V25 — GRUB Forge

**Etapa GRUB a proiectului Obsidian OS.** Am refăcut rama, materialele și selecția sistemului prin cod Python. Nu este un ISO și **nu este încă o verificare de randare pe GRUB-ul tău**. Captura `GRUB-PREVIEW.png` este o simulare Python, marcată explicit ca atare.

## Ce se vede și de unde vine

- Fundal: imaginea montană deja creată pentru proiectul V24 (`generator/mountain-source.png`), transformată prin calcule monocrome, vignetare și compoziție în `generator/build.py`. Această fotografie/ilustrație-sursă NU este generată de la zero în V25.
- Panou de sistem, chamfer, reflexii argintii, contururi, separatoare, siglă și text static: **desenate din cod Python**, nu o captură a unei ferestre.
- Intrările de boot: **elementul GRUB `boot_menu`**, NU sunt desenate în `background.png`.
- Selecția activă: 9 imagini PNG `select_*.png`, cu colțuri fixe și mijloc de 1 pixel pentru întindere fără artefacte repetitive.
- Paletă: complet neutru RGB (R=G=B), fără cyan.
- Nu modifică meniul de boot, intrările de Windows/Linux, kernel, parametri kernel, GRUB_DEFAULT sau GRUB_TIMEOUT.

## 1. Inspecție locală înainte de modificări

Din folderul extras:

```bash
python3 tools/grub25.py inspect
```

Dacă nu există `/boot/grub/grub.cfg`, **nu activa acest pachet**; poate fi systemd-boot sau altă dispunere GRUB.

## 2. Instalare fișiere GRUB — fără activare

```bash
sudo python3 tools/grub25.py check
sudo python3 tools/grub25.py stage
sudo python3 tools/grub25.py verify
```

Acest pas creează exclusiv folderul `/boot/grub/themes/obsidian-black-grub-25/`, plus un manifest de stare în `/var/lib/obsidian-grub25/`. Nu editează configurația de boot.

Pachetele V21–V24 și setările existente nu sunt suprascrise.

## 3. Activare GRUB (numai după ce ai o cale de recuperare)

**Nu rula dacă nu știi cum ajungi la TTY sau la un USB live de recuperare.** Verifică înainte că folosești Kali/Debian cu GRUB2, ai `update-grub`, fișierul `/boot/grub/grub.cfg`, că sistemul poate porni și că ai o copie de siguranță.

```bash
sudo python3 tools/grub25.py enable --confirm ENABLE-GRUB-V25
```

La activare, scriptul creează **numai** `/etc/default/grub.d/99-obsidian-grub25.cfg`, păstrând `/etc/default/grub`. Salvează copia configurării curente în `/var/lib/obsidian-grub25/grub.cfg.before-enable` și rulează `update-grub`. Dacă `update-grub` eșuează sau fișierul generat nu conține tema, încearcă eliminarea fragmentului și revenirea. Nu schimbă partiții sau pachete.

**La prima repornire**, fotografiază ecranul GRUB dacă poți, apoi comparăm randarea reală. Din această conversație nu pot reporni eu Kali Linux sau verifica video pre-OS.

## 4. Restaurare / eliminare

Restaurarea selecției anterioare:

```bash
sudo python3 tools/grub25.py restore --confirm RESTORE-GRUB-V25
```

Aceasta șterge doar fragmentul propriu V25 și reface configul cu `update-grub`. Dacă fragmentul a fost editat manual, scriptul refuză să-l șteargă.

După restore, poți șterge doar resursele V25:

```bash
sudo python3 tools/grub25.py unstage --confirm UNSTAGE-GRUB-V25
```

Nu executa `unstage` cât timp tema este activă. Dacă reinstalezi kerneluri între activare și restaurare, `update-grub` va genera intrările potrivite sistemului curent, nu va restaura orbește un `grub.cfg` vechi.

Dacă apare o eroare de boot din cauza unei modificări de temă, intră printr-un Live USB, montează partițiile corect și înlătură `/etc/default/grub.d/99-obsidian-grub25.cfg`, apoi regenerează configurația GRUB în `chroot`. Nu șterge GRUB sau partiția EFI.

## 5. Regenerează materialele în cod

Pe un mediu cu Python 3, Pillow și NumPy:

```bash
python3 generator/build.py
```

Fișierele se regenerează determinist în `grub/obsidian-black-grub-25/` și `GRUB-PREVIEW.png`.

Există și `generator/terrain_v24.py`, o alternativă integral procedurală bazată pe zgomot/fractali, care necesită NumPy, SciPy și Pillow. **Nu este fundalul GRUB implicit**, deoarece compoziția sa era mai puțin apropiată de imaginile Obsidian decât sursa montană existentă.

Teste fără root:

```bash
python3 -m unittest discover -s tests -v
```

## 6. Ce rămâne de validat

- Randarea adevărată de GRUB2 în firmware-ul tău, dimensiunea textului și disponibilitatea fontului `Unifont`.
- Funcționalitatea pe mod grafic efectiv 1366×768 și alte rezoluții.
- Rezultatul în condiții de multiboot, limbi diferite și multe intrări.
- Comparația cu imaginile de referință. Referințele sunt capturi ale desktopului, nu ale unui ecran GRUB original; de aceea aspectul e adaptat, nu copiat pixel cu pixel.

**Următoarea etapă a proiectului**: Plymouth → SDDM → KWin/Plasma/Qt; aici livrăm GRUB ca modul separat, testabil și reversibil.

Documentație de format: https://www.gnu.org/software/grub/manual/grub/grub.html#Theme-file-format
