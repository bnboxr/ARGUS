> **SUPERSEDED** — înlocuit de `design/particle-boot-animation-v1.md` (decizia proprietarului, 2026-12-21: logo-particulele înlocuiesc scenariul EMBER D1–D3). Nu se implementează; păstrat ca istoric.

# ARGUS — Scenariu tehnic al animației cinematice de boot, v1

### Pânză de referință 1920×1080. Autorat, nu măsurat (referința e un singur PNG, fără timpi).

**Regula care guvernează documentul:** fiecare număr de aici e fie **moștenit** dintr-o valoare deja măsurată în cod (`ember.rs`, `paint.rs`), fie **derivat** printr-o operație scrisă explicit. Niciun număr nu e ales pentru cum arată.

**Decizii ale proprietarului, 2026-12-06 — confirmate, nu ipoteze:**
- **D1 confirmat:** subiectul animației este emblema EMBER `A`, desenată din exact tabelul de poligoane al meniului (`ember::mark`).
- **D2 confirmat:** faza IV „Eye Activation" se remontează pe cele două aperturi reale ale lui `A` (trapezul de sub vârf + fanta oblică). Fără iris.
- **D3 confirmat:** lockup-ul are două linii — `ARGUS` (cap 41) + `OPERATING SYSTEM` (cap 14). Totalul rămâne **2400 ms**.

**Conflict închis prin măsurare, 2026-12-06:** pixelul (20,20), (5,5), (1900,1060) și (960,540) din `artifacts/screens/bootmenu-ember-1920x1080.png` sunt toate `#080808`. Valoarea desenată câștigă; comentariul de modul din `ember.rs` și `design/ember-scaling-amendment.md` se corectează la `#080808`.

---

## 1. Cadru, moștenire, scalare

- **Pânză de referință:** 1920×1080. Toate lungimile de mai jos sunt în pixeli de referință.
- **Scalare:** `s = min(W/1920, H/1080)`, rotunjire `.5` în sus, minim absolut 1 px pentru linii și 6 px pentru padding — exact regula din `ember-scaling-amendment.md` §1–§4. Procentele nu există în animație (compoziția e ancorată la cadru, nu la procente).
- **Poarta de desenare:** animația folosește aceeași poartă ca EMBER (`Geo::new`: `H·s ≥ 600` și `42·s ≥ 24`). Dacă EMBER nu se desenează, animația nu se desenează, iar loaderul rămâne pe jurnalul de boot. La 640×480 și 800×600 animația nu există.
- **Textul nu se scalează niciodată.** Cele trei stiluri din atlas au cap fix (0 = wordmark 41, 8 = mono_label 14). Pe un ecran mai mic textul se re-centrează, nu se micșorează — consecința declarată deja în amendament §3.
- **Tokeni de culoare folosiți (toți din `ember.rs`, niciunul nou):** `#080808` desktop, `#553729` linie cadru, `#FF7D00` accent, `#F0DCC0` linie caldă, `#FFE2BE` nucleu cald, `#5C2D0E` separator, `#4A2607` margine rând, `#B4540A` marcă stinsă, `#E9E4DE` text antet, `#9C9289` text subsol. **Nu se folosesc** `#7E3C0D`, `#D96A0F`, `#7E390C`, `#C8690F`, `#180F09`, `#201309`, `#080606`, `#E6D9CC`, `#FFF1DC`, `#C9BEB2` — acelea aparțin interfeței care dispare la t=0.

## 2. Geometria compoziției (1920×1080)

Cadrul exterior **rămâne** și e singurul element comun cu meniul. Interiorul lui: **x 160.5 … 1762.5** (1602), **y 164.5 … 918.5** (754). Centru: **(961.5, 541.5)**.

Lockup-ul (emblemă + wordmark + descriere) are înălțimea **585 px** și e centrat pe centrul interior al cadrului:

| Element | Valoare exactă | Derivație |
|---|---|---|
| Cutia emblemei | **x 683.0 … 1240.0** (557), **y 249.0 … 681.0** (432) | înălțime 432 = înălțimea meniului (`0.40 × 1080`); lățime = 432 × 67/52 (aspectul măsurat al mărcii) = 556.6 → 557; centrată pe 961.5 |
| Spațiu liber stânga / dreapta | 522.5 / 522.5 | 683.0 − 160.5 ; 1762.5 − 1240.0 |
| `g1` gol emblemă → wordmark | **72** | ales o singură dată, apoi fixat de simetria de mai jos |
| Wordmark `ARGUS` | cap **41**, cap-top **753.0**, baseline **794.0**, centrat pe x 961.5 | stilul 0 din atlas (wordmark, bold, advance÷cap 1.02) |
| `g2` gol wordmark → descriere | **26** | idem |
| `OPERATING SYSTEM` | cap **14**, cap-top **820.0**, baseline **834.0**, centrat pe x 961.5 | stilul 8 (mono_label, advance÷cap 1.00) |
| Verificare de simetrie | sus 249.0 − 164.5 = **84.5** ; jos 918.5 − 834.0 = **84.5** | 754 − 585 = 169 ; 169/2 = 84.5 |

