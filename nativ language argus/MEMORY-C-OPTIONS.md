# Memorie și MMIO — etapa C: opțiuni de sintaxă pentru fereastră și tampon

Propunere pentru proprietar: **nimic din acest document nu e implementat**. Etapa A e dovedită, etapa B e decisă (mânerul în `rdi`), etapa C nu are încă sintaxă. Aici sunt trei variante complete, fiecare cu un program `.argus` întreg, ce se verifică la compilare și ce se verifică la rulare, și cum rămâne compatibilă cu ce e deja înghețat. La final e recomandarea mea.

---

## Ce rămâne înghețat (condiția proprietarului)

- Liniile `[[register …]]` sunt **identice caracter cu caracter** în A, B și C. `[[device]]` păstrează `span` și harta de registre.
- Accesul la registru rămâne `uart.status >> read >> seen` și `uart.data, byte >> write`.
- Convenția de intrare din B rămâne: **un singur mâner în `rdi`**, încărcătorul face `call`, la prima instrucțiune `rsp ≡ 8 (mod 16)`, `rbp, rbx, r12–r15` se păstrează, portul de intrare stă la slotul 2 (slotul 1 e `r15` salvat), **cel mult un port de intrare**.
- Un tip de dispozitiv nu se fabrică dintr-un întreg și nu se convertește într-un întreg. La fel, în C, o fereastră sau un tampon nu se obțin dintr-un întreg și nu devin întreg.

## Convenția de încărcător pentru fereastră (comună tuturor celor trei variante)

**Fixată de inginerul ABI (`MEMORY-C-CONTRACT`, raportul delegației `8da18166`):** încărcătorul dă fereastra în **două registre** — `rdi` = adresa de bază, `rsi` = lungimea în octeți (`x0`/`x1` pe AArch64).

- Programul scrie `rdi` în slotul 2 și `rsi` în slotul 3 al cadrului de intrare, în prolog. Lungimea **nu e valoare**: fără nume, fără `bind`, fără conversie.
- Încărcătorul garantează: `[base, base+len)` e mapat cu drepturile cerute, `base` e aliniat la 8, `base + len` nu se revarsă peste 64 de biți, iar maparea, baza și lungimea rămân fixe pe toată durata apelului. De aceea verificarea e o singură comparație nesemnată (`len < offset + WIDTH` → 74), emisă lipit de instrucțiunea de memorie, cu zero accese proprii.
- Un port de **dispozitiv** (`[[start (uart : uart)]]`) păstrează convenția B exact: `rdi` = adresa de bază, lungimea e `span`-ul static din declarație; verificarea e la compilare, zero instrucțiuni la rulare. Programele din B compilează și rulează neschimbate.
- Respinse explicit: descriptorul `{base, len}` în memorie (costă o mapare în plus și e stare mutabilă în care programul trebuie să aibă încredere) și mai multe ferestre (un singur port de intrare, deci un singur `rdi`/`rsi`).
- `span` pe un dispozitiv legat la port: lungimea de la încărcător e autoritativă; `span` rămâne doar limita statică a hărții de registre.

## Codul 74

**74 = încadrare de memorie**: intervalul de octeți atins de un acces, `[i*WIDTH, i*WIDTH + WIDTH)`, nu e conținut în `[0, len)`.

- Se raportează ca 70–73: profilul Linux iese cu starea 74; profilul raw întoarce 74 în `rax` după ce se desfășoară până la cadrul intrării. Nu e fault de procesor și nu e citire inventată.
- Verificarea se face **înaintea** accesului: la 74 nici un octet nu e citit și nici unul nu e scris.
- `i * WIDTH` și `i * WIDTH + WIDTH` se calculează cu aritmetică verificată; depășirea lor e **70**, nu 74.
- Indexul e `u64` (nesemnat), deci un offset negativ nu poate ajunge la o fereastră. Un `i64` intră doar prin `trunc!`, care dă 73 dacă nu încape.

