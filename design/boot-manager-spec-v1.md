# ARGUS boot interface — measured specification v1

**Source of truth:** `shared/design/reference/boot-manager-reference-1920x1080.png`
(1920×1080, 8-bit RGB, verified from IHDR). Every number below was read out of that
file. Nothing here is an opinion about the picture.

**Status:** static geometry, colour and type are **measured**. States other than
"selected", the animation and the ARGUS substitution are **authored** — they are not
in the PNG and are marked `[A]` wherever they appear. Anything I could not measure is
marked `[UNMEASURED]`; there are no guessed numbers.

---

## 0. Method (so the numbers can be re-checked)

```sh
# 1. decode to raw RGB (no PIL, no ImageMagick needed)
ffmpeg -v error -i boot-manager-reference-1920x1080.png -f rawvideo -pix_fmt rgb24 ref.rgb
# 2. read pixels with python3: offset = (y*1920 + x)*3, 3 bytes R,G,B
#    luminance = 0.2126R + 0.7152G + 0.0722B   (linear-light weighting on sRGB values)
```

Conventions used throughout:

| term | meaning in this document |
|---|---|
| **ink bbox** | min/max x,y of pixels with luminance > 60 (the text/glyph body). For the selected row's light text, threshold 150. |
| **cap height** | ink bbox height of a string with no descenders and no lowercase ascender above cap height |
| **stroke** | horizontal run length through a vertical stem, measured at the visual middle of the glyph |
| **advance** | distance between the ink starts of two adjacent glyphs (column-projection, gap ≥ 1px) |
| **lum** | the weighted luminance above, 0–255 |
| **contrast** | WCAG 2.x ratio, (L1+0.05)/(L2+0.05) |

Two places where a threshold changes the answer, stated explicitly:
hairlines are read at luminance > 12 against their local background; the ring and grid
are read as *local contrast* (pixel minus the mean of the surrounding ±18 px box) because
they are only 1 px thick and sit on a gradient.

---

## 1. Geometry (1920 × 1080 canvas)

All coordinates are `x0..x1` inclusive, `y0..y1` inclusive, top-left origin.

### 1.1 Corner rules and their dots

| id | rule rect | width × height | colour | endpoint dot |
|---|---|---|---|---|
| top-left | x 60..435, y 92..93 | 376 × 2 | `#0A2E3D` | Ø10 circle, x 46..55, y 88..96, centre (50.5, 92), `#2A7888` |
| top-right | x 1720..1861, y 92..93 | 142 × 2 | `#092A3A` | Ø7 circle, x 1855..1861, y 89..95, centre (1858, 92), `#184552` |
| bottom-left | x 60..435, y 999..1000 | 376 × 2 | `#0A2E3D` | Ø10 circle, x 46..55, y 995..1003, centre (50.5, 999), `#2A7888` |
| bottom-right | x 1720..1861, y 999..1000 | 142 × 2 | `#092A38` | Ø7 circle, x 1855..1861, y 996..1002, centre (1858, 999), `#184552` |

The two dot sizes are **not** equal in the reference: left dots are 10 px, right dots
7 px, and the right dots are dimmer (`#184552` vs `#2A7888`). Reproduced as measured;
if the intent was symmetry, this is a 3 px / −11 lum discrepancy to resolve with the owner.

The rules are *not* symmetric either: left rules run 60→435 (376 px), right rules
run 1720→1861 (142 px). Left rules start 60 px from the edge; right rules end 59 px from it.

### 1.2 Tick marks

**Top-right tick group** — 17 ticks, 2 px wide, hanging *below* the rule line:

- x = 1510 + 18·k, k = 0..16 → 1510 … 1798 (pitch 18, width 2)
- top edge y = 96 for all; heights alternate on a period of 4:
  **21 px** at k = 0, 4, 8, 12, 16 (x 1510, 1582, 1654, 1726, 1798), **8 px** at the other 12
- colour `#23AADD`

**Bottom-right tick group** — 8 ticks, 6 px wide, sitting *above* the rule line:

- x = 1620 + 25·k, k = 0..7 → 1620 … 1795 (pitch 25, width 6)
- top edge y = 955 for all; heights on a period of 3:
  **13 px** at k = 0, 3, 6 (x 1620, 1695, 1770), **21 px** at k = 1, 2, 4, 5, 7
- colour is a left-to-right ramp, measured at 6 points: `#081E2C` (1620) → `#092232` (1670)
  → `#0A2637` (1720) → `#0B2D3E` (1795). Ramp span: +3 R, +15 G, +18 B over 175 px.

### 1.3 Wordmark block

| element | ink bbox | size | baseline (last ink row) |
|---|---|---|---|
| `OXR` | x 112..233, y 153..193 | 122 × 41 | y 193 |
| `// BOOT INTERFACE` | x 275..489, y 170..185 | 215 × 16 | y 185 |

