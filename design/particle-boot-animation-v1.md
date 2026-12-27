# ARGUS — Animația de boot cu particule, v1

### Specificație măsurată, pânză de referință 1920×1080

**Înlocuiește** `design/boot-animation-screenplay-v1.md` (scenariul EMBER, D1–D3). Decizia proprietarului,
2026-12-21: logo-particulele se asamblează din zero la boot, pulsează ca valul unei ape la final, iar în
meniul Boot Manager sunt fundalul din spatele intrărilor. Totul procedural — fără gif, mp4 sau cadre
pre-randate; `ARGUS_Particule_preview.mp4` este **referință**, nu resursă.

**Regula documentului:** fiecare număr e **măsurat** (în mp4, în cadrele 1080p sau în codul care rulează),
**moștenit** dintr-o valoare măsurată, sau **derivat** printr-o operație scrisă. Ce e ales de designer e
marcat „ales"; nu se prezintă ca măsurat.

---

## 1. Ce s-a măsurat (și ce s-a corectat față de brief)

Măsurat pe `ARGUS_Particule_preview.mp4` (768×432, 24 fps, 96 cadre, 4.000 s, yuv420p) și pe cadrele 1080p
fixate în `design/reference/particle-boot/` (upscale nearest-neighbour 768×432 → 1920×1080, 2.5×).

| Mărime | Valoare măsurată | Unde |
|---|---|---|
| Fundal mp4 | `#0F0E11` | (5,5), (384,20), (760,420) |
| Fundal în PNG-urile 1080p | `#0D0D10` | (10,10), (960,40), (1900,1070) — conversia RGB a extragerii |
| Pixeli aprinși, luma ≥ 24 | **9.35 %** (mp4) / 9.22 % (1080p) | prag pe luma `(54R+183G+19B)>>8` |
| Pixeli aprinși, luma ≥ 40 | **7.67 %** / 7.69 % | idem |
| Pixeli aprinși, luma ≥ 60 | 5.74 % / 5.82 % | idem |
| Cutia aprinsă (luma ≥ 40), 1080p | **x 415 … 1507, y 158 … 922** (1092×764) | frame-1.6 |
| Cutia aprinsă (luma ≥ 80), 1080p | x 420 … 1507, y 160 … 922 | frame-1.6 |
| Semnul (mark) | **x 620 … 1304, y 158 … 659** (684×501); acoperiș y 158…437, bară y 463…659 | profile de rând/coloană, frame-1.6 |
| Wordmark | x 415 … 1507, **y 778 … 922** (1092×144), despicat de o tăietură orizontală y 835…842 | idem |
| Gol semn → wordmark | **119 px** | 778 − 659 |
| Raze de pixeli aprinși (mp4, prag 60 / 80) | median **3 / 2 px**, medie 3.39 / 2.52 px | rulări orizontale și verticale |
| Vârfuri locale de luma (mp4, ≥ 80) | **2 331**; luma medie a vârfurilor **129** | maxim local 3×3 |
| Luma pixelilor aprinși (mp4, ≥ 40) | p10 **47**, p50 **80**, p90 **129**, p99 **169**, max **224** | frame 48 |
| Luma maximă în cadrele 1080p | 214 / 226 / 219 / 219 / 243 / 216 | cele 6 cadre |
| Medie pixeli aprinși (≥ 100), 1080p | 125.1 | frame-1.6 |
| Diferență între cadre consecutive (24 fps) | **6.09 %** din pixeli se schimbă cu > 10 niveluri pe canal; medie 1.83 / canal pe tot cadrul | cadrele 48 → 49 |

**Corecții față de brief (măsurat, nu presupus):**

- Fundalul referinței este `#0F0E11` (mp4) / `#0D0D10` (PNG extras), **nu** `#09080B`. Nimic din referință nu
  e `#080808`; pânza noastră rămâne `#080808` (`DESKTOP`, `ember.rs:165`), iar negrul ridicat al referinței
  nu se reproduce.
- Cutia aprinsă la 1080p este x 415…1507, y 158…922 (brief: 430…1490 / 160…910). Ambele variante depășesc
  interiorul cadrului (y 165.7…917.3), deci lockup-ul **se scalează și se clampează** (§3).
- Particulele referinței sunt **neutre** (medie a pixelilor aprinși la prag 100: 125.1, 124.3, 124.0 — R ≈ G ≈ B).

## 2. Cadru, poartă de desenare, scalare, tokeni

- **Pânză de referință 1920×1080.** Toate lungimile de mai jos sunt în pixeli de referință.
- **Cadrul exterior nu se atinge:** x 160.5…1762.5, y 164.5…918.5, teșitură 49, linie 2 px, `#553729` /
  `#F0DCC0`, halou. **Interiorul utilizabil: x 161.7…1761.3, y 165.7…917.3** (1599.6 × 751.6). Tot câmpul
  de particule — ținte, poziții de start, deplasare de val — trăiește în interior.