## Ce e nou, în toate variantele

- Un efect nou: **`memory`**. Se declară în `[[effects …]]` pe graf și pe fiecare regiune care citește sau scrie o fereastră ori un tampon. Regula de incluziune a efectelor rămâne cea existentă.
- Două declarații noi, lângă `[[device]]`, înaintea regiunilor:
  - `[[window NAME : WIDTH]]` — fereastră cu lungimea dată de încărcător; `WIDTH` ∈ `u8`/`u16`/`u32`/`u64`. Opțional `, read` o face doar-citire (scrierea pe ea e eroare la compilare). Fără clauză, e citire+scriere.
  - `[[buffer NAME : WIDTH, COUNT:u64]]` — tampon al programului: `COUNT` elemente de `WIDTH`, lungime statică `COUNT*WIDTH` octeți, zero înainte de pornire, viață cât programul. Unde stă (zonă scrisbilă a imaginii raw, pentru inginerul ABI) nu se fixează aici.
- În această etapă: **cel mult o `[[window]]` per program** (încărcătorul are un singur mâner); tampoanele nu sunt limitate numeric.
- O fereastră sau un tampon **nu e valoare** în variantele 1 și 3: numele lui nu poate fi operand singur, nu se copiază, nu se convertește. (În varianta 2 fereastra e valoare, vezi acolo.)

---

## Varianta 1 — fereastră cu nume, index la fiecare acces (`read`/`write` refolosite)

Numele ferestrei sau al tamponului stă în stânga, indexul e operand, operația e cea care există deja.

### Suprafața

```argus
[[window win : u8]]                  // lungimea: de la încărcător
[[buffer scratch : u8, 32:u64]]      // 32 de elemente u8, lungime statică

win, i >> read >> b                  // citește elementul i (tip WIDTH)
win, i, b >> write                   // scrie elementul i; fără rezultat
win >> length >> n                   // lungimea în octeți, u64
scratch, i >> read >> b              // aceleași trei operații pe tampon
```

Portul de intrare numește fereastra, ca în B: `[[start (w : win)]]`.

### Exemplu complet (`examples/window-indexed.argus`)

```argus
[[start (w : win)]]
[[effects io, memory]]

// Fereastra: elemente u8; baza vine în rdi, lungimea în rsi, de la încărcător.
[[window win : u8]]
// Tamponul e al programului: 32 de elemente u8.
[[buffer scratch : u8, 32:u64]]

// Citește octetul 0 din fereastră și îl pune în tampon.
win, 0:u64 >> read >> first
scratch, 0:u64, first >> write

// Scrie 66 la octetul 1 din fereastră.
win, 1:u64, 66:u8 >> write

// Lungimea vine de la încărcător. Citirea de la indexul `n` e chiar după
// ultimul octet: în afara ferestrei -> 74.
win >> length >> n
win, n >> read >> past

0:u8 >> code
code >> !exit
[[end]]
```

### Verificat la compilare

- `win` e declarată `[[window]]` și e legată de portul de intrare; o fereastră fără legare de la încărcător, sau două ferestre, e eroare cu linia și coloana.
- Indexul e `u64`; valoarea scrisă e exact `WIDTH` (fără conversie implicită; `trunc!`/`zext`/`sext` se scriu în sursă).
- Pe tampon: index constant `≥ COUNT` → eroare la compilare; `scratch >> length >> n` e constanta `COUNT*WIDTH`.
- `read`/`write`/`length` cer efectul `memory` pe regiune și pe graf.
- `write` pe o fereastră declarată `, read` → eroare.
- `win >> x` (fereastra ca valoare) → eroare: „o fereastră nu e valoare — acceseaz-o cu `win, <index>`".
- Toate verificările statice ale registrelor rămân neatinse.

### Verificat la rulare

