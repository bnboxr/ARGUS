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

## Decizii de implementare (B, aplicate în compilator)
- **`at` rămâne acceptat** (nu e interzis): un `[[device]]` cu `at` e legarea din A și merge în continuare neschimbat; un `[[device]]` fără `at` e tip nominal și ia adresa din portul de intrare. Ambele forme într-un singur compilator, ca programele din A să nu se strice.
- **Prefixul accesului** `x.registru`: dacă `x` e numele unui port de intrare, dispozitivul e tipul portului; altfel `x` e numele unui dispozitiv declarat. Dacă dispozitivul are `at`, adresa vine din `at`; dacă are și port de tipul lui, portul câștigă; fără `at` și fără port → eroare la compilare, cu linia și coloana numelui.
- **Cel mult un port de intrare** în această etapă: încărcătorul pune un singur mâner în `rdi`. Al doilea port → eroare explicită. Un port de intrare trebuie să aibă tip de dispozitiv declarat.
- **Mânerul în slot**: prologul intrării scrie `rdi` în slotul portului din cadrul intrării; regiunile ajung la el prin `r15` (ancora intrării), deci `dev.status` merge și într-o regiune cu `!device`. Un port nu e valoare: `dev >> bind >> x` e eroare.
- **Tipul nominal** e `device:<nume>` în verificator: nicio conversie din întreg spre el, nicio conversie din el spre întreg; o regiune nu poate lua încă un asemenea tip ca parametru (eroare de tip necunoscut).
- **Profilul Linux** compilează sursa B, dar nu o rulează: intrarea unui ELF nu primește mâner ARGUS în `rdi`.
- **Harness**: `test/device-harness.c` primește acum `[dev_addr]` și pasează pagina în `rdi`; `test/raw-harness.c` primește `[handle]` și îl pasează în `rdi`. Dovada B rulează la `0x2000_0000` și `0x3000_0000` — adrese pe care sursa nu le numește.