- **Poarta de desenare** e cea din `Geo::new` (`ember.rs:411–416`): `1080·s ≥ 600` și `42·s ≥ 24`. La
  1920×1080, 1366×768, 1280×800 se desenează; la 1024×768 nu (tabelul din amendament §5 e greșit, codul
  câștigă). Când poarta cade, animația nu există și loaderul rămâne pe jurnalul de boot.
- **Scalare:** `s = min(W/1920, H/1080)`; fiecare constantă de mai jos se înmulțește cu `s` (poziții
  fracționare, lungimi rotunjite `.5` în sus, minim 1 px). Raza particulei: `max(2.0, r·s)`. Meniul
  folosește procentele proprii din `Geo::new` (`0.24/0.33/0.52/0.40`), nemodificate. La 1366×768: `s = 0.7111`.
- **Tokeni.** Niciun token EMBER nu e neutru: cel mai apropiat, `#9C9289` (TEXT_DIM), are R−B = 19. Se
  **declară un token nou**, singurul nou din acest document:

  ```
  pub const PARTICLE_GREY: u32 = 0x9A_9A_9A;   // 154,154,154 — neutru, R = G = B
  ```

  Particula nu are culoare proprie: se desenează cu `PARTICLE_GREY` la alpha `a_i(t)` (§4.6), deci pixelul
  compus pe `#080808` este `8 + (154 − 8)·a/255` — o scală de gri neutră, ca referința.

  | Valoare | L (WCAG) | vs `#080808` | vs `#E6D9CC` |
  |---|---|---|---|
  | `#080808` desktop | 0.0024 | 1.00 | 14.46 |
  | `#444444` plafon meniu | **0.0578** | 2.06 | **7.03** |
  | `#606060` (4.5:1) | 0.1170 | 3.18 | 4.54 |
  | `#9A9A9A` PARTICLE_GREY | 0.3231 | 7.12 | 2.03 |
  | `#C0C0C0` particulă maximă la repaus | 0.5271 | 11.01 | 1.31 |
  | `#E6D9CC` text rând | 0.7081 | 14.46 | 1.00 |
  | `#4A2607` contur rând | 0.0286 | 1.50 | 9.65 |
  | `#B4540A` iconiță rând | 0.1607 | 4.02 | 3.60 |
  | `#180F09` placă selecție | 0.0056 | 1.06 | 13.65 |

## 3. Lockup-ul: geometria țintă (1920×1080)

Referința: lockup 1092 × 764 px (x 415…1507, y 158…922), cu semn 684×501 și wordmark 1092×144, gol 119.
Interiorul are 751.6 px înălțime, deci referința **nu încape**: se scalează cu

```
k = 0.96        ales: cel mai mare factor cu 2 zecimale care lasă ≥ 9 px liber sus și jos
```

**Așezare (derivată):** lockup-ul se centrează pe centrul interiorului, **(961.5, 541.5)**.

| Element | Valoare exactă (1080p) | Derivație |
|---|---|---|
| Înălțimea totală | **733.44** | 764 × 0.96 |
| Marginea de sus / jos | **9.08 / 9.08** | (751.6 − 733.44) / 2; 165.7 + 9.08 = 174.78; 917.3 − 9.08 = 908.22 |
| Semn — cerneală | **x 633.0 … 1289.9** (657), **y 174.78 … 655.74** (481) | 684×0.96, 501×0.96, centrat pe x 961.5 |
| Gol semn → wordmark | **114.24** | 119 × 0.96 |
| Wordmark — cerneală | **y 769.98 … 908.22** (138.24) | 655.74 + 114.24; 144 × 0.96 |
| Wordmark — lățime | **x 624.3 … 1298.6** (674.3) | aspectul atlasului, vezi mai jos |
| Lățimea totală | 674.3 | max(657, 674.3) |

**Wordmark-ul nu se întinde.** Referința are un wordmark stencil de 1092 px lățime la cap 144 (aspect 7.58);
atlasul are `ARGUS` la cap 41 cu cerneală 200 px (aspect 4.88). Wordmark-ul de particule este **același
atlas** (stilul 0), scalat izotrop la cap 138.24: factor `s_w = 138.24 / 41 = 3.3717`, cerneală
`200 × 3.3717 = 674.3 px`. Originea pen-ului: `pen0 = 961.5 − 94·s_w = 644.5` (cerneala atlasului: −6 … 194
în unități de pen). Nu există stretch orizontal; lățimea de 674.3 px e consecința asumată.

### 3.1 Masca țintelor — două mulțimi

**M1 — semnul.** Exact tabelul `ember::mark()` (`ember.rs:757–790`), ca în meniu: `upper` ∪ `lower` ∖ `slit`
(cele 24 de puncte, neschimbate). Cutia în care se mapează `(u,v)`: extinderea cernelii tabelului este
u ∈ [0, 0.985], v ∈ [0, 0.98], deci cutia poligoanelor este

```
x0 = 633.0   x1 = 633.0 + 657/0.985 = 1300.0
y0 = 174.78  y1 = 174.78 + 481/0.98 = 665.6
```