- Fiecare `read`/`write` pe fereastră: `i*WIDTH + WIDTH ≤ len` (depășire → 70, în afară → 74), o dată per acces, înaintea accesului.
- Fiecare `read`/`write` pe tampon cu index **neconstant**: aceeași verificare față de `COUNT*WIDTH` → 74. Cu index constant, verificarea e la compilare și nu se mai emite.

### Compatibilitate

- `[[device]]` și `[[register]]` nu se ating deloc: un dispozitiv rămâne exact suprafața din A/B, accesul e doar prin registrele numite. (Intern compilatorul poate trata un dispozitiv ca fereastră cu lungime statică `span` — e o decizie de implementare, nu se vede în sursă.)
- Port de dispozitiv: `rdi` = adresa de bază (B, neschimbat). Port de fereastră: `rdi` = baza, `rsi` = lungimea. Cel mult un port de intrare, la slotul 2; fereastra folosește sloturile 2 și 3.

### Cost

Cel mai mic dintre cele trei. Parser: două declarații, un cuvânt rezervat (`length`), `read`/`write` primesc forme cu 2, respectiv 3 operanzi (după forma operandului se știe dacă e registru sau fereastră). Verificator: tipul indexului și al valorii, verificarea constantă pe tampon. Generator: baza și lungimea din sloturile intrării, o comparație înainte de acces, stub de eroare 74 lângă cele pentru 70–73.

---

## Varianta 2 — fereastra ca valoare: port de regiune, felie (`take`), `load`/`store`

Fereastra e o valoare de tip `window WIDTH` (adresă + lungime, două sloturi). Se poate felia și se poate trece ca parametru de regiune, ca un tampon să ajungă la o regiune oarecare.

### Suprafața

```argus
[[buffer scratch : u8, 32:u64]]         // dă o valoare de tip window u8, lungime 32
w >> length >> n                        // lungimea în octeți, u64
w, i >> load >> b                       // citește elementul i
w, i, b >> store                        // scrie elementul i; fără rezultat
w, from, count >> take >> s             // felie: window WIDTH, lungime count
[[region r : (v : window u8, i : u64) -> (b : u8) !memory]]   // fereastra ca parametru
```

Portul de intrare are tip de fereastră: `[[start (w : window u8)]]`.

### Exemplu complet (`examples/window-value.argus`)

```argus
[[start (w : window u8)]]
[[effects io, memory]]

[[buffer scratch : u8, 32:u64]]

// O regiune primește fereastra ca valoare, ca orice alt parametru.
[[region poke : (v : window u8, i : u64, b : u8) -> (done : u8) !memory]]
  v, i, b >> store
  0:u8 >> done
[[end]]

// Felie de 1 octet de la 0: 0 + 1 <= n, verificat la rulare.
w >> length >> n
w, 0:u64, 1:u64 >> take >> head

head, 0:u64 >> load >> first        // citește octetul 0 din fereastră
scratch, 0:u64, first >> store      // îl pune în tampon
head, 0:u64, 66:u8 >> poke >> sent  // scrie 66 în octetul 0, prin regiune

// Felie de la 1 cu n octeți: 1 + n > n -> 74.
w, 1:u64, n >> take >> bad
bad, 0:u64 >> load >> past

0:u8 >> code
code >> !exit
[[end]]
```

### Verificat la compilare

- Tipul `window WIDTH`: nu se convertește din sau în întreg, nu se scrie într-un tampon, nu se compară cu nimic. O regiune poate lua `window WIDTH` ca parametru și îl poate întoarce; brațele unui `fork` trebuie să lege același tip, ca orice altă valoare.
- `load`/`store`/`length`/`take` cer efectul `memory`.
- Indexul, `from`, `count` sunt `u64`; valoarea e exact `WIDTH`.
- Pe tampon, cu index constant la `load`/`store` sau cu `from`/`count` constante la `take`: verificat la compilare față de `COUNT*WIDTH`.
- `[[device]]` și `[[register]]`: neschimbate; un dispozitiv e o fereastră cu lungime statică `span` și hartă de registre, deci `uart, 4:u64 >> load >> b` e legal și verificat la compilare față de `span`.

