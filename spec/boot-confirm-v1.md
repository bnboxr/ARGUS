# ARGUS — Canalul de confirmare scris de kernel, Faza I

Spec pentru `argus-boot-confirm`. Stare: **ipoteză de lucru a echipei**, transcrisă
din design-ul arhitectului de securitate din 2026-12-06. Nu este ratificată de
proprietar.

Documentul înlocuiește schița de 80 B din `boot-ab-v1.md` §7.3.

## 0. Ce lipsește azi, exact

- `bootloader/src/efi.rs` nu are deloc `RuntimeServices`; zero `GetVariable` /
  `SetVariable` în tot arborele. Kernelul primește `BootInfo.system_table`
  (`bootinfo.rs:412`) și îl tipărește (`kernel/src/main.rs:414`), dar nu-l folosește.
- `main.rs:2376` scrie `next.boot_nonce = next.seq` — nonce-ul **este** seq-ul,
  deci `boot_nonce` și `ab_seq` sunt azi același număr. Iar blocul
  `AbAction::StableBoot` (`main.rs:2423-2437`, T16) pune `boot_nonce = 0` în orice
  boot stabil care avea un nonce nenul, ca pas **W8** și fără nonce nou: un boot
  stabil rămâne fără nonce, deci T9 și `E_AB_STABLE_FAILING` sunt imposibile prin
  construcție.
- Floor-ul urcă din markerul propriu al loaderului: `security.rs:681-709` îl
  ridică din `\ARGUS\CONFIRM`, scris **înainte** de handoff, iar
  `security.rs:612-613` face `effective = max(floor_file, confirm.security_version)`.
  Ambele încalcă §8 direcția 2 din `boot-ab-v1.md` și se scot.
- `BootInfo` (ABI 1) nu are `boot_nonce`, `ab_seq`, `security_version`,
  `slot_generation` — kernelul nu are de unde să le ia, fiindcă nu poate citi ESP-ul.

**Verificare 2026-12-06, contra arborelui:** toate referințele de mai sus sunt
exacte (`efi.rs` fără `RuntimeServices`; `bootinfo.rs:411-412`; `kernel/src/main.rs:414`;
`security.rs:611-613` și `681-709`; `run.sh:77-78`). Transcrierea greșea în două
locuri, corectate aici: descrierea lui T16 de mai sus (scrierea e **condiționată**
și e W8, nu „pe orice boot stabil") și formula nonce-ului din §2 (fără mască, bitul
63 nu putea însemna ce pretinde că înseamnă).

## 1. Canalul

| | |
|---|---|
| Nume | `ArgusBootConfirm` — CHAR16, 16 caractere, fără terminator în `DataSize` |
| GUID | `{6f1d2a4c-9b3e-4f7a-8c21-0d5e7b9a4c11}` |
| Atribute | `NV｜BS｜RT` = `0x00000007`, **identice la fiecare scriere, niciodată schimbate** |
| Mărime | 96 B, mereu aceeași; niciodată ștearsă înainte de scriere |
| Scriitor | **numai kernelul**. Loaderul doar citește. Singura excepție în tot depozitul: sonda de instalare din felia 3b (`E_AB_NO_CONFIRM_CHANNEL`), care nu e pe calea de boot |

### Format v3 (96 B, little-endian)

| Off | Mărime | Câmp | De ce |
|---|---|---|---|
| 0x00 | 8 | `magic` = `"ARGCONF3"` | distinct de `ARGCONF1` (markerul de fișier, retras) și de `ARGCONF2` (schița de 80 B) |
| 0x08 | 2 | `fmt` = 1 | cititorul refuză orice altceva, nu ghicește |
| 0x0A | 2 | `pad` = 0 | |
| 0x0C | 1 | `slot` | 0=A, 1=B; `>1` → corupt |
| 0x0D | 1 | `milestone` | 1 = M1; permite ca M2 (Faza IV) să nu poată promova un candidat M1 |
| 0x0E | 2 | `pad` = 0 | |
| 0x10 | 8 | `boot_nonce` | identitatea *pornirii* |
| 0x18 | 8 | `ab_seq` | identitatea *commit-ului* |
| 0x20 | 8 | `ab_epoch` | **obligatoriu**: T14/T15 resetează epoch; fără el, o confirmare din viața anterioară a mașinii poate supraviețui unui reset de fabrică |
| 0x28 | 8 | `security_version` | din manifestul semnat al slotului |
| 0x30 | 8 | `slot_generation` | leagă de *imagine*, nu doar de versiune |
| 0x38 | 32 | `kernel_digest` | valoarea **semnată** din manifest, ecou — nu recalculată de kernel |
| 0x58 | 4 | `crc32` peste `[0x00, 0x58)` | același `crc32.rs` |
| 0x5C | 4 | `pad` = 0 | |