- The `O` is a **perfect circle**: 41 × 41 px (x 112..152, y 153..193). Stroke 11 px.
- `X` ink x 154..192 (39 wide); `R` ink x 199..233 (35 wide).
- Advances: O→X = 42 px, X→R = 45 px. Ink gaps: O–X 1 px, X–R 6 px.
- Gap wordmark → subtitle: 275 − 233 = **42 px**.
- Subtitle sits **8 px higher** than the wordmark baseline (185 vs 193) — it is optically
  centred against the wordmark, not baseline-aligned.
- The `//` is two 9 px-wide strokes at x 275..283 and 287..295 (gap 3 px), then a
  **28 px** gap to `BOOT` at x 323.

### 1.4 Section head and hairline

| element | ink bbox | size |
|---|---|---|
| `SYSTEM SELECTION` | x 113..303, y 222..236 | 191 × 15 |
| hairline | x 110..805, y 262 (1 px tall) | 696 × 1, colour `#0A2433` |

Hairline is 696 px, i.e. it runs from 6 px left of the text to 501 px past its right end —
it is a section divider, not a text underline. It is 26 px below the text baseline.

### 1.5 Panel

| property | value |
|---|---|
| outer rect | x 104..824, y 300..764 → **721 × 465** |
| border | **2 px**, `#0E2D3A` (sampled 104,500 and 460,300) |
| corner radius | **16 px** (straight top edge begins x 120 = 104+16; straight left edge begins y 316 = 300+16; the arc spans (120,300)→(104,316)) |
| fill | `#030C17` (sampled 400,700) |

### 1.6 Label tab

| property | value |
|---|---|
| tab rule | x 130..220, y 315..316 → **91 × 2**, `#1F6F8B` |
| tab rule inset | 26 px from panel left edge, 15 px below panel top |
| label text `CHOOSE AN OPERATING SYSTEM` | ink x 133..366, y 331..341 → **234 × 11**, cap height 11 |
| label inset | 29 px from panel left edge (133 − 104), 16 px below the tab rule |

The tab rule is only 91 px long — it is a short marker above the label, not a rule the
width of the label (which is 234 px).

### 1.7 Bracket marks

Three, all attached to the panel:

| id | rect | size | colour |
|---|---|---|---|
| left bracket, upper | x 104..107, y 332..378 | 4 × 47 | `#2CAACB` |
| left bracket, lower | x 104..107, y 700..744 | 4 × 45 | `#217F99` |
| right bar, lower | x 700..794, y 750..751 | 95 × 2 | `#185B73` |

The left brackets sit **on** the panel border (border occupies x 104..105, the bracket
x 104..107), so they read as a 2 px thickening of the border inward. They are 47 and 45 px
tall (2 px difference) and differ in colour by 12 lum (`#2CAACB` vs `#217F99`).

### 1.8 Rows

| row | box | text ink bbox | text cap height |
|---|---|---|---|
| 1 `OXR Linux` (selected) | x 134..788, y 373..428 (655 × 56) | x 163..283, y 387..404 (121 × 18) | 18 |
| 2 `Advanced options for Linux` | x 134..788, y 435..490 | x 162..487, y 449..471 (326 × 23, incl. `p` descender) | 18 |
| 3 `Windows Boot Manager` | x 134..788, y 497..552 | x 163..444, y 511..533 (282 × 23) | 18 |
| 4 `UEFI Firmware Settings` | x 134..788, y 559..614 | x 164..438, y 573..595 (275 × 23) | 18 |

- **row height 56 px, pitch 62 px, gap 6 px.**
- text left inset: 162 − 134 = **28 px** (rows 2–4), 29 px row 1.
- text top inset: ink top is **+14 px** from its box top on all four rows
  (387−373, 449−435, 511−497, 573−559).
- rows 2–4 are 0.5–1 px apart in ink left edge (162/163/164) — that is glyph sidebearing
  variation (`A`, `W`, `U`), not a layout offset.
- last row ends at y 614; panel ends at 764 → **150 px of empty panel** below row 4.
- row content width: the box is 655 px, the longest string is 326 px → the rows are
  left-aligned with 28 px inset and no wrapping. `[UNMEASURED]` what happens to strings
  longer than 655 − 28 − 36 = 591 px: the reference has none.

### 1.9 Selection (row 1, measured state)

| property | value |
|---|---|
| rect | x 134..788, y 373..428 → **655 × 56** |
| fill | `#17759B` (sampled 300,390 / 500,390 / 700,390) |
| border | `#41D5F8`, **2 px** on top (y 373..374), bottom (y 427..428) and right (x 787..788) |
| left edge | `#41D5F8`, **7 px** wide (x 134..140) — i.e. 2 px border + 5 px accent bar |
| corner radius | **6 px** (right edge inset 6 at y 373 → 0 by y 379) |
| text | `#EFFEFF` |

### 1.10 Key-hint block

