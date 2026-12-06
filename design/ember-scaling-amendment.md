# Amendament la `design/boot-manager-spec-v1.md` — scalarea ecranului EMBER

Data: 2026-12-06. Motiv: proprietarul are un **ThinkPad X250**, panou de 12,5" care
poate fi 1366×768 sau 1920×1080. Specificația măsurată există doar pentru
1920×1080, iar `shared/src/ember.rs` are pânza fixată la `CANVAS_W = 1920`,
`CANVAS_H = 1080`. Pe un panou care nu e 1080p, meniul ar ieși tăiat.

Acest amendament definește **regula de scalare**, derivată aritmetic din
specificația măsurată. Nu introduce valori noi de culoare, material sau tipografie:
acelea rămân cele din specificația de bază.

---

## 1. Factorul de scalare

Fie `W`, `H` modul grafic real oferit de firmware prin GOP.

```
s = min(W / 1920, H / 1080)
```

Se folosește `min`, nu media: dacă ecranul e mai lat proporțional decât 16:9,
geometria trebuie să încapă pe înălțime, nu să iasă în lateral.

| Mod | s |
|---|---|
| 1920×1080 | 1.0000 |
| 1600×900 | 0.8333 |
| 1440×900 | 0.7500 |
| 1366×768 | 0.7111 |
| 1280×800 | 0.6667 |
| 1024×768 | 0.5333 |
| 640×480 | 0.3333 |

## 2. Ce se scalează

Orice dimensiune exprimată în pixeli de referință se înmulțește cu `s` și se
rotunjește la cel mai apropiat întreg (`.5` în sus). Aplicabil la: înălțimea
rândului, padding, spațiere, latura iconiței, spațiul iconiță–text, grosimea
chenarului, lungimea și pasul hașurii, raza colțurilor, grosimea liniilor.

Procentele din `theme.txt` — meniu la 24% stânga, 33% sus, 52% lățime, 40%
înălțime — **nu se scalează**: se recalculează din `W` și `H` reali. Sunt
procente tocmai ca să funcționeze pe orice canvas.

## 3. Ce NU se scalează — și de ce

**Fontul bitmap 8×16 nu se scalează.** Un font bitmap nu poate fi redus cu 0,71
fără să devină ilizibil; generarea unei a doua dimensiuni de font este o lucrare
separată, nu o scalare.

Consecința, spusă deschis: **proporția textului față de rând crește** pe ecranele
mici. La 1920×1080 un glif de 16 px într-un rând de 42 px ocupă 38%. La
1366×768, rândul scalat are 30 px și același glif ocupă 53%. Textul e relativ
mai mare — și, pentru un meniu de boot citit de la 60 cm, asta e în favoarea
lizibilității, nu împotriva ei.

Gliful se centrează pe verticală în cutia lui de rând.

## 4. Minime absolute

Nicio dimensiune scalată nu coboară sub valoarea de mai jos, oricât de mic ar fi `s`:

| Element | Minim | Motiv |
|---|---|---|
| orice linie / contur | **1 px** | sub 1 px nu se poate desena |
| înălțimea rândului | **22 px** | glif 16 px + 2×3 px padding |
| latura iconiței | **12 px** | sub asta nu mai citește ca iconiță |
| padding orizontal text | **6 px** | textul nu atinge marginea |

## 5. Pragul de renunțare

**EMBER nu se desenează** dacă înălțimea rândului calculată, `round(42 · s)`,
coboară sub minimul de 22 px. Atunci se afișează jurnalul de boot simplu, cu
fontul 8×16, exact ca pe calea `log`. Un meniu desenat pe un canvas prea mic
arată ca un defect, nu ca un design.

Condiția se exprimă pe înălțimea rândului, **nu** pe `H · s` — o formulă pe
`H · s` ar fi tăiat exact cazul pe care îl reparăm: la 1366×768, `H · s = 546`,
sub orice prag de 600, deși rândul iese la 30 px și încape perfect.

| Mod | s | rând | rezultat |
|---|---|---|---|
| 1920×1080 | 1.000 | 42 | meniu |
| 1366×768 | 0.711 | 30 | **meniu** |
| 1280×800 | 0.667 | 28 | meniu |
| 1024×768 | 0.533 | 22 | meniu (la minim) |
| 800×600 | 0.417 | 18 | jurnal |
| 640×480 | 0.333 | 14 | jurnal |

Testul existent `artifacts/screens/boot-640x480.png` rămâne valid și trebuie să
arate în continuare jurnalul.

## 6. Valorile calculate pentru 1366×768

`s = 0.7111`

| Element | Referință | Calculat | Folosit |
|---|---|---|---|
| înălțime rând | 42 | 29.87 | **30** |
| padding rând | 10 | 7.11 | **7** |
| spațiere între rânduri | 9 | 6.40 | **6** |
| iconiță | 25×25 | 17.78 | **18×18** |
| spațiu iconiță–text | 15 | 10.67 | **11** |
| contur chenar | 2 | 1.42 | **1** |
| hașură, pas | 18 | 12.80 | **13** |
| hașură, lățime slash | 2 | 1.42 | **1** |
| text | 8×16 | — | **8×16, nescălat** |

Verificare de încadrare pe verticală, 1366×768:
rând 30 px × 4 intrări = 120 px, plus 3 spațieri × 6 = 18 px → 138 px de listă.
Meniul are 40% din 768 = 307 px. Încape cu loc pentru antet și subsol.

## 7. Criteriu de acceptare

Un meniu nu se consideră corect pentru o rezoluție până când nu există o
**captură QEMU reală la acea rezoluție**, cu `\ARGUS\SCREEN.CFG` forțând modul,
și până când geometria din captură nu corespunde cu valorile din §6 la o
măsurare directă pe pixeli.

Captura se compară cu referința de 1920×1080 redimensionată la 1366×768.
Diferențele admise sunt exact cele declarate în §3: textul mai mare proporțional.

Fișier așteptat: `artifacts/screens/bootmenu-ember-1366x768.png`.