**Citire:** `DataSize != 96`, magic greșit, `fmt != 1`, pad nenul, `slot > 1`,
`milestone` necunoscut, CRC greșit → **corupt**, tratat ca absent, cu linie
proprie. Nu se ghicește nimic — aceeași regulă ca `AB.META` §2.4.6.

## 2. Nonce și `ab_seq`

**`ab_seq`** = `seq`-ul din `AB.META` la handoff, scris în **același commit** care
precede handoff-ul. Este cheia de ordonare: orice commit ulterior (W5, W6, W7,
W8, W9, W10) îl face vechi. Consumarea unei confirmări nu cere deci nicio scriere
suplimentară: **consumarea este** commit-ul tranziției care schimbă `seq`.

**`boot_nonce`** = 64 biți, nenul, calculat la commit:

```
nonce = ( mix64( (epoch << 32) ^ seq_next ^ rdtsc_la_commit ) & 0x7FFF_FFFF_FFFF_FFFF )
        | (prev_unconfirmed << 63)
dacă nonce == 0: nonce = 1        // invariantul „există un handoff" e bitul de non-zero
```

- unicitatea vine din `seq_next` (unic prin construcție); termenul `rdtsc` există
  pentru un singur motiv: după T15 `epoch` revine la 1, deci un nonce pur
  determinist în `(epoch, seq)` s-ar repeta peste vieți ale mașinii și o
  confirmare veche ar putea potrivi;
- **bit 63 = „pornirea precedentă nu a confirmat"** — contorul de 1 bit de care
  are nevoie `E_AB_STABLE_FAILING` (două eșecuri consecutive) fără schimbare de
  format `AB.META`. **Masca `0x7FFF…` este obligatorie, nu cosmetică:** fără ea,
  bitul 63 al lui `mix64` ar ridica flagul în circa jumătate din porniri fără ca
  vreo pornire să fi eșuat, iar „două eșecuri consecutive" ar deveni zgomot.
  Cei 63 de biți rămași sunt identitatea nonce-ului; bitul 63 nu este entropie,
  este un contor;
- `boot_nonce != 0` este singurul câmp care spune „există un handoff
  necontabilizat". De aceea acceptarea începe mereu cu testul acesta.

**Ce nu este nonce-ul, spus cinstit:** nu e secret și nu e imprevizibil — stă în
clar în `AB.META` la 0x020. `ab_seq` singur ar fi suficient împotriva
replay-ului; `boot_nonce` își câștigă locul prin bitul 63 și prin faptul că două
câmpuri independente trebuie să potrivească. Nu se pretinde entropie: în Faza I
nu există sursă de entropie înainte de handoff.

## 3. Când scrie kernelul, și la ce milestone

Ordinea este obligatorie; fiecare pas are linie serială.

1. `BootInfo` validat: magic, ABI, `abi_size`, checksum, flaguri cunoscute
   (`kernel/src/main.rs:154-209`).
2. `BootInfo.confirm.expected == 1` **și** `confirm.boot_nonce != 0`; altfel
   `[ARGUS-KERNEL] stage=confirm event=skip reason=not_expected` și **niciun**
   `SetVariable`.
3. Kernelul își reconstruiește lista de rezervări din `loader_reserved` +
   `[kernel_phys_start, +kernel_phys_len)` + intervalul `BootInfo` și o tipărește
   (`event=reserved count=N`). Azi kernelul doar afișează lista loaderului.
4. Kernelul își recalculează propriul digest: SHA-256 peste segmentele din
   `BootInfo.segments`, în ordinea program headers, `filesz` octeți fiecare, și îl
   compară cu `BootInfo.confirm.image_sha256` (calculat de loader **după**
   copiere, peste aceiași octeți). Neegal → `event=skip reason=image_digest_mismatch`
   și **niciun** `SetVariable`. Aceasta este singura dovadă reală că rulează
   imaginea pe care loaderul a verificat-o.
