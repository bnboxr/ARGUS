# ARGUS — Sloturi A/B, confirmare și rollback, Faza I, felia 3

Author: security architect · 2026-11-29 · specificație, fără cod.
Status: ipoteză de lucru a echipei, nu ratificată de proprietar.
Acoperă §5 din `ARGUS-PHASE-I-BOOT.md`. **Extinde** `boot-trust-model-v1.md` §3–§4, nu îl repetă.

## 0. Ce este derivat și ce este ales

**Derivat, obligatoriu** (contract §5, decizie de proprietar, model de încredere):
două sloturi independente; instalarea merge în slotul inactiv; după verificarea imaginii și a semnăturii slotul devine *candidat*, nu implicit; număr limitat de încercări — **3, decizie a proprietarului din 2026-11-28**; kernelul confirmă printr-un protocol documentat; fără confirmare se revine la imaginea stabilă; metadatele rezistă întreruperii alimentării; actualizările nu distrug imaginea stabilă; rollback de disponibilitate separat de floor-ul anti-rollback, care câștigă; fiecare pas de scriere dovedit prin linie serială proprie.

**Ales de mine, marcat `[ALES]` în text** — proprietarul poate cere altfel fără să contrazică vreun contract: CRC32 în loc de MAC în Faza I; două copii de 4096 B; canalul de confirmare prin variabilă NVRAM UEFI; momentul M al confirmării; sursa nonce-ului; excepția de bootstrap; faptul că promovarea nu șterge slotul stabil anterior; vocabularul liniilor seriale; GUID-ul variabilei; simularea rupturii de sector în afara VM-ului.

**Neacoperit intenționat:** TPM NV (Faza V), driver de stocare în kernel (Faza III), interfața Slot Manager (felia 3b), instalarea propriu-zisă a pachetului de update (felia 3a).

## 1. Unde stă și de ce

`\ARGUS\AB.META` pe ESP (partiția EFI, FAT32), **un fișier de 8192 B creat o singură dată, niciodată redimensionat**. Două copii de 4096 B: copia A la offset 0, copia B la offset 4096.

Imaginile: `\ARGUS\SLOT\A\{KERNEL.ELF,ARGUS.MF}` și `\ARGUS\SLOT\B\{KERNEL.ELF,ARGUS.MF}`.
*Această cale înlocuiește `\ARGUS\ARGUS.MF` din felia 2, care presupunea un singur slot.*

**De ce ESP:** este singurul mediu pe care loaderul îl poate citi și scrie prin protocoalele firmware (`SimpleFileSystem`) fără un driver propriu de bloc. Metadatele stau lângă sloturi, deci dacă ESP-ul dispare metadatele sunt irelevante oricum — nu există o stare „metadate valide, sloturi pierdute" care să inducă în eroare.

**De ce nu NVRAM pentru AB.META:** variabilele firmware pot fi șterse din setup sau la un reset de NVRAM, sunt mici, iar comportamentul la scriere diferă între vendori. NVRAM-ul este folosit **doar** pentru confirmarea scrisă de kernel (§7), unde este singurul canal pe care kernelul îl are în Faza I.

**De ce nu o partiție brută:** ar cere un strat de bloc propriu în loader; amânat pentru Faza III, când kernelul are driver de stocare.

**De ce 4096 B per copie și 4096 B distanță:** fiecare copie ocupă un bloc de 4 KiB distinct, deci o ruptură de sector de 512 B nu poate atinge ambele copii, iar pe medii cu sector fizic de 4 KiB copiile sunt în blocuri fizice diferite. Fișierul este prealocat la 8192 B, deci o scriere de metadate **nu** modifică tabela FAT, nu alocă clustere și nu schimbă dimensiunea fișierului — altfel actualizarea intrării de director ar fi o a doua scriere necontrolată, în afara argumentului de atomicitate din §4.

**Ce nu promite:** AB.META nu este autentificat în Faza I (CRC32 detectează coruperea, nu falsificarea). Cine poate scrie pe ESP poate rescrie metadatele. Consecința este limitată prin construcție: fiecare ieșire de securitate a metadatelor este revalidată în aval — slotul ales trebuie să treacă semnătura manifestului și digestul, iar `security_version` trebuie să treacă floor-ul. Falsificarea duce la **refuz de serviciu sau la promovarea unui candidat care oricum trece verificările**, niciodată la rularea unei imagini neautorizate sau la coborârea sub floor. MAC cu cheie sigilată în TPM: Faza V, conform `boot-trust-model-v1.md` §2.

## 2. Formatul AB.META v1

Little-endian. Toate câmpurile la offset față de începutul copiei (0 sau 4096). `record_len` = 240: CRC-ul acoperă `[0x000, 0x0EC)`, restul celor 4096 B este zero și nu este acoperit.

### 2.1 Antet (0x000–0x03F, 64 B)

| Off | Mărime | Câmp | Semnificație |
|---|---|---|---|
| 0x000 | 8 | `magic` | `"ARGAB001"` |
| 0x008 | 2 | `fmt_version` | 1. Cititorul refuză orice altă valoare cu `E_AB_VERSION`; nu ghicește. |
| 0x00A | 2 | `hdr_len` | 64 |
| 0x00C | 4 | `record_len` | 240. Refuz dacă ≠ 240. |
| 0x010 | 8 | `seq` | +1 la fiecare commit reușit. Cheia de ordonare: `(epoch, seq)`. |
| 0x018 | 8 | `epoch` | +1 doar la reset de fabrică / reinițializare din recovery. |
| 0x020 | 8 | `boot_nonce` | Nonce-ul pornirii în curs; 0 = niciuna în curs. |
| 0x028 | 1 | `default_slot` | 0=A, 1=B. Slotul care bootează când nu există candidat. |
| 0x029 | 1 | `candidate_slot` | 0=A, 1=B, 0xFF=niciunul. |
| 0x02A | 1 | `last_good_slot` | Ultimul slot confirmat vreodată; 0xFF=necunoscut. |
| 0x02B | 1 | `state` | §5: 0=FACTORY, 1=STABLE, 2=CANDIDATE_READY, 3=CANDIDATE_TRYING, 4=CANDIDATE_CONFIRMED, 5=ROLLBACK, 6=RECOVERY. |
| 0x02C | 1 | `attempts_used` | 0..=3. §6. |
| 0x02D | 3 | `pad` | 0 |
| 0x030 | 4 | `flags` | bit0 `recovery_requested`, bit1 `factory_defaults`, restul 0. Refuz dacă biți necunoscuți. |
| 0x034 | 4 | `pad` | 0 |
| 0x038 | 8 | `pending_floor` | `security_version` care trebuie ridicat în floor după promovare; 0 = nimic de ridicat. |