Aria cernelii: `0.45288 × 667 × 490.8 = 148 255 px²` (P1 0.20525 + P2 0.25399 − fanta 0.00636).

**M2 — wordmark-ul.** Acoperirea glyph-urilor `A R G U S` din stilul 0 al atlasului (`bootmenu_atlas.bin`,
cap 41), mapată izotrop în cutia de cerneală x 624.3…1298.6, y 769.98…908.22. Test de mască pentru un punct
(x, y): `gx = (x − 644.5)/s_w`, `row = (y − 769.98)/s_w`; se găsește glyph-ul al cărui interval de advance
îl conține pe `gx` (A 0–39, R 39–80, G 80–123, U 123–164, S 164–202), `col = gx − pen − dx`; punctul e în
mască dacă `0 ≤ col < w`, `0 ≤ row < h` și `alpha[offset + row·w + col] ≥ 128`. Aria: `4 051 px² × s_w² =
46 053 px²`.

**Împărțirea particulelor urmează aria:** 148 255 / (148 255 + 46 053) = **76.3 % semn**, 23.7 % wordmark.

## 4. Starea 1 — asamblarea din zero (t = 0 … 1600 ms)

### 4.1 Numărul de particule și mărimea (derivate din măsurători)

- Pixeli aprinși în referință (luma ≥ 40): 7.67 % × 2 073 600 = **159 068 px**.
- Raza de pixeli ai unei particule: median 2–3 px la 768 → **6.3–7.5 px diametru** la 1080p.
- **N = 4 800 particule**, raza `r_i = 3.0 + 0.5·u_i` px (diametru 6.0–7.0 px), medie 3.25 px.
  Aria totală: `4 800 · π · 3.25² = 159 279 px` = **7.68 %** din pânză — egal cu măsuratul 7.67 %.
- Defalcare: **N_mark = 3 662**, **N_word = 1 138** (76.3 % / 23.7 %).
- Fiecare particulă e un disc plin: `Surface::disc(cx, cy, r_i, PARTICLE_GREY)` la alpha `a_i(t)`.

### 4.2 PRNG determinist

```
xorshift64:  x ^= x << 13;  x ^= x >> 7;  x ^= x << 17;
u  = (x >> 11) as f64 / 9007199254740992.0;      // 53 de biți, u ∈ [0,1)
sămânța:  x0 = 0x41524755535F5031                // ASCII "ARGUS_P1"
```

Ordinea extragerilor este fixă și face parte din specificație: pentru fiecare particulă i = 0…N−1, în
ordine — (1) `sx`, (2) `sy`, (3) `g_i`, (4) `rad_i`, (5) `φ_i`. Țintele se extrag **înaintea** acestor cinci:
întâi N_mark ținte în M1, apoi N_word ținte în M2, fiecare prin respingere — `(x, y)` uniform în cutia
măștii, acceptat dacă masca e 1. Același seed dă aceleași 4 800 de particule pe orice mașină.

### 4.3 Pozițiile de start — distribuția și regiunea

`sx_i, sy_i` uniform pe arie în **interiorul cadrului**: x ∈ [161.7, 1761.3], y ∈ [165.7, 917.3]
(`sx = 161.7 + u·1599.6`, `sy = 165.7 + u·751.6`). Nimic nu pornește în afara interiorului.

### 4.4 Rangul și întârzierea

Coordonate normalizate ale țintei în lockup: `u_i = (x_t − 624.3)/674.3`, `v_i = (y_t − 174.78)/733.44`.

```
r_i = 0.75·v_i + 0.25·u_i            ∈ [0,1]
d_i = 900 · r_i  (ms)                → 0 … 900 ms
```

O măturare diagonală sus→jos, stânga→dreapta: semnul (v ≤ 0.66) se ridică primul, wordmark-ul (v ≥ 0.81)
urmează. Zero dependență de PRNG: rangul e o funcție de țintă.

### 4.5 Zborul — poziția ca polinom închis

`F = 700 ms`. Pentru `t ∈ [d_i, d_i + 700]`: `s = (t − d_i)/700`; `p = 1 − (1 − s)³` (**EASE_OUT_CUBIC**).

```
x_i(t) = sx_i + p · (x_t − sx_i)
y_i(t) = sy_i + p · (y_t − sy_i)
```

Ultima particulă aterizează la `900 + 700 = 1600 ms`. Fără libm: un cub.

### 4.6 Luminozitatea pe parcursul zborului

Griul de repaus al particulei: `g_i = 96 + 96·u_i` ∈ **[96, 192]** (măsurat: luma pixelilor aprinși p10 47 …
p99 169, max 224; vârfuri medii 129). Alpha pe durata zborului:

```
a_i(t) = 255 · (0.30 + 0.70 · p_i(t))      0.30 → 1.00
```

Pixelul compus pe `#080808` (gri = `8 + (154 − 8)·a/255` pentru PARTICLE_GREY, apoi scala de gri `g_i`):