| row | ink bbox | tokens (ink x) |
|---|---|---|
| 1 | x 117..371, y 843..858 (255 × 16) | `[` 117..120 · `↑` 149..153 · `/` 168..175 · `↓` 192..196 · `]` 224..227 · `NAVIGATE` 288..371 (84) |
| 2 | x 117..350, y 883..898 (234 × 16) | `[` 117..120 · `ENTER` 148..199 · `]` 224..227 · `LAUNCH` 289..350 (62) |

- bracket: 4 px wide, 16 px tall, arms 4 px.
- bracket-to-glyph gap 28 px (120→149 / 120→148); glyph-to-bracket gap 28 px (196→224 / 199→224).
- bracket-to-label gap: 288 − 227 = **61 px**, identical on both rows (289 − 227 = 62).
- row pitch **40 px** (843 → 883).
- both rows share the same left x (117) and the same label column (288/289).

### 1.11 Footer and caption

| element | ink bbox | size |
|---|---|---|
| `OXR / CORE SYSTEM INTERFACE` | x 111..335, y 966..976 | 225 × 11 |
| `OXR // GRUB 2` | x 1604..1703, y 1034..1043 | 100 × 11 |

Footer baseline 976 is 23 px above the bottom rule (y 999).

### 1.12 Mark (the graphic) and its ring

**Mark bounding boxes**

| part | bbox | size |
|---|---|---|
| whole mark | x 1207..1589, y 226..725 | **383 × 500** |
| abstract glyph (upper) | x 1301..1506, y 226..619 | 206 × 394 |
| wordmark `OXR` (lower) | x 1207..1589, y 620..725 | 383 × 106 |

- wordmark `O` inside the mark: x 1207..1299, y 649..725 → **93 × 77** (wider than tall,
  ratio 1.21). Stroke through its left stem at y 670: **27 px** (x 1208..1234).
- the mark's three letters touch: the ink is a single run x 1207..1589 at every row scanned.
- mark colour: dominant `#D8FFFF`, range `#D5FFFF`–`#DAFFFF` (glyph and wordmark alike).

**Halo (bloom) around the mark** — measured on the vertical through x = 1400, below the
wordmark: lum 27.2 at y 720 (mark edge) → 22.1 at 728 → 18.5 at 752 → 15.2 at 768 → 10.1
(background) at 776. So the halo is **+17 lum at the edge, decaying to 0 over ≈ 56 px**.

**Ring** — measured as local contrast (1 px stroke on a gradient, invisible to a plain
threshold):

| ring | radius from centre (1400, 503) | evidence | stroke | colour |
|---|---|---|---|---|
| outer | rx 414, ry 423 | top y 80, bottom y 926 (centre x 1400), left x 986 | 1 px | `#05131E` at (1400,80) over bg `#020913`; `#0C2938` at (1812,503) |
| middle | 380 | crossings at (1360,125) and (1360,881), +9 lum | 1 px, broken arcs | `[UNMEASURED]` where it is absent — it is not a closed circle |
| inner | 360 | closed circle, mean local contrast +12.3 over 720 sampled points; crossings (1360,145.5) and (1360,860.5) | 1 px | `[UNMEASURED]` exact hex — too faint to separate from the gradient |

Outer ring bounding box: **x 986..1814, y 80..926 → 828 × 846**. rx/ry differ by 9 px
(2 %), so "circle Ø 838 ± 9" is a fair statement and an ellipse is what the file actually
holds. Near the horizontal extremes several arcs overlap: at y 503 the left band is 5 px
wide (x 986..990) and the right band is ≥ 15 px wide (x 1810..1824) — **which of the three
rings those bands belong to is `[UNMEASURED]`**.

Ring centre is 10 px right of the mark's horizontal centre (mark centre x = 1398,
ring centre 1400) and 118 px above the mark's vertical centre (mark centre y = 475.5,
ring centre 503). It is not concentric with the mark.

### 1.13 Background grid

| axis | lines | extent | colour | local contrast |
|---|---|---|---|---|
| vertical | x = 790 + 90·k, k = 0..12 (790 … 1870) | y 6..994 (measured at x 1060) | `#051320` over `#030B16` | +7 lum |
| horizontal | y = 90 + 90·k, k = 1..11 (180 … 990) | first detected x 857, to x 1920 | `#05121F` over `#030C17` | +5 lum |

- **there is no grid on the left half.** Verified at (300,270): `#02060D`, identical to
  (300,260) — no line. The grid starts at x = 790 and covers 1080 × 900 px.
- the vertical lines run past the top and bottom rules (y 6 to 994), so they are behind
  the rules, not bounded by them.
- the horizontal lines fade in: at y 270 the first pixel above the local background is at
  x 857, 67 px right of the first vertical line. `[UNMEASURED]` the exact fade curve.

---

## 2. Colour tokens (each with the coordinate it was sampled at)

Re-check any of these by decoding the PNG and reading the pixel at the stated coordinate.

