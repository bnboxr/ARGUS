# Reference images — pinned 2026-11-19

Both supplied by the owner in chat. Files here are the pinned copies; the originals
remain in `shared/uploads/`. These are the acceptance targets: real QEMU/OVMF
screenshots are compared against them at the same resolution.

## 1. `boot-manager-reference-1920x1080.png`

- **True size: 1920×1080**, 8-bit, RGB. Verified from the IHDR, not the filename.
- Content: a boot interface captioned `OXR // GRUB 2` — brand `OXR`, subtitle
  `// BOOT INTERFACE`, panel label `CHOOSE AN OPERATING SYSTEM`, four entries
  (`OXR Linux` selected, `Advanced options for Linux`, `Windows Boot Manager`,
  `UEFI Firmware Settings`), key hints `[ ↑ / ↓ ] NAVIGATE` and `[ ENTER ] LAUNCH`,
  footer `OXR / CORE SYSTEM INTERFACE`, large geometric mark on the right inside a
  faint ring, faint grid and constellation dots in the background.

### Colours sampled from the file (not eyeballed)

| Role | Value | Where sampled |
|---|---|---|
| Background, corners | `#02060D` | 20,20 and 1900,1040 |
| Background, lifted centre | `#030E1A` | 20,700 region dominant |
| Rule / hairline | `#0A2E3D` | 300,92 |
| Accent text + ticks | `#38BBDE` | dominant non-bg in 280,156 200×24 |
| Selection fill | `#17759B` | 460,392 and 700,380 |
| Selection top highlight | `#41D5F8` | 5% of selection strip |
| Mark, pale mint | `#D7FFFF`–`#E0FFFF` | logo region |
| Secondary text (antialiased) | `#7FB7CC` | 140,228 |

### Conflict with the ratified visual contract

`shared/spec/ARGUS-BOOT-MANAGER-VISUAL.md` (owner, 2026-11-08) specifies a
different screen: matte black `#08090B`, ARGUS red `#D40020`/`#FF1735`, the ARGUS
emblem (3D letter A, mechanical ring, red iris, metal inscription), **five** buttons
with icon + title + description, and a **six-phase** cinematic animation.

This reference has none of those: navy `#02060D`, teal accent, **four** plain text
entries, a flat geometric mark, no emblem, no iris, no ring mechanism, no animation
phases shown. The two cannot both be the target.

**RESOLVED — owner, 2026-11-19:** *"Păstrează exact culorile și așezarea din poza
OXR, dar pune numele și emblema ARGUS în loc de OXR."* This reference governs the
layout and the palette; the ARGUS name and emblem replace the OXR ones. The older
spec's palette, background, panel, button count and emblem are superseded — see the
dated amendment at the top of `shared/spec/ARGUS-BOOT-MANAGER-VISUAL.md`.


## 2. `desktop-reference-hsmc.png`

- **True size: 1672×941**, 8-bit, RGBA. NOT 1920×1080 — a 1920×1080 copy is needed
  before it can be measured as a reference.
- Content: a full desktop environment branded `HSMC OS` ("Obsidian Command") — top
  bar, dock, browser window, AI panel, system control panel, terminal with neofetch,
  system monitor, network panel, process list, file manager.
- Scope: this is desktop-environment work — Phase IV in the ratified plan, not
  Phase I. Kept here as the long-range visual target; nothing is built against it now.