| moment | alpha | pixel pentru g_i = 96 | pixel pentru g_i = 192 |
|---|---|---|---|
| t = 0 (împrăștiate) | 0.30 | **34** | **63** |
| mijlocul zborului (p = 0.5) | 0.65 | 65 | 128 |
| aterizare (p = 1) | 1.00 | **96** | **192** |

La t = 0 câmpul apare dintr-o tăietură (ca în vechiul scenariu), la alpha 0.30 — praf gri întunecat care se
aprinde pe măsură ce aterizează.

### 4.7 Shimmer-ul de repaus (măsurat în referință, acum definit)

Referința nu se mișcă: silueta e fixă, strălucirea pulsează. Model:

```
T(u) = 1 − |2u − 1|                                     undă triunghiulară, fără trig
g_i(t) = g_i · (0.80 + 0.40 · T( (t/360 + φ_i) mod 1 ))  φ_i = extras/255, perioadă P = 360 ms
```

Factor ∈ [0.80, 1.20], medie 1.00 → **luma medie constantă**, ca măsuratul. La 24 fps (41.67 ms), Δu = 0.1157,
ΔT = 0.463 → Δg = 0.185·g_i ∈ **[18, 36]** niveluri între cadre consecutive, medie 26 — față de măsuratul
≈ 24 pe pixel aprins și 6.09 % din pânză schimbându-se cu > 10 niveluri. Se aplică **numai după aterizare**
(§7, pasul 10). Plafon absolut: **g ≤ 224** (luma maximă măsurată în referință).

## 5. Starea 2 — valul (pulsul), t = 1600 … 2900 ms

**Bătăile inimii: două bătăi, nu una.** Un puls singur ar fi un inel; inima bate „lub-dub". Două bătăi per
bătaie, două bătăi complete.

| Parametru | Valoare | Derivație / motiv |
|---|---|---|
| Origine `O` | **(961.5, 415.3)** | centrul cutiei de cerneală a semnului: (633.0+1289.9)/2, (174.78+655.74)/2 |
| Direcție | **radială, spre exterior** | inel de apă; `ux = (x−Ox)/d`, `uy = (y−Oy)/d` |
| Viteza `c` | **1.6 px/ms** | inelul ajunge la cea mai apropiată țintă (d = 407) în 254 ms și la cea mai depărtată (d = 597.2) în 373 ms |
| Lungimea de undă `λ` | **220 px** | grosimea inelului; trece un punct în λ/c = 137.5 ms |
| Profilul undei | `B(s) = 4·S(s)·(1 − S(s))`, `S(s) = s³(10 − 15s + 6s²)` | bell C¹ (valoarea și derivata 0 la capete), vârf 1 la s = 0.5; doar polinoame |
| Faza | `s = (d_i − c·(t − τ_k)) / λ`; `B = 0` dacă `s ∉ [0, 1)` | inelul pornește din O la τ_k |
| Distanța `d_i` | `approx_sqrt((x−961.5)² + (y−415.3)²)` | `paint.rs:815`; se precalculează o dată |
| Amplitudinea | `A_1A = 7 px`, `A_1B = 4.34 px`, `A_2A = 5.95 px`, `A_2B = 3.69 px` | 7 px e maximul care ține tot câmpul în interior (§5.2) |
| Amortizarea cu distanța | `D(d) = 1 / (1 + d/900)²` | rațional, fără `exp`; 1 la O, 0.36 la d = 597 |
| Deplasarea | `Δ_i(t) = Σ_k A_k · B(s_ik) · D(d_i)` pe direcția radială | sumă peste pulsuri active |
| Strălucirea | `β_1A = 0.55`, `β_1B = 0.40`, `β_2A = 0.47`, `β_2B = 0.34`; `g_i(t) = min(224, g_i · shimmer · (1 + Σ_k β_k·B(s_ik)))` | creasta inelului se aprinde |

**Pozitia în timpul valului:** `x_i' = x_t + Δ_i·ux_i`, `y_i' = y_t + Δ_i·uy_i`. Deplasarea e **numai
radială** — particulele se îndepărtează de centrul semnului și revin; nu se rotesc, nu se scalează.

### 5.1 Cele patru pulsuri

| Puls | τ (ms) | A (px) | β | Se stinge la (ms) |
|---|---|---|---|---|
| 1 — bătaia 1, A (lub) | **1600** | 7.00 | 0.55 | 2111 |
| 2 — bătaia 1, B (dub) | **1780** | 4.34 | 0.40 | 2291 |
| 3 — bătaia 2, A | **2200** | 5.95 | 0.47 | 2711 |
| 4 — bătaia 2, B | **2380** | 3.69 | 0.34 | 2891 |

