# Memorie și MMIO — etapa B (mânerul vine de la încărcător)

A este dovedită și închisă. B schimbă **doar de unde vine adresa**. Declarația de registru rămâne identică — asta e condiția proprietarului și se dovedește prin diff între cele două drivere.

## Suprafața de limbaj

```argus
[[start (dev : uart)]]
[[effects io, device]]

[[device uart : span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
```

- `[[start (nume : tip, …)]]` — porturi de intrare ale grafului. Tipurile de dispozitiv declarate cu `[[device]]` devin tipuri nominale.
- Blocul `[[device]]` pierde clauza `at`; păstrează `span` și registrele.
- Accesul rămâne `dev.status >> read >> x` și `dev.data, b >> write`.
- Un tip de dispozitiv **nu se poate fabrica dintr-un întreg**. Nu există conversie.

## Convenția de intrare (de la inginerul ABI)
- Mânerul vine în **`rdi`** (`x0` pe AArch64), nu pe stivă.
- La prima instrucțiune: `rsp ≡ 8 (mod 16)`, `[rsp]` = adresa de întoarcere. Încărcătorul face `call`, nu `jmp`.
- `rax, rcx, rdx, rsi, rdi, r8–r11` pot fi distruse; `rbp, rbx, r12–r15` trebuie păstrate.
- `[[start]]` fără porturi: `rdi` e ignorat, comportamentul de azi rămâne neschimbat (compatibil invers).
- Prologul mută mânerul într-un slot de stivă, ca regula „valorile stau în sloturi" să rămână valabilă.

## Verificări
- Toate verificările statice din A rămân (offset + lățime ≤ span, fără suprapuneri, aliniere, mod de acces, efect `device`).
- **Un program care nu are port de tipul dispozitivului nu poate numi un registru al lui** — eroare la compilare, cu linie și coloană. Test negativ obligatoriu.
- Un `[[device]]` fără `at` nu poate fi folosit în etapa A; în B, `at` devine interzis (sau acceptat doar în A) — de decis și documentat, nu lăsat ambiguu.

## Dovada prin execuție
Harness-ul raw, extins:
1. Mapează pagina oriunde, o umple cu STATUS gata, **pune adresa în `rdi`**, face `call` la intrare.
2. Verifică în memorie octetul 65 la offset 4.
3. Cazul de expirare: STATUS gol → ieșire 1, offset 4 neatins.
4. Cazul de re-citire: exact 2 citiri.

Plus: **diff între `examples/uart-driver.argus` (A) și versiunea B**, care trebuie să arate schimbate doar linia `[[start …]]` și clauza `at` — liniile `[[register …]]` identice, caracter cu caracter.

## Profilul Linux
Compilează, dar **nu poate porni**: intrarea unui ELF nu primește argumente ARGUS, deci ar citi gunoi de pe stiva inițială. Se raportează ca atare, separat de dovada prin execuție.

## Ce rămâne deschis după B
- Cine garantează că la adresa primită există `span` octeți: **încărcătorul**. Contract de încredere, scris în specificație.
- Izolarea între regiuni devine reală abia când tipul e transmis ca parametru și nu poate fi obținut altfel — se dovedește cu testul negativ de mai sus.