### Verificat la rulare

- `load`/`store`: `i*WIDTH + WIDTH ≤ len` (depășire → 70, în afară → 74).
- `take`: `from + count ≤ len` (depășire la adunare → 70, în afară → 74). O felie nu poate ieși din fereastra din care s-a luat; felia are lungimea `count`, nu mai mult.

### Compatibilitate

- Liniile `[[register …]]` și accesul `uart.status >> read >> seen` rămân identice; în plus, dispozitivul e numit și ca fereastră (`uart, 4:u64 >> load >> b`), verificat static față de `span`.
- Port de dispozitiv: `rdi` = adresa de bază (B). Port de fereastră: `rdi` = baza, `rsi` = lungimea. Un singur port de intrare, la slotul 2; valoarea fereastră ia două sloturi.

### Cost

Cel mai mare dintre cele trei: un tip de valoare nou (`window WIDTH`) care trăiește în două sloturi, parametri de regiune de acest tip, `take` cu adunare verificată, și reguli de tip la `fork`/`reenter`/apel pentru el. În schimb e singura care duce un tampon la o regiune — ce va trebui la module, la driverul de framebuffer și la DMA. Riscul de rezolvat mai târziu: două nume de tip `window` pot arăta spre aceeași memorie (aliasing); regulile de proprietate/împrumut din arhitectură vin peste el.

---

## Varianta 3 — celula: `>> at` dă un nume verificat, ca un registru

`at` verifică o dată încadrarea și leagă o **celulă** — un nume folosit doar cu `read`/`write`, exact ca un registru de dispozitiv. `uart.status >> read >> seen` și `c >> read >> seen` arată la fel.

### Suprafața

```argus
[[window win : u8]]
[[buffer scratch : u8, 32:u64]]

win, i >> at >> c        // verifică încadrarea, dă o celulă de tip cell u8
c >> read >> b           // citește celula (tip WIDTH)
c, b >> write            // scrie celula; fără rezultat
win >> length >> n       // lungimea în octeți, u64
```

### Exemplu complet (`examples/window-cell.argus`)

```argus
[[start (w : win)]]
[[effects io, memory]]

[[window win : u8]]
[[buffer scratch : u8, 32:u64]]

// `at` verifică încadrarea o dată și dă o celulă: un nume ca un registru.
win, 0:u64 >> at >> first
first >> read >> b0
first, 66:u8 >> write

// Pe un tampon cu index constant, încadrarea se verifică la compilare.
scratch, 1:u64 >> at >> slot
slot >> read >> b1
slot, b1 >> write

// Celula de la indexul `n` (lungimea de la încărcător) e în afara ferestrei -> 74.
win >> length >> n
win, n >> at >> past
past >> read >> x

0:u8 >> code
code >> !exit
[[end]]
```

### Verificat la compilare

- `at` are index `u64` și cere efectul `memory`; celula are tipul `cell WIDTH` al ferestrei/tamponului.
- O celulă e **locală** regiunii (sau grafului) care a produs-o: nu e parametru de regiune, nu e rezultat de regiune, nu se convertește în întreg, nu se scrie într-un tampon, nu se compară. E folosită doar de `read`/`write`.
- Pe tampon (sau dispozitiv), index constant în afară de `[0, COUNT)` (respectiv `span`) → eroare la compilare; cu index constant în interior, `at` nu emite nicio verificare la rulare.
- `write` pe o fereastră `, read` → eroare.
- `[[register …]]` neschimbate; un dispozitiv e o fereastră cu lungime statică `span`, iar `uart.status` e celula de la offsetul 0 al ei: `uart, 4:u64 >> at >> c` urmat de `c >> read >> seen` e același lucru cu `uart.data >> read >> seen`.

### Verificat la rulare