**Lățimi de cerneală** (se măsoară o dată pe un cadru randat, apoi se fixează): `ARGUS` ≈ **205 px** → x_ink ≈ **859 … 1064**; `OPERATING SYSTEM` ≈ **220 px** → x_ink ≈ **851 … 1071**. Centrul e fix (961.5); doar x-ul de start se recalculează din lățimea măsurată.

### 2.1 Cele patru poligoane (u,v normalizat în cutia emblemei; x = 683 + u·557, y = 249 + v·432)

**P1 — chevron superior (acoperișul)**, umplere:
`(0.507,0.000)→(965.4,249.0)` · `(0.761,0.000)→(1106.9,249.0)` · `(0.925,0.500)→(1198.2,465.0)` · `(0.701,0.500)→(1073.5,465.0)` · `(0.642,0.250)→(1040.6,357.0)` · `(0.597,0.250)→(1015.5,357.0)` · `(0.418,0.500)→(915.8,465.0)` · `(0.194,0.500)→(791.1,465.0)`

**P2 — chevron inferior (bara)**, umplere:
`(0.179,0.615)→(782.7,514.7)` · `(0.955,0.615)→(1214.9,514.7)` · `(0.985,0.980)→(1231.6,672.4)` · `(0.761,0.980)→(1106.9,672.4)` · `(0.687,0.827)→(1065.7,606.3)` · `(0.358,0.827)→(882.4,606.3)` · `(0.209,0.980)→(799.4,672.4)` · `(0.000,0.980)→(683.0,672.4)`

**P3 — fanta oblică**, umplere (nu decupaj):
`(0.388,0.615)→(899.1,514.7)` · `(0.418,0.615)→(915.8,514.7)` · `(0.343,0.827)→(874.1,606.3)` · `(0.313,0.827)→(857.3,606.3)`

**P4 — „ochiul" (trapezul de sub vârf)**, umplere — nou, dar derivat numai din vârfurile lui P1:
`(0.597,0.250)→(1015.5,357.0)` · `(0.642,0.250)→(1040.6,357.0)` · `(0.701,0.500)→(1073.5,465.0)` · `(0.418,0.500)→(915.8,465.0)`

P1, P2, P3 sunt **exact** tabelul din `ember::mark()` — trebuie extrase ca `pub const MARK_UPPER / MARK_LOWER / MARK_SLIT` în `ember.rs`, ca animația și meniul să nu poată diverge. P4 se adaugă lângă ele.

### 2.2 Traseele (faza II) — 8 bucăți, 4 perechi

- **y = 303, 411, 519, 627** (exact: 465 ± 162 și 465 ± 54; 432/4 = 108).
- **Lungime 522 px**, grosime **2 px**, culoare de repaus `#5C2D0E`.
- Stânga: **x 683 → 161** (crește dinspre emblemă spre cadru). Dreapta: **x 1240 → 1762**.
- Traseele **nu intră niciodată** în cutia emblemei și nu ating linia cadrului mai aproape de 1 px.

### 2.3 Bevel-urile (materialitatea, faza III)

Câte o dungă de **2 px** în `#FFE2BE`, alpha 0→140, exact pe muchia de sus a fiecărei părți, numai după ce partea e umplută:
- acoperiș: **x 965.4 … 1106.9, y 249 … 250** (o singură dungă — fanta lui e la v 0.250, nu la 0.000);
- bară: **două** dungi, **x 782.7 … 882.4** și **x 1065.7 … 1214.9**, ambele **y 515 … 516** (întrerupte de crestătura barei).

## 3. Ce se compune o singură dată (nu se recalculează per cadru)

1. **Baza** = desktop `#080808` + cadru + halou, adică `ember::background()` fără pasul 2 (banda de antet) și fără pasul 3 (conturul panoului). Se compune **o dată**, într-un patch de **x 200 … 1722, y 240 … 900** = 1523 × 661 = **1 006 703 px ≈ 4.03 MB**.
2. **Măștile de acoperire** ale celor patru poligoane, 1 octet/px peste cutia emblemei (557 × 432 = 240 624 px fiecare, **962 kB** total). Rasterizarea `polygon()` cu 4×4 supraeșantionare se face o dată; animația nu mai rasterizează geometrie niciodată — doar re-colorează și re-maschează măști gata făcute. Fără asta, un singur cadru ar costa ~10–20 ms numai pentru emblema.