5. **M1**, definit onest pentru codul de azi: după 1–4, kernelul tipărește exact

   ```
   [ARGUS-KERNEL] stage=ready milestone=M1 slot=<A|B> security_version=<v> ab_seq=<s> nonce=0x<16 hex>
   ```

   **înainte** de scriere. Nu se pretinde scheduler: nu există thread-uri în
   Faza I și nu se scrie nicăieri că ar exista. Ce dovedește M1: „kernelul a
   pornit, a validat handoff-ul și și-a dovedit propria imagine". Nu „sistemul e
   utilizabil". Când Faza II aduce schedulerul, M devine M2, `milestone` devine 2,
   iar `REQUIRED_MILESTONE` din loader se mută în același commit.
6. `SetVariable(L"ArgusBootConfirm", &GUID, 0x7, 96, &rec)` o singură dată. Succes:
   `event=written slot=… security_version=… ab_seq=… nonce=0x… milestone=1 bytes=96 status=0x0`.
   `EFI_INVALID_PARAMETER` (variabilă preexistentă cu atribute/mărime diferite):
   **o** ștergere (`DataSize=0`, aceleași atribute) + **o** rescriere,
   `event=rewritten_after_delete`. Orice altă eroare: `event=failed status=0x…`,
   fără reîncercare, fără buclă.
7. Abia după aceea kernelul continuă (azi: `hlt`).

**Constrângere pentru Faza II, de notat acum:** kernelul rulează pe harta
identitate și **nu** cheamă `SetVirtualAddressMap`. Când apare memoria virtuală,
fie o cheamă înainte de prima folosire a `RuntimeServices`, fie ține regiunea
runtime identitate-mapată; altfel `SetVariable` fault-ează.

## 4. Ce face loaderul, în ordinea asta

După citirea `AB.META` (§2.4 din `boot-ab-v1.md`) și **înainte** de verificarea slotului:

| Caz | Linie | Efect |
|---|---|---|
| `AB.META` `E_AB_CORRUPT`/`VERSION`/`SEQ` | — | variabila **nu se citește**; RECOVERY fără commit (T12) |
| `EFI_NOT_FOUND` | `[ARGUS-AB] stage=confirm event=absent` | neconfirmat |
| altă eroare de firmware | `event=unreadable status=0x…` | neconfirmat; distinct de „kernelul n-a scris", ca diagnosticul să nu mintă |
| mărime/magic/fmt/pad/CRC/milestone greșit | `event=corrupt detail="…" code=E_CONFIRM_CORRUPT` | neconfirmat |
| `m.boot_nonce == 0` | `event=no_boot_pending variable_nonce=0x…` | rămasă de la o viață anterioară; nu se atinge, nu se acceptă |
| altfel | cele opt teste de mai jos | |

### Cele opt teste, în ordine, toate obligatorii

Fiecare cu linia ei (`variable=… expected=…`).

1. `slot == m.boot_slot()` → altfel `event=other_slot`. O confirmare pentru alt
   slot nu se acceptă pentru slotul curent și nu se aplică nici slotului din ea,
   pentru că acel slot nu e cel predat; bootul continuă pe slotul stării, nu pe
   cel din variabilă — altfel variabila ar fi o cale de alegere a slotului, în
   afara mașinii de stări.
2. `ab_epoch == m.epoch` → altfel `event=stale_epoch`
3. `ab_seq == m.seq` → altfel `event=stale_seq` — **replay**: o confirmare veche
   nu potrivește niciodată, fiindcă orice commit a schimbat `seq`
4. `boot_nonce == m.boot_nonce` → altfel `event=stale_nonce`
5. `security_version == m.slots[slot].security_version` → altfel `event=version_mismatch`
6. `slot_generation == m.slots[slot].slot_generation` → altfel `event=generation_mismatch`
7. după `enforce_manifest`: `kernel_digest == manifest.kernel_digest` → altfel `event=digest_mismatch`
8. `milestone == REQUIRED_MILESTONE (=1)` → altfel `event=milestone_mismatch`

Toate trec → `[ARGUS-AB] stage=confirm event=match slot=… ab_seq=… nonce=0x… decision=T5|T9|T16`.