| token | hex | sampled at | lum | contrast on its own background |
|---|---|---|---|---|
| bg.base | `#02060D` | 20,20 · 20,1040 · 1900,1060 | 5.7 | — |
| bg.lift | `#030C17` | 400,700 (panel fill) · 480,540 | 10.9 | — |
| bg.glow | `#072947` | 1440,540 (inside the halo) | 39.4 | — |
| rule.hairline | `#0A2E3D` | 200,92 · 200,999 | 39.3 | 1.42 : 1 on bg.base |
| rule.dot.left | `#2A7888` | 50,92 · 50,999 | 115 | 4.0 : 1 on bg.base |
| rule.dot.right | `#184552` | 1858,92 | 66 | 1.94 : 1 on bg.base |
| tick.bright | `#23AADD` | 1510,100 · 1582,100 · 1798,110 | 172 | 7.60 : 1 on bg.base |
| tick.dim | `#081E2C` → `#0B2D3E` | 1620,960 → 1795,965 | 28 → 40 | — |
| panel.border | `#0E2D3A` | 104,500 · 460,300 | 39.3 | 1.36 : 1 on bg.lift |
| panel.tabrule | `#1F6F8B` | 170,315 · 180,315 | 105 | 3.47 : 1 on bg.lift |
| bracket.upper | `#2CAACB` | 106,345 · 106,350 | 160 | 7.22 : 1 on bg.lift |
| bracket.lower | `#217F99` | 106,720 · 106,730 | 122 | 5.3 : 1 on bg.lift |
| bar.right | `#185B73` | 750,750 · 750,751 | 89 | 2.6 : 1 on bg.lift |
| hairline.section | `#0A2433` | 400,262 | 33 | 1.27 : 1 on bg.base |
| grid.vertical | `#051320` | 1060,700 | 17 | 1.05 : 1 on bg.lift |
| grid.horizontal | `#05121F` | 1200,270 | 16.2 | 1.04 : 1 on bg.lift |
| ring.outer | `#05131E` | 1400,80 | 16.7 | 1.06 : 1 on bg.base |
| select.fill | `#17759B` | 300,390 · 500,390 · 700,390 | 99.8 | 3.79 : 1 on bg.lift |
| select.edge | `#41D5F8` | 134,400 · 400,374 · 400,428 | 188 | 2.98 : 1 on select.fill |
| accent | `#38BBDE` | 279,177 (dominant of the subtitle) | 168 | 9.02 : 1 on bg.base |
| accent.label | `#3AB0E0` | dominant of `CHOOSE AN…` | 163 | 7.92 : 1 on bg.lift |
| text.wordmark | `#DAF6FF` | dominant of the `OXR` block | 240 | 17.99 : 1 on bg.base |
| text.section | `#88C4DA` | dominant of `SYSTEM SELECTION` | 185 | 10.59 : 1 on bg.base |
| text.row | `#A2CCDE` | dominant of row 2 | 196 | 11.44 : 1 on bg.lift |
| text.row.selected | `#EFFEFF` | dominant of row 1 | 252 | 5.00 : 1 on select.fill |
| text.hint | `#89B4C8` | dominant of the key-hint block | 173 | 9.11 : 1 on bg.base |
| text.footer | `#5694AF` | dominant of the footer | 133 | 6.04 : 1 on bg.base |
| text.caption | `#49A1BA` | dominant of `OXR // GRUB 2` | 128 | 6.85 : 1 on bg.base |
| mark.fill | `#D8FFFF` (range `#D5FFFF`–`#DAFFFF`) | dominant of 1301..1506 × 226..619 | 249 | 19.01 : 1 on bg.base |

Notes that matter for implementation:

1. **The selected row's text has the lowest contrast in the whole screen** — 5.00 : 1,
   against 11.44 : 1 for unselected rows. It passes WCAG AA for normal text (4.5) with
   only 0.5 to spare, and `#A2CCDE` on the selection fill would fail at 3.02 : 1. The
   white `#EFFEFF` is not decorative, it is the minimum that passes.
2. The hairlines and the grid are **1.04–1.42 : 1**. They are below any legibility
   threshold; they read as texture on a good panel and vanish on a poor one. Treat them
   as optional garnish in the loader, not as information.
3. `bg.lift` is not a flat value: the panel fill is `#030C17` while the same nominal
   background at 480,540 is also `#030C17`, but at 1440,540 it is `#072947`. The left
   half is flat `#02060D`; the right half carries a radial lift toward the mark.

---

## 3. Typography

Measured per style. "advance ÷ cap" is the number to hold the build to — it is
font-independent and can be re-measured from a screenshot with the same column projection.