### 2.2 Intrare de slot (2 × 64 B, la 0x040 = A și 0x080 = B)

| Off | Mărime | Câmp | Semnificație |
|---|---|---|---|
| +0x00 | 1 | `state` | 0=EMPTY, 1=STABLE, 2=CANDIDATE |
| +0x01 | 1 | `index` | 0 sau 1, verificat contra poziției — prinde mutarea unei intrări. |
| +0x02 | 2 | `pad` | 0 |
| +0x04 | 8 | `security_version` | Din manifestul semnat al slotului. |
| +0x0C | 8 | `slot_generation` | Din manifest; prinde aceeași versiune cu altă imagine. |
| +0x14 | 8 | `manifest_version` | Din manifest. |
| +0x1C | 4 | `pad` | 0 |
| +0x20 | 32 | `kernel_digest` | SHA-256 al ELF-ului, din manifestul semnat. |

### 2.3 Coada (0x0C0–0x0EF)

0x0C0–0x0EB: zero. 0x0EC: `crc32` (4 B). Restul până la 4096: zero.

**Checksum per copie `[ALES]`:** CRC-32 IEEE 802.3, aceeași implementare ca `security/src/crc32.rs` (reflected, init `0xFFFFFFFF`, xorout `0xFFFFFFFF`), calculat peste `[0x000, 0x0EC)` din acea copie, scris LE la 0x0EC. Fiecare copie are CRC-ul ei, peste datele ei — de aceea o copie ruptă nu invalidează cealaltă.

### 2.4 Reguli de citire

1. Citește ambele copii. O copie este **validă** dacă: `magic` corect, `fmt_version` = 1, `hdr_len` = 64, `record_len` = 240, `index` al fiecărei intrări de slot = poziția ei, `pad` și biții necunoscuți zero, CRC corect.
2. Zero copii valide **și** nicio copie cu `magic` → `E_AB_ABSENT` (stare FACTORY, nu corupere).
3. Zero copii valide **dar** cel puțin o copie cu `magic` → `E_AB_CORRUPT`. Nu se bootează pe metadate ghicite: o valoare necunoscută a `attempts_used` ar fi fie un candidat veșnic, fie un rollback prematur. Se intră în RECOVERY.
4. O copie validă, alta nu → se folosește cea validă, se raportează copia ruptă, **nu** se rescrie nimic în timpul citirii.
5. Ambele valide → câștigă `(epoch, seq)` mai mare. `epoch` egal și `seq` egal la ambele copii → `E_AB_SEQ` (nu poate apărea dintr-un commit corect, care incrementează mereu), cu o singură excepție: dacă cele două copii sunt identice octet cu octet — starea pe care o lasă bootstrap-ul (§4.5), care scrie același record în ambele — se acceptă și se raportează copia A. Doi scriitori corecți nu produc `seq` egal cu conținut diferit.
6. `fmt_version` necunoscut la ambele → `E_AB_VERSION`, RECOVERY. Nu se degradează la o versiune veche.
7. Verificări de consistență, oricare eșuată → `E_AB_CORRUPT`: `candidate_slot` ≠ 0xFF și `state` ∉ {2,3,4}; `state` = 2/3/4 și `candidate_slot` = 0xFF; `candidate_slot` = `default_slot`; `attempts_used` > 3; intrarea `candidate_slot` are `state` ≠ 2; `default_slot` are `state` ≠ 1.

## 3. Instalarea: ordinea care face metadatele atomice

Instalarea atinge **numai** slotul inactiv. Slotul din care se bootează acum nu este scris niciodată. Dacă slotul inactiv conține o imagine veche, aceea se pierde — garanția din contract este despre **imaginea stabilă activă**, nu despre orice imagine veche de pe disc.

Ordinea, fiecare pas cu refuz propriu:

