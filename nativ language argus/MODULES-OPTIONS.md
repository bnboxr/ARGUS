# Module — etapa 4: opțiuni de sintaxă

**Statut:** propunere de proiectare, **neimplementată**. Nimic din acest document nu există încă în compilator; proprietarul alege varianta, apoi se scrie specificația normativă și se implementează. Punctul de pornire este starea dovedită de azi: un singur fișier `.argus`, cu `[[start …]] … [[end]]`, `[[device]]`/`[[register]]`, `[[window]]`, `[[buffer]]` și `[[region]]`.

Trei variante, aceeași semantică, trei moduri de a scrie granița:

| | 1 — fișierul e modulul: `[[gives]]` / `[[takes "cale"]]` | 2 — marcă pe fiecare declarație: `[[out]]`, `[[module]]`, `[[use]]` | 3 — lista importatorului: `[[takes a, b from "cale"]]` |
|---|---|---|---|
| Cine spune ce e vizibil | exportatorul, o dată, într-o linie | exportatorul, pe fiecare declarație | importatorul, pe fiecare import |
| Prefix la apel | nu (numele intră direct în spațiu) | da (`uart.send`) | nu |
| Linii noi în fișierul importator | 1 | 1 | 1 |
| Linii noi în fișierul exportator | 1 (`[[gives]]`) | 1 (`[[module]]`) + câte una (`[[out]]`) pe declarație | 0 |
| Declarații private | da (tot ce nu e în `[[gives]]`) | da (tot ce nu are `[[out]]`) | nu (orice nume de nivel superior e importabil) |
| Conflict de nume între module | eroare la linia de import | doar dacă același nume e cerut neprefixat; altfel prefixul separă | eroare la linia de import |

---

## Ce e comun tuturor variantelor

### Un fișier e fie program, fie modul

