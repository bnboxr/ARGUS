# ARGUS — Revocarea cheilor de boot, Faza I, felia 2

Author: security architect · 2026-12-06 · specificație, fără cod.
Status: **ipoteză de lucru a echipei**, nu ratificată de proprietar.
Extinde `boot-trust-model-v1.md` §5, care numește `KEYREV.MF` într-o singură frază și trimite aici pentru tabelul de autoritate, și se sprijină pe `boot-ab-v1.md` §8 (floor-ul urcă numai pe confirmare scrisă de kernel) și pe `DECISION-anti-rollback-escape.md`. Nu repetă ce este acolo. Revizuit 2026-12-08 și verificat în arbore la `5e3b239`; corecțiile față de textul din 2026-12-06 sunt marcate în loc.

Revizuit 2026-12-20: deciziile proprietarului din §13 sunt închise, iar punctele 1–8 din §12 sunt implementate pe branch-ul `key-revocation`.

## 0. Ce este derivat, ce este ales, ce nu acoperă

**Derivat, obligatoriu:** contractul §3 cere „administrarea cheilor publice de încredere" și §10 cere testul „revocarea cheilor"; decizia proprietarului din 2026-11-08 (varianta C) fixează proprietarii K1/K2/K3 (utilizatorul) și K5 (ARGUS, ștergibilă de proprietar); `boot-trust-model-v1.md` §5 fixează deja numele fișierului și ideea de `key_id` + `effective security_version`; §3 al aceluiași document interzice legarea de mașină în Faza I.

**Ales de mine, marcat `[ALES]`:** formatul binar al listei; două copii de 4096 B; regula „fail-open" la listă invalidă; faptul că activarea e guvernată de floor-ul confirmat, nu de o dată; cine are voie să semneze ce; refuzul intrărilor K2 în v1; faptul că loaderul nu scrie niciodată lista.

**Neacoperit intenționat:** TPM NV (Faza V, singura locație în care revocarea devine anti-replay), înrolarea din firmware (db, în afara codului nostru), recovery media (felia 3b), interfața Boot Manager pentru revocare.

## 1. Starea de azi, verificată în arbore

