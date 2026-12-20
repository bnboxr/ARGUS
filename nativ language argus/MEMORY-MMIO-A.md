# Memorie și MMIO — etapa A (decizie de proprietar)

Proprietarul a ales **varianta A** (bloc de dispozitiv cu adresă în sursă), cu o condiție obligatorie: **declarația de registru rămâne aceeași la trecerea la B și la C.**

## Regula de stabilitate (constrângere de proiectare)

Sintaxa registrului e înghețată. Ce se schimbă între etape este **doar de unde vine adresa**, nu cum arată registrul.

```argus
[[register status : 0:u64, u8, read,  volatile]]
[[register data   : 4:u64, u8, write, volatile]]
```

Aceste linii trebuie să fie **identice** în A, B și C. Consecințe pentru implementare:
- adresa și harta registrelor sunt **clauze separate** în declarația de dispozitiv; `at …` e o clauză de legare, nu parte din registru;
- în B dispare doar clauza `at` (adresa vine ca port de intrare al grafului);
- în C blocul `[[device]]` devine formă scurtă peste o fereastră de memorie, iar liniile de registru rămân neschimbate;
- compilatorul nu are voie să deducă nimic din ordinea sau din prezența lui `at` pentru semantica registrului.

## Suprafața de limbaj pentru A

```argus
[[start]]
[[effects io, device]]

// 268435456 = 0x1000_0000
[[device uart : at 268435456:u64, span 8:u64]]
  [[register status : 0:u64, u8, read,  volatile]]
  [[register data   : 4:u64, u8, write, volatile]]
[[end]]
```

- `[[device NAME : at ADDR:u64, span N:u64]]` … `[[end]]`, declarat înaintea regiunilor.
- `[[register NAME : OFFSET:u64, WIDTH, MODE, volatile]]` — `WIDTH` ∈ u8/u16/u32/u64; `MODE` ∈ `read`/`write`; `volatile` obligatoriu.
- Acces citire: `uart.status >> read >> seen` (rezultatul e valoarea registrului).
- Acces scriere: `uart.data, byte >> write` (instrucțiune de efect, fără rezultat).
- Efect nou `device`, declarat în rândul grafului și pe fiecare regiune care atinge un dispozitiv; regula de incluziune a efectelor există deja.

## Verificări statice (toate la compilare)
- `offset + width ≤ span`.
- Registrele nu se suprapun.
- `offset % width == 0`.
- Nume de registru inexistent → eroare care listează registrele declarate, cu linia și coloana.
- `read` pe un registru `write` → eroare; `write` pe un registru `read` → eroare.
- O regiune fără efectul `device` care numește un registru → eroare.
- Nicio conversie întreg → adresă: nu există cale de a ieși din bloc.

## Volatilitate
Un `read`/`write` din sursă = **exact un acces** în cod, în ordinea programului. Fără fuzionare, fără eliminare, fără mutare peste alt acces. Se documentează ca regulă; testul de re-citire o apără pentru ziua când va exista un optimizator.

## Dovada prin execuție (profilul raw)
Harness C, exclusiv de test, în afara limbajului și a lanțului de producție. Trei cazuri:
1. **Gata:** STATUS cu bitul 0 setat → ieșire 0, iar harness-ul citește în memorie octetul 65 la offset 4.
2. **Expirare:** STATUS = 0 → ieșire 1 după exact 16 încercări, offset 4 neatins.
3. **Re-citire:** STATUS 0 la prima citire, 1 la a doua → driverul transmite la a doua iterație, cu exact 2 citiri.

Plus verificările existente: imaginea raw fără `0f 05`, pagina de cod fără drept de scriere, pagina de dispozitiv fără drept de execuție.

## Profilul Linux
Compilează aceeași sursă, dar **nu poate rula** driverul: nimeni nu mapează pagina de dispozitiv în procesul copil. Se raportează ca atare, separat de dovada prin execuție.

## Limite asumate, de scris în specificație
- Adresa e în sursă; nu e un secret.
- Nu există izolare între regiunile aceluiași program — cine are efectul `device` are accesul.
- Bariere: nu sunt necesare pentru acest driver; o construcție `bar` rămâne propunere pentru etapa DMA/ARM64 și nu se raportează ca existentă.