Bătaia A→B: **180 ms**. Bătaie→bătaie: **600 ms** (1600 → 2200). A doua bătaie e 0.85 × prima (semnul
obosește). Fiecare puls se stinge la `τ + (d_max + λ)/c = τ + 511 ms`, cu `d_max = 597.2 px` (colțurile de jos
ale wordmark-ului, x 624.3 / 1298.6, y 908.22). Pulsurile 2 și 3 se suprapun 91 ms; se adună.

### 5.2 Verificarea interiorului

Deplasarea maximă: 7 px × D(597) = 7 × 0.361 = 2.53 px la colțurile wordmark-ului; 7 × D(407) = 3.32 px la
vârful semnului. Cu raza particulei (3.25 px): sus 174.78 − 3.32 − 3.25 = **168.2** > 165.7 ✓; jos
908.22 + 2.53 + 3.25 = **914.0** < 917.3 ✓. Niciun pixel nu atinge linia cadrului; nu e nevoie de clamp.

### 5.3 Sfârșitul și ultimul cadru

**T = 2900 ms.** Ultimul puls se stinge la 2891 ms; la 2900 toate deplasările sunt 0 și toate pulsurile sunt
stinse. **Ultimul cadru = starea de repaus:** toate cele 4 800 de particule pe ținte, `g_i` la alpha 255 cu
shimmer-ul evaluat la t = 2900, plafon 224, cadrul exterior și desktopul neschimbate. Animația returnează,
ultimul cadru rămâne pe framebuffer, loaderul cheamă `ExitBootServices` (ca în vechiul scenariu §7).

## 6. Starea 3 — fundalul meniului Boot Manager

Meniul se pictează **înaintea** animației (2000 ms, ca azi). Câmpul de particule intră în **pasa de fundal**
(`ember::background()`), înaintea regulilor, antetului, rândurilor și subsolului — deci rândurile, selecția și
indicațiile sunt desenate peste el și nu sunt acoperite niciodată.

### 6.1 Așezare

Lockup-ul de particule, **scalat cu `k_m = 0.56`** și centrat pe centrul cutiei de meniu
(460 + 998/2, 356 + 432/2) = **(959, 572)**:

| Element | Valoare (1080p) |
|---|---|
| Lockup (cerneală) | x **770.2 … 1147.8**, y **366.6 … 777.4** (377.6 × 410.7) |
| Semn | x 775.0 … 1143.0, y 366.6 … 636.0 (367.9 × 269.4) |
| Wordmark | x 770.2 … 1147.8, y 699.9 … 777.4 (377.6 × 77.4) |
| Margini în cutia meniului | sus 10.6, jos 10.6, stânga 310.2, dreapta 309.2 |

`k_m = 0.56` e ales astfel încât lockup-ul să încapă în cutia meniului (432 px) cu 10.6 px liber sus și jos;
nu depășește cutia, deci nu atinge banda de antet (până la y 274) și nici regula de subsol (y 811).
La 1366×768 totul se scalează cu `s`; cutia de meniu are propriile procente (327, 253, 710, 307).

### 6.2 Particulele din meniu

- **N_m = 1 504** = 4 800 × 0.56² (densitatea pe arie se păstrează); raza `r_i = 0.56·r_i` → 1.68…1.96 px.
- Aceleași ținte, aceeași mască, același PRNG și același seed; generația e cea a stării de repaus.

### 6.3 Înghețat, nu animat — motivul măsurat

`remember_background()` copiază cutia meniului o dată în `BG_CACHE` (1024×448 ≥ 998×432), iar `update()`
restaurează cutia și refulează doar cutia la fiecare tastă/tick (`ember.rs:112–158, 1186–1226, 1369–1392`).
Un shimmer care ar rula în cutie ar fi **șters la prima tastă**. Deci: **câmpul din meniu este înghețat** —
se coace în pasa de fundal înainte de `remember_background()`, iar instantaneul îl conține; `update()` îl
restaurează identic. Nimic din afara cutiei nu se redesenează oricum. Niciun cadru de meniu nu se
recalculează după prima pictare.

Starea înghețată este starea de repaus cu shimmer-ul evaluat la t = 0:
`g_rest_i = min(224, g_i · (0.80 + 0.40·T(φ_i)))`.

### 6.4 Estomparea (plafonul de lizibilitate)

Fiecare particulă din meniu se desenează cu alpha 255 și griul

```
g_menu_i = 8 + (g_rest_i − 8) · DIM,      DIM = 0.278
```

`DIM = 0.278` e derivat din plafon: cel mai luminos pixel posibil, `g_rest = 224`, dă
`8 + 216·0.278 = 68 = #444444`, L = 0.0578 ≤ 0.058 → **7.03 : 1** față de `#E6D9CC` (textul rândurilor
neselectate și al indicațiilor) — pragul de 7:1 din brief. Pixelul mediu: `8 + (144−8)·0.278 = 46`
(`#2E2E2E`, 9.80:1 față de `#E6D9CC`). Referința ar da 3.13:1 (eșec AA) — de aceea câmpul din meniu **nu**
are luminozitatea din mp4.

### 6.5 Masca din meniu — ce nu se atinge

