# ARGUS — Handoff

Scris 2026-12-06. Starea reală a lucrurilor, ca să poți continua singur.
Tot ce e aici e verificabil în repo: `https://github.com/bnboxr/ARGUS`.

Regula care guvernează tot restul documentului: **o afirmație fără log serial
sau captură în `artifacts/` nu este un rezultat.** Nu "merge", nu "aproape
gata", nu "am testat local". Dovada sau nimic.

---

## 1. Ce este produsul

Un sistem de operare care se instalează pe PC: bootloader UEFI propriu,
microkernel, HAL și drivere, runtime, privacy core, compositor și desktop,
scrise de la zero. Nu folosim kernel Windows/Linux/macOS/Android dedesubt.

**Nu este un site.** Pagina publică existentă nu este produs, nu este
publicată și nu primește muncă.

Sursa de adevăr: `spec/`. Patru documente, în ordinea importanței:

| Fișier | Ce conține |
|---|---|
| `spec/ARGUS-SPEC-v1.md` | specificația generală, 23 de secțiuni |
| `spec/ARGUS-PHASE-I-BOOT.md` | contractul Fazei I, 13 secțiuni, de la tine |
| `spec/boot-ab-v1.md` | sloturi A/B, ordinea de scriere, matricea de pană de curent |
| `spec/ARGUS-BOOT-MANAGER-VISUAL.md` | contractul vizual, cu cele două amendamente |

Un document de specificație descrie o **țintă**, nu o stare de fapt. Fiecare
componentă se consideră realizată numai după implementare, integrare și test.

---

## 2. Starea reală, pe componente

### Dovedit, cu log sau captură

| Componentă | Ce e dovedit | Unde e dovada |
|---|---|---|
| Bootloader UEFI x86-64 | bootează sub OVMF, citește FAT, încarcă ELF64, validează, face handoff | `artifacts/boot.log` |
| Validare ELF64 | entry, segmente, limite — imagine acceptată și imagine respinsă | `artifacts/` + `tests/negative-tests.sh` |
| Hartă de memorie | `GetMemoryMap` + `ExitBootServices` cu reîncercare | `artifacts/boot.log` |
| ACPI / GOP | ACPI RSDP găsit; mod grafic selectat din 30 oferite de firmware | `artifacts/boot.log`, `artifacts/screens/boot-640x480.png` |
| BootInfo | structură versionată, checksum verificat de kernel | `artifacts/boot.log` |
| Lanț de încredere | manifest semnat RSA, SHA-256, chei de test | `security/src/`, `keys/test/` |
| Ecran EMBER | desenat integral din cod, 1920×1080, fără PNG-ul de 415 KB din tema GRUB | `artifacts/screens/bootmenu-ember-1920x1080.png` |
| EMBER implicit | fără fișier de config → EMBER | `artifacts/boot.log` |
| AB.META v1 | două copii, CRC32 per copie, ordine de scriere în șase pași | `security/src/abmeta.rs`, 47 teste unitare |
| Kernel | banner propriu, verifică BootInfo, ajunge la halt | `artifacts/boot.log` |

### Implementat, dar cu dovezi incomplete

| Componentă | Ce lipsește |
|---|---|
| Matricea de pană de curent W0–W8 | rularea nu e concludentă — vezi §7 |
| Suita A/B T01–T08 | T08 nu a fost observat |
| Suitele vechi (negative, manifest, firmware-matrix, crypto-kat) | nu au fost rulate din nou după mutarea sloturilor în `\ARGUS\SLOT\` și după creșterea timeout-ului la 45 s |

### Neînceput

Kernel real (memorie virtuală, procese, IPC, capabilități), drivere, HAL,
filesystem, rețea, compositor, desktop, runtime, criptare disc, actualizări,
compatibilitate externă, Cyber, blockchain, Self-Bank, Adaptive Engine.

Kernelul de azi este de câteva sute de linii: tipărește un banner, verifică
BootInfo, se oprește. Este un punct de plecare corect, nu un kernel.

---

## 3. Repo: ce e unde

```
build.sh            construiește tot și verifică ce a scris
run.sh              bootează imaginea din dist/ sub QEMU
Cargo.toml          workspace Rust

