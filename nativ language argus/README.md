# ARGUS — limbajul (compilator propriu, de la zero)

Compilatorul limbajului ARGUS: lexer, parser, verificare de tipuri și referințe, generare directă de cod x86-64 și scrierea ELF-ului făcută manual. **Fără assembler, fără linker, fără libc, fără traducere în alt limbaj.**

Programul sursă (`.argus`) devine cod mașină direct. Ținta limbajului este construirea unui sistem de operare, nu demonstrarea unui concept.

## Stare

- Funcționează: grafuri de valori tipizate, regiuni cu porturi (funcții), `fork` (ramificații), `reenter` (bucle, stivă constantă), efecte declarate, tipuri întregi `u8…u64` / `i8…i64` / `bool`, aritmetică verificată (`add! sub! mul! div!`), comparații, operații pe biți, conversii explicite.
- Coduri de eroare la rulare: `70` depășire, `71` împărțire la zero, `72` deplasare peste lățime, `73` conversie în afara intervalului.
- Profiluri de ieșire: ELF Linux (harness de test) și **raw freestanding** (imagine plată, entry la offset 0, zero instrucțiuni de syscall).
- Nu există încă: memorie tipizată, MMIO, module, ARM64, linker, self-hosting.

## Rulare

```sh
bun run src/cli.ts examples/first.argus -o first.elf && ./first.elf; echo $?
bun run src/cli.ts examples/driver-poll.argus --profile raw -o driver.bin
bun run test        # suita pe profilul Linux
bun run test:raw    # suita pe profilul raw, prin harness
```

## Documente de direcție

- `ARGUS-DIRECTION.md` — regulile de limbaj și de produs (nu se împrumută sintaxă din Python, C sau assembler).
- `SECURITY-BAR.md` — bara de securitate obligatorie pentru orice feature.
- `KNOWN-ISSUES.md` — defecte deschise, cu cele reproduse prin execuție.
- `UART-TARGET.md` — ținta de acceptare pentru memorie și MMIO.
- `SYNTAX-PROPOSAL.md` — propunerea de sintaxă aleasă (Variant A).