| style | sample | cap | x-height | stroke | stroke ÷ cap | advance ÷ cap | weight (inferred) | face |
|---|---|---|---|---|---|---|---|---|
| wordmark | `OXR` | 41 | — | 11 | 0.27 | 1.02 | Bold | **geometric sans** — `O` is a 41×41 perfect circle |
| subtitle | `// BOOT INTERFACE` | 16 | — | 2 | 0.13 | 0.75 | Regular | geometric sans |
| section | `SYSTEM SELECTION` | 15 | — | 2 | 0.13 | 0.80 | Regular, tracked | geometric sans |
| label | `CHOOSE AN OPERATING SYSTEM` | 11 | — | 2 | 0.18 | 0.82 | Medium, tracked | geometric sans |
| row | `Windows Boot Manager` | 18 | 13 (0.72 cap) | 2–3 | 0.14 | 0.69 | Regular | geometric sans |
| hint | `[ ↑ / ↓ ] NAVIGATE` | 16 | — | 2 | 0.13 | 0.66 | Regular | geometric sans |
| footer | `OXR / CORE SYSTEM INTERFACE` | 11 | — | 2 | 0.18 | 0.82 | Regular, tracked | geometric sans |
| caption | `OXR // GRUB 2` | 11 | — | 2 | 0.18 | 0.82 | Regular | geometric sans |
| **mark wordmark** | `OXR` (in the mark) | 106 | — | 27 | 0.35 | touches (letters kerned to zero) | Black/Display | **squarish display face** — `O` is 93×77 (1.21 w/h), corners chamfered, not a circle |

Per-style detail:

- **Wordmark** — cap 41, O circle 41×41, X ink 39 wide, R ink 35 wide, stroke 11.
  Advances 42 and 45 px. This is the only style at Bold; stroke ÷ cap 0.27.
- **Subtitle** — cap 16, advance ≈ 12 px (0.75 cap). Sits 8 px above the wordmark baseline.
- **Section head** — cap 15, advance 12 (0.80 cap). Ink gaps between letters: 1–2 px.
- **Label** — cap 11, advance 9 (0.82 cap), ink gap 2 px, glyph ink width 7 px. The
  largest advance ÷ cap in the screen: it is the most tracked-out style.
- **Rows** — cap 18, x-height 13 (0.72 of cap — high x-height, geometric), advance
  ≈ 12.5 px (0.69 cap). Descender depth: `p` in "options" reaches y 471 from baseline 466
  = 5 px below baseline (0.28 cap).
- **Hints** — cap 16, advance 10.5 (0.66 cap): the *tightest* caps in the screen, i.e. the
  hint labels are not tracked out even though they are caps.
- **Footer / caption** — cap 11, advance 9 (0.82 cap).

Two different faces, not one:
the interface text (wordmark, subtitle, rows, hints) is a **geometric sans** — the `O` is
a circle (41×41) and the lowercase `o` is 13 px wide at a 13 px x-height (circular counter).
The wordmark inside the mark is a **squarish display face** — `O` 93 × 77, 27 px stroke
(0.35 of cap), letters touching. A single family cannot produce both; the build needs two
faces, or one face plus the mark as artwork.

**CSS-ready starting values** (derived from the ratios, not measured — the reference has
no font file):
- font-size = cap ÷ 0.70 for a geometric sans (0.70 is the usual cap/em ratio of that
  class; verify against the chosen face by measuring its cap height in a rendered frame).
  That gives ≈ 59 px wordmark, 23 px subtitle, 21 px section, 16 px label, 26 px rows,
  23 px hints, 16 px footer.
- letter-spacing: set it so that the rendered advance ÷ cap matches the column above.
  Do not take a px value from me — take the ratio and iterate once on a rendered frame.

---

## 4. States

Only **selected** and **normal** exist in the reference. The rest are `[A]` authored, built
only from the measured palette so the deltas are exact and re-checkable.

| state | fill | border | text | delta vs normal |
|---|---|---|---|---|
| **normal** (measured, rows 2–4) | none (panel `#030C17`) | none | `#A2CCDE`, 11.44 : 1 | — |
| **selected** (measured, row 1) | `#17759B` | `#41D5F8`, 2 px + 7 px left bar | `#EFFEFF`, 5.00 : 1 | +full-width fill, +2 px edge, +5 px left bar, text → `#EFFEFF` |
| **hover** `[A]` | `#0A3145` (= `#17759B` @ 35 % over `#030C17`) | none | `#A2CCDE` unchanged | fill only; 0 px geometry change |
| **hover on selected** `[A]` | `#0F4A66` (= `#17759B` @ 80 % over `#030C17`) | unchanged | unchanged | none visible — do not add a hover on the selected row |
| **focused** `[A]` | unchanged | `#41D5F8` 2 px rect inset 2 px inside the row box → x 136..786, y 375..426, radius 5 | unchanged | +2 px ring, −2 px inset, 0 px layout shift |
| **disabled** `[A]` | none | none | `#435967` (= `#A2CCDE` @ 40 % over `#030C17`), 2.68 : 1 | text −15 lum, no hover, not focusable |
| **pressed / activating** `[A]` | `#12607F` (= `#17759B` @ 88 % over `#030C17`) for 90 ms | unchanged | unchanged | one frame of dimming |