bootloader/src/     loader-ul UEFI
  main.rs             secvența de boot, jurnalizarea
  efi.rs              wrappere UEFI
  fat.rs              cititor FAT32 propriu
  elf.rs              validare ELF64
  ab.rs               citirea sloturilor A/B la boot
  security.rs         verificarea manifestului semnat
  fwcfg.rs            qemu fw_cfg (pentru teste)

kernel/src/main.rs  kernelul minimal

shared/src/         cod comun loader + kernel
  bootinfo.rs         structura BootInfo versionată
  paint.rs            suprafață de desen, compunere pe rând
  ember.rs            ecranul EMBER, desenat analitic
  bootmenu.rs         ecranul teal (referința OXR)
  fbcon.rs, font8x16.rs, screen.rs, serial.rs

security/src/       criptografie și politică, fără dependențe externe
  abmeta.rs           AB.META v1, stare, tranziții
  floor.rs            anti-rollback
  manifest.rs         manifestul de boot
  rsa.rs, sha256.rs, crc32.rs, bigint.rs

spec/               sursa de adevăr (vezi §1)
tests/              harness-urile
tools/              bootmenu-preview, sign-manifest, generatoare
design/             referințe vizuale, spec măsurat, pachetul de temă
artifacts/          log-uri seriale, capturi, matrice
keys/test/          chei de TEST, nu de producție
dist/               rezultatul build-ului (nu se comite)
```

---

## 4. Cum construiești

```bash
. /etc/profile.d/rust.sh          # cargo, rustc
export CARGO_TARGET_DIR=/opt/argus-target   # /home e mic, ~300 MB
cd /home/team/shared/argus
./build.sh
```

`build.sh` produce în `dist/`:

- `BOOTX64.EFI` — loader-ul UEFI
- `ARGUSKRN.ELF` — kernelul
- `ARGUS.MF` — manifestul semnat
- `BOOT.CFG` — configul acoperit de `config_digest`
- `FLOOR` — pragul anti-replay
- `argus-disk.img` — disc MBR de 16 MiB cu ESP FAT16 de 15 MiB, bootabil
- `esp/` — același conținut ca fișiere simple, pentru inspecție

**Ieșirea 0 înseamnă că fiecare artefact a fost citit înapoi din imagine și
comparat byte cu byte.** Un build care nu-și poate dovedi ce a scris este un
build eșuat, nu unul instabil.

`./build.sh --check` verifică un `dist/` existent fără să construiască.

**Capcană:** `/home` are ~300 MB. `CARGO_TARGET_DIR` trebuie să fie în `/opt`,
altfel umpli discul și terminalul pare stricat.

---

## 5. Cum rulezi

```bash
./run.sh
```

Bootează `dist/argus-disk.img` sub QEMU + OVMF, serial pe stdio, fără fereastră.
Log complet în `artifacts/boot.log`, timpi în `artifacts/timing.txt`.

**`run.sh` NU construiește.** Bootează ce e în `dist/` acum. Dacă build-ul a
eșuat, imaginea veche e încă acolo și scriptul o va boota și va ieși 0 — corect
pentru imaginea primită, înșelător pentru schimbarea pe care tocmai ai făcut-o.
Mereu: `./build.sh && ./run.sh`, și uită-te la ieșirea lui `build.sh` întâi.

Ieșirea lui `run.sh`:
- `0` — kernelul și-a tipărit bannerul, a verificat BootInfo, a ajuns la halt. Bootul e **dovedit**.
- `1` — bannerul nu a apărut, loader-ul a refuzat imaginea, sau kernelul a refuzat BootInfo.
- altceva — QEMU nu a pornit (cale firmware greșită, imagine lipsă).

Pentru imagine pe stick USB: `dd if=dist/argus-disk.img of=/dev/sdX bs=4M`.
Este exact ce rulează sub QEMU.

**Fără KVM pe mașina asta** — QEMU merge în TCG, deci totul e de ~4 ori mai
lent decât pe hardware real. Ecranul EMBER: ~19 s sub TCG, 44–46 ms nativ.

---

## 6. Cum testezi

```bash
./tests/run-all.sh            # tot, secvențial
```

Sau individual:

| Script | Ce verifică |
|---|---|
| `ab-tests.sh` | T01–T08, starea A/B citită la boot |
| `powercut-tests.sh` | W0–W8, pană de curent la fiecare pas de scriere |
| `negative-tests.sh` | imagini respinse: manifest lipsă, semnătură rea, ELF invalid |
| `manifest-tests.sh` | manifestul semnat, câmpuri, acoperire |
| `firmware-matrix.sh` | mai multe versiuni de firmware OVMF |
| `crypto-kat.sh` | vectori cunoscuți pentru SHA-256, RSA, CRC32 |
| `screens.sh` | capturi de ecran la rezoluții diferite |
| `bootmenu.sh` | cele trei variante de meniu |
| `bootinfo-checksum.sh` | checksum-ul BootInfo |

Uneltele ajutătoare din `tests/`:
- `ab-meta.py` — scrie/citește AB.META, inclusiv `--tear` pentru a simula o ruptură
- `corrupt.py` — corupe un fișier la un offset
- `powercut.py` — bootează și taie VM-ul cu QMP `quit` pe un byte anume de pe portul `0xF4`
- `lib.sh` — funcțiile comune; `TEST_TIMEOUT=45`

**Un singur QEMU odată.** Instanțele rămase blochează suita următoare și
arată ca o eroare de cod. Verifică: `ps aux | grep qemu`.

---

## 7. Defecte deschise acum

Trei cauze, toate găsite prin rularea matricei de pană de curent din
2026-12-06. Sunt documentate aici ca să nu le redescoperi.

### 7.1 Rupturile `[SIMULAT]` nu rup nimic

O copie AB.META are 4096 de biți, dar doar **~240 utili**; restul e zero.
`spec/boot-ab-v1.md` §10 cere ruptură la 1536 și 2048 — adică în zona de zero.
A rupe zero cu zero nu schimbă nimic: CRC-ul rămâne valid, copia rămâne bună,
testul raportează "both copies valid".

**Reparație:** ruptura se face într-un offset din zona utilizată, iar fiecare
rând verifică **înainte de boot** că copia chiar e invalidă. Un test care nu
poate pica e mai rău decât lipsa testului.

### 7.2 Loader-ul nu tipărește liniile cerute de contract

`spec/boot-ab-v1.md` rândul 310 fixează literal textul jurnalului:
`stage=meta event=corrupt detail="copy A crc fail, copy B absent" code=E_AB_CORRUPT`,
`event=loaded seq=1 copy=A detail="copy B absent"`,
`event=copy_torn copy=B ... detail="using copy A seq=40"`.

Loader-ul tipărește altceva (`seq=1 epoch=1 copy=A`, `reason=absent`).
**Aici se repară loader-ul, nu testul** — jurnalul serial este dovada, iar
dovada trebuie să fie cea din contract.

### 7.3 W2b — boot fără niciun output după pană

Pană reală tăiată la `stage=attempt` (scrierea contorului de încercări).
La repornire loader-ul nu a tipărit **nimic**: log de 157 biți, doar ștergeri
de ecran de la firmware, apoi timeout la 45 s. W0b și W1b, tăiate tot real,
au bootat normal — deci nu e o problemă generică de cache de disc.

**Trebuie diagnosticat înainte de a avea încredere în orice alt rând.** Două
explicații posibile: (a) o pană în acel punct lasă ESP-ul nebootabil — defect
real de produs; (b) un artefact al modelului de cache al QEMU. Până la
diagnostic, ambele rămân posibile.

---

## 8. Ce lipsește până la un OS funcțional

Nu există o cale scurtă. Există o cale ordonată, cu porți.

| Fază | Conținut | Livrabil verificabil | Stare |
|---|---|---|---|
| **I** | bootloader, boot manager, animație | imagine care bootează pe PC-ul tău, log serial complet | ~60% |
| **II** | kernel: memorie virtuală, procese, IPC, capabilități | un proces care rulează și comunică; revocare de capabilitate dovedită | 0% |
| **III** | HAL, drivere izolate sub IOMMU, filesystem, rețea | hardware-ul tău detectat și folosit | 0% |
| **IV** | runtime nativ, compositor, desktop | o aplicație scrisă de noi, într-o fereastră | 0% |
| **V** | criptare disc, actualizări atomice, profiluri | update întrerupt de pană, recuperat | 0% |
| **VI** | catalog de instrumente, package manager semnat | instalare de pachet cu verificare de semnătură | 0% |
| **VII** | compatibilitate externă | matrice publică de teste | 0% |
| **VIII** | blockchain, Self-Bank | vault izolat, semnare, portofel non-custodial | 0% |
| **IX** | Adaptive Engine | politici declarate, jurnalizate, reversibile | 0% |
| **X** | platformă universală | profiluri, performanță măsurată, matrice hardware | 0% |

**Regula de poartă:** nimic din faza următoare nu începe înainte ca testul de
acceptare al fazei curente să ruleze și să treacă.

### Ce mai rămâne concret în Faza I

1. Repararea celor trei cauze din §7 și rerularea matricei W0–W8.
2. T08 din suita A/B.
3. A doua jumătate a feliei 3: promovarea candidatului, protocolul de
   confirmare din kernel (NVRAM, nonce proaspăt per boot, milestonul M1),
   rollback față de floor cu `E_AB_ROLLBACK_BLOCKED`.
4. Felia 4: configurare, intrări de boot, sloturi A/B cu confirmare,
   recovery și instrumente, setări firmware, testarea automată.
5. Animația cinematică, calculată programatic, cu scenariu tehnic propriu.
6. Rularea pe laptopul tău real.

### Ordinul de mărime, ca să ai așteptări corecte

seL4 a luat ~20 de ani-om pentru un microkernel verificat. Linux are peste 30
de milioane de linii. Un sistem care bootează, rulează o aplicație și se
folosește zilnic este o treabă de **ani**, nu de luni. Ce putem controla este
să livrăm felii mici, fiecare dovedită, și să nu mințim pe drum.

"Fără buguri" nu este o stare pe care cineva ți-o poate promite — nici Linux,
nici Windows, nici seL4 nu sunt acolo. Ce se poate promite, și se promite aici:
**fiecare afirmație are un test care rulează.**

---

## 9. Ce trebuie să dai tu

1. **Modelul laptopului** — producător, model, versiune BIOS, Secure Boot
   pornit/oprit. Blochează două lucruri deodată: matricea de testare hardware
   și dovada că timpul real de desenare a ecranului EMBER e bun pe mașina ta,
   nu doar în QEMU.
2. **Decizia despre cheia K5** (recuperare la nivel de flotă): o păstrezi sau
   o elimini la înrolare. Dacă o elimini, accepți pierderea recuperării
   centralizate. Ești pe opțiunea C (hibrid), cu K1/K2/K3 la tine.
3. **Politica de branch și merge** — acum munca se face pe `ARGUS`, iar `main`
   este linia principală. Dacă vrei altceva, spune și se schimbă în
   `WORKFLOW.md`.

---

## 10. Cum lucrezi cu echipa

Cinci oameni: `agent-systems-engineer` (low-level, bootloader, kernel),
`agent-engineer` (full-stack), `agent-designer` (identitate vizuală),
`agent-security-architect` (amenințări, capabilități, lanț de încredere),
`agent-researcher-and-technical-writer` (precedente, documentație, legal).

**O singură delegație care scrie rulează odată, pentru toată echipa.** Deci
lucrul de cod se serializează. Investigațiile read-only pot rula în paralel,
până la trei.

Când ceri ceva, cere o felie mică, cu un rezultat pe care îl poți vedea. Nu
"C repară OS-ul", ci "repară ruptura din testul W0a și arată-mi logul".

---

## 11. Reguli care contează

1. **Git este singurul loc unde trăiește munca.** Fiecare artefact se comite și
   se împinge. `shared/` este ciornă.
2. **Nimic nu se raportează ca funcțional fără log serial sau captură.**
3. **Un test care nu poate pica nu este un test.** Verifică precondiția.
4. **Specificația este ținta, nu starea de fapt.** Nu cita un document ca dovadă
   că ceva funcționează.
5. **Un singur QEMU odată.** Curăță înainte să dai vina pe cod.
6. **`/home` are ~300 MB.** Build-urile merg în `/opt`.

---

## 12. Primul pas, dacă te întorci mâine

```bash
cd /home/team/shared/argus
git pull
. /etc/profile.d/rust.sh
export CARGO_TARGET_DIR=/opt/argus-target
./build.sh && ./run.sh
```

Dacă `run.sh` iese 0, bootul e dovedit. Apoi citește §7 și decide ce repari
primul — recomandarea este 7.3, pentru că este singurul care ar putea fi un
defect real de produs.