**Memorie totală de rezervat:** canvas 8.29 MB + patch 4.03 MB + măști 0.96 MB ≈ **13.3 MB**, declarată în `BootInfo::loader_reserved` cu un tip nou (`reservation_kind::ANIMATION`), aliniată la pagină, înainte de `ExitBootServices`.

## 4. Cronologia

Timp de la primul cadru al animației. **Total: 2400 ms.** Eșantionare la **16 ms** (≈62,5 fps); fiecare cadru evaluează starea la propriul `t`, deci un pas care începe la 1060 e vizibil pentru prima dată la 1072 — întârziere de cel mult un cadru, **durata pasului nu se schimbă niciodată**.

| # | t (ms) | dur | Element | Ce se schimbă exact | Easing |
|---|---|---|---|---|---|
| 1 | 0 | **0** | interfața EMBER | dispare integral, într-un singur cadru: bandă antet, contur panou, marcă antet, `ARGUS` antet, hașură 9, separator, etichetă dreapta, 3 rânduri (umplere + contur + iconiță + text), regulă subsol, `ARGUS // boot sequence ready`, hașură 6 | — (tăietură) |
| 2 | 0 | 320 | fantoma emblemei | P1∪P2 la alpha **0 → 26** (10,2 %), culoare `#FF7D00` | `EASE_OUT_QUAD` |
| 3 | 320+60k, k=0..3 → 320/380/440/500 | 300 | perechile de trasee (4) | lungime **0 → 522**, capătul dinspre emblemă fix | `EASE_OUT_CUBIC` |
| 4 | 620+60k | până la 2200 | intensitatea traseelor | `w = 0.40 + 0.60 · T(((t − t_k − 300) + 225k) mod 900 / 900)`; culoare = lerp(`#5C2D0E`, `#FF7D00`, w) | — (undă triunghiulară) |
| 5 | 800 | 260 | P1 (acoperișul) | mască verticală **y 249 → 465**; umplere `#4A2607` | `EASE_IN_OUT_QUAD` |
| 6 | 1060 | 200 | P1: lumina | `#4A2607 → #FF7D00` | `EASE_OUT_QUAD` |
| 7 | 1060 | 200 | bevel acoperiș | alpha **0 → 140** | `EASE_OUT_QUAD` |
| 8 | 1120 | 260 | P2 (bara) | mască verticală **y 515 → 672**; umplere `#4A2607` | `EASE_IN_OUT_QUAD` |
| 9 | 1380 | 200 | P2: lumina | `#4A2607 → #FF7D00` | `EASE_OUT_QUAD` |
| 10 | 1380 | 200 | bevel bară (2 dungi) | alpha **0 → 140** | `EASE_OUT_QUAD` |
| 11 | 1580 | 200 | P4 (ochiul) | `#080808 → #FFE2BE` — **singurul puls din secvență** | `EASE_OUT_QUAD` |
| 12 | 1780 | 160 | P4: așezarea | `#FFE2BE → #FF7D00` | `EASE_IN_OUT_QUAD` |
| 13 | 1800 | 200 | P3 (fanta) | `#080808 → #FF7D00` | `EASE_OUT_QUAD` |
| 14 | 2000 | 300 | wordmark `ARGUS` | revelare prin baleiaj **x 859 → 1064**; text `#E9E4DE`; muchie de 2 px `#FFE2BE` la alpha 200 călătorind cu baleiajul | `EASE_OUT_CUBIC` |
| 15 | 2200 | 200 | `OPERATING SYSTEM` | alpha **0 → 255**, culoare `#9C9289` | `EASE_OUT_QUAD` |
| 16 | 2200 | 200 | emblema: așezarea | P1, P2, P3: `#FF7D00 → #B4540A`; **P4 rămâne `#FF7D00`** (ochiul rămâne aprins) | `EASE_IN_OUT_QUAD` |
| 17 | 2200 | 200 | traseele: repaus | w **→ 0**, culoare → `#5C2D0E` | `EASE_IN_OUT_QUAD` |
| 18 | **2400** | **0** | **handoff** | cadrul se îngheață; loaderul cheamă `ExitBootServices` | — |

**Faze:** I = 0–320 (tăietură + fantomă) · II = 320–800 (trasee) · III = 800–1580 (formare) · IV = 1580–2000 (aperturi) · V = 2000–2400 (identitate + așezare) · **VI = 2400, durată zero** — faza VI nu e un interval, *este* evenimentul de handoff.