- **Program** = are `[[start …]] … [[end]]`. Un program nu poate fi importat: eroare la linia de import („fișierul are graf de intrare și nu poate fi importat").
- **Modul** = numai declarații de nivel superior: `[[device]]`, `[[region]]`, `[[window]]`, `[[buffer]]`. Nu are `[[start]]`, deci nici rând `[[effects]]` de graf, nici `!exit`. Regiunile lui au rândul lor de efecte, ca azi (`!device`, `!memory`, `!none`).
- Un modul poate importa alte module; un program importă module. Ciclurile sunt interzise.
- Liniile de import stau la începutul fișierului, înaintea oricărei declarații și a `[[start]]`. O linie de import nu e o declarație de valoare: nu produce nume în afara celor importate.
- `[[register …]]`, `[[device …]]`, `[[window …]]`, `[[buffer …]]`, `[[region …]]`, `[[effects …]]`, `[[start …]]`, `fork`, `reenter`, `>>` — **toate liniile existente rămân neschimbate**. Variantele adaugă doar linii de antet; niciuna nu atinge linia `[[register]]` și nici antetul dispozitivului.

### Calea fișierului

Calea se scrie între ghilimele: `"uart.argus"`, `"drivers/uart.argus"`. Este **primul literal de tip text din limbaj**; apare doar în liniile de import (valorile de tip text rămân etapa 6). Se rezolvă relativ la directorul fișierului care importă. O cale absolută e respinsă (eroare la linia de import): proiectul trebuie să rămână mutabil și reproductibil.

### Ce se verifică la compilare (pentru oricare variantă)

1. **Fișierul importat există**, se lexează, se parsează și este modul (nu program). Altfel eroare la linia de import, cu numele fișierului.
2. **Nicio cale de import nu e duplicată** în același fișier (eroare la a doua linie). **Niciun ciclu** — eroarea e la linia de import care închide ciclul și listează fișierele ciclului.
3. **Numele cerut există la nivel superior** în fișierul numit și e vizibil după regula variantei. Altfel eroare la linia de import (variantele 1 și 3) sau la locul folosirii (varianta 2), cu o notă la declarația apropiată.
4. **Fără conflicte de nume** în spațiul comun al programului: un nume importat nu poate coincide cu alt nume importat, cu o declarație a programului sau cu o altă declarație a aceluiași modul. Dispozitivele, ferestrele și tampoanele rămân într-un singur spațiu de nume, ca azi; regiunile au spațiul lor. Două module care declară fiecare `[[device uart]]` și sunt importate amândouă → eroare la a doua linie de import („dispozitivul 'uart' e deja declarat în uart.argus").
5. **Tipurile dispozitivelor sunt nominale peste graniță.** `uart` importat din `uart.argus` e exact tipul pe care îl ia `[[start (uart : uart)]]`; niciun întreg nu se preface în el. Un port de regiune nu poate avea tip de dispozitiv (neschimbat față de azi: mânerul vine doar de la încărcător, în portul de intrare).
6. **Semnătura regiunii importate** se verifică la fiecare apel: numărul și tipurile porturilor, tipurile rezultatelor, ca în fișierul care o declară.
7. **Efectele se verifică la fiecare apel, peste graniță:** efectele declarate ale regiunii importate trebuie să fie conținute în rândul apelantului (regiune sau graf). `send` are `!device`, deci apelantul trebuie să aibă `device` în rând (la nivel de graf: `[[effects io, device]]`).
8. **Legarea la intrare:** orice dispozitiv sau fereastră ale cărui registre, respectiv octeți, sunt atinse oriunde în program — inclusiv în interiorul unei regiuni importate — trebuie legat în portul de intrare al programului (`[[start (uart : uart)]]`, respectiv `[[start (w : win)]]`). Un program are în continuare **cel mult un port de intrare** și **cel mult o fereastră** — acum pe tot programul, nu pe fișier. O regiune importată care atinge `uart.data` fără ca programul să lege `uart` la intrare → eroare la `[[start]]` (nota arată regiunea și fișierul ei).
9. **Tampoanele** rămân pe cadrul programului: `[[buffer]]` poate fi declarat într-un modul, se alocă în cadrul programului, plafonul de 65536 de octeți și verificarea offsetului constant rămân neschimbate; două tampoane cu același nume în module diferite → eroare la import.
10. **Registrele nu se importă individual.** Se importă dispozitivul (`uart`); harta lui de registre (`status`, `data`, offset, lățime, mod) vine cu el. O linie `[[register …]]` nu are nume propriu în afara dispozitivului și nu poate fi importată sau re-declarată de alt fișier.
11. **Nicio verificare nouă la rulare.** Modulele nu schimbă codurile de eroare (70 depășire, 71 împărțire la zero, 72 deplasare, 73 conversie, 74 încadrare) și nu adaugă verificări: verificarile de limite ale ferestrei și verificările aritmetice rămân exact cele de azi.

### Compilare separată

- Un modul se poate compila singur: `argusc --module uart.argus -o uart.argusm`. Rezultatul e un **obiect de modul** `.argusm`: interfața (numele exportate cu felul lor — dispozitiv cu `span` și harta de registre verificată, regiune cu porturi și rândul de efecte, fereastră cu lățimea și modul, tampon cu lățimea și numărul), corpul verificat al modulului și o amprentă (hash) a sursei din care a fost construit. Corpul modulului e verificat o singură dată, la compilarea lui; importatorul se verifică **numai față de interfață**, fără să re-citească sursa modulului și fără să re-verifice corpul.
- Când se compilează un program, fiecare linie de import se rezolvă astfel: dacă există un `.argusm` pentru calea cerută, se folosește interfața lui (fără sursă); altfel se citește sursa, se verifică modulul și se folosește interfața rezultată. Un `.argusm` mai vechi decât sursa lui se semnalează (eroare la linia de import: „uart.argus e mai nou decât uart.argusm — recompilă modulul") în loc să fie folosit pe tăcute.
- **Ce NU intră în etapa 4:** linkerul. Etapa 4 dovedește granița — modulul se verifică singur și importatorul se verifică față de interfața lui. Imaginea finală se produce în continuare de compilator dintr-un singur apel, care primește rădăcina și obiectele modulelor ei (sau sursele lor) și le așază împreună. Separarea obiectelor în fișiere și legarea lor într-o imagine e etapa 8. Amprenta din interfață există pentru ca linkerul din etapa 8 să poată refuza combinarea a două obiecte construite față de interfețe diferite.
- Un modul folosit de două module diferite (import în diamant) apare **o singură dată** în program: un singur corp, un singur set de regiuni, numele lui vizibile în fiecare importator după regula variantei.
- Oricare variantă se poate compila în ambele profiluri (ELF Linux și raw); modulele nu schimbă profilul și nici antetul ELF / imaginea raw.

### Diagnosticile: `fișier:linie:coloană`

Formatul de azi rămâne exact: `<fișier>:<linie>:<coloană>: error: <mesaj>`. Se adaugă doar partea de fișier pentru fișierele importate și liniile `note:`.

- **Fișierul rădăcină** se tipărește cum a fost dat pe linia de comandă (de obicei numele scurt, `main.argus`) — deci aserțiunile existente pe `linie:coloană` pentru programele cu un fișier rămân valide neschimbate.
- **Fișierele importate** se tipăresc ca cale rezolvată relativ la directorul fișierului rădăcină: `uart.argus:5:13`, `drivers/uart.argus:12:1`. Orice diagnostic are un fișier; niciodată o locație fără fișier și niciodată `1:1` inventat.
- **Locația principală e locul unde se repară:**
  - la **locul folosirii** — nume necunoscut, nume neexportat (varianta 2), apel cu porturi greșite, efect lipsă în apelant, folosirea unui dispozitiv nelegat la intrare;
  - la **linia de import** — fișier lipsă, fișier care e program, nume cerut care nu există în modul (variantele 1 și 3), cale duplicată, ciclu, nume în conflict cu alt import, `.argusm` învechit;
  - la **declarație** — erorile din corpul modulului, când modulul e compilat singur.
- **Nota** e o a doua linie, cu propria locație: `<fișier>:<linie>:<coloană>: note: <mesaj>`. Ea arată declarația implicată în alt fișier. Exemple:

```
main.argus:6:15: error: 'send' takes 1 port (byte:u8) -> (done:u8), the call passes 2 values
uart.argus:14:1: note: 'send' declared here
```

```
main.argus:7:15: error: 'helper' is not exported by 'uart.argus'
uart.argus:22:1: note: 'helper' declared here (not marked [[out]])
```

```
main.argus:1:10: error: 'uart.argus' does not give 'wait_ready'
uart.argus:1:1: note: module 'uart.argus' declares: uart, send
```

```
main.argus:2:1: error: region 'uart.send' accesses device 'uart', but the entry does not bind it — declare [[start (uart : uart)]]
uart.argus:14:1: note: region 'uart.send' declared here
```

- **Ordinea** e deterministă: fișierul rădăcină, apoi fișierele importate în ordinea primei apariții a liniei de import (adâncime întâi), apoi linia, apoi coloana. Același proiect → aceleași diagnostice, în aceeași ordine.

### Compatibilitate cu liniile `[[register …]]` și cu convenția `rdi`/`rsi`

- **Liniile `[[register …]]` rămân identice caracter cu caracter** (inclusiv spațiile): blocul `[[device uart : span 8:u64]] … [[end]]` din `uart-driver-b.argus` se mută, neatins, în `uart.argus`. Niciuna dintre variante nu pune nimic pe linia `[[register]]` sau pe antetul `[[device]]`; varianta 2 pune `[[out]]` pe o linie separată, înaintea blocului. Proba rămâne diff-ul: liniile `[[register …]]` identice între A, B, C și exemplul cu module.
- **Convenția de intrare nu se schimbă.** Încărcătorul pune în continuare **un singur mâner în `rdi`** (dispozitiv) sau **baza în `rdi` și lungimea în `rsi`** (fereastră), la intrarea programului. `[[start (uart : uart)]]` numește tipul de dispozitiv importat; `rdi`/`rsi` nu se ating, ancora `r15` și registrele callee-saved (`rbx`, `rbp`, `r12`–`r15`) rămân exact ca azi, iar o regiune dintr-un modul importat ajunge la baza dispozitivului prin același slot de port de intrare al programului (de aceea regula 8: programul trebuie să lege dispozitivul la intrare).
- **Efectul `device` și `memory`** rămâne declarat pe fiecare regiune și pe graful programului; verificarea de incluziune se face la fiecare apel, acum și peste granița de modul.
- **Dovada cerută la implementare:** `uart-driver-b.argus` cu blocul `[[device]]` mutat în `uart.argus` și o singură linie de import în `main.argus` dă același comportament ca azi — octetul 65 ajunge la offset 4, la expirare offset 4 rămâne neatins, callee-saved `ok`, imaginea raw fără `0f 05`. Și: compilat cu `--module`, `uart.argus` se verifică singur; `main.argus` se verifică față de interfața lui fără sursa lui.

---

## Varianta 1 — fișierul e modulul: `[[gives]]` o dată, `[[takes "cale"]]` la importator

Modulul spune o singură dată, într-o linie, ce dă afară. Tot restul e privat. Importatorul cere fișierul; numele date intră în spațiul lui de nume, fără prefix.

### Suprafața

```argus
// în modulul exportator, înaintea oricărei declarații:
[[gives nume, nume, ...]]

// în fișierul importator, înaintea oricărei declarații sau a [[start]]:
[[takes "cale/relativă.argus"]]
```

- Fiecare nume din `[[gives]]` trebuie să fie o declarație de nivel superior în același fișier (dispozitiv, regiune, fereastră sau tampon); altfel eroare la linia `[[gives]]`, la coloana numelui. Un nume dat de două ori → eroare. Un fișier fără `[[gives]]` nu dă nimic afară; poate fi importat, dar orice folosire a unui nume din el e eroare la locul folosirii.
- `[[takes "…"]]` aduce toate numele date de fișierul acela. Numele folosite se scriu simplu: `>> send`, `>> wait_ready`, `uart.data`.
- Numele importate și cele locale sunt în același spațiu: o coliziune e eroare la linia de import (sau la declarația locală, dacă e vorba de o declarație locală făcută după import).

### Exemplu complet, două fișiere

`uart.argus`:

```argus
// uart.argus — driverul UART ca modul
[[gives uart, send, wait_ready]]

[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]

// Trimite un octet dispozitivului: o singură scriere volatilă.
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]

// Așteaptă STATUS bit 0, cel mult 16 citiri.
[[region wait_ready : (tries:u64) -> (ok:bool) !device]]
  tries, 16:u64 >> lt >> pending
  pending >> fork >> attempt, expired
  [[attempt]]
    uart.status >> read >> seen
    seen, 1:u8 >> and >> bit
    bit, 0:u8 >> eq >> idle
    idle >> fork >> retry, ready
    [[retry]]
      tries, 1:u64 >> add! >> next
      next >> reenter wait_ready
    [[end]]
    [[ready]]
      bit, 1:u8 >> eq >> ok
    [[end]]
  [[end]]
  [[expired]]
    pending >> ok
  [[end]]
[[end]]
```

`main.argus`:

```argus
// main.argus — programul care folosește driverul
[[takes "uart.argus"]]
[[start (uart : uart)]]
[[effects io, device]]

0:u64 >> wait_ready >> device_up
device_up >> fork >> transmit, give_up
[[transmit]]
  65:u8 >> send >> sent
  0:u8 >> code
[[end]]
[[give_up]]
  1:u8 >> code
[[end]]
code >> !exit
[[end]]
```

Comparație cu `uart-driver-b.argus`: blocul `[[device uart : span 8:u64]] … [[end]]` și regiunile `send` și `wait_ready` sunt identice; în `main.argus` a dispărut blocul dispozitivului și a apărut o singură linie, `[[takes "uart.argus"]]`. Antetul `[[start (uart : uart)]]` și rândul `[[effects io, device]]` sunt neschimbate.

### Verificat la compilare, specific variantei

- `[[gives]]` e unică, stă înaintea primei declarații, și fiecare nume din ea e o declarație de nivel superior din fișier.
- `[[takes]]` cere un fișier care e modul; un fișier care e program → eroare la linia de import.
- Un nume folosit dar nu importat și nu declarat local → eroare la locul folosirii; dacă există într-un modul importat dar nu e în `[[gives]]`, nota spune „declarat aici, dar nu e dat afară".
- Coliziune între nume importate din două module → eroare la a doua linie de import, cu nota la prima.

### Cost

Mic. Parser: două anteturi noi (`gives`, `takes`) și un literal de cale. Verificator: un tabel de nume importate per fișier, fuzionat în spațiul programului, cu note încrucișate. Fără sintaxă nouă la apeluri și la declarații.

---

## Varianta 2 — marcă pe fiecare declarație: `[[out]]`, `[[module]]`, `[[use]]`, apel prefixat

Fiecare declarație publică poartă `[[out]]` pe linia de dinainte. Importatorul leagă un nume de modul și cheamă cu prefix: `uart.send`.

### Suprafața

```argus
// exportator:
[[module uart]]          // opțional; implicit, numele fișierului fără .argus

[[out]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]

[[out]]
[[region send : (byte:u8) -> (done:u8) !device]]
  ...
[[end]]

// fără [[out]] înainte: privat, nevăzut din alt fișier
[[region helper : (x:u8) -> (y:u8) !none]]
  ...
[[end]]

// importator:
[[use uart : "uart.argus"]]
```

- `[[out]]` trebuie să stea imediat înaintea unei declarații de nivel superior; în alt loc (înainte de `[[start]]`, de `[[end]]`, la sfârșitul fișierului, de două ori la rând) → eroare la linia `[[out]]`. Nu se pune pe `[[register]]`, pe `[[start]]` sau pe liniile din interiorul unei regiuni.
- `[[use NUME : "cale"]]` leagă numele `NUME` de fișierul dat. `NUME` trebuie să fie identic cu numele modulului din `[[module]]` (sau cu numele fișierului fără `.argus` dacă fișierul nu are `[[module]]`); altfel eroare la linia `[[use]]`. Două `[[use]]` cu același `NUME` → eroare.
- **Membrul prefixat:** `NUME.region` e o chemare de regiune exportată: `65:u8 >> uart.send >> sent`. `NUME.tampon` / `NUME.fereastra` dacă modulul exportă unul (accesul la ele rămâne cel de azi, doar numele e prefixat). **Dispozitivele nu se prefixează la accesul la registre:** `uart.status >> read` e registrul `status` al dispozitivului `uart`, iar tipul din `[[start (uart : uart)]]` e dispozitivul `uart` exportat cu `[[out]]`. Deci un nume `A.b` se rezolvă astfel: dacă `b` e registru al dispozitivului `A` → acces de registru; altfel, dacă `A` e un `[[use]]` și `b` e un nume exportat al lui → membrul modulului; dacă e și una și alta → eroare la locul folosirii („'data' e și registru al dispozitivului 'uart' și regiune a modulului 'uart' — redenumește una"). Fără `[[use]]`, `NUME.region` e eroare la locul folosirii.
- **În interiorul modulului**, numele proprii se folosesc neprefixat, ca azi (`>> send`, `uart.data`).
- Un nume neexportat folosit prin prefix → eroare la locul folosirii, cu nota la declarație („declarat aici, fără `[[out]]`").

### Exemplu complet, două fișiere

`uart.argus`:

```argus
// uart.argus — driverul UART ca modul
[[module uart]]

[[out]]
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]

[[out]]
[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]

[[out]]
[[region wait_ready : (tries:u64) -> (ok:bool) !device]]
  tries, 16:u64 >> lt >> pending
  pending >> fork >> attempt, expired
  [[attempt]]
    uart.status >> read >> seen
    seen, 1:u8 >> and >> bit
    bit, 0:u8 >> eq >> idle
    idle >> fork >> retry, ready
    [[retry]]
      tries, 1:u64 >> add! >> next
      next >> reenter wait_ready
    [[end]]
    [[ready]]
      bit, 1:u8 >> eq >> ok
    [[end]]
  [[end]]
  [[expired]]
    pending >> ok
  [[end]]
[[end]]
```

`main.argus`:

```argus
// main.argus — programul care folosește driverul
[[use uart : "uart.argus"]]
[[start (uart : uart)]]
[[effects io, device]]

0:u64 >> uart.wait_ready >> device_up
device_up >> fork >> transmit, give_up
[[transmit]]
  65:u8 >> uart.send >> sent
  0:u8 >> code
[[end]]
[[give_up]]
  1:u8 >> code
[[end]]
code >> !exit
[[end]]
```

Aici `uart` înainte de `.` e când modulul (`uart.send`, `uart.wait_ready`), când dispozitivul (`uart.status` dacă programul ar citi registrul); membru decis face diferența. Liniile `[[register …]]` sunt neatinse: `[[out]]` stă pe linia de dinaintea blocului `[[device]]`.

### Verificat la compilare, specific variantei

- `[[module NUME]]` e unică, prima linie a fișierului (după comentarii); `NUME` se potrivește cu cel din `[[use]]` care îl importă.
- `[[out]]` stă imediat înaintea unei declarații de nivel superior; numele marcate sunt singurele vizibile din alt fișier.
- `NUME.region` cere un `[[use]]` cu acel nume și o regiune exportată cu acel nume; `NUME.b` cu `b` registru al dispozitivului `NUME` e acces de registru; ambele → eroare la locul folosirii.
- Prefixul nu se propagă: în interiorul modulului nu se scrie `uart.uart.send`.

### Cost

Mijlociu. Parser: `[[out]]` ca marcă de declarație, `[[use]]` cu nume și cale, `[[module]]`; membrul `NUME.x` are deja tokenii `.` și identificatorul. Verificator: două tabele (nume de module, membri exportați) și regula de rezolvare a `A.b`; mesajul de ambiguitate trebuie gândit bine. Costul de întreținere pentru utilizator: fiecare declarație publică are o linie în plus.

---

## Varianta 3 — lista importatorului: `[[takes a, b from "cale"]]`

Nu există marcă de export și nici antet de modul. Orice declarație de nivel superior a unui fișier e importabilă; importatorul numește exact ce ia. Numele intră neprefixat.

### Suprafața

```argus
// în fișierul importator, înaintea oricărei declarații sau a [[start]]:
[[takes nume, nume, ... from "cale/relativă.argus"]]
```

- Fiecare nume din listă trebuie să fie o declarație de nivel superior în fișierul numit; altfel eroare la linia `[[takes]]`, la coloana numelui, cu nota la declarația apropiată și lista numelor pe care fișierul le declară.
- Un nume cerut de două ori în același `[[takes]]` → eroare. Același fișier cerut de două ori (în linii diferite) → eroare la a doua linie; se poate cere o dată, cu toate numele.
- Numele nu sunt prefixate; coliziunile se rezolvă la linia de import: dacă numele e deja luat (importat sau declarat local) → eroare la linia `[[takes]]` (sau la declarația locală), cu nota la celălalt loc.
- Nu există privat: tot ce e la nivel superior într-un fișier poate fi cerut. Un ajutor intern al modulului e importabil de oricine îi știe numele — și trebuie numit în `[[takes]]` ca să intre în spațiu.

### Exemplu complet, două fișiere

`uart.argus`:

```argus
// uart.argus — driverul UART ca modul
[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]

[[region send : (byte:u8) -> (done:u8) !device]]
  uart.data, byte >> write
  0:u8 >> done
[[end]]

[[region wait_ready : (tries:u64) -> (ok:bool) !device]]
  tries, 16:u64 >> lt >> pending
  pending >> fork >> attempt, expired
  [[attempt]]
    uart.status >> read >> seen
    seen, 1:u8 >> and >> bit
    bit, 0:u8 >> eq >> idle
    idle >> fork >> retry, ready
    [[retry]]
      tries, 1:u64 >> add! >> next
      next >> reenter wait_ready
    [[end]]
    [[ready]]
      bit, 1:u8 >> eq >> ok
    [[end]]
  [[end]]
  [[expired]]
    pending >> ok
  [[end]]
[[end]]
```

`main.argus`:

```argus
// main.argus — programul care folosește driverul
[[takes uart, send, wait_ready from "uart.argus"]]
[[start (uart : uart)]]
[[effects io, device]]

0:u64 >> wait_ready >> device_up
device_up >> fork >> transmit, give_up
[[transmit]]
  65:u8 >> send >> sent
  0:u8 >> code
[[end]]
[[give_up]]
  1:u8 >> code
[[end]]
code >> !exit
[[end]]
```

`uart.argus` e exact blocul dispozitivului plus regiunile, fără nicio linie nouă; `main.argus` e `uart-driver-b.argus` fără blocul dispozitivului, cu o singură linie în plus. `uart` din lista de import e dispozitivul (tipul nominal și harta lui de registre); `send` și `wait_ready` sunt regiunile.

### Verificat la compilare, specific variantei

- Fiecare nume din `[[takes]]` e o declarație de nivel superior în fișierul numit.
- Numele cerute intră în spațiul programului fără prefix; coliziune → eroare la linia de import (sau la declarația locală), cu nota la celălalt loc.
- Un nume folosit care nu e în niciun `[[takes]]` și nu e local → eroare la locul folosirii; dacă e declarat într-un fișier importat dar nu a fost cerut, nota arată linia de import care trebuie completată.
- Un fișier importat care e program → eroare la linia de import.

### Cost

Mic la parser (o singură formă nouă: `[[takes]] … `from` …); verificatorul e ca la varianta 1, fără tabel de exporturi (orice nume de nivel superior e vizibil). Costul de proiectare: nu există încapsulare — orice detaliu intern al unui modul e vizibil și importabil; când modulele cresc (kernel, drivere), numele interne ajung să fie parte din suprafața publică de facto.

---

## Recomandarea mea: **varianta 1**

Varianta 1 spune granița o dată, în două locuri mici și lizibile: `[[gives …]]` în modul și `[[takes "cale"]]` în importator. Are cele mai puține linii noi în total (2 pe proiect, nu 2 + una pe fiecare declarație publică), nu atinge nicio declarație existentă — deci liniile `[[register …]]`, blocurile `[[device]]`, anteturile `[[region]]` și `[[start (uart : uart)]]` rămân literal cum sunt — și păstrează apelurile la fel de scurte ca azi (`>> send`, nu `>> uart.send`). Spațiul de nume plat se potrivește cu ce e deja în limbaj: un dispozitiv e nominal pe tot programul, iar o fereastră e unică pe program; nu adăugăm un al doilea sistem de nume peste el. Conflictele se prind la linia de import, cu nota la declarația care se ceartă.

Varianta 2 e a doua alegere: prefixul `uart.send` e frumos când două module expun același nume de regiune, dar cere o linie `[[out]]` pe fiecare declarație publică (ușor de uitat, deci o eroare de vizibilitate apare ca „nu e exportat" la altcineva) și introduce regula `A.b` în care `A` poate fi și modul, și dispozitiv — o ambiguitate care trebuie explicată în fiecare mesaj de eroare. Dacă proprietarul vrea prefix, varianta 2 e cea care îl dă direct.

Varianta 3 e cea mai mică la suprafață și cea mai simplă de implementat, dar nu are încapsulare: orice ajutor intern al unui modul e importabil, iar fiecare importator trebuie să știe și să scrie numele exacte — fragil când modulul crește.

Ce e aditiv peste varianta 1, dacă va fi nevoie mai târziu: un prefix opțional la import (`[[takes uart from "uart.argus"]]`, nume prefixate `uart.send`) se poate adăuga fără să schimbe fișierele scrise deja. Nu propun în etapa 4: generice, pachete, versiuni în linia de import, re-export, compilare condiționată. Amprenta din interfața `.argusm` ține locul versiunii până la linkerul din etapa 8.