Câmpul se pictează **numai** dacă toate condițiile sunt adevărate:

1. **În cutia meniului:** x 460…1457, y 356…787 (oricum adevărat pentru lockup-ul de la §6.1).
2. **În afara conturului oricărui rând:** `|rounded_rect_sdf(rând)| > 2.0 px` pentru fiecare rând desenat
   (`paint.rs:522`, existent). Conturul `#4A2607` stă la exact 1.50:1 pe `#080808`; peste `#444444` ar cădea
   la 1.37:1. Masca îl ține la nivelul desktopului — 2 px de gol în jurul conturului.
3. **În afara cutiei iconiței:** x 469…496, y `top+10 … top+31` pentru fiecare rând desenat (iconița
   `#B4540A` cere fundal cu L ≤ 0.020, adică acoperire ≤ 12–18 %; câmpul nu are voie sub ea).

Rândul selectat este o placă opacă `#180F09` desenată după câmp și îl acoperă singur. Textul rândurilor,
indicațiile de taste și linia de numărătoare se desenează după câmp și rămân ≥ 7.03:1 prin plafonul din
§6.4; nu li se aplică mască. **Rândurile, selecția, contururile, iconițele, textul, antetul, banda de antet,
regula de subsol și cadrul rămân exact cum sunt azi** — nicio culoare, poziție sau dimensiune schimbată.
Cadrul EMBER (poligoane, trasee, bevel-uri, fazele D1–D3) **dispare**; singurul lucru care se schimbă în
meniu este că pasa de fundal are în plus câmpul de particule estompat.

Cu 2 intrări (bootul de azi: `entries=2` în `artifacts/boot.log`), câmpul stă sub rândurile 0–1 (y 356…448)
și în banda liberă y 449…721; cu 3–4 intrări (`MENU_MAX_ENTRIES = 4`) rândurile suplimentare trec peste el și
rămân lizibile prin aceleași trei reguli — de aceea masca e definită pe geometria rândurilor, nu pe un
dreptunghi fix.

## 7. Cronologia (ms, de la primul cadru al animației)

Eșantionare la **16 ms** (≈ 62.5 fps); fiecare cadru evaluează starea la propriul `t`. Un pas care începe
la 1060 e vizibil prima dată la 1072 — întârziere de cel mult un cadru, durata nu se schimbă.

| # | t (ms) | dur (ms) | Element | Ce se schimbă exact | Easing |
|---|---|---|---|---|---|
| 1 | 0 | 0 | meniul EMBER | dispare integral, într-un singur cadru (antet, bandă, contur panou, rânduri, subsol, câmpul de particule al meniului) | tăietură |
| 2 | 0 | 0 | câmpul (4 800) | apar la pozițiile de start (§4.3), `g_i` §4.6, alpha **0.30** | tăietură |
| 3 | 0 | 900 | rangul | `d_i = 900·(0.75·v_i + 0.25·u_i)` — particula i pleacă la `d_i` | — |
| 4 | `d_i` | 700 | zborul | `s = (t − d_i)/700`; `p = 1 − (1−s)³`; `(x,y) = start + p·(țintă − start)`; alpha `0.30 + 0.70·p` | `EASE_OUT_CUBIC` |
| 5 | 1600 | 0 | asamblarea | toate particulele pe ținte, alpha 1.00, `g_i` ∈ [96,192]; shimmer pornește | — |
| 6 | 1600 | 511 | bătaia 1, A | puls τ = 1600, A = 7.00 px, β = 0.55, `B(s)` §5 | bell `4S(1−S)` |
| 7 | 1780 | 511 | bătaia 1, B | puls τ = 1780, A = 4.34 px, β = 0.40 | bell |
| 8 | 2200 | 511 | bătaia 2, A | puls τ = 2200, A = 5.95 px, β = 0.47 | bell |
| 9 | 2380 | 511 | bătaia 2, B | puls τ = 2380, A = 3.69 px, β = 0.34 | bell |
| 10 | 1600 | până la 2900 | shimmer | `g_i(t) = g_i·(0.80 + 0.40·T((t/360 + φ_i) mod 1))`, plafon 224, peste tot după așezare | triunghi |
| 11 | **2900** | **0** | **handoff** | ultimul cadru = repaus (§5.3), înghețat; loaderul cheamă `ExitBootServices` | — |

**Faze:** I = 0–1600 (asamblare) · II = 1600–2900 (pulsuri, cu shimmer continuu) · III = 2900, durată zero
(handoff). **Durata totală: 2900 ms** (față de 2400 ms în scenariul EMBER). Cost de boot: +2900 ms după cei
2000 ms ai meniului.

**Curbe, nume și polinoame (fără libm):** `EASE_OUT_CUBIC`: `p = 1 − (1−s)³`; `EASE_OUT_QUAD`:
`p = 1 − (1−s)²` (rezervat, nefolosit); triunghiul `T(u) = 1 − |2u − 1|`; bell-ul
`B(s) = 4·S(s)·(1 − S(s))`, `S(s) = s³(10 − 15s + 6s²)`.