**De ce ordinea asta:** urmează traseul ochiului pe verticală (cadru → trasee → acoperiș → bară → aperturi → inscripție), iar fiecare pas începe numai după ce predecesorul lui e așezat în poziția pe care o va ocupa în cadrul final. Niciun pas nu se suprapune peste altul în aceeași zonă de pixeli.

## 5. Curbele de easing — nume, bezier, polinom

Loaderul nu are `libm`, deci fiecare curbă are un **polinom închis** egal cu bezierul numit (diferență < 1 % din interval). Bezierul e referința de verificat în browser; polinomul e ce execută codul.

| Nume | `cubic-bezier` | Polinom evaluat | `t` la care ajunge la 0,5 |
|---|---|---|---|
| `EASE_LINEAR` | (0, 0, 1, 1) | `p = t` | 500 |
| `EASE_OUT_QUAD` | (0.25, 0.46, 0.45, 0.94) | `p = 1 − (1−t)²` | 293 |
| `EASE_OUT_CUBIC` | (0.215, 0.61, 0.355, 1) | `p = 1 − (1−t)³` | 206 |
| `EASE_OUT_QUINT` | (0.23, 1, 0.32, 1) | `p = 1 − (1−t)⁵` | 126 |
| `EASE_IN_OUT_QUAD` | (0.455, 0.03, 0.515, 0.955) | `p = t<0.5 ? 2t² : 1 − (−2t+2)²/2` | 500 |
| `EASE_IN_OUT_CUBIC` | (0.645, 0.045, 0.355, 1) | `p = t<0.5 ? 4t³ : 1 − (−2t+2)³/2` | 500 |

`EASE_OUT_QUINT` e definit dar **nefolosit** în v1 — rezervat pentru varianta în care pulsul din pasul 11 trebuie să fie mai scurt. Unda triunghiulară: `T(u) = 1 − |2u − 1|`, `u ∈ [0,1)`; fără sinus, fără `powf`.

## 6. Ce nu se animă niciodată

1. **Cadrul exterior.** Poziție (160.5, 164.5)–(1762.5, 918.5), teșitură 49, linie 2 px, `#553729` / `#F0DCC0`, lobii de halou (190,180) și (1730,900), raze 700×320. Constant de la t=0 până la handoff, identic cu cel din meniu — altfel trecerea meniu → animație ar fi o discontinuitate vizibilă.
2. **Desktopul** `#080808`. Constant.
3. **Poziția și lățimea emblemei** (x 683.0 … 1240.0). Nu se translatează, nu se rotește, nu se scalează neuniform. Aspectul 67:52 e invariant.
4. **Tabelul de poligoane.** Cei 24 de puncte nu se mișcă; se schimbă doar masca verticală (wipe) și culoarea.
5. **Textul.** Niciun glif nu se scalează, nu se rotește, nu primește tracking diferit de `advance ÷ cap` din atlas. `ARGUS` e mereu cap 41, `OPERATING SYSTEM` mereu cap 14.
6. **Niciun element nu se mișcă în x sau y** după ce a apărut. Singurele geometrii care se schimbă sunt: lungimea traseelor (0→522, o singură dată), măștile verticale ale părților, masca orizontală a wordmark-ului. Zero translații, zero zoom, zero parallax, zero „cameră".
7. **Niciun indicator de progres**: fără bară, procent, spinner, contor, linie de scanare, puls de inel, efect de mașină de scris, particule, tremur. Niciun element nu se redesenează de două ori în același cadru (fără motion blur, fără afterimage).
8. **Nicio culoare în afara celor 10 tokeni** din §1. În special: **niciun roșu, în nicio fază**.
9. **Niciun font rasterizat la boot.** Atlasul e compilat; animația doar blitează.
10. **Nimic după 2400 ms.** Niciun cadru nu se scrie după handoff. „Iluminarea scade" din specificație se face *înainte* de 2400 (pașii 16–17), nu după.
11. **Meniul, când animația e dezactivată** (`noanim` în `\ARGUS\BOOTMENU.CFG`): rămâne exact cadrul de azi, neschimbat, iar loaderul trece direct la `ExitBootServices`. Calea `log` și calea `oxr` nu primesc animație.

## 7. Unde o taie handoff-ul către kernel

**Faza VI are durată zero.** Secvența reală din `bootloader/src/main.rs`, cu punctul exact de tăiere:

1. `draw_boot_menu` pictează EMBER, apoi `stall(MENU_HOLD_US)` = 2000 ms (timeout-ul de selecție; selecția = intrarea implicită).
2. **Aici intră animația:** `animation::run(fb)` → calibrare ceas, bake bază + măști, apoi 150 de cadre până la `t = 2400 ms`.
3. La `t ≥ 2400` animația **returnează**. Ultimul cadru scris rămâne pe framebuffer. Nu se mai scrie niciun pixel de la loader.
4. `exit_boot_services(...)`. Dacă eșuează → `screen::refusal` desenează codul peste cadrul înghețat și `halt()`. Dacă reușește → `bi.seal()`, apoi `jump_to_kernel`.
5. Kernelul își desenează bannerul **peste** cadrul înghețat. Nu există cadru negru: la handoff ecranul arată lockup-ul așezat (emblemă `#B4540A` cu ochiul aprins, `ARGUS` `#E9E4DE`, `OPERATING SYSTEM` `#9C9289`, trasee `#5C2D0E`, cadru cu halou).

**Ceasul** (singura sursă de timp permisă): `rdtsc` — deja folosit pentru `bi.boot_tsc` — calibrat o dată cu `bs.stall(10_000 µs)`: `cycles_per_ms = (tsc1 − tsc0) / 10`. Apoi `t_ms = (rdtsc − t0) / cycles_per_ms`. Asta e „timp măsurat, nu presupuneri despre viteză" din §9. Fallback dacă TSC-ul e instabil: acumulator din `stall(1000)` per cadru, exact la ±1 ms pe pas. **`stall` nu se folosește niciodată ca durată a animației** — doar la calibrare.

**Costul în timp de boot, declarat:** +**2400 ms**, o singură dată, după cei 2000 ms ai meniului. Total meniu→handoff = 4400 ms. Nimic altceva nu se adaugă; calibrarea costă 10 ms, bake-ul ~40–80 ms nativ.

## 8. Buget de cadre și degradare (cifre măsurate, nu presupuse)

- Referință măsurată în repo: ecranul EMBER complet se compune în **44–46 ms nativ**, **~19 s sub TCG** (`HANDOFF.md` §5).
- Per cadru, după bake: restaurare patch 4.03 MB ≈ **1–2 ms** + compunere măști emblemei ≈ **1–2 ms** + 8 segmente de traseu ≈ **0,1 ms** + text (numai faza V) ≈ **0,3 ms** + `flush` 8.29 MB ≈ **2–4 ms** → **5–9 ms/cadru**. Sub 16 ms nativ; ~20–36 ms sub TCG (28–50 fps).
- **Regula de degradare:** dacă un cadru depășește 16 ms, se sare la următorul multiplu de 16 peste timpul măsurat — **cadrele se aruncă, timpul nu se întinde**. Peste 100 ms/cadru, animația trece în modul cheie: randează numai la 0, 320, 620, 800, 1060, 1580, 2000, 2200, 2400.
- Animația **nu poate opri bootul**: orice eroare de compunere închide animația și loaderul continuă cu ce e pe ecran.

## 9. Ce trebuie să existe ca să fie „acceptat" (fără dovadă nu e rezultat)

- **Hook de test** `argus_test_anim_t`: fixează `t` și randează un singur cadru, ca să fie reproductibil. Fără el, capturile nu se pot compara.
- **8 capturi cheie** la 1920×1080: `artifacts/screens/anim-0000ms`, `0320`, `0800`, `1060`, `1580`, `2000`, `2200`, `2400`; plus aceleași 8 la 1366×768 pentru poarta de scalare.
- **Linii seriale** (dovada rulării): `[ARGUS-ANIM] stage=clock event=calibrated cycles_per_ms=… source=tsc`; câte o linie `stage=anim event=step name=… t_ms=…` la fiecare pas; la final `stage=anim event=end t_ms=2400 frames=… dropped=… max_compose_us=…`, urmată imediat de linia existentă `stage=exit-boot-services`.
- **Refactor obligatoriu înainte de orice cod de animație:** tabelul de poligoane iese din `ember::mark()` în `pub const` (P1/P2/P3), ca meniul și animația să deseneze literalmente același obiect. Fără asta, cele două pot diverge și „aceeași emblemă" devine o afirmație neverificabilă.
- **Modul nou:** `shared/src/animation.rs` (devine `argus-boot-animation` când se separă crate-urile din §11). Nu se cere niciun primitiv nou de rasterizare: `polygon`, `segment`, `rounded_rect`, `text`, `blend`, `row_fill` există în `paint.rs`. Se adaugă doar două variante mascate — `polygon_masked(max_y)` și `text_masked(max_x)` — fiecare ~3 linii.