**Regula de replay, integral:** loaderul nu șterge niciodată variabila.
Acceptarea este urmată *întotdeauna* de un commit (W6, W9, W10) care schimbă
`seq` și/sau pune `boot_nonce=0`, deci confirmarea devine instantaneu veche. O
pană între acceptare și commit lasă aceeași confirmare validă pentru același
`(epoch, seq, nonce, slot)`; următorul boot o re-acceptă și reface **aceeași**
tranziție: idempotent, nu un al doilea eveniment. Ștergerea ar fi strict mai rea
— ar pierde confirmarea la pană și ar produce un rollback fals.

## 5. Tranzițiile, cu canalul legat

| # | Când | Commit | Ce se scrie |
|---|---|---|---|
| T4 | candidat selectat | W2/W3/W4 | `attempts_used+1`, **nonce nou**, `ab_seq = seq nou` |
| T5→T6 | `event=match`, stare TRYING | W6 | slot candidat `STABLE`, `default_slot`=el, `last_good_slot`=el, `candidate_slot=0xFF`, `attempts_used=0`, `boot_nonce=0`, `pending_floor=security_version` |
| — | după W6 | W7 | fișierul `FLOOR`, două copii, markere W7a/W7b |
| — | după W7 | W8 | `pending_floor=0` **și** nonce nou pentru handoff (un singur commit: dacă e rupt, rămâne starea de dinainte, care se reia idempotent) |
| T7 | fără potrivire, `attempts_used<3` | W3/W4 | ca T4 |
| T8 | fără potrivire, `attempts_used=3` | W5 | candidat `EMPTY`, `candidate_slot=0xFF`, `attempts_used=0`, `state=ROLLBACK`, **nonce nou** pentru bootul de rollback |
| T9 | ROLLBACK + `event=match` pe slotul stabil | commit | `state=STABLE`, `last_good_slot`=slotul stabil, `boot_nonce=0`, `pending_floor=security_version` dacă e peste floor, apoi W7/W8 |
| T16 | STABLE, fără candidat | **W9** | `seq+1`, nonce nou, restul neschimbat; bitul 63 = „precedenta nu a confirmat" dacă nu a fost `event=match` |

**W9 este nou** și e scrierea cea mai frecventă din sistem: un commit de 4096 B
la fiecare pornire. Costul se declară: o pană poate pierde exact acel commit, iar
un loader care moare între W9 și handoff lasă un nonce neconsumat, care se vede
la bootul următor ca o singură neconfirmare — de aceea `E_AB_STABLE_FAILING` cere
**două** consecutive și de aceea bitul 63 e suficient.

Dacă W9 eșuează (ESP read-only sau plin): bootul **continuă** — nu se refuză o
imagine verificată pentru un metadat scris eșuat —, `confirm.expected=0` în
`BootInfo`, `event=nonce_not_armed code=E_AB_WRITE`; kernelul nu scrie nimic;
bootul următor vede nonce vechi fără potrivire → o neconfirmare, numărată cinstit.

**Floor-ul:** `pending_floor` este jurnalul unui fapt care s-a întâmplat deja (un
kernel a scris confirmarea), nu o predicție — de aceea are voie să existe în
`AB.META` scris de loader. Floor-ul efectiv = `max(floor_file, pending_floor)`,
iar `security_version` confirmată intră în calcul **numai** prin `pending_floor`,
scris în commit-ul tranziției. `\ARGUS\CONFIRM` iese complet din calea de boot.

## 6. Recovery: T12–T15