## 8. Memoria pe care loaderul trebuie s-o rezerve

Starea unei particule, aliniată la 8 octeți (**40 B**):

```
#[repr(C, align(8))]
struct Particle {        // 40 B
    tx: f32, ty: f32,    // 8   ținta (px pânză)
    sx: f32, sy: f32,    // 8   startul (px pânză)
    d:  f32,             // 4   distanța la originea valului
    ux: f32, uy: f32,    // 8   vectorul unitar radial (precalculat)
    rank: u16,           // 2   r_i × 65535 → d_i = 900·rank/65535 ms
    grey: u8,            // 1   g_i ∈ [96,192]
    phase: u8,           // 1   φ_i ∈ [0,255]
    rad: u8,             // 1   r_i × 4 (12…14 → 3.0…3.5 px)
    pad: u8,             // 1
}
```

| Rezervă | Calcul | Bytes | Pagini de 4 KiB |
|---|---|---|---|
| Canvas 1920×1080 (există deja, `CANVAS_PIXELS`) | 1920·1080·4 | 8 294 400 | 2 025 |
| Patch de fundal (bază + cadru + halou, refăcut din el în fiecare cadru) | 1604 × 756 × 4 (x 160…1763, y 164…919) | 4 853 760 | 1 185 |
| Particule | 4 800 × 40 = 192 000 → 192 512 | 192 512 | 47 |
| **Total** | | **13 340 672 B (12.72 MiB)** | 3 257 |

**Nou față de azi: 5 046 272 B (4.81 MiB)**, declarat în `BootInfo::loader_reserved` cu un tip nou
(`reservation_kind::ANIMATION`), aliniat la pagină, înainte de `ExitBootServices`. Măștile nu se
stochează: se evaluează o dată la coacere, direct din poligoane (`point_in_polygon`, `ember.rs:729`) și din
atlas. Meniul refolosește același tablou (primele 1 504 intrări). Zero alocări per cadru.

## 9. Acceptarea în QEMU (1920×1080)

### 9.1 Cadrele de referință fixate

Fixate în `design/reference/particle-boot/` (extrase din `ARGUS_Particule_preview.mp4`, 768×432 →
1920×1080 nearest-neighbour; referința e 24 fps, deci nu se compară cadru-cu-cadru, ci statistic):

| Fișier | t în mp4 | Ce fixează |
|---|---|---|
| `frame-0.0-1080p.png` | 0.000 s | silueta de repaus, faza de start a buclei |
| `frame-1.6-1080p.png` | 1.600 s | silueta de repaus, faza de mijloc — **ținta principală** |
| `frame-3.2-1080p.png` | 3.200 s | silueta de repaus, strălucirea cea mai puternică (max luma 243) |
| `frame-3.95-1080p.png` | 3.950 s | silueta de repaus, sfârșitul buclei |

Celelalte două (0.8, 2.4) sunt aceeași siluetă cu alt shimmer; nu adaugă o condiție de acceptare.
SHA-256: 0.0 `5abf918d…`, 1.6 `534ece9f…`, 3.2 `956ba1ab…`, 3.95 `7d4e68b6…`.

### 9.2 Capturile QEMU comparate

Cu hook-ul de test `argus_test_anim_t` (fixează `t` și randează un singur cadru, ca în vechiul scenariu
§9), comise în `artifacts/screens/`:

| Captură | t / stare | Se compară cu |
|---|---|---|
| `particle-final-1920x1080.png` | t = 2900 (ultimul cadru) | `frame-1.6-1080p.png` |
| `particle-assembly-0900-1920x1080.png` | t = 900 (zbor în curs) | — (se judecă singură, criteriile 8–10) |
| `particle-wave-1700-1920x1080.png` | t = 1700 (bătaia 1 A, la vârf) | — (criteriile 11–12) |
| `bootmenu-particles-1920x1080.png` | meniul, numărătoare 2 s | `frame-1.6-1080p.png` + criteriile 13–16 |
| `particle-final-1366x768.png` | t = 2900 la 1366×768 | poarta de scalare |

### 9.3 Cum se judecă fiecare

Măsurat pe captură cu același prag de luma `(54R+183G+19B)>>8` folosit pe referință.

