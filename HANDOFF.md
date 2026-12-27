# ARGUS — Handoff

Scris 2026-12-27. Starea reală a lucrurilor, ca să poți continua singur.
Tot ce e aici e verificabil în repo: `https://github.com/bnboxr/ARGUS`.
Verificat pe arborele `ARGUS` la `091f896` (2026-12-27).

Regula care guvernează tot restul documentului: **o afirmație fără log serial
sau captură comisă în `artifacts/` nu este un rezultat.** Nu „merge", nu „aproape
gata", nu „am testat local". Dovada sau nimic.

---

## 1. Ce este produsul

Un sistem de operare care se instalează pe PC: bootloader UEFI propriu,
microkernel, HAL și drivere, runtime, privacy core, compositor și desktop,
scrise de la zero. Nu folosim kernel Windows/Linux/macOS/Android dedesubt.

**Nu este un site.** Pagina publică existentă nu este produs, nu este
publicată și nu primește muncă.

Sursa de adevăr: `spec/`. Documentele care contează pentru Faza I:

| Fișier | Ce conține |
|---|---|
| `spec/ARGUS-SPEC-v1.md` | specificația generală, 23 de secțiuni |
| `spec/ARGUS-PHASE-I-BOOT.md` | contractul Fazei I, 13 secțiuni, de la tine |
| `spec/boot-ab-v1.md` | sloturi A/B, ordinea de scriere, matricea de pană de curent |
| `spec/boot-confirm-v1.md` | confirmarea scrisă de kernel și promovarea |
| `spec/boot-key-revocation-v1.md` | lista de revocare a cheilor și limitele ei |
| `spec/DECISION-phase-i-gate.md` | poarta se acceptă în QEMU + OVMF |
| `spec/DECISION-anti-rollback-escape.md` | ieșirea din anti-rollback (neconstruită) |
| `spec/ARGUS-BOOT-MANAGER-VISUAL.md` | contractul vizual al meniului |

O specificație descrie o **țintă**, nu o stare de fapt. Fiecare componentă se
consideră realizată numai după implementare, integrare și test.

---

## 2. Ce s-a făcut și e dovedit

Fiecare rând are dovada comisă în `artifacts/`. Unde dovada e un log de suită,
logul e cel din depozit, nu o rulare locală.