1. Verifică spațiu liber pe ESP ≥ `kernel_len + manifest + 64 KiB` → altfel `E_AB_NO_SPACE`, **zero scrieri**.
2. Verifică semnătura manifestului pachetului și digestul imaginii din pachet, în RAM, înainte de orice scriere pe disc → `E_SIG_INVALID` / `E_KERNEL_DIGEST` (codurile din felia 2).
3. Verifică `security_version` al pachetului ≥ floor → altfel `E_MANIFEST_ROLLBACK`, **zero scrieri**.
4. Scrie `KERNEL.ELF` și `ARGUS.MF` în `\ARGUS\SLOT\<inactiv>\`.
5. `Flush`, apoi **citește înapoi de pe disc** și reverifică digestul — prinde o scriere de imagine ruptă, pe care verificarea din RAM nu o vede.
6. Abia acum commit-ul de metadate W1 (§4): slotul inactiv devine `CANDIDATE`, `attempts_used = 0`, `candidate_slot = <inactiv>`, `state = CANDIDATE_READY`.

Un update întrerupt la pașii 1–5 lasă metadatele neatinse: următorul boot bootează slotul stabil, iar slotul inactiv rămâne `EMPTY` în metadate și deci **nu este niciodată selectat**, oricât de complet ar fi scris pe disc. Scrierea imaginii nu este atomică; commit-ul de metadate este, iar imaginea este invizibilă până la el. Aceasta este întreaga dovadă a cerinței „un update întrerupt nu strică pornirea".

## 4. Ordinea exactă a scrierilor

### 4.1 Invarianta

**I1. În orice moment după un commit reușit, cel puțin una dintre cele două copii este un record complet cu CRC valid.**

Se ține prin construcție, cu o singură excepție declarată (bootstrap, §4.5).

### 4.2 Un commit, exact șase pași

Fie `auth` = copia validă cu `(epoch, seq)` maxim, `other` = cealaltă copie.

1. Citește ambele copii (§2.4). Dacă niciuna nu e validă → oprește, `E_AB_CORRUPT`; un commit nu se face niciodată peste o stare necunoscută.
2. Construiește noul record în RAM: `seq = auth.seq + 1`, `epoch` neschimbat, restul câmpurilor actualizate. `target = other`.
3. Scrie **toți cei 4096 B ai copiei `target`** într-un singur `EFI_FILE_PROTOCOL.Write`, la offset-ul fix al copiei. Nu se scrie parțial, nu se scrie câmp cu câmp, nu se scrie în două apeluri.
4. `Flush()` pe handle. Abia după întoarcerea din `Flush` scrierea este considerată depusă.
5. Citește înapoi copia `target` și verifică `magic` + `record_len` + CRC + `seq` = cel scris. Eșec → o singură reîncercare identică a pașilor 3–5. Al doilea eșec → `E_AB_WRITE`, operația este abandonată, `auth` a rămas intactă, starea de dinainte rămâne în vigoare.
6. Abia acum noul record este autoritativ pentru restul bootului.

### 4.3 Ce este interzis, explicit

- **Niciodată** nu se scrie în copia `auth`. Scriitorul atinge doar copia care nu este cea mai recentă și validă.
- **Niciodată** nu se invalidează (zero-uiește, șterge, trunchiază) o copie înainte de a scrie cealaltă. Ștergerea întâi este exact bug-ul care lasă ambele copii invalide.
- **Niciodată** ambele copii în aceeași operație.
- **Niciodată** scrierea nu se face înainte de citirea din pasul 1: un commit „orb" peste o copie despre care nu știi dacă e validă poate suprascrie singura copie bună.
- Fișierul nu se redimensionează, nu se șterge și nu se recreează în timpul unui commit.

### 4.4 De ce un sector scris pe jumătate nu strică nimic

O scriere de 4096 B poate fi întreruptă la orice byte: primul sector poate fi nou, al treilea vechi, al optulea zero. Rezultatul este o copie `target` cu conținut amestecat, al cărei CRC nu corespunde — copie invalidă, ignorată la citire. Copia `auth` nu a fost atinsă de această operație, deci rămâne completă și validă: I1 se ține.

Trei consecințe, toate testate în §10:

- Ruptura lovește **mereu** copia mai veche, niciodată pe cea din care se citește.
- O copie ruptă **nu** produce niciodată un record aparent valid: CRC-ul acoperă toți cei 240 B de record, inclusiv `seq`; o jumătate nouă și o jumătate veche nu pot avea CRC-ul niciuneia.
- Recuperarea după o ruptură este automată și fără intervenție: următorul boot citește copia validă și continuă de acolo. Pierderea maximă este **un** commit, adică starea dinaintea lui.

### 4.5 Excepția de bootstrap `[ALES]`

La prima creare a fișierului nu există o copie `auth` de protejat, deci I1 nu poate fi garantată: o rupere în timpul scrierii primei copii lasă ambele invalide. Aleg să nu complic formatul cu un marker de „inițializare în curs" și să tratez cazul explicit: `E_AB_CORRUPT` → RECOVERY, care oferă reinițializarea metadatelor din manifestele semnate de pe disc (W0). Este sigur pentru că **nu se pierde nimic**: nu există încă o imagine stabilă, iar recovery reconstruiește starea din date semnate, nu din memorie. Costul este un boot în recovery la prima instalare întreruptă de pană de curent — eveniment care în practică are loc o dată, la instalare.

Ordinea de bootstrap: copia A completă, `Flush`, verificare read-back, apoi copia B. O rupere între cele două lasă A validă și bootul continuă normal.

## 5. Mașina de stări

Stările sunt în `state` (0x02B). Fiecare tranziție este un commit (§4.2) și lasă o linie `stage=state event=transition`.

| # | De la | La | Trigger | Efect pe disc |
|---|---|---|---|---|
| T1 | FACTORY | STABLE | boot cu metadate absente și cel puțin un slot cu manifest semnat valid și digest potrivit | W0: bootstrap, slotul respectiv `STABLE`, `default_slot` = el |
| T2 | FACTORY | RECOVERY | metadate absente și niciun slot verificabil | W0 nu se face; `E_AB_ABSENT`, recovery |
| T3 | STABLE | CANDIDATE_READY | instalare verificată în slotul inactiv (§3) | W1: `candidate_slot`, intrare slot `CANDIDATE`, `attempts_used = 0` |
| T4 | CANDIDATE_READY | CANDIDATE_TRYING | loader selectează candidatul, consumă încercarea 1, predă controlul | W2: `attempts_used = 1`, `boot_nonce = N` |
| T5 | CANDIDATE_TRYING | CANDIDATE_CONFIRMED | boot următor găsește o confirmare care trece **toate cele opt teste** din `boot-confirm-v1.md` §4 (`slot`, `ab_epoch`, `ab_seq`, `boot_nonce`, `security_version`, `slot_generation`, `kernel_digest`, `milestone`) | niciunul; decizia se ia în RAM, commit-ul este T6 |
| T6 | CANDIDATE_CONFIRMED | STABLE | promovare | W6: intrare slot `STABLE`, `default_slot` = el, `candidate_slot = 0xFF`, `attempts_used = 0`, `pending_floor = security_version`, `boot_nonce = 0`, `last_good_slot` = el |
| T7 | CANDIDATE_TRYING | CANDIDATE_TRYING | boot următor fără confirmare potrivită și `attempts_used < 3` | W3/W4: `attempts_used + 1`, `boot_nonce` nou |
| T8 | CANDIDATE_TRYING | ROLLBACK | boot următor fără confirmare potrivită și `attempts_used = 3` | W5: intrare candidat `EMPTY`, `candidate_slot = 0xFF`, `attempts_used = 0`, `state = ROLLBACK`, **`boot_nonce` nou** pentru bootul de rollback (nu 0: acel boot trebuie să poată confirma slotul stabil, T9), `default_slot` neschimbat |
| T9 | ROLLBACK | STABLE | bootul de rollback ajunge la M și confirmă slotul stabil (cele opt teste din `boot-confirm-v1.md` §4) | commit care curăță `state`, `last_good_slot` = slotul stabil, `boot_nonce = 0`, `pending_floor = security_version` dacă e peste floor, apoi W7/W8 |
| T10 | ROLLBACK | ROLLBACK | bootul de rollback nu confirmă | rămâne; se numără separat (§6.4) |
| T11 | CANDIDATE_READY | STABLE | candidatul nu trece verificarea la boot (digest, manifest, slot) | W5 cu `attempts_used = 0`: candidatul devine `EMPTY`, `E_AB_SLOT_INVALID` |
| T12 | STABLE | RECOVERY | niciun slot nu bootează; floor blochează toate sloturile; `E_AB_CORRUPT`; `E_AB_VERSION`; `E_AB_SEQ` | `flags bit0` |
| T13 | orice | RECOVERY | oricare refuz din §9 care nu are tranziție proprie | `flags bit0` |
| T14 | RECOVERY | STABLE | operatorul alege reinițializarea, un slot trece verificarea | W8: bootstrap cu `epoch + 1` |
| T15 | RECOVERY | FACTORY | reset de fabrică cerut explicit din recovery | W8: fișier zero-uit, apoi bootstrap |
| T16 | STABLE | STABLE | boot normal fără candidat | **W9**: `seq + 1` și **`boot_nonce` nou la fiecare handoff — niciodată 0 cât timp există un handoff necontabilizat**; bitul 63 = „pornirea precedentă nu a confirmat"; restul neschimbat; floor neschimbat dacă `pending_floor = 0` |

**Tranziții ilegale, refuzate cu `E_AB_STATE` și raportate, nu „reparate":** STABLE → CANDIDATE_CONFIRMED (confirmare fără candidat); CANDIDATE_CONFIRMED → CANDIDATE_TRYING (reproducerea unei confirmări deja consumate); ROLLBACK → CANDIDATE_TRYING; orice → FACTORY fără T15; `attempts_used` > 3; `candidate_slot = default_slot`.

## 6. Contorul de încercări

### 6.1 Unde stă
`attempts_used`, 1 B la 0x02C, în fiecare copie a AB.META. Nu în NVRAM, nu în RAM: trebuie să supraviețuiască unei pene de curent și să fie citit înainte de a rula un byte din kernel.

### 6.2 Increment
**O singură dată per pornire a candidatului, înainte de `ExitBootServices`, ca commit durabil (W2/W3/W4).** Ordinea este: commit → verificare read-back → `boot_nonce` deja scris în același commit → abia apoi handoff. Consecința: o încercare este numărată dacă și numai dacă handoff-ul a avut loc. Un kernel care moare la un microsecund după handoff a consumat încercarea; un loader care moare înainte de handoff nu a consumat-o, și corect este așa, pentru că nimic nu a rulat.

Contorul nu scade niciodată și nu se incrementează în alt loc. Nu există cale de cod care să-l pună pe 0 în afara T3, T6 și T8.

### 6.3 Reset
Doar la: instalarea unui candidat nou (T3, `slot_generation` nou), promovare (T6), rollback (T8). Un reset de fabrică (T15) șterge fișierul cu totul.

### 6.4 Comportamentul la 3
`attempts_used = 3` înseamnă **epuizat**. La următorul boot, dacă nu există confirmare potrivită pentru a treia încercare, loaderul **nu** mai predă controlul candidatului: comite W5 (candidatul → `EMPTY`, `state = ROLLBACK`) și bootează `default_slot`. Nu există „încă o încercare", nu există reset implicit, nu există contor negativ.

`attempts_used = 3` **cu** confirmare potrivită este o promovare normală (T5→T6), nu un rollback: confirmarea câștigă în fața contorului, pentru că dovada este pozitivă.

### 6.5 Limita onestă a contorului
`Flush()` UEFI nu garantează că cache-ul discului/firmware-ului a ajuns pe mediu. O pană de curent imediat după un commit poate pierde **ultimul** commit, deci un candidat poate primi în practică o încercare în plus. Ce **nu** se poate întâmpla: contorul să fie pierdut astfel încât candidatul să devină implicit. Promovarea cere o confirmare scrisă de kernel, iar aceea nu apare prin pierderea unui commit. Formularea corectă a garanției: **cel mult 3 încercări numărate durabil; o pană de curent poate adăuga cel mult o încercare, nu un boot nemărginit.**

## 7. Protocolul de confirmare, scris de kernel

### 7.1 De ce se schimbă ce există acum
Felia 2 scrie `\ARGUS\CONFIRM` **înainte de handoff**, deci dovada este „loaderul a ajuns la handoff", nu „kernelul a pornit". Un kernel care moare imediat după `ExitBootServices` produce exact aceeași dovadă ca unul care rulează — și ridică floor-ul. În felia 3 acel fișier **încetează să mai fie confirmare**: rolul lui de bookkeeping de încercare este preluat de `attempts_used` + `boot_nonce` din AB.META, iar confirmarea propriu-zisă este scrisă de kernel.

### 7.2 Canalul `[ALES]`
Variabila UEFI `ArgusBootConfirm`, GUID `{6f1d2a4c-9b3e-4f7a-8c21-0d5e7b9a4c11}`, atribute `NV | BS | RT`, **96 B, format v3**. Kernelul o scrie prin `RuntimeServices->SetVariable` folosind pointerul la tabela de runtime primit în BootInfo — `SetVariable` rămâne apelabilă după `ExitBootServices`, deci nu este nevoie de driver de stocare în kernel. **Scriitorul este numai kernelul; loaderul doar citește** — singura excepție în tot depozitul este sonda de instalare din felia 3b (`E_AB_NO_CONFIRM_CHANNEL`), care nu e pe calea de boot. Canalul pe disc (jurnal brut rezervat) este alternativa din Faza III, când kernelul are propriul strat de bloc; atunci confirmarea se mută acolo și variabila devine doar oglindă.

Definiția completă — format, motivul fiecărui câmp, regulile de citire, cele opt teste de potrivire și ordinea scrierii — este `boot-confirm-v1.md`. Secțiunea de față o rezumă; dacă cele două se contrazic, `boot-confirm-v1.md` câștigă.

### 7.3 Conținutul (96 B, LE, format v3)

| Off | Mărime | Câmp |
|---|---|---|
| 0x00 | 8 | `magic` = `"ARGCONF3"` (v3; distinct de `ARGCONF1`, markerul de fișier retras, și de `ARGCONF2`, schița de 80 B retrasă) |
| 0x08 | 2 | `fmt` = 1 |
| 0x0A | 2 | `pad` = 0 |
| 0x0C | 1 | `slot` |
| 0x0D | 1 | `milestone` = 1 (M1) |
| 0x0E | 2 | `pad` = 0 |
| 0x10 | 8 | `boot_nonce` — exact cel din AB.META la handoff |
| 0x18 | 8 | `ab_seq` — `seq`-ul AB.META la handoff |
| 0x20 | 8 | `ab_epoch` — `epoch`-ul AB.META la handoff; fără el, o confirmare din viața anterioară a mașinii supraviețuiește unui T14/T15 |
| 0x28 | 8 | `security_version` al slotului confirmat |
| 0x30 | 8 | `slot_generation` al slotului confirmat — leagă de *imagine*, nu doar de versiune |
| 0x38 | 32 | `kernel_digest` — valoarea **semnată** din manifest, ecou al ei, nu recalculată de kernel |
| 0x58 | 4 | `crc32` peste `[0x00,0x58)` |
| 0x5C | 4 | `pad` = 0 |

**`kernel_digest` și `image_sha256` sunt două câmpuri diferite, iar schița de 80 B le confunda.** `kernel_digest` este câmpul semnat din `ARGUS.MF`: SHA-256 al fișierului ELF. Kernelul **nu vede niciodată fișierul ELF** — primește segmentele deja copiate în RAM — deci nu-l poate recalcula; îl ecouă, iar loaderul îl compară cu manifestul. Ce **poate** recalcula kernelul este SHA-256 peste octeții din `BootInfo.segments` (în ordinea program headers, `filesz` octeți fiecare); loaderul îl calculează separat, **după copiere**, peste aceiași octeți, și îl pune în `BootInfo.confirm.image_sha256` (ABI 2). Egalitatea celor două este singura dovadă că în RAM rulează imaginea pe care loaderul a verificat-o. Formularea „`kernel_digest` recalculat de kernel peste propria imagine" **nu este implementabilă și se retrage**.

### 7.4 Momentul M `[ALES]`
Kernelul scrie confirmarea **numai după** toate trei, în ordinea asta: (1) a validat `BootInfo` (magic, ABI, `abi_size`, checksum, flaguri cunoscute) și și-a recalculat digestul peste segmente, potrivindu-l cu `BootInfo.confirm.image_sha256`; (2) și-a reconstruit propria listă de rezervări din `loader_reserved` + intervalul `[kernel_phys_start, +kernel_phys_len)` + intervalul `BootInfo` și a tipărit-o (`event=reserved count=N`); (3) a emis linia `[ARGUS-KERNEL] stage=ready milestone=M1 slot=… security_version=… ab_seq=… nonce=0x…`, **înainte** de scriere. **Nu se pretinde scheduler:** în Faza I nu există thread-uri de kernel, deci „rulează primul thread" nu poate fi o condiție a confirmării și nu se scrie nicăieri că ar exista. M1 dovedește „kernelul a pornit, a validat handoff-ul și și-a dovedit propria imagine", nu „sistemul este utilizabil". Faza II mută M la M2 (scheduler prezent) și mută `REQUIRED_MILESTONE` din loader în același commit; Faza IV îl mută la „serviciul de init raportează sesiunea pornită". Detalii și ordinea exactă a scrierii: `boot-confirm-v1.md` §3.

### 7.5 De ce un kernel mort după handoff nu poate satisface protocolul
Trei motive, fiecare suficient:

1. **Nonce proaspăt per pornire.** `boot_nonce` este scris durabil în același commit care numără încercarea, înainte de handoff. Confirmarea trebuie să conțină exact acel nonce. Un kernel care moare înainte de M nu scrie nimic; unul care a murit la bootul precedent a scris un nonce pe care commit-ul următor l-a înlocuit.
2. **Singurul scriitor valid este codul care a atins M.** Loaderul nu mai scrie confirmări. Nu există cale prin care un boot întrerupt să lase o confirmare pentru sine.
3. **`ab_seq` leagă confirmarea de commit-ul concret.** O confirmare veche, păstrată în NVRAM, nu se potrivește cu `seq`-ul curent și este raportată `event=stale_seq`, nu acceptată.

O scriere NVRAM întreruptă este fie veche (nonce/seq nepotrivit → **neconfirmat**), fie completă (M a fost atins). Toate modurile de eșec ale canalului de confirmare degradează spre „neconfirmat", niciodată spre „confirmat" — aceasta este proprietatea care face rollback-ul sigur.

### 7.6 Ce rămâne posibil și este declarat
Un kernel care atinge M1 și apoi se blochează a confirmat corect: promovarea se face. Un atacator cu drept de scriere pe NVRAM la runtime poate fabrica o confirmare și poate promova un candidat care crapă la fiecare boot — refuz de serviciu, nu ocolire de semnătură sau de floor. Un kernel care moare **în timpul** `SetVariable` nu produce o confirmare falsă pentru un boot care nu a atins M.

## 8. Rollback de disponibilitate vs. floor anti-rollback

Sunt opuse și nu împart niciodată stare. Regula, în două direcții:

**Direcția 1 — disponibilitatea nu coboară sub floor.** Un slot poate fi selectat, fie ca implicit, fie ca țintă de rollback, numai dacă `security_version(slot) >= floor`. Dacă ținta de disponibilitate este sub floor, rollback-ul este **refuzat** și sistemul intră în RECOVERY cu `E_AB_ROLLBACK_BLOCKED`. **Retragere parțială (decizia proprietarului, 2026-12-06):** formularea „aici nu există negociere și nu există «o singură dată»" se retrage. Există **exact o excepție numită**: autorizarea de downgrade semnată cu K1, legată de `slot_generation`, de `security_version`-ul țintă și de un nonce consumat o singură dată, jurnalizată pe serial la fiecare folosire. Nu există comutator de configurare, nu există „mod dezvoltator", nu există o a doua excepție. Vezi `spec/DECISION-anti-rollback-escape.md` și `boot-trust-model-v1.md` §4.

**Direcția 2 — floor-ul nu urcă pe o promisiune, și aceasta este singura cale de ridicare.** Floor-ul urcă numai după o confirmare scrisă de kernel pentru slotul care poartă acel `security_version` (T5→T6→W7). Nu urcă la instalare, nu urcă la handoff, nu urcă pe baza unei intenții. Markerul pre-handoff `\ARGUS\CONFIRM` — scris de loader **înainte** de handoff, din care `security.rs:681-709` ridica floor-ul și pe care `security.rs:612-613` îl aduna la floor-ul efectiv — **a ieșit din calea de boot, în cod, nu doar în text** (`security.rs:83`, `:525`): fișierul nu mai este citit nici ca sursă de ridicare, nici ca termen al lui `effective`, `commit_boot_state` (`security.rs:626-636`) nu mai ridică nimic (verificat la `6bd2150`), iar promovarea T5/T6/T9 este în build-ul de produs (`9fe026e`). `pending_floor` din AB.META a rămas singurul jurnal al unei versiuni confirmate. Detalii, ordinea W6→W7→W8 și testele: `boot-confirm-v1.md` §5 și §7. **Ce dovedește „confirmarea", exact (2026-12-08):** acceptarea este potrivirea a opt câmpuri (`confirm.rs:320-346`), iar toate se citesc din `AB.META` — nesemnat, doar CRC32 — sau din manifestul public: `slot`, `ab_epoch`, `ab_seq`, `boot_nonce`, `security_version`, `slot_generation`, `kernel_digest`, `milestone`. Cine poate scrie pe ESP poate rescrie `AB.META` ca să se potrivească cu o confirmare veche și poate produce o promovare — deci o ridicare de floor — fără ca vreun kernel să fi pornit (audit `8fb7870d`). Până când pragul se mută în TPM NV (Faza V), floor-ul dovedește *cine a scris ultima dată*, nu *ce a rulat*, și nicio afirmație din acest document nu se sprijină pe „un kernel a confirmat" ca pe o garanție.

**Cine câștigă:** floor-ul, întotdeauna, când cele două se contrazic. Disponibilitatea câștigă numai în interiorul floor-ului. Consecința acceptată explicit, moștenită din `boot-trust-model-v1.md` §4: între instalare și prima confirmare, un atacator cu acces la disc poate restaura versiunea imediat anterioară; fereastra este de un boot și este prețul plătit pentru a nu ridica floor-ul pe o imagine care nu a pornit niciodată.

**Ordinea de scriere între promovare și floor (W6 → W7 → W8):** promovarea scrie `pending_floor` în AB.META **înainte** de a atinge floor-ul. O pană între W6 și W7 lasă `pending_floor` setat, iar următorul boot ridică floor-ul din el. Ordinea inversă ar pierde ridicarea pentru totdeauna, pentru că la bootul următor nu ar mai exista nicio dovadă a versiunii confirmate. `pending_floor` este jurnalul care face recuperabilă această fereastră.

## 9. Cazuri de eșec

| Caz | Detectat de | Comportament | Cod | Stare după |
|---|---|---|---|---|
| O copie coruptă | CRC per copie | se folosește cealaltă, se raportează, bootul continuă | — (`event=copy_torn`) | neschimbată |
| Ambele copii corupte | CRC, `magic` prezent | niciun boot pe metadate ghicite; recovery oferă reinițializare din manifeste semnate | `E_AB_CORRUPT` | RECOVERY |
| Fișier absent | niciun `magic` | bootstrap dacă un slot verifică, altfel recovery | `E_AB_ABSENT` | FACTORY→STABLE / RECOVERY |
| Versiune de format necunoscută | `fmt_version` | refuz, fără degradare la o versiune veche | `E_AB_VERSION` | RECOVERY |
| `seq`/`epoch` imposibil | comparație între copii | refuz; un commit corect nu produce egalitate | `E_AB_SEQ` | RECOVERY |
| Ambele sloturi invalide | verificare per slot: manifest semnat, digest, `security_version ≥ floor` | niciun slot nu bootează; recovery; se încearcă `\ARGUS\RECOVERY\` semnat cu K5, `security_version = 0` (trust model §4); dacă K5 a fost ștearsă la înrolare, singura ieșire rămasă este autorizarea K1 de downgrade (§8, direcția 1); imaginea de recovery este supusă revocării ca oricare alta — o intrare activă pe K5 o face indisponibilă exact ca `recovery_key = none` (`boot-key-revocation-v1.md` §6) | `E_AB_NO_BOOTABLE_SLOT` | RECOVERY |
| Candidatul nu confirmă niciodată | lipsa confirmării potrivite, `attempts_used` | T7 de două ori, apoi T8; revine pe `default_slot` | — (`event=exhausted`) | ROLLBACK→STABLE |
| Candidat invalid la boot | digest/manifest/slot | nu se consumă încercări: se elimină imediat | `E_AB_SLOT_INVALID` | STABLE |
| NVRAM indisponibil la instalare | sondă `SetVariable` pe o variabilă de probă, înainte de W1 | instalarea este **refuzată**: nu se începe un update care nu poate fi confirmat niciodată | `E_AB_NO_CONFIRM_CHANNEL` | STABLE, neatinsă |
| NVRAM devine indisponibil după instalare | `SetVariable` eșuat în kernel / variabilă absentă la boot | candidatul nu poate confirma; se consumă cele 3 încercări și se revine la stabil — direcția sigură | — (`event=confirm_channel_lost`) | ROLLBACK→STABLE |
| Confirmare cu `nonce` vechi | comparație cu `boot_nonce` | ignorată, se numără ca neconfirmare | — (`event=stale_nonce`) | T7/T8 |
| Slot stabil care nu mai atinge M | lipsa confirmării pe un slot `STABLE` | **fără** rollback automat: slotul anterior rămâne `STABLE` pe disc și este oferit în Boot Manager ca „Kernel anterior valid"; două eșecuri consecutive → recovery | `E_AB_STABLE_FAILING` | RECOVERY |
| ESP plin / read-only | verificare înainte de W1 | instalarea refuzată înainte de orice scriere | `E_AB_NO_SPACE` / `E_AB_WRITE` | neschimbată |
| Read-back eșuat de două ori | pasul 5 din §4.2 | operația abandonată; `auth` intactă | `E_AB_WRITE` | neschimbată |
| Metadate restaurate dintr-o copie veche | nu se poate detecta în Faza I | un candidat vechi poate reapărea ca proaspăt: încercări în plus, refuz de serviciu; floor-ul blochează orice coborâre de versiune | — | declarat, nu prevenit |
| Pană de curent la orice pas | §10 | se pierde cel mult ultimul commit; I1 se ține | — | starea de dinaintea pasului |

## 10. Teste

Fiecare linie: test · ce se face · rezultatul observabil. Toate rulează în QEMU/OVMF, cu excepția celor marcate `[HW]`.

**Format și citire**
1. `T01` boot cu AB.META valid scris de unealtă · `[ARGUS-AB] stage=meta event=loaded seq=1 copy=A ... state=STABLE`.
2. `T02` copia B ruptă (CRC rău), A validă · bootul continuă, `event=copy_torn copy=B`, slotul implicit bootează.
3. `T03` ambele copii cu CRC rău · `code=E_AB_CORRUPT`, ecran de recovery, niciun kernel încărcat.
4. `T04` fișier absent, slot A verifică · `event=absent` apoi bootstrap și `state=transition from=FACTORY to=STABLE`.
5. `T05` `fmt_version=2` · `code=E_AB_VERSION`, recovery, fără degradare.
6. `T06` ambele copii valide, `seq` egal · `code=E_AB_SEQ`.
7. `T07` `candidate_slot = default_slot` · `code=E_AB_CORRUPT`, recovery.
8. `T08` `attempts_used = 4` · `code=E_AB_CORRUPT`, recovery.

**Instalare și candidat**
9. `T09` instalare normală în slotul inactiv · `state=CANDIDATE_READY`, slotul activ neatins (digest identic înainte/după).
10. `T10` instalare cu ESP plin · `code=E_AB_NO_SPACE`, zero bytes scriși (hash de disc identic).
11. `T11` instalare cu `security_version` sub floor · `code=E_MANIFEST_ROLLBACK`, zero scrieri.
12. `T12` update întrerupt după scrierea imaginii, înainte de W1 · bootul următor bootează slotul stabil, slotul inactiv rămâne `EMPTY`.
13. `T13` candidat cu digest greșit pe disc · `code=E_AB_SLOT_INVALID`, `attempts_used` rămâne 0.

**Contor și confirmare**
14. `T14` candidat care atinge M1 · bootul următor: `event=confirm match`, apoi `event=promote` și `default_slot` schimbat.
15. `T15` kernel care iese imediat după handoff (test-hook) · `event=confirm absent`, `attempts_used=1`, se reîncearcă.
16. `T16` trei astfel de booturi · la al treilea: `event=exhausted`, `state=ROLLBACK`, slotul stabil bootează.
17. `T17` confirmare cu nonce vechi injectată în NVRAM · `event=stale_nonce`, tratată ca neconfirmare.
18. `T18` confirmare cu `ab_seq` vechi · `event=stale_seq`, tratată ca neconfirmare.
19. `T19` NVRAM read-only la instalare · `code=E_AB_NO_CONFIRM_CHANNEL`, instalarea refuzată, starea neatinsă.
20. `T20` NVRAM devine indisponibil după instalare · candidatul se epuizează, rollback la stabil, fără blocaj.
21. `T21` `attempts_used=3` dar confirmare validă · promovare (T5→T6), nu rollback.
22. `T22` kernel care atinge M1 și apoi panică · promovat; `event=stable_failing` la următorul boot; fără rollback automat.

**Securitate și floor**
23. `T23` rollback cerut către un slot sub floor · `code=E_AB_ROLLBACK_BLOCKED`, recovery, slotul nu bootează.
24. `T24` ambii loci sub floor · `E_AB_ROLLBACK_BLOCKED`, se încearcă `\ARGUS\RECOVERY\` cu `security_version=0`.
25. `T25` floor urcat după promovare · `event=floor raised from=X to=Y trigger=kernel_confirm`, iar un manifest vechi este apoi refuzat cu `E_MANIFEST_ROLLBACK`.
26. `T26` pană între W6 și W7 · `pending_floor` nenul la bootul următor, floor ridicat, `pending_floor` curățat.

**Matricea de pană de curent**

Mecanismul de injecție, două moduri, ambele oneste despre ce dovedesc:

- **Pana reală la graniță de pas:** loaderul scrie numărul pasului pe portul `0xF4` imediat înainte de fiecare scriere; harness-ul QMP vede valoarea și trimite `quit` — oprire dură, fără flush, fără shutdown ACPI. Aceasta este o pană de curent reală la graniță de operație.
- **Ruptura de sector (în mijlocul scrierii):** nu este reproductibilă în QEMU, pentru că nu se poate opri VM-ul la un byte anume al unei scrieri. Se injectează offline: harness-ul, cu VM-ul oprit, scrie primii K bytes ai copiei țintă din noul record și restul din recordul vechi, apoi bootează. Este exact starea de pe mediu pe care o lasă o ruptură reală, iar cititorul nu poate distinge sursa. Marcat `[SIMULAT]`; ruptura reală pe hardware se testează doar pe standul de pană de curent `[HW]`.

| Pas | Ce se scrie | Injecție | Ce trebuie să raporteze bootul următor | Linia serială care dovedește |
|---|---|---|---|---|
| W0 | bootstrap: copia A completă, apoi B | `[SIMULAT]` ruptură la 1536 B în copia A | nicio copie validă, `magic` prezent → recovery, reinițializare disponibilă | `[ARGUS-AB] stage=meta event=corrupt detail="copy A crc fail, copy B absent" code=E_AB_CORRUPT` |
| W0 | idem | pană reală între A și B | copia A validă, boot normal, `seq=1` | `[ARGUS-AB] stage=meta event=loaded seq=1 copy=A detail="copy B absent"` |
| W0-pre | scrierea imaginii în slotul inactiv (înainte de W1) | pană reală oriunde în timpul scrierii | slotul stabil bootează; slotul inactiv rămâne `EMPTY`; nicio schimbare de stare | `[ARGUS-AB] stage=install event=incomplete slot=B detail="metadata unchanged, stable slot A boots"` |
| W1 | commit candidat (slot B `CANDIDATE`, `attempts_used=0`) | `[SIMULAT]` ruptură la 2048 B în copia țintă | se folosește copia anterioară; `state=STABLE`, niciun candidat; slotul stabil bootează | `[ARGUS-AB] stage=meta event=copy_torn copy=B crc_stored=0x00000000 detail="using copy A seq=40"` |
| W1 | idem | pană reală imediat după `Flush`, înainte de read-back | commit-ul poate fi prezent sau absent; ambele sunt corecte, iar starea raportată este consistentă | `[ARGUS-AB] stage=commit event=unverified step=W1 detail="commit not confirmed by read-back; state as read from media"` |
| W2 | încercarea 1: `attempts_used=1`, `boot_nonce=N1`, apoi handoff | `[SIMULAT]` ruptură la 1024 B în copia țintă | `attempts_used=0`, candidatul rămâne `READY` cu 3 încercări; încercarea nu a avut loc | `[ARGUS-AB] stage=attempt event=not_consumed detail="decrement not durable, no handoff occurred"` |
| W2 | idem | pană reală după commit, înainte de handoff | `attempts_used=1`, nicio confirmare → se consumă încercarea 2 | `[ARGUS-AB] stage=attempt event=consumed slot=B attempts_used=1 of=3 nonce=0000000000000001` |
| W3 | încercarea 2: `attempts_used=2` | `[SIMULAT]` ruptură în copia țintă | `attempts_used=1` (se pierde doar ultimul commit), reîncercare | `[ARGUS-AB] stage=meta event=copy_torn copy=A detail="using copy B seq=43 attempts_used=1"` |
| W3 | idem | pană reală după commit, înainte de handoff | `attempts_used=2`, fără confirmare → încercarea 3 | `[ARGUS-AB] stage=attempt event=consumed slot=B attempts_used=2 of=3` |
| W4 | încercarea 3: `attempts_used=3` | pană reală după commit, înainte de handoff | `attempts_used=3`, fără confirmare → rollback, nu a patra încercare | `[ARGUS-AB] stage=rollback event=exhausted slot=B attempts_used=3 target=A` |
| W5 | rollback: candidat `EMPTY`, `state=ROLLBACK` | `[SIMULAT]` ruptură în copia țintă | starea anterioară (`TRYING`, `attempts_used=3`) → rollback-ul se repetă identic; idempotent | `[ARGUS-AB] stage=rollback event=retry detail="previous commit torn, exhausting again"` |
| W5 | idem | pană reală după commit | `state=ROLLBACK`, slotul stabil bootează, așteaptă confirmarea lui | `[ARGUS-AB] stage=state event=transition from=CANDIDATE_TRYING to=ROLLBACK trigger=exhausted` |
| W6 | promovare: slot `STABLE`, `pending_floor` setat, `boot_nonce=0` | `[SIMULAT]` ruptură în copia țintă | confirmarea din NVRAM încă se potrivește cu `boot_nonce` → promovarea se reia | `[ARGUS-AB] stage=promote event=retry detail="confirmation still matches boot_nonce, re-committing"` |
| W6 | idem | pană reală după commit | `state=STABLE`, noul `default_slot`, `pending_floor` nenul | `[ARGUS-AB] stage=promote event=ok from=B to=B security_version=12 pending_floor=12` |
| W7a | floor, copia 1 | pană reală între cele două copii ale FLOOR | floor neschimbat, `pending_floor` încă setat → se ridică din nou | `[ARGUS-AB] stage=floor event=pending retry=1 detail="floor copy 1 written, copy 2 not"` |
| W7b | floor, copia 2 | `[SIMULAT]` ruptură în copia 2 | copia 1 validă → floor ridicat; `pending_floor` se curăță la pasul următor | `[ARGUS-AB] stage=floor event=raised from=11 to=12 trigger=kernel_confirm copy=1` |
| W8 | curățare `pending_floor` | `[SIMULAT]` ruptură în copia țintă | `pending_floor` încă setat → ridicare repetată, fără efect (floor deja ≥), apoi curățare | `[ARGUS-AB] stage=floor event=already_raised floor=12 pending=12 detail="clearing pending"` |
| W8 | idem | pană reală după commit | `pending_floor=0`, boot normal | `[ARGUS-AB] stage=floor event=pending_cleared seq=47` |

Fiecare rând de mai sus este un test separat în `tests/powercut-tests.sh`, cu `quit` declanșat de valoarea de pe portul `0xF4` pentru pana reală, respectiv de o rescriere offline a copiei pentru `[SIMULAT]`. Un rând trece numai dacă **linia serială așteptată apare exact o dată** și bootul ajunge la un kernel sau la ecranul de recovery — nu la un hang.

## 11. Limite declarate

1. **CRC32 nu este autentificare.** Cine scrie pe ESP poate rescrie AB.META. Consecința este limitată la refuz de serviciu și la promovarea unui candidat care trece oricum verificările; MAC-ul cu cheie sigilată în TPM este Faza V.
2. **Ruptura de sector este simulată în QEMU**, nu produsă. Ea dovedește că cititorul tolerează starea de pe mediu, nu că firmware-ul scrie exact așa. Ruptura reală: stand de pană de curent `[HW]`.
3. **`Flush` nu garantează mediul fizic.** Cel mult ultimul commit se pierde; §6.5 dă formularea corectă a garanției de 3 încercări.
4. **Confirmarea dovedește M1, nu un sistem utilizabil.** Până la Faza IV, un kernel care atinge M1 și crapă este promovat.
5. **NVRAM ca singur canal de confirmare în Faza I** este o dependență de firmware. Pe o mașină unde kernelul nu poate scrie NVRAM, update-urile nu pot fi confirmate; loaderul refuză instalarea în loc să pornească un update fără sfârșit.
6. **Metadatele nu sunt protejate împotriva restaurării unei copii vechi** (replay pe disc). Floor-ul blochează coborârea de versiune; numărul de încercări poate fi ocolit astfel — refuz de serviciu.
7. **Nimic din acest document nu este „validat" până când testele din §10 nu rulează.** Conform contractului §13, un mecanism dovedit doar cu simulare se raportează ca „implementat, netestat pe hardware".