Rules the deltas follow, so the build stays honest:
- **no state changes geometry**: row height stays 56 px, pitch 62 px, text inset 28 px.
  Only colour and the 2 px focus ring move.
- **the left accent bar exists only on selected** (7 px), and it is the only element that
  makes a row wider than its text.
- disabled text at 40 % of `#A2CCDE` gives 2.68 : 1 — deliberately below AA, because a
  disabled control must not look available. If the owner wants disabled entries readable,
  the value has to rise to `#5A7684` (55 %, 4.08 : 1) and that is a decision, not a detail.

---

## 5. Animation screenplay `[A]` — authored, not measured

The reference is a single PNG: it contains **no timing, no frames, no easing**. Everything
in this section is a proposal with numbers, written so it can be implemented and then
verified frame by frame in QEMU. It is not a description of the file.

**Hard rule (from the owner's brief, and it governs everything below): no fake progress.**
Nothing on this screen may display a percentage, a bar, a spinner or a countdown that is
not bound to a real event returned by the loader. The only real events available in
Phase I are: GOP initialised, `BootInfo` written, image signature verified, A/B slot
chosen, `ExitBootServices` returned, kernel entry reached. If an event does not arrive,
the screen keeps showing the last real state — it never invents motion to look busy.

### 5.1 Screenplay

Total: **1100 ms** to the static end state, then input-ready. All times are offsets from
the first framebuffer write. Easing is given as a cubic-bezier so it is unambiguous.

| # | t (ms) | dur | element | change | easing |
|---|---|---|---|---|---|
| 0 | 0 | 1 | canvas | fill `#02060D` | — |
| 1 | 0 | 240 | background layer (grid + 3 rings + halo) | alpha 0 → 1 | `cubic-bezier(0.25,0.46,0.45,0.94)` |
| 2 | 80 | 240 | corner rules ×4 | width 0 → 376 / 142 px, growing outward from their dots | `cubic-bezier(0.215,0.61,0.355,1)` |
| 3 | 200 | 120 | tick groups | alpha 0 → 1 | linear |
| 4 | 200 | 240 | wordmark `OXR` | alpha 0 → 1, translateY +8 → 0 px | `cubic-bezier(0.215,0.61,0.355,1)` |
| 5 | 320 | 160 | subtitle | alpha 0 → 1 | linear |
| 6 | 380 | 180 | section head + hairline | alpha 0 → 1; hairline width 0 → 696 px, left-anchored at x 110 | `cubic-bezier(0.25,0.46,0.45,0.94)` |
| 7 | 480 | 200 | panel | border alpha 0 → 1 (fill stays 0 until the border is up) | linear |
| 8 | 600 | 200 | panel fill | alpha 0 → 1 | linear |
| 9 | 600 | 120 | label tab rule | width 0 → 91 px, left-anchored at x 130 | linear |
| 10 | 640 | 120 | label text | alpha 0 → 1 | linear |
| 11 | 640 | 140 ×4 | rows | alpha 0 → 1, stagger **60 ms** → rows start at 640 / 700 / 760 / 820 | linear |
| 12 | 880 | 120 | selection | fill alpha 0 → 1; left bar width 0 → 7 px | `cubic-bezier(0.215,0.61,0.355,1)` |
| 13 | 900 | 140 ×2 | key hints | alpha 0 → 1, stagger 40 ms → 900 / 940 | linear |
| 14 | 980 | 120 | footer + caption + bottom rules | alpha 0 → 1 | linear |
| 15 | 1100 | — | **end state = §1–§3 exactly** | — | — |

Frame budget: 1100 ms = **66 frames at 60 fps** (16.7 ms/frame) or 33 frames at 30 fps
(33.3 ms/frame). If the loader cannot hold 60 fps, drop to 30 fps and keep the same
durations — do not stretch the times, or the boot screen will outlast the kernel.

Order rationale (tied to the measured geometry, not taste): the order follows the eye's
path down the measured left column — rules (y 92) → wordmark (y 153) → section (y 222) →
panel (y 300) → rows (y 373…614) → hints (y 843) → footer (y 966) — so each element
appears when the previous one has landed in the place it occupies in the static frame.

What is deliberately **not** in the screenplay: a progress bar, a percentage, a spinner,
a scanning line, a pulsing ring, a typewriter effect, a camera shake, a particle field.
Each of them would be motion that carries no information.

### 5.2 If a real milestone is available

If the loader exposes real events, they map onto the same timeline without changing it:
`BootInfo` written → step 6; signature verified → step 10; `ExitBootServices` returned →
step 13; kernel entry → step 15. The events choose *when* a step starts; they never change
its duration. If the kernel is slow, the screen simply holds its last completed step and
the selection stops accepting input — it does not animate to fill the time.

---

## 6. ARGUS substitution table

Two options, and they are different amounts of work. "Literal copy" means reproducing the
OXR screen as it is; "ARGUS branding" means the same measured layout carrying ARGUS marks.

| element | literal copy (as measured) | ARGUS branding | what changes, numerically |
|---|---|---|---|
| wordmark | `OXR`, ink 122 × 41 at x 112..233, cap 41, advance ÷ cap 1.02 | `ARGUS` (5 glyphs) | at cap 41 and the measured advance of 42 px per glyph the block becomes ≈ 5 × 42 = **210 px** wide (112..322). That collides with the subtitle at x 275. Two fixes: **(a)** keep cap 41, move the subtitle to x = 112 + 210 + 42 = **364**; **(b)** keep the subtitle at 275 and shrink the wordmark: max width = 275 − 42 − 112 = **121 px** → cap = 41 × 121/210 = **24 px**. Pick one; do not split the difference. |
| subtitle | `// BOOT INTERFACE` 215 × 16 at x 275, baseline 8 px above the wordmark | `// BOOT INTERFACE` (unchanged) or `// BOOT MANAGER` | no geometry change if the wordmark keeps its width; re-measure the ink width if the wording changes |
| mark | bespoke `OXR` glyph 383 × 500 (x 1207..1589, y 226..725) + ring Ø 838 at centre (1400,503) | ARGUS emblem | **this does not carry over.** The measured mark is a single-colour flat glyph with a 1 px ring. The ratified `shared/spec/ARGUS-BOOT-MANAGER-VISUAL.md` asks for a 3D letter A with a mechanical ring and a red iris — a different object at a different cost. The 383 × 500 box and the ring's 828 × 846 box are the space to fill; nothing inside them transfers. |
| palette: background | `#02060D` left / `#030C17` panel / `#072947` glow | `#08090B` matte black (ratified) | every bg token moves; the 90 px grid at `#051320` was tuned to `#02060D` and must be re-derived, or it disappears |
| palette: accent | `#38BBDE` subtitle, `#3AB0E0` label, `#23AADD` ticks | `#FF1735` (ratified accent) | contrast on `#02060D`-class bg: 9.02 : 1 → **5.25 : 1** on `#02060D`, 5.08 : 1 on `#030C17`. Still passes AA, loses half its headroom. |
| palette: selection | fill `#17759B`, edge `#41D5F8`, text `#EFFEFF` | fill `#D40020`, edge `#FF1735`, text `#FFFFFF` | text on `#D40020` = **5.31 : 1** (passes); text on `#FF1735` = **3.74 : 1** (passes only as large text ≥ 18 px — the rows are 18 px, so it is exactly on the line). If the edge is `#FF1735` and the fill `#D40020`, both reds are close in luminance, so the 2 px edge will read as a colour shift rather than an outline — `[UNMEASURED]` until someone renders it, since the reference has no red edge to compare. |
| palette: mark | `#D8FFFF` flat | white or `#FF1735` | `#FF1735` on the navy bg = 5.25 : 1, on matte black `#08090B` = 5.15 : 1 |
| geometry | all coordinates in §1 | unchanged | the layout is brand-independent; only the wordmark width and the mark contents move |
| caption | `OXR // GRUB 2` at x 1604..1703 | must **not** be copied | "GRUB 2" is a factual claim about the software. Our boot manager is not GRUB and is not a GRUB derivative. Copying this caption would make the boot screen state something untrue. Replace with `ARGUS // BOOT MANAGER` (same 100 px slot, re-measured) or remove it. |

Summary of the choice: a literal copy is ~0 design work and carries a false caption and
another company's mark. ARGUS branding is: one wordmark decision (a or b above), one new
mark inside an unchanged 383 × 500 box, and a palette swap that halves the accent's
contrast headroom and puts the selected-row text exactly on the large-text AA line.

---

## 7. Honest feasibility note — what these effects cost in a UEFI loader with no GPU

Context: `gop->Blt()` is not available on most firmware, so every pixel is a CPU write to
linear framebuffer memory. Assume ~2–4 GB/s effective memcpy. One full 1920 × 1080 × 32 bpp
frame is **8.29 MB**, so a full-screen blit is **2–4 ms** — that is the budget unit below.
All costs are arithmetic on that unit, not measurements from the PNG.

| effect | what it actually costs | verdict |
|---|---|---|
| flat fills (bg, panel fill, selection fill, rules, ticks) | one `memset`/row-copy per rect; the whole 24-element chrome is < 0.6 M px ≈ **0.3 ms** | keep as-is, procedural |
| 1 px hairlines (rules, grid: 13 + 11 lines) | 24 line fills ≈ 24 k px ≈ **0.02 ms** | keep procedural |
| rounded corners (panel r16, selection r6) | needs per-pixel coverage. Two options: precompute four 16×16 and four 6×6 alpha masks (≈ 1.5 KB total) and blend 8 corner boxes ≈ 1.5 k px ≈ **0.01 ms**; or per-pixel distance math at ~20 ops/px on 1.5 k px — also negligible | keep, with precomputed masks |
| **glow / bloom around the mark** (measured: +17 lum, decay over 56 px) | a true Gaussian at σ≈20 / radius 56 is separable: 2 passes × 113 taps = **226 multiply-adds per pixel**. Over the halo's area (≈ 900 × 1000 px = 0.9 M px) that is **203 M MAC per frame**. At a scalar 1 GFLOP/s that is **≈ 200 ms per frame** — 12× over a 60 fps budget, 6× over 30 fps. | **do not compute it per frame.** Bake the halo into the background bitmap (cost becomes one blit), or drop it. |
| 3 concentric 1 px rings (Ø 846 / 760 / 720) | runtime AA circles: ~2.4 k perimeter px × 16 sub-samples = 38 k samples/frame ≈ 0.4 ms — affordable, but the coverage code (and the 2 % ellipse, rx 414 vs ry 423) is fiddly and its AA will not match the reference's softness | bake into the same background layer; drawing them procedurally is acceptable but will look harder |
| constellation dots, tick groups | dots are 1–2 px; 25 ticks are 25 rect fills ≈ 0.1 k px | keep procedural |
| text (8 styles, cap 11…41) | no font rasteriser in a loader unless one is linked in. A TrueType rasteriser is ~60–120 KB of code and ~1–3 ms per glyph at these sizes, so a 30-character label ≈ 30–90 ms on every redraw. A pre-baked glyph atlas (ASCII, 8 sizes, 4 bpp alpha, ~512×512 = 128 KB) costs one blend per glyph pixel: a full label ≈ 3 k px ≈ 0.1 ms | **bake an atlas.** Do not rasterise at boot. |
| text antialiasing | greyscale AA is inherent in the atlas (alpha blend per pixel); cost is already counted above. Subpixel (LCD) AA is not worth it — the panel is unknown | keep greyscale AA from the atlas |
| **the whole animation (§5)** | every frame is one full-screen composite of the baked background + the elements that are currently changing. Worst case (all steps overlapping) ≈ 1 full-screen blit + ~0.3 M px of alpha blends ≈ **3–5 ms/frame** at 1920 × 1080 | feasible at 60 fps **only** with the background baked. With per-frame bloom it is not feasible at any frame rate. |
| memory | background layer 8.29 MB + front buffer 8.29 MB (+ 8.29 MB for a second buffer) = **16.6–24.9 MB**. Must be reserved from the memory map before `ExitBootServices` and be page-aligned | budget it explicitly in the BootInfo handoff |

**Simplify these three, in this order:**

1. **Bloom** — bake it, or remove it. It is the single most expensive effect on the screen
   (200 ms/frame if computed) and it carries no information. Removing it costs the screen
   its only soft edge; baking it costs 8.29 MB of image and ~4 ms once.
2. **Rings** — bake them with the grid and the dots into one background layer. That turns
   three AA circles, 24 grid lines, 25 ticks and ~40 dots into a single blit, and removes
   the 2 % ellipse from the code path.
3. **The 1.04–1.42 : 1 details** (grid, rings, hairlines) — if the memory budget is tight,
   these are the first to go. They are texture, not information, and they are the only
   elements that can be removed without breaking the layout.

What must **not** be simplified: the 28 px text inset, the 56 / 62 px row rhythm, the
5.00 : 1 selected-row contrast, and the 8 px subtitle lift. Those are the four measured
relationships that make the screen look like the reference; everything else is fill.

---

## 8. Unmeasured — stated, not guessed

- Exact hex of the **inner ring (r 360)** and of the **middle ring (r 380)**: both are
  1 px on a gradient and too faint to separate from the background by threshold. What is
  measured is their radius, their 1 px stroke and their local contrast (+12.3 and +9 lum).
- Which ring the 5 px left band (x 986..990) and the ≥ 15 px right band (x 1810..1824) at
  y 503 belong to.
- The **exact fade curve** of the horizontal grid lines (first pixel above background at
  x 857 at y 270; the ramp itself was not resolved).
- Individual **constellation dot positions**. They exist (1–2 px, `#041420`–`#0C2A3A`),
  they are numerous and scattered over the right half, and they are not individually
  measured. `[UNMEASURED]` by position.
- **Font identity.** No font file is in the reference. Cap height, x-height, stroke, advance
  and shape class are measured; the family name is not.
- **Overflow behaviour** for row strings wider than 591 px, and for a fifth entry — the
  reference has four rows and no overflow case.
- **Hover, focus, disabled, pressed** — not in the reference at all; §4 is authored.
- **All timing** — the reference is one frame; §5 is authored.
- The right-hand **halo's horizontal extent**: measured vertically through x = 1400
  (56 px decay) only. The radial profile is `[UNMEASURED]`.