| # | Criteriu | Referință (măsurat) | Bandă de trecere |
|---|---|---|---|
| 1 | Fundal, pixel (10,10) | `#0D0D10` | exact `#080808` (codul câștigă; referința nu se copiază) |
| 2 | Pixeli aprinși, luma ≥ 40 | 7.69 % | **6.9 – 8.5 %** |
| 3 | Pixeli aprinși, luma ≥ 100 | 2.43 % | 1.9 – 3.2 % |
| 4 | Cutia aprinsă (luma ≥ 40) | x 415…1507, y 158…922 | **x 621…1302, y 171…912** ± 8 px (lockup-ul nostru, §3) |
| 5 | Luma maximă | 219 (1.6) / 243 (3.2) | ≤ 224 |
| 6 | Media pixelilor cu luma ≥ 100 | 125.1 | **110 – 150** |
| 7 | Rulare mediană de pixeli aprinși pe rând (luma ≥ 60) | 2–3 px la 768 → 6.3–7.5 px | **5.5 – 8.0 px** |
| 8 | t = 900: particule în afara interiorului (x 161.7…1761.3, y 165.7…917.3) | — | **0 pixeli** |
| 9 | t = 900: pixeli aprinși (≥ 24) | — | **6.5 – 8.0 %** (particulele sunt încă împrăștiate, aria totală a discurilor e 7.68 %) |
| 10 | t = 900: luma maximă | — | ≤ 192 (nicio particulă nu și-a atins griul de repaus înainte de aterizare) |
| 11 | t = 1700: inelul de val | — | pixeli aprinși la d ∈ [140, 360] px față de O cu luma > repausul lor (creasta, β·B ≥ 0.2) |
| 12 | t = 1700: luma maximă | — | ≤ 224, ≥ 192 (creasta se aprinde) |
| 13 | Meniu: pixelul cel mai luminos din cutia meniului, sub rânduri/indicații | — | **≤ #444444 (68,68,68)** |
| 14 | Meniu: contrast text rând neselectat `#E6D9CC` față de fundalul de sub el | — | **≥ 7.0 : 1** (L_fundal ≤ 0.058) |
| 15 | Meniu: conturul `#4A2607` al rândurilor neselectate | 1.50:1 pe `#080808` | **neschimbat**: pixelii conturului au fundal `#080808` (masca §6.5.2) |
| 16 | Meniu: iconița `#B4540A` | 4.02:1 pe `#080808` | fundal sub iconiță `#080808` (masca §6.5.3) |
| 17 | Meniu: stabilitate la tastă | — | diferență 0 între `bootmenu-particles` înainte și după prima tastă (câmpul înghețat, §6.3) |
| 18 | 1366×768: cutia aprinsă | — | x 441…926, y 122…648 ± 6 px (lockup × s) |

### 9.4 Liniile seriale (dovada rulării)

```
[ARGUS-ANIM] stage=particles event=baked count=4800 mark=3662 word=1138 seed=41524755535F5031
[ARGUS-ANIM] stage=particles event=menu count=1504 scale=560 dim=278 frozen=1
[ARGUS-ANIM] stage=particles event=assembled t_ms=1600 frames=… dropped=…
[ARGUS-ANIM] stage=particles event=pulse index=1 t_ms=1600 amp_px=7.00 beta=0.55
[ARGUS-ANIM] stage=particles event=pulse index=2 t_ms=1780 amp_px=4.34 beta=0.40
[ARGUS-ANIM] stage=particles event=pulse index=3 t_ms=2200 amp_px=5.95 beta=0.47
[ARGUS-ANIM] stage=particles event=pulse index=4 t_ms=2380 amp_px=3.69 beta=0.34
[ARGUS-ANIM] stage=particles event=end t_ms=2900 frames=… dropped=… max_compose_us=…
```

## 10. Ce nu se face niciodată

1. **Niciun indicator de progres:** fără bară, procent, spinner, contor, text de stare, linie de scanare.
   Particulele nu comunică un progres; se asamblează și pulsează.
2. **Niciun roșu**, în nicio fază. Singurele griuri noi sunt neutre (`PARTICLE_GREY`, scala `g_i`); restul
   tokenilor sunt cei din `ember.rs`.
3. **Cadrul exterior, desktopul, panoul, antetul, rândurile, selecția, indicațiile, numărătoarea și subsolul
   meniului** nu se mișcă, nu se rescalează și nu se recolorează.
4. **Nimic în afara interiorului** (x 161.7…1761.3, y 165.7…917.3) — nici la start, nici în zbor, nici la
   val.
5. **Niciun text desenat de animație:** wordmark-ul e mască de particule din atlasul existent, nu text
   rasterizat la boot; niciun glif nu se scalează în meniu.
6. **Nicio imagine, gif sau cadru pre-randat** în depozit; mp4-ul rămâne doar în `shared/uploads/`.
7. **Nimic după 2900 ms.** Ultimul cadru e cel de la t = 2900; apoi handoff.
8. **Fără `libm`:** doar adunări, înmulțiri, `approx_sqrt`, `floor_i`, și polinoamele din §7.
9. **Meniul fără animație** (`noanim` în `\ARGUS\BOOTMENU.CFG`) rămâne exact cadrul de azi, fără câmpul de
   particule; căile `log` și `oxr` nu primesc animație.
10. **Degradarea:** dacă un cadru depășește 16 ms, se sare la următorul multiplu de 16 — cadrele se aruncă,
    timpul nu se întinde. Peste 100 ms/cadru, modul cheie: randează numai la 0, 900, 1600, 1700, 2200, 2900.
    Orice eroare de compunere închide animația și loaderul continuă cu ce e pe ecran.