| # | De la → la | Trigger | Efect pe disc |
|---|---|---|---|
| T12 | STABLE → RECOVERY | niciun slot bootabil (`E_AB_NO_BOOTABLE_SLOT`); floor blochează toate sloturile (`E_AB_ROLLBACK_BLOCKED`); `E_AB_CORRUPT`; `E_AB_VERSION`; `E_AB_SEQ` | dacă `AB.META` e **citibil** (primele două): **W10** = `state=RECOVERY`, `flags bit0`, `boot_nonce=0`, `attempts_used=0`, `candidate_slot=0xFF`, intrarea candidat `EMPTY`, `default_slot` și `pending_floor` neatinse, `seq+1`. Dacă e **necitibil**: **niciun commit** — nu există copie validă pe care să construiești; metadatele rămân exact cum au fost găsite, pentru unealta de recovery |
| T13 | orice → RECOVERY | orice refuz §9 fără tranziție proprie (`E_AB_WRITE`, `E_AB_NO_CONFIRM_CHANNEL`, `E_FLOOR_CORRUPT`, config respins pe ambele sloturi) | aceeași regulă W10-dacă-e-citibil |
| T14 | RECOVERY → STABLE | operatorul cere reinițializarea, un slot trece verificarea | W8-bootstrap: `epoch = old_epoch+1` dacă epoch-ul e citibil, altfel 1 cu `event=epoch epoch_unknown=1`; `seq=1`, `state=STABLE`, `default_slot=last_good_slot`=slotul verificat, intrarea lui `filled(STABLE, security_version, slot_generation, manifest_version, kernel_digest)` din manifest, cealaltă `EMPTY`, `attempts_used=0`, `candidate_slot=0xFF`, `pending_floor=0`, `flags=0`, **nonce de handoff în același record** (o singură scriere; dacă e ruptă, ambele copii sunt invalide → `E_AB_CORRUPT` → tot în RECOVERY) |
| T15 | RECOVERY → FACTORY | reset de fabrică cerut explicit | W8: 4096 zerouri în copia A, apoi 4096 în copia B (fiecare cu markerul ei), apoi bootstrap ca la T14 cu `epoch = max(old_epoch+1, 1)` citit înainte de zeruire, `flags=0`, `pending_floor=0`. O pană în timpul zeruirii → `E_AB_CORRUPT` → RECOVERY, adică exact de unde am plecat |

Trei lucruri care trebuie spuse, nu presupuse:

1. **Variabila nu se șterge la RECOVERY.** W10 pune `boot_nonce=0`, iar acceptarea
   cere `boot_nonce != 0`: orice confirmare rămasă devine inoperantă prin
   construcție, fără o scriere suplimentară. La T14/T15, `ab_epoch` schimbat face la fel.
2. **T14 nu coboară floor-ul.** Verifică `security_version(slot) >= floor_file`
   înainte de selecție; dacă nu trece, refuză `E_AB_ROLLBACK_BLOCKED`, zero
   scrieri, înapoi pe ecranul de recovery.
3. **T15 nu este o ieșire anti-rollback.** Nu atinge fișierul `FLOOR`. Dacă floor-ul
   blochează singura imagine, ieșirile sunt K5 `op=SET_FLOOR` sau autorizarea K1 de
   downgrade — decizia proprietarului din 2026-12-06
   (`spec/DECISION-anti-rollback-escape.md`). „Reset la fabrică" nu trebuie să fie
   o ocolire de floor. `FLAG_FACTORY_DEFAULTS` rămâne **nesetat**: nu-l consumă
   niciun cod, iar un flag pe care codul nu-l onorează este o afirmație pe care
   codul nu o poate ține.

Autorizarea K1 rămâne un artefact separat, cu propriul nonce consumat o singură
dată — un al doilea record NVRAM. T12/T14 nu trebuie să fie o cale de a ajunge la
un downgrade fără ea.

## 7. Ce trebuie schimbat în cod

1. **`security/src/confirm.rs` (nou):** GUID, nume, atribute, codec 96 B, funcția
   de potrivire (cele opt teste) cu cod de motiv, teste unitare. O singură
   definiție, folosită de loader **și** de kernel — ca `abmeta.rs`.
2. **`bootloader/src/efi.rs`:** `RuntimeServices` (`GetVariable` @0x48,
   `SetVariable` @0x58 de la baza structurii, header de 24 B) + `EFI_VARIABLE_*`.
   Loaderul folosește doar `GetVariable`.
3. **`shared/src/bootinfo.rs`:** `ABI_VERSION = 2`; la coadă,
   `confirm: BootConfirm { fmt, expected, slot, pad, boot_nonce, ab_seq, ab_epoch,
   security_version, slot_generation, kernel_digest[32], image_sha256[32] }`.
   `BOOTINFO.md` se actualizează în același commit. Fără asta kernelul nu are ce ecoua.
4. **`bootloader/src/main.rs`:** citirea și potrivirea variabilei înainte de
   verificarea slotului; W9 la fiecare handoff; W10; `pending_floor` scris în
   commit-ul tranziției; `BootInfo.confirm` umplut; `AbAction::StableBoot` nu mai
   pune nonce 0.
5. **`bootloader/src/security.rs`:** se scot ridicarea floor-ului din
   `commit_boot_state` (liniile 681-709) și `effective = max(floor, confirm.security_version)`
   (612-613); `ConfirmRecord` / `\ARGUS\CONFIRM` ies din calea de boot.