- `at` pe o fereastră sau cu index neconstant: `i*WIDTH + WIDTH ≤ len` (depășire → 70, în afară → 74), la nodul `at`, o dată, în ordinea programului. `read`/`write` de după nu mai verifică nimic — celula e deja verificată.
- Un `at` a cărui celulă nu e folosită tot își face verificarea (nodul e efect, nu se elimină).

### Compatibilitate

- `[[register …]]` și accesul la registre neschimbate; dispozitivul e o fereastră cu lungime statică, deci și celulele lui sunt statice.
- Port de dispozitiv: `rdi` = adresa de bază (B). Port de fereastră: `rdi` = baza, `rsi` = lungimea. Un singur port de intrare, la slotul 2.

### Cost

Mijlociu. Parser: o operație nouă (`at`), un cuvânt rezervat (`cell` nu se scrie în sursă, dar tipul există în verificator). Verificator: un tip `cell WIDTH` care nu se propagă (doar local, doar la `read`/`write`). Generator: ca la varianta 1, dar verificarea se mută la `at`. Riscul de conștientizat: celula e, în interior, o adresă absolută — un pointer care nu se poate numi, dar există în cadrul regiunii. De aceea trebuie ținută strict locală.

---

## Dovada prin execuție (aceeași pentru toate variantele)

Harness-ul raw (`test/raw-harness.c`), extins: pune **baza paginii în `rdi` și lungimea ei în `rsi`**, face `call` la intrare, iar după întoarcere raportează ieșirea (`rax`) și octeții paginii mapate la `base`.

1. **În interior:** citire la 0 și scriere la 1 → ieșire 0, iar harness-ul vede octetul scris în pagină.
2. **Citire în afară:** indexul `len` → 74, pagina neatinsă.
3. **Scriere în afară:** scriere la indexul `len` → 74 și **nici un octet nu s-a schimbat**.
4. **Negativ static:** index constant peste lungimea unui tampon → eroare la compilare, cu linia și coloana.
5. **Regresie:** `callee_saved=ok`; imaginea raw fără `0f 05`; driverul din B, nemodificat, rulează în continuare.
6. **Dispozitivul:** diff între `examples/uart-driver.argus`, `uart-driver-b.argus` și versiunea C — liniile `[[register …]]` identice caracter cu caracter.

---

## Comparație scurtă

| | 1 — index la acces | 2 — fereastra ca valoare | 3 — celula `at` |
|---|---|---|---|
| Operații noi | `length`; `read`/`write` cu index | `load`, `store`, `length`, `take`; tip `window W` | `at`, `length`; tip `cell W` (local) |
| Fereastra ca parametru de regiune | nu | **da** | nu |
| Feliere | nu | **da** (`take`) | nu |
| Dispozitiv accesibil pe octeți | nu (doar registre) | da, static | da, static |
| Cost în compilator | mic | mare | mijlociu |
| Riscul principal | limitat: o regiune nu poate primi un tampon | aliasing între valori `window`; mai mult de verificat | celula e un pointer ascuns, de ținut local |

## Recomandarea mea: **varianta 1**

Face exact ce cere etapa C — fereastră cu lungimea de la încărcător, verificare la rulare cu 74, tampoane cu lungime statică — cu cea mai mică suprafață nouă și cu mecanismul deja dovedit în B (un nume legat de un slot de intrare, rezolvat prin ancora `r15` din orice regiune). Dispozitivele și registrele rămân literal neschimbate, iar convenția `rdi` se extinde fără să se schimbe: dispozitiv = adresă (lungime statică), fereastră = adresă în `rdi` plus lungime în `rsi`.

Varianta 3 e a doua alegere dacă proprietarului îi place simetria cu registrul; o resping ca prim pas pentru că introduce primul tip care ascunde o adresă. Varianta 2 e cea care trebuie să vină peste una-două etape, când regiunile pot lua parametri compuși (după module): atunci `window u8` devine tip de parametru și `take` se adaugă peste varianta 1 fără să schimbe ce s-a scris deja — totul e aditiv.