| Fapt | Unde |
|---|---|
| Identitatea unei chei este deja definită: `key_id` = primii 16 octeți din SHA-256 peste modulusul big-endian de 256 B | `security/src/rsa.rs:36` (`PublicKey::key_id`) |
| Loaderul are **exact o** cheie publică compilată, derivată din ea, și este cheia de test (jumătatea privată e în depozit) | `bootloader/src/security.rs:101` (`MANIFEST_KEY`), `bootloader/src/test_key.rs` |
| Manifestul poartă un singur `key_id` — al semnatarului K3. Nu există `key_id` pentru K2 nicăieri | `security/src/manifest.rs:28` |
| `E_KEY_REVOKED` nu este produs de niciun cod: zero apariții ale lui `REVOKED` în `*.rs` | verificat 2026-12-08 |
| Nu există cod de revocare, nu există cheie K1 sau K5 compilată, nu există constantă de cale pentru `\ARGUS\RECOVERY\` | verificat 2026-12-08 |
| Ordinea pe calea de boot: `enforce_manifest` → `enforce_rollback` (citește floor-ul) → citirea și verificarea kernelului | `bootloader/src/security.rs:346`, `:527`; apelurile în `bootloader/src/main.rs:2398`, `:2403` |
| Markerul pre-handoff `\ARGUS\CONFIRM` **a ieșit din calea de boot**; floor-ul se ridică numai din `AB.META.pending_floor`, iar `commit_boot_state` nu mai ridică nimic | `bootloader/src/security.rs:83`, `:525`, `:626-636` (verificat la `6bd2150`) |
| Promovarea (T5/T6) și ieșirea din ROLLBACK (T9) sunt în build-ul de produs, nu doar în teste | `9fe026e` |

Consecința directă: **în Faza I, setul de chei de încredere este o constantă de compilare.** O listă de revocare citită de la runtime nu poate *lărgi* acel set — nu poate înrola o cheie — și nu trebuie să pretindă că o face. Poate doar să îl *îngusteze*.

## 2. Identitatea celor patru chei

| Cheie | Rol | Cine o deține | Unde e verificată azi | `key_id` |
|---|---|---|---|---|
| **K1** | cheia `db`, semnează `BOOTX64.EFI`; autoritatea de la care coboară totul | proprietarul | firmware, nu noi (`boot-trust-model-v1.md` L2) | SHA-256(modulus), primii 16 B — **necompilat azi** |
| **K2** | semnătură detașată a kernelului, consultativă | proprietarul | **nicăieri** — nu există verificator, nu există artefact | **nu există** — vezi §9.1 |
| **K3** | manifestul `ARGUS.MF` | proprietarul | loaderul | compilat (azi: cheia de test) |
| **K5** | `\ARGUS\RECOVERY\`, `op=SET_FLOOR` | ARGUS, ștergibilă de proprietar | nicăieri — nu există imagine de recovery | necompilat |

**Regula de identitate, unică pentru toate patru:** `key_id` = primii 16 octeți din SHA-256 peste modulus, exact funcția care există deja. Nu se inventează un al doilea sistem de nume, nu se atribuie id-uri de mână, nu se hash-uiește certificatul DER (s-ar schimba la fiecare re-semnare a aceluiași modulus).

**Rolul nu face parte din identitate.** Aceeași cheie folosită în două roluri are același `key_id`. De aceea o intrare de revocare poartă și `role`, dar **potrivirea se face pe `key_id`, iar `role` se validează** — altfel revocarea unui rol ar rata cheia folosită în celălalt rol.

**K1, în particular:** `key_id` se calculează peste modulus, nu peste certificatul din `db`. Când constanta K1 intră în build, un KAT în `tests/crypto-kat.sh` compară modulusul compilat cu `subjectPublicKeyInfo` din certificatul proprietarului — la fel cum `crypto-kat.sh` verifică azi (§4) că `TEST_MANIFEST_KEY_ID` din `bootloader/src/test_key.rs` este `key_id`-ul cheii de pe disc (`keys/test/manifest-key.pem`). KAT-ul existent compară id-ul, nu modulusul; pentru K1 comparația trebuie făcută pe modulus, fiindcă un id potrivit nu dovedește cu ce octeți s-a semnat. Fără KAT, o cheie K1 greșită compilată ar face ca autorizarea de downgrade și revocarea K3 să nu funcționeze niciodată, în tăcere.

## 3. Cine poate revoca pe cine

Regula, într-o frază: **autoritatea curge strict în jos, iar o cheie nu se poate revoca pe sine.**

| Semnatar ↓ / țintă → | K1 | K2 | K3 | K5 |
|---|---|---|---|---|
| **K1** | interzis | rezervat — refuzat în v1 | **permis** | **permis** |
| **K3** | interzis | rezervat — refuzat în v1 | interzis (self) | **permis** |
| **K5** | interzis | interzis | interzis | interzis |

Trei decizii, fiecare cu motivul ei:

- **K1 nu este revocabilă de nimeni din ARGUS.** Nu există intrare validă cu `role=1`; un fișier care conține una este invalid în întregime. Revocarea lui K1 este o operație în setup-ul firmware-ului (`db`), a proprietarului, în afara codului nostru. A promite altceva ar fi o afirmație pe care codul nu o poate ține.
- **K5 nu semnează niciodată o revocare.** K5 este cheia ARGUS; dacă ar putea revoca K3, ARGUS ar putea închide cheile proprietarului. Decizia C spune invers: utilizatorul deține K1–K3, ARGUS doar K5, iar K5 e ștergibilă de proprietar. Deci K3 (a proprietarului) poate revoca K5, și invers nu.
- **K2 nu poate fi țintă în v1** fiindcă nimic nu verifică o semnătură K2. O intrare pe care niciun cod nu o evaluează este exact genul de afirmație pe care proiectul a refuzat-o la `FLAG_FACTORY_DEFAULTS` (`boot-confirm-v1.md` §6.3). Rolul 2 rămâne rezervat în format și este refuzat de loader și de unealta de semnare până în ziua în care există un verificator K2.

**Etapizare onestă:** azi loaderul are doar K3 compilat, deci singura revocare funcțională este **K5 semnată cu K3**. Revocarea lui K3 de către K1 apare în același commit cu constanta K1 cerută de `DECISION-anti-rollback-escape.md` — același cost, aceeași verificare, niciun format nou.

## 4. Fișierul `\ARGUS\KEYREV.MF`

### 4.1 Unde stă și de ce

`\ARGUS\KEYREV.MF`, pe ESP (FAT32), **fișier prealocat de 8192 B, niciodată redimensionat**, două copii de 4096 B la offset 0 și 4096. Fiecare copie conține un înregistrări complet, **semnat independent**.

- **De ce ESP:** același motiv ca `AB.META` și `FLOOR` (`boot-ab-v1.md` §1) — este singurul mediu pe care loaderul îl citește fără driver de bloc propriu. O revocare trebuie citită înainte de a executa un byte de kernel, deci nu poate sta într-o partiție brută până în Faza III.
- **De ce nu NVRAM:** variabilele firmware pot fi șterse din setup sau la un reset de NVRAM, au limite de mărime și comportament de scriere diferit între vendori. NVRAM-ul rămâne folosit **doar** pentru confirmarea scrisă de kernel (`boot-confirm-v1.md` §1).
- **De ce două copii, când semnătura dă deja autenticitatea:** o scriere ruptă produce o copie cu semnătură invalidă. Cu o singură copie, o pană în timpul instalării ar șterge *toate* revocările fără ca nimeni să observe altceva decât o linie de jurnal. Cu două copii, cea veche rămâne validă și completă. Costul e de 4 KiB și o scriere; câștigul e că instalarea unei revocări are aceeași proprietate de atomicitate ca `AB.META` §4.
- **Cine scrie:** numai unealta de instalare / build, offline sau din recovery media. **Loaderul nu scrie niciodată acest fișier, iar kernelul nu îl vede deloc.** Un verificator care își mută singur fișierul de politică este un punct unic de compromitere; regula e aceeași care interzice loaderului să înroleze chei în `db`.

### 4.2 Format v1, little-endian, 740 B

Antet, 64 B:

| Off | Mărime | Câmp | Semnificație |
|---|---|---|---|
| 0x000 | 8 | `magic` | `"ARGUSKR\0"` |
| 0x008 | 4 | `fmt_version` | 1. Cititorul nu ghicește nicio altă valoare. |
| 0x00C | 4 | `flags` | 0; biți necunoscuți → invalid |
| 0x010 | 8 | `rev_seq` | crește strict la fiecare listă emisă; ordonează copiile între ele |
| 0x018 | 8 | `issued_counter` | același sens ca în manifest |
| 0x020 | 1 | `entry_count` | 0..=8; `>8` → invalid |
| 0x021 | 1 | `signer_role` | 1 = K1, 3 = K3; **ecou pentru jurnal** |
| 0x022 | 2 | `pad` | 0 |
| 0x024 | 16 | `signer_key_id` | cheia compilată care trebuie să verifice fișierul |
| 0x034 | 12 | `pad` | 0 |

Intrări: 8 × 48 B, la 0x040 (sfârșit 0x1C0):

| Off | Mărime | Câmp | Semnificație |
|---|---|---|---|
| +0x00 | 1 | `role` | 3 = K3, 4 = K5; 1 și 2 → invalid în v1 |
| +0x01 | 1 | `action` | 1 = REVOKE; orice altceva → invalid |
| +0x02 | 6 | `pad` | 0 |
| +0x08 | 16 | `key_id` | cheia revocată |
| +0x18 | 8 | `effective_security_version` | §5: intrarea mușcă din momentul în care floor-ul atinge valoarea asta |
| +0x20 | 16 | `replacement_key_id` | informativ; poate fi zero; nu se verifică existența lui |

Coadă:

| Off | Mărime | Câmp |
|---|---|---|
| 0x1C0 | 32 | `payload_digest` = SHA-256 peste `[0x000, 0x1C0)` |
| 0x1E0 | 2 | `sig_alg` = 1 (RSA-2048 PKCS#1 v1.5 / SHA-256) |
| 0x1E2 | 2 | `sig_len` = 256 |
| 0x1E4 | 256 | `signature` peste SHA-256(`payload_digest`) |

Total 0x2E4 = 740 B. Restul fiecărei copii de 4096 B este zero și nu este acoperit.

Semnătura refolosește **exact** verifierul existent, cu aceeași schemă în două niveluri ca manifestul (`security/src/manifest.rs`): `payload_digest` prinde coruperea ieftin, semnătura prinde falsificarea. Niciun algoritm nou, nicio cale `no_std` nouă.

### 4.3 Reguli de citire și validare

Se citesc ambele copii. O copie este **validă** dacă trec toate, în ordinea asta:

1. mărimea citită ≥ 740 B și `magic` corect;
2. `fmt_version` = 1, `flags` = 0, `pad`-urile zero;
3. `entry_count` ≤ 8, iar octeții dincolo de `entry_count` sunt zero;
4. fiecare intrare: `action` = 1, `role` ∈ {3, 4}, `key_id ≠ signer_key_id` (fără auto-revocare), fără `key_id` duplicat, `replacement_key_id ≠ key_id`;
5. `signer_key_id` se rezolvă într-o cheie compilată, iar `signer_role` corespunde rolului ei real;
6. combinația (semnatar, țintă) este permisă de tabelul din §3;
7. `payload_digest` corespunde;
8. semnătura este validă.

Apoi: dacă ambele copii sunt valide, câștigă cea cu `rev_seq` mai mare; dacă doar una, se folosește aceea; dacă niciuna, vezi §4.4.

**Nicio aplicare parțială.** O listă cu o singură intrare invalidă este invalidă în întregime. O politică pe jumătate aplicată este o politică pe care nimeni nu a semnat-o.

### 4.4 Ce face loaderul când lista lipsește sau e invalidă — și de ce așa

| Situație | Linie serială | Efect |
|---|---|---|
| fișier absent | `stage=keyrev event=absent entries=0` | boot normal; nimic revocat |
| `entry_count=0`, semnătură validă | `event=read rev_seq=N entries=0` | boot normal; „nu e revocat nimic", afirmat explicit |
| o copie validă, una ruptă | `event=copy_torn copy=B kept=A rev_seq=N` | se folosește cea validă |
| ambele invalide (semnătură, format, signer necunoscut, reguli §4.3) | `event=invalid code=E_KEYREV_INVALID detail="…"` **și** `event=not_applied entries=0` | **boot normal, fără revocări** |

`[ALES]` **Fail-open, deliberat.** O listă invalidă nu oprește bootul. Motivul nu este comoditatea, este că alternativa e mai rea: dacă un fișier corupt ar opri bootul, atunci „șterge sau strică `KEYREV.MF`" devine un buton de brick pentru oricine are acces la disc — iar acela este exact adversarul împotriva căruia fișierul nu poate apăra nimic (§8). Fail-closed ar adăuga un mod de pană fără să adauge o garanție. Prețul se declară: **o listă invalidă înseamnă revocări pierdute, nu revocări aplicate.** De aceea linia `event=not_applied` este obligatorie și separată: nimeni nu trebuie să poată citi „invalid" ca „refuzat".

Aceeași regulă pentru un format viitor: un loader vechi care vede `fmt_version=2` tratează lista ca invalidă și bootează. De aceea o schimbare de format se instalează **după** loaderul care o citește, niciodată înainte.

## 5. Când devine activă o intrare

**Regula, singura:** o intrare este **activă** dacă

```
effective_floor = max(floor_file, AB.META.pending_floor)
effective_floor >= entry.effective_security_version
```

Nu există un al doilea criteriu. Nu timp, nu RTC, nu prezență fizică, nu un comutator de configurare. Consecvent cu `boot-trust-model-v1.md` §2: loaderul nu are o sursă de timp în care să aibă încredere, deci o revocare cu dată de expirare ar fi o revocare ocolibilă prin simpla schimbare a ceasului.

**De ce legat de floor, și nu imediat:** o revocare aplicată imediat ce e instalată ar putea opri bootul slotului care rulează chiar acum, semnat cu cheia tocmai revocată, înainte să existe o imagine semnată cu cheia nouă. Ordinea care nu brick-ează este: imagine nouă → boot → confirmare de kernel → floor urcă → **abia acum** revocarea vechii chei devine activă. Până atunci intrarea e `pending` și nu mușcă.

**De ce asta este și onest, și suficient:** floor-ul urcă numai pe o confirmare scrisă de kernel (`boot-ab-v1.md` §8, direcția 2; `boot-confirm-v1.md` §5). Deci o revocare nu poate fi activată de loader pe propria-i răspundere. Ce urmează din asta se declară: **o revocare nu poate opri ce s-a întâmplat înainte de activare** — dacă o cheie K3 scursă semnează o versiune mai mare decât floor-ul înainte ca intrarea să devină activă, acea imagine trece. Revocarea oprește utilizarea *viitoare*, nu trecutul.

**Ce anume dovedește floor-ul — și de ce revocarea moștenește limita lui (revizuit 2026-12-08).** Regula „floor-ul urcă numai pe o confirmare scrisă de kernel" este acum adevărată în cod, nu doar în text: markerul pre-handoff `\ARGUS\CONFIRM` a ieșit din calea de boot (`security.rs:83`, `:525`), `commit_boot_state` nu mai ridică nimic (`security.rs:626-636`, verificat la `6bd2150`), iar promovarea T5/T6/T9 este în build-ul de produs (`9fe026e`). **Dar „confirmat de kernel" înseamnă, în Faza I, „un record din NVRAM se potrivește cu opt câmpuri"**, iar toate cele opt se citesc din `AB.META` (nesemnat, doar CRC32) sau din manifestul public: `slot`, `ab_epoch`, `ab_seq`, `boot_nonce`, `security_version`, `slot_generation`, `kernel_digest`, `milestone` (`security/src/confirm.rs:320-346`). Cine poate scrie pe ESP poate rescrie `AB.META` ca să se potrivească cu o confirmare veche — deci poate produce o promovare, și deci o ridicare de floor, **fără ca vreun kernel să fi pornit**. Un audit separat (`8fb7870d`) a găsit exact asta. Consecințele pentru revocare, ambele declarate:

- **poate fi activată fără un boot real** — un atacator cu acces la ESP poate ridica floor-ul la `security_version`-ul unui manifest semnat aflat deja pe disc și poate activa astfel o intrare `pending`, refuzând slotul curent înainte să existe o imagine semnată cu cheia nouă: exact brick-ul pe care regula de mai sus pretinde că îl evită;
- **poate fi ținută inactivă** — același atacator poate ține floor-ul jos (§9.2).

Deci revocarea moștenește limita floor-ului și nu o poate repara. Floor-ul devine o dovadă despre *cine a scris ultima dată*, nu despre *ce a rulat*, abia în Faza V, când pragul se mută în TPM NV. Până atunci nicio afirmație din acest document nu se sprijină pe „un kernel a confirmat" ca pe o garanție.

## 6. Ce face loaderul când o cheie este revocată

Ordinea pe calea de boot devine:

```
AB.META → (per slot) enforce_manifest → enforce_rollback (citește floor-ul)
        → enforce_keyrev (NOU) → citirea kernelului + digest → handoff