6. **`kernel/src/main.rs`:** lista proprie de rezervări, re-hash-ul imaginii,
   linia M1, scrierea cu tratarea erorilor de mai sus.
7. **Teste:** `tests/confirm-tests.sh` are nevoie de **un varstore persistent
   între cele două booturi** — azi `run.sh:77-78` copiază `OVMF_VARS` la fiecare
   rulare, deci NVRAM-ul se pierde între booturi și canalul nu poate fi dovedit.
   Rânduri: C01 atinge M1 → `event=match` + promovare; C02 kernel mort înainte de
   M (hook) → `event=absent`, `attempts_used=1`; C03 nonce vechi injectat; C04
   `ab_seq` vechi; C05 alt slot; C06 epoch după T14; C07 CRC stricat; C08
   `milestone=2`; C09 pflash `unit=1,readonly=on` → `event=failed` în kernel,
   rollback după 3; C10 replay cu pană între acceptare și W6 → promovare
   idempotentă, fără a doua promovare.

## 8. Ce canalul **nu** dovedește

- Dovedește „cod care a atins M1 în pornirea asta a scris recordul". **Nu**
  dovedește că scriitorul e kernelul nostru: NVRAM e scriibil la runtime de orice
  cod ring-0, iar recordul e CRC32, nu MAC. Un falsificator poate promova un
  candidat care crapă la fiecare boot — refuz de serviciu, niciodată ocolire de
  semnătură sau de floor, fiindcă slotul tot trebuie să treacă manifest + digest
  + floor ca să fie selectat.
- Nu dovedește un sistem utilizabil: M1, nu „sesiune pornită".
- Atomicitatea `SetVariable` este o proprietate a firmware-ului, nu o garanție
  UEFI. O pană în timpul scrierii poate, pe unele firmware-uri, corupe tot
  varstore-ul; pe o mașină cu Secure Boot asta poate pierde `db`. Singura
  mitigare onestă: o singură scriere de 96 B pe boot, aceleași atribute și mărime
  mereu, niciodată ștergere-înainte-de-scriere. Riscul se declară, nu se ascunde.
- Floor-ul rămâne un fișier pe ESP (`security/src/floor.rs`). Canalul schimbă
  **cine are voie să ridice** floor-ul, nu **cine îl poate coborî**: un atacator cu
  acces la disc îl coboară indiferent de confirmare. Câștigul real vine în Faza V,
  când pragul se mută în TPM NV.

## 9. Corecții necesare în spec-urile existente

*(1–3 aplicate în `boot-ab-v1.md` la 2026-12-06; 4 rămâne o alegere deschisă, de luat înainte de implementare.)*

1. `boot-ab-v1.md` §7.3: schița de 80 B se înlocuiește cu v3 de 96 B (epoch +
   generation + milestone). `kernel_digest` „recalculat de kernel peste propria
   imagine" **nu este implementabil** — kernelul nu vede niciodată fișierul ELF; se
   separă în `kernel_digest` (valoare semnată, ecou) + `image_sha256` în `BootInfo`
   (recalculat). **Aplicat.**
2. `boot-ab-v1.md` §5 T16: „doar `boot_nonce` nou și curățat" se contrazice și,
   implementat ca `boot_nonce=0`, face T9 și `E_AB_STABLE_FAILING` imposibile.
   Formularea corectă: nonce **nou** la fiecare handoff, niciodată 0 cât timp
   există un handoff necontabilizat. **Aplicat.**
3. `boot-ab-v1.md` §8 direcția 2 devine singura cale de ridicare a floor-ului: se
   retrage explicit markerul pre-handoff al loaderului — în cod, nu doar în text.
   **Aplicat** (direcția 1 primește totodată excepția K1 din
   `DECISION-anti-rollback-escape.md`, iar `boot-trust-model-v1.md` §4 e pus în
   acord cu ambele).
4. Bitul 63 din nonce ca „precedenta nu a confirmat" este o alegere `[ALES]` a
   arhitectului, ca să nu fie nevoie de schimbare de format `AB.META`. Alternativa
   — un octet `stable_failures` în pad-ul de la 0x02D — cere `fmt_version = 2` și
   trimite orice `AB.META` existent în `E_AB_VERSION` → RECOVERY. Recomandarea
   arhitectului: bitul 63. Dacă echipa preferă un câmp explicit, decizia se ia
   **înainte** de implementare, nu după.