| Componentă | Ce dovedește | Dovada comisă |
|---|---|---|
| Bootloader UEFI x86-64 + handoff | bootează sub QEMU + OVMF, citește fișierele prin SimpleFileSystem al firmware-ului, validează ELF64, face `ExitBootServices` și predă BootInfo; kernelul ajunge la `boot_proven` | `artifacts/phase1/elf-defects-boot.log` (2026-12-27, codul după `091f896`), `artifacts/boot.log` |
| BootInfo versionat | structură versionată, checksum verificat de kernel (`bootinfo_checksum=ok`), refuz pe checksum greșit | `artifacts/phase1/elf-defects-boot.log`; suita `bootinfo-checksum.sh` PASS în `artifacts/phase1/run-all.log` (2026-12-20) |
| Hartă de memorie, ACPI, GOP | `GetMemoryMap` + `ExitBootServices`, RSDP găsit, mod grafic selectat din cele oferite de firmware | `artifacts/phase1/elf-defects-boot.log`, `artifacts/boot.log`; capturi `artifacts/screens/boot-1920x1080.png`, `artifacts/screens/boot-640x480.png` |
| Validare ELF64, inclusiv cele două cazuri noi | imagine acceptată și imagini respinse cu coduri numite; suprapunerea se verifică și pe adresa de încărcare (`E_SEGMENTS_OVERLAP`), `p_memsz` are plafon (`E_SEGMENT_TOO_LARGE`), plus `E_MAGIC`, `E_PHDR_TRUNCATED`, `E_VADDR_UNUSABLE`, `E_KERNEL_DIGEST`, `E_KERNEL_UNREADABLE` | `artifacts/phase1/elf-defects-negatives.log` — 56 PASS, 0 FAIL, `negative-tests: PASSED` (2026-12-27, `091f896`, PR #6) |
| Lanțul de încredere — refuzurile manifestului | manifest lipsă, magic greșit, digest payload/kernel/config, cheie necunoscută, semnătură rea, slot nepotrivit, rollback, loader prea vechi — fiecare refuz cu codul lui, fără ca kernelul să ruleze | `artifacts/phase1/run-all.log` (2026-12-20, secțiunea manifest: toate cazurile PASS); `artifacts/phase1/manifest-tests-s12-13.log` (23 PASS, 2026-12-06) |
| Confirmarea scrisă de kernel | kernelul scrie confirmarea, loaderul o citește pe bootul următor și o potrivește; o confirmare potrivită promovează candidatul; pragul urcă pe bootul următor | `artifacts/phase1/confirm-boot1.log`, `confirm-boot2.log`, `confirm-promotion.log`, `confirm-floor.log` |
| Revocarea cheilor K01–K11 | listă semnată cu două copii, activată de prag, `E_KEY_REVOKED` pe slot și pe recovery, `sign-manifest keyrev` | `artifacts/phase1/keyrev-tests.log` — 88 PASS, 0 FAIL, `keyrev-tests: PASSED` (2026-12-21, `c50f333`, PR #3); boot-uri `keyrev-k05-*.log`, `keyrev-k11-*.log` |
| Sloturi A/B și rollback, pană de curent | W0–W8, 19 rânduri: tăietură reală cu QMP unde se poate, `[SIMULAT]` unde nu; fiecare rând citează linia serială a bootului următor | `artifacts/phase1/powercut-matrix.md`, `artifacts/phase1/powercut-tests.log` — 60 PASS, `PASSED` (2026-12-19) |
| Meniu EMBER la două rezoluții | meniul desenat din cod la 1920×1080 și 1366×768, cu capturi citite înapoi; suita `bootmenu.sh` PASS la ambele | `artifacts/screens/bootmenu-ember-1920x1080.png`, `artifacts/screens/bootmenu-ember-1366x768.png`, `artifacts/screens/screens.log`; `artifacts/phase1/run-all.log` (2026-12-20) |
| Tastatura meniului | săgeți + Enter, numărătoare oprită la tastă, intrarea aleasă (`start-argus`, `log-console`) | `artifacts/phase1/menu-keyboard-nav.log`, `menu-keyboard-default.log`, `menu-keyboard-stop.log`; capturi `artifacts/screens/menu-keyboard-*.png` |
| Crypto KAT | vectori cunoscuți SHA-256, RSA, CRC32 | suita `crypto-kat.sh` PASS în `artifacts/phase1/run-all.log` (2026-12-20) |

**Atenție la ce nu e în tabel:** `tests/menu-keyboard.sh` există, dar **nu este
rulat de `tests/run-all.sh`**; dovezile de mai sus vin din rularea lui directă.
Suita A/B `ab-tests.sh` are log verde doar din 2026-12-06
(`artifacts/phase1/ab-tests.log`, T01–T08 PASSED); la poarta din 2026-12-20 a
picat T02 — vezi §5.

---

## 3. Ce funcționează, dar cu limite cunoscute

Aici sunt lucrurile care există în cod și rulează, dar nu țin ce ar promite
numele lor. Limitele sunt declarate în specificații; le găsești și în cod.

| Ce | Limita reală | Unde se vede |
|---|---|---|
| `BOOT.CFG` | verificat **doar ca digest** (`E_CONFIG_DIGEST`), niciodată parsat. Nu există citire de intrări, timeout, parametri kernel sau politică de securitate din el | `bootloader/src/security.rs` (`CONFIG_PATH`, `verify_config`); cazul `configdigest` din `tests/manifest-tests.sh` |
| Pragul anti-rollback `\ARGUS\FLOOR` | fișier pe ESP, doar CRC, **nesemnat**. Cine poate scrie pe disc îl poate șterge sau rescrie; ștergerea dezactivează anti-rollback-ul. Până când contorul ajunge în TPM NV (Faza V), apără împotriva coruperii și a unui atacator fără acces la disc, nu împotriva unuia cu acces fizic | `security/src/floor.rs`; `spec/boot-key-revocation-v1.md` §162–164 |
| Lista de revocare `\ARGUS\KEYREV.MF` | **semnată** (K3, două copii independente), dar tot un fișier obișnuit pe ESP: ștergerea lui înseamnă zero revocări. Fail-open este deliberat și declarat — o listă invalidă nu oprește bootul, ci se raportează `event=not_applied` | `bootloader/src/security.rs`; `spec/boot-key-revocation-v1.md` §143 |
| `AB.META` | doar **CRC32**, nesemnat. Confirmarea se poate rejuca: toate cele opt câmpuri comparate se citesc din `AB.META` sau din manifestul public; cine scrie pe ESP poate rescrie `AB.META` ca să se potrivească cu o confirmare veche, deci poate produce o promovare și o ridicare de prag **fără ca vreun kernel să fi pornit** | `spec/boot-key-revocation-v1.md` §162–164; `spec/boot-ab-v1.md` |
| Recovery | **doar etichetă de stare**: loaderul intră în `RECOVERY` când metadatele sunt refuzate, nu rescrie nimic și nu încarcă nimic. Nu există imagine de recovery și nici loader de recovery | `bootloader/src/main.rs` (`from=UNKNOWN to=RECOVERY`); `bootloader/src/security.rs` („Phase I has no recovery image loader yet") |
| Consola text din meniu (`Boot log console`) | arată jurnalul de boot pe ecran și continuă același boot verificat. **Nu este recovery** | `bootloader/src/main.rs` (`EntryKind::BootLogConsole`) |
| Cheile compilate | K3 (manifest), K1 (revocare/downgrade) și K5 (recovery) sunt chei de **test**, cu jumătatea privată în depozit (`keys/test/`). „Manifest semnat" înseamnă deocamdată „cine are depozitul". K5 e absentă în configurația de referință (`recovery_key = none`, decizia ta 2026-12-20) și compilată doar ca test pentru cazul K09. Cheile reale nu există | `bootloader/src/test_key.rs`, `keys/test/` |
| Confirmarea „de kernel" | în Faza I înseamnă „un record din NVRAM se potrivește cu opt câmpuri"; vezi limita de rejucare de la `AB.META` | `security/src/confirm.rs` |
| QEMU + OVMF | **nu este firmware real.** Ce trece în QEMU nu dovedește că bootează pe laptopul tău | `spec/DECISION-phase-i-gate.md` |

---

## 4. Ce nu este făcut deloc

Verificat pe arborele `ARGUS` la 2026-12-27. Niciunul dintre acestea nu are
cod, log sau captură în depozit.

- **Configurarea de boot și intrările gestionate** (contract §4): parsarea
  `BOOT.CFG`, intrare implicită, timeout, parametri kernel, politică de
  securitate; intrările Recovery, Slot A/B, kernel anterior, Diagnostics,
  Firmware Settings, chainload.
- **Recovery T12–T15 și ieșirea din anti-rollback** (contract §6):
  `E_AB_ROLLBACK_BLOCKED`, `op=SET_FLOOR` conform
  `spec/DECISION-anti-rollback-escape.md`; pachetul de recovery.
- **Secure Boot**: detecția, politica de refuz, semnarea `BOOTX64.EFI`.
- **TPM 2.0 / measured boot**: niciun driver, niciun PCR, niciun event log;
  anti-rollback-ul în TPM NV.
- **Cheile reale K1, K3 și K5**: în build sunt doar chei de test (vezi §3).
- **Animația cu particule** (contract §8): decizia ta din 2026-12-21 cere
  logo-particulele din referința `ARGUS_Particule_preview.mp4` în locul
  scenariului EMBER (D1–D3), asamblate la boot, cu pulsația de val la final și
  ca fundal în spatele intrărilor din Boot Manager. Nu există încă o
  specificație comisă pentru varianta cu particule (în repo e doar
  `design/boot-animation-screenplay-v1.md`, scenariul EMBER vechi), nici
  implementare, nici captură. **Netestat.**
- **Teste negative lipsă**: fără GOP, NVRAM indisponibil, hartă de memorie
  modificată, recovery indisponibil.
- **Build reproductibil**: nu există verificare.
- **Updater**: nu există nicio cale de a instala sau actualiza o imagine pe
  slot; sloturile se pregătesc din harness-ul de teste.

---

## 5. Ce mai e de făcut, în ordine

### Starea porții, la 2026-12-27

Ultimul log de poartă complet comis este `artifacts/phase1/run-all.log`
(2026-12-20T14:16:57Z, 48m13s) și se termină **`[run-all] FAILED`**: 5 din 14
suite roșii — manifest chain (doar cazul `leave-rollback`), corrupted ELF,
break-kernel, A/B T02, firmware matrix. **La 2026-12-27 nu există un log de
poartă complet mai nou comis.** Poarta nu trece azi.

De atunci s-au mai comis: revocarea cheilor K01–K11 verde (`c50f333`,
2026-12-21), reîncercarea din `tests/lib.sh` pentru un boot al cărui jurnal e
sub 300 de octeți, și reparația ELF cu log verde (`091f896`, 2026-12-27).

### Cel mai scurt drum spre poarta verde

1. **Reparația ELF — făcută.** Ramura `elf-defects` a fost contopită în
   `ARGUS` la `091f896` (PR #6, 2026-12-27). Suita negativă are log comis:
   `artifacts/phase1/elf-defects-negatives.log` — 56 PASS, 0 FAIL.
2. **`tests/break-kernel.sh` — două așteptări vechi, produsul e bun:**
   - `not-an-elf` refuză la poarta manifestului cu `E_KERNEL_LEN`, nu cu
     `stage=elf-validate result=REJECT`;
   - `kernel-absent` tipărește `stage=kernel-read result=REFUSED
     code=E_KERNEL_UNREADABLE … reason=not_found`, nu
     `stage=kernel-read event=fail`.
3. **`tests/firmware-matrix.sh`:**
   - fiecare rând cu varstore-ul lui (`ARGUS_VARS=… ARGUS_VARS_RESET=1`),
     proaspăt când se schimbă blobul de firmware; compară hash-ul în `run.sh`
     ca să nu pornească pe un varstore otrăvit;
   - rândul secure-boot trebuie să verifice refuzul, nu să accepte `loader=no`
     (indistinguibil de un hang);
   - scoate sau marchează explicit `plain-nvme`: QEMU 8.2 respinge `if=nvme`.
4. **Adaugă `tests/menu-keyboard.sh` în `tests/run-all.sh`** — acum există, dar
   poarta nu îl rulează.
5. **Rulează poarta completă** (`./tests/run-all.sh`) și comite logul verde.
   Aici se confirmă și celelalte două suite căzute pe 2026-12-20: manifest
   `leave-rollback` (codul din `9fe026e` scoate rollback-ul la o confirmare
   potrivită) și A/B T02 (reîncercarea din `tests/lib.sh`). Dacă vreuna pică
   din nou, cauza se vede în logul suitei, nu se ghicește.
6. **Apoi lucrurile din contract, din §4**, în ordinea: configurare de boot +
   intrări gestionate → recovery T12–T15 + ieșirea din anti-rollback → Secure
   Boot + TPM + chei reale → animația cu particule → testele negative lipsă +
   build reproductibil.

---

## 6. Ce e amânat prin decizia proprietarului

- **Fără imagine bootabilă, stick USB sau ISO până nu e gata tot sistemul**
  (decizie 2026-12-06). Instrumentele de împachetat rămân în depozit,
  nefolosite, pentru final.
- **Poarta Fazei I se acceptă doar în QEMU + OVMF**, cu log serial și capturi
  comise în depozit (`spec/DECISION-phase-i-gate.md`). Cerințele de testare pe
  hardware real din contract §10 și §12 **nu se retrag**: se amână la faza
  finală.
- **Testul pe PC-ul proprietarului (X250) e amânat la faza finală.** Până
  atunci formularea corectă este „dovedit în QEMU", niciodată „merge pe PC-ul
  proprietarului".
- **Faza II (kernel: memorie virtuală, procese, IPC, capabilități) nu începe**
  până nu trece testul de acceptare al Fazei I.

---

## 7. Cum se construiește și se rulează

### Reinstalarea toolchain-ului (după recrearea mașinii)

```bash
sudo bash /home/team/shared/setup-toolchain.sh
```

Instalează `qemu-system-x86`, `ovmf`, `mtools`, `dosfstools`, `build-essential`,
`sbsigntool`, `efitools`, `swtpm`, `swtpm-tools`, `python3-virt-firmware` și
Rust în `/opt` cu `/etc/profile.d/rust.sh`.

### Build

```bash
. /etc/profile.d/rust.sh
export CARGO_TARGET_DIR=/opt/argus-target
cd /home/team/shared/argus
./build.sh
```

`/home` e mic (~300 MB): `CARGO_TARGET_DIR` trebuie să fie în `/opt`.

### Boot

```bash
./run.sh
```

**`run.sh` nu construiește.** Bootează ce e în `dist/` acum; mereu
`./build.sh && ./run.sh`.

Variabile de mediu citite de `run.sh`:

| Variabilă | Ce face |
|---|---|
| `ARGUS_VARS` | copia persistentă de varstore din care se bootează (implicit `artifacts/OVMF_VARS.run.fd`); supraviețuiește între rulări, deci NVRAM-ul se păstrează |
| `ARGUS_VARS_RESET=1` | recopiază `OVMF_VARS` peste `ARGUS_VARS` înainte de boot (varstore proaspăt) |
| `ARGUS_KEYREV=<fișier>` | pune fișierul pe ESP ca `\ARGUS\KEYREV.MF` înainte de boot; `ARGUS_KEYREV=none` șterge fișierul de pe ESP |
| `QEMU_DRIVE_IF` | interfața `-drive` a QEMU pentru disc (implicit `virtio`; `ide`, `sata`, …) |
| `OVMF_CODE` | blobul de cod firmware (implicit `/usr/share/OVMF/OVMF_CODE_4M.fd`) |
| `OVMF_VARS` | varstore-ul de firmware (implicit `/usr/share/OVMF/OVMF_VARS_4M.fd`; fișierul de sistem nu e modificat) |

### Teste

```bash
./tests/run-all.sh
```

Construiește întâi (`./build.sh`), rulează toate suitele secvențial și iese 0
numai dacă toate trec; codul lui de ieșire este poarta. `tests/lib.sh`
reîncearcă un boot al cărui jurnal are sub 300 de octeți (firmware-ul nu a
ajuns la loader), până la 5 încercări.

Suita de tastatură a meniului se rulează separat:

```bash
./tests/menu-keyboard.sh
```

**Un singur QEMU odată.** Instanțele rămase blochează suita următoare și arată
ca o eroare de cod. Verifică: `ps aux | grep qemu`.