```

`enforce_keyrev` stă **după** verificarea semnăturii și **înainte** de citirea octeților kernelului. Costul de a verifica semnătura unui manifest semnat cu o cheie revocată (un RSA irosit) este acceptat deliberat, ca să nu se reordoneze refuzurile existente: ordinea codurilor din `tests/manifest-tests.sh` rămâne neschimbată.

| Caz | Linie serială | Efect |
|---|---|---|
| intrare activă, `key_id` = cheia care a semnat manifestul slotului | `stage=keyrev result=REFUSED code=E_KEY_REVOKED slot=A key_id=… effective=… floor=…` | slotul e refuzat, **fără** citirea kernelului; se încearcă slotul următor |
| nicio intrare activă pentru cheia slotului | `stage=keyrev event=ok slot=A key_id=…` | boot continuă |
| intrare cu `effective > floor` | `stage=keyrev event=entry role=K3 key_id=… effective=12 floor=11 state=pending` | inertă |
| intrare activă pentru K5, pe calea de recovery | `result=REFUSED code=E_KEY_REVOKED path=recovery` | recovery indisponibil; rămâne autorizarea K1 |
| toate sloturile refuzate | `E_KEY_REVOKED` per slot, apoi T13 (`boot-ab-v1.md` §5) | RECOVERY, cu codul de motiv păstrat |
| intrare `role=1` sau `role=2`, auto-revocare, duplicat | `E_KEYREV_INVALID` + `not_applied` | fișierul întreg e invalid (§4.4) |

**Text utilizator** (aceeași voce ca `boot-trust-model-v1.md` §4): „Cheia care a semnat această imagine a fost revocată. Pornirea este blocată." — fără să sugereze că datele sunt afectate, fiindcă nu sunt.

**Ce nu face loaderul:** nu șterge intrarea, nu „permite o dată", nu oferă un comutator, nu întreabă utilizatorul dacă vrea să continue. O revocare activă este un refuz, nu o preferință. Singurele ieșiri rămân cele două din `DECISION-anti-rollback-escape.md` — și niciuna nu ocolește revocarea: `op=SET_FLOOR` coboară floor-ul, dar imaginea restaurată trebuie totuși semnată cu o cheie nerevocată.

## 7. Rotația

### 7.1 Ce înseamnă „adăugarea" unei chei

În Faza I setul de chei de încredere este compilat. Deci:

- **K3 → K3′:** se construiește un loader cu ambele chei în keyring (`{K3, K3′}`), se semnează `BOOTX64.EFI` cu K1, se instalează prin firmware. Loaderul alege cheia după `manifest.key_id`; o cheie care nu e în keyring dă `E_KEY_UNKNOWN` (cod existent).
- **K1 → K1′:** numai în setup-ul firmware-ului, de proprietar: certificatul nou intră în `db`. ARGUS nu are și nu pretinde nicio cale de rotație pentru K1. Loaderul trebuie reconstruit cu modulusul K1′ în același timp, altfel autorizarea de downgrade și revocarea K3 semnate cu K1′ nu se mai verifică (`E_KEY_UNKNOWN` la verificarea listei → `not_applied`).
- **K5 → K5′:** ARGUS emite K5′, re-semnează imaginea de recovery, proprietarul o instalează; K5 veche se revocă printr-o intrare semnată cu K3 sau K1, activă la floor-ul atins de imaginea nouă. Alternativa legitimă rămâne ștergerea lui K5 (varianta C): `recovery_key = none`.

**Nu există cale de runtime prin care să intre o cheie de încredere nouă, și nu trebuie să existe.** Orice cod care poate înrola o cheie este rădăcina; înrolarea este fie firmware (`db`, K1), fie un loader nou semnat (K3, K5, K2).

### 7.2 Procedura de rotație K3, pas cu pas

1. Se generează K3′ offline. Se construiește loaderul cu `{K3, K3′}`, semnat cu K1.
2. Se semnează imaginea noului slot cu K3′ la `security_version = N`; se instalează în slotul inactiv (`boot-ab-v1.md` §3, neschimbat).
3. Se scrie `KEYREV.MF` cu intrarea `{role=3, key_id=K3, effective=N}` — **inertă** până când floor-ul atinge N. Poate fi scrisă înainte de bootul candidatului; nu are efect.
4. Boot candidat → kernelul confirmă → promovare → floor = N (T5→T6→W7, neschimbat).
5. Bootul următor: intrarea e activă. Orice manifest semnat cu K3 este refuzat, **inclusiv unul cu `security_version ≥ N`** — și aceasta este singura proprietate pe care floor-ul nu o are: floor-ul oprește versiunile mai vechi, revocarea oprește cheia.
6. Retragerea propriu-zisă: loaderul următor se construiește fără constanta K3. O cheie compilată nu dispare altfel.

**Fereastra de tranziție** dintre instalarea lui K3′ și activarea revocării este declarată: în ea, ambele chei semnează imagini acceptate. Ea se închide la pasul 5, nu la pasul 1, și nu poate fi închisă mai devreme fără să riște un brick (pasul 3 ar opri bootul slotului curent).

## 8. Ce confirmă kernelul, și ce nu

### 8.1 Ce confirmă deja, și este suficient

Kernelul confirmă `security_version` prin `ArgusBootConfirm` (`boot-confirm-v1.md` §3). Aceea este **exact intrarea care activează revocarea**: floor-ul urcă din `pending_floor`, scris în commit-ul tranziției pe baza confirmării, iar `effective_floor` decide dacă o intrare mușcă. Deci lanțul „revocare activă ⇒ un kernel a confirmat versiunea" există deja, fără un câmp nou. **Ce înseamnă „confirmat", exact:** potrivirea celor opt câmpuri din `confirm.rs:320-346`, dintre care `ab_epoch`, `ab_seq` și `boot_nonce` vin din `AB.META` (nesemnat). Lanțul este deci de *logică*, nu de *autenticitate*, până în Faza V — vezi §5 și §9.7.

### 8.2 Ce nu trebuie să confirme, și de ce este un principiu, nu o lipsă

Kernelul **nu** poate fi pus să confirme starea cheilor. Nu poate recalcula nimic despre ea: nu vede ESP-ul (niciun driver de stocare până în Faza III), iar `BootInfo` îi este livrat de loader și este neautentificat (L6 în `boot-trust-model-v1.md` §1). Un ecou al lui `key_id` din `BootInfo` ar dovedi doar că loaderul a spus-o — exact categoria de la care spec-ul s-a delimitat deja când a separat `kernel_digest` (ecou al valorii semnate) de `image_sha256` (**recalculat** de kernel, `boot-ab-v1.md` §7.3). Kernelul confirmă ce poate observa singur; starea cheilor nu este printre ele. A scrie „kernelul confirmă cheia" ar fi o afirmație pe care codul nu o poate ține.

### 8.3 `[ALES]` Ecou de jurnal, opțional — decizie de luat acum

Dacă echipa vrea ca linia M1 să poarte și cheia, se adaugă în `BootInfo.confirm` (ABI 3) `key_id[16]` și `keyrev_seq u64`, iar kernelul le tipărește:

```
[ARGUS-KERNEL] stage=ready milestone=M1 slot=A security_version=12 ab_seq=57 nonce=0x… key_id=… keyrev_seq=3
```

Valoarea este **coerența jurnalului**: o singură linie leagă bootul care rulează de politica de chei sub care a fost verificat, ca un log să nu poată fi asamblat din două booturi diferite. Nu este o graniță de securitate și nu se prezintă ca atare. Recordul de 96 B rămâne neschimbat. **Revizuit 2026-12-08: fereastra s-a închis.** Canalul de confirmare este acum dovedit în QEMU la formatul v3 de 96 B, cu varstore persistent și loguri comise (`artifacts/phase1/confirm-promotion.log`, commit `5e3b239`), deci ecoul nu mai e gratuit: costă un format v4 de 128 B cu propriile teste. Recomandarea se schimbă în **nu acum** — valoarea este coerența jurnalului, nu o graniță de securitate, iar un format nou chiar înainte de poarta Fazei I plătește teste pentru un câștig de citire. Dacă proprietarul îl vrea, este o decizie de format v4, nu un câmp adăugat.

### 8.4 Ce rămâne neconfirmat, declarat

NVRAM-ul nu dovedește niciodată, singur, cu ce cheie a fost promovat un boot. Jurnalul serial este singura dovadă, iar el este scris de loader, nu de kernel. Nu se pretinde contrariul.

## 9. Ce nu poate face revocarea în Faza I

1. **Nu oprește un atacator cu acces la disc.** `KEYREV.MF` este un fișier pe ESP, lângă `FLOOR`. Cine îl șterge șterge revocările; cine rescrie `FLOOR` coboară pragul. Aceeași clasă de atac, aceeași limită. Nu se face nicio afirmație contrară.
2. **Nu oprește un replay al listei vechi.** Nu există stare monotonică pentru `rev_seq` în afara fișierului. Dacă o cheie a fost revocată fiindcă a scurs, iar atacatorul are și cheia și drept de scriere pe disc, poate pune la loc lista de dinainte și poate semna o imagine la orice versiune ≥ floor: **ocolire completă.** Numai contorul din TPM NV (Faza V) închide asta.
3. **Nu poate fi aplicată parțial și nu poate fi „amânată" de utilizator.** O listă validă se aplică întreagă; una invalidă nu se aplică deloc, și o spune.
4. **Nu apără împotriva unui token de DoS portabil.** Fără legare de mașină (§3 din trust model), un `KEYREV.MF` semnat, scurs de pe o mașină, poate opri bootul altei mașini ale cărei imagini sunt semnate cu cheia revocată. Severitatea e mică — cere oricum drept de scriere pe ESP — dar consecința e persistentă: refuzul rămâne și după ce imaginea e restaurată. Se acceptă sau se adaugă legare de mașină în Faza V.
5. **Nu revocă K1.** Nu există cale; `db` este firmware.
6. **Nu poate activa o revocare fără un boot reușit.** Dacă imaginea nouă nu bootează, floor-ul nu urcă, intrarea rămâne `pending`, iar cheia veche continuă să fie acceptată. Mod de eșec sigur (fără brick), dar și fără revocare.
7. **Nu poate garanta că activarea ei a fost cauzată de un kernel real.** `AB.META` este nesemnat, deci confirmarea care ridică floor-ul poate fi rejucată (§5). Consecința nu este o revocare ratată, ci una **forțată**: un refuz persistent, fără boot-ul care ar fi trebuit să îl justifice. Împotriva unui atacator cu acces la ESP, revocarea este exact atât de puternică precum floor-ul — adică deloc — până în Faza V.

### 9.7 Formularea publică admisă

> „ARGUS refuză să pornească o imagine semnată cu o cheie revocată, cât timp fișierul de revocare de pe partiția de boot este intact. Împotriva cuiva care poate scrie pe disc, revocarea este detectabilă în jurnal, nu preventivă, până când pragul și contorul de revocare se mută în TPM (Faza V)."

Formularea interzisă: orice variantă de „revocarea cheilor protejează împotriva unui atacator cu acces fizic".

## 10. Contradicții și corecții necesare în spec-urile existente

1. **`boot-trust-model-v1.md` §2, rândul „Kernel ELF":** „revoked → `E_KEY_REVOKED`" **nu poate fi produs de niciun cod**. Nu există verificator K2, nu există `key_id` K2 în manifest, nu există artefact semnat cu K2. Corecție: rândul se retrage, iar K2 se declară „fără identitate în Faza I; semnătura detașată este consultativă și neverificată". Alternativa — adăugarea unui `kernel_key_id` în `ARGUS.MF` — cere `fmt_version = 2` și contrazice regula proprie din §2 („manifestul este singura semnătură autoritativă"). Nu o recomand.
2. **§5, „Revocation: `KEYREV.MF` signed by the new root":** „the new root" nu este definit și este greșit ca principiu. Se înlocuiește cu tabelul din §3 de aici: K1 → {K3, K5}, K3 → {K5}, K5 → nimic, nimeni → K1.
3. **§5, „Rotation: new key added, old retired":** „added" nu poate însemna o operație la runtime. Se înlocuiește cu „cheia nouă intră compilată într-un loader nou, semnat cu K1; cheia veche iese din build după ce floor-ul a atins `effective_security_version`".
4. **§4, `\ARGUS\RECOVERY\` semnat cu K5:** trebuie spus explicit că imaginea de recovery este supusă revocării ca oricare alta, și că revocarea lui K5 este echivalentă cu configurația `recovery_key = none` din decizia C.
5. **§2, „No time-based expiry":** revocarea respectă aceeași regulă; `effective_security_version` este o versiune, nu o dată. Se spune, ca să nu apară un `not_after` „pentru simetrie".
6. **§3, „no machine binding":** are o consecință care nu e scrisă — lista semnată este un token portabil (§9.4). Se adaugă la limitările asumate.
7. **§6, tabelul de testabilitate:** nu are niciun rând pentru revocare. Se adaugă: „revocare, listă validă/invalidă/activă/pending — logic da, în QEMU, cu chei de test; contor monoton în TPM NV — Faza V".
8. **§5, „Physical-presence recovery … re-enrolment from firmware setup":** consistent, dar re-înrolarea este muncă în `db`, nu cod ARGUS. Nicio afirmație că ARGUS ar face-o.
9. ~~**`boot-confirm-v1.md` §0:** cât timp `security.rs:681-709` și `612-613` sunt în cod, floor-ul urcă și pe cuvântul loaderului, deci și revocarea se poate activa pe cuvântul loaderului.~~ **RETRAS (verificat la `6bd2150`, confirmat la `5e3b239`).** `commit_boot_state` (`security.rs:626-636`) nu mai ridică nimic, floor-ul efectiv este `max(floor_file, AB.META.pending_floor)`, markerul `\ARGUS\CONFIRM` a ieșit din calea de boot (`security.rs:83`, `:525`), iar promovarea T5/T6/T9 este în build-ul de produs (`9fe026e`). Dependența descrisă aici nu mai există. Ce rămâne în locul ei este limita din §5: floor-ul urcă numai pe confirmare, dar confirmarea este rejucabilă până în TPM NV.

## 11. Teste (QEMU/OVMF, cu chei de test marcate ca atare)

`tests/keyrev-tests.sh`, fiecare test cu linia lui serială, în stilul `manifest-tests.sh`.

| # | Ce se face | Ce trebuie să apară |
|---|---|---|
| K01 | fără `KEYREV.MF` | `stage=keyrev event=absent entries=0`, boot normal |
| K02 | listă validă, intrare pe o cheie care nu e a slotului | `event=ok slot=A`, boot normal |
| K03 | intrare activă pe cheia slotului | `result=REFUSED code=E_KEY_REVOKED`, **niciun** `stage=kernel`, ecran de recovery |
| K04 | intrare cu `effective` peste floor | `event=entry … state=pending`, boot normal |
| K05 | revocare instalată, apoi boot confirmat care ridică floor-ul | primul boot `pending`, al doilea `state=active` + `E_KEY_REVOKED` — dovedește că activarea e condusă de floor |
| K06 | semnătură stricată | `event=invalid code=E_KEYREV_INVALID` **și** `event=not_applied`, boot normal |
| K07 | copia A ruptă, B validă | `event=copy_torn kept=B`, revocarea se aplică |
| K08 | ambele copii invalide, `magic` prezent | fail-open, `not_applied`, boot normal |
| K09 | intrare activă pe K5 + imagine de recovery semnată K5 | `E_KEY_REVOKED path=recovery` |
| K10 | intrare `role=1`, `role=2`, duplicat, auto-revocare | fișier invalid în întregime, `E_KEYREV_FORMAT`, `not_applied` |
| K11 | după activare, se restaurează lista veche | bootul **trece** — testul afirmă limita declarată din §9.2, nu o proprietate de securitate |

K05 și K11 sunt cele două teste care contează: unul dovedește că revocarea nu se activează pe promisiune, celălalt dovedește că știm exact ce nu apără.

## 12. Ce trebuie schimbat în cod

1. **`security/src/keyrev.rs` (nou):** formatul, codecul de 740 B, `RevocationSet`, `lookup(key_id) -> Absent | Pending | Active`, regulile §4.3, teste unitare. O singură definiție, folosită de loader **și** de unealta de pe host, ca `abmeta.rs` și `confirm.rs`.
2. **`security/src/keys.rs` (nou):** `Keyring` — array fix `{ role, PublicKey }`, `MAX_KEYS = 4`, `lookup(key_id)`. Înlocuiește constanta unică `MANIFEST_KEY` (`bootloader/src/security.rs:101`).
3. **`bootloader/src/test_key.rs`:** rămâne pentru K3; se adaugă chei de test pentru K1 și K5, marcate la fel de tare ca cea existentă („nu este rădăcină de încredere").
4. **`bootloader/src/security.rs`:** `read_keyrev` (două copii, verificare independentă, `rev_seq` maxim) și `enforce_keyrev(&Manifest, &BootState, &RevocationSet)`; codul `E_KEY_REVOKED` în `Refusal`.
5. **`bootloader/src/main.rs`:** citirea listei înainte de bucla de sloturi; apelul `enforce_keyrev` între `enforce_rollback` și citirea kernelului; aceeași funcție pe calea de recovery.
6. **`tools/sign-manifest`:** subcomenzile `keyrev sign|print|verify`, care refuză să emită `role` 1 sau 2, auto-revocare, semnatar K5, duplicate și `entry_count > 8` — unealta nu trebuie să poată produce un fișier pe care loaderul îl declară invalid.
7. **`build.sh` / `run.sh`:** generarea listei de test și un mod de a o plasa (sau nu) pe ESP între rulări.
8. **`tests/keyrev-tests.sh`** cu K01–K11.

Niciunul dintre punctele 1–8 nu există azi: `security/src/` conține `abmeta.rs`, `bigint.rs`, `confirm.rs`, `crc32.rs`, `floor.rs`, `lib.rs`, `manifest.rs`, `rsa.rs`, `sha256.rs`, fără `keyrev.rs` sau `keys.rs`, iar `enforce_keyrev` are zero apariții în `*.rs` (verificat 2026-12-08).

**Stare 2026-12-20:** punctele 1–8 există pe branch-ul `key-revocation` — `security/src/keyrev.rs`, `security/src/keys.rs`, `read_keyrev`/`enforce_keyrev` în `bootloader/src/security.rs`, apelurile din `bootloader/src/main.rs` (slot și calea de recovery), subcomenzile `sign-manifest keyrev`, `dist/KEYREV.TEST.MF` generat de `build.sh`, `ARGUS_KEYREV` în `run.sh`, și `tests/keyrev-tests.sh` (K01–K11).

## 13. Decizii ale proprietarului (2026-12-20) — închise

Toate cele trei întrebări deschise de până acum sunt **rezolvate**. Textul deciziilor
este cel din brief-ul de implementare aprobat de proprietar; el este autoritatea
pentru această secțiune.

1. **Formularea publică îngustă din §9.7 — ACCEPTATĂ.** „ARGUS refuză să pornească o
   imagine semnată cu o cheie revocată, cât timp fișierul de revocare de pe partiția
   de boot este intact. Împotriva cuiva care poate scrie pe disc, revocarea este
   detectabilă în jurnal, nu preventivă, până când pragul și contorul de revocare se
   mută în TPM (Faza V)." Revocarea nu este o apărare împotriva accesului fizic în
   Faza I. Această formulare este singura admisă în textul public.
2. **Fără ecou `key_id`/`keyrev_seq` în confirmare — FĂRĂ v4.** Canalul de confirmare
   rămâne `ArgusBootConfirm` v3, 96 de octeți, neschimbat. Ecoul opțional din §8.3
   nu intră în Faza I.
3. **Ordinea de implementare — felia de tastatură a Boot Manager-ului prima, apoi
   revocarea cheilor.** Felia de tastatură s-a contopit (`d4f933d`, PR #2); această
   felie este imediat următoare.
4. **`recovery_key = none` (varianta C) rămâne configurația de referință.** Pe mașina
   proprietarului revocarea lui K5 este deci irelevantă, iar autorizarea K1 este
   singura plasă. Testele care exercită o imagine de recovery semnată cu K5 (K09)
   rămân în suită ca teste cu chei de test, marcate ca atare; configurația de
   referință este `none`.
