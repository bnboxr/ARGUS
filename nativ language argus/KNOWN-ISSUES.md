# ARGUS — defecte cunoscute (deschise)

Sursa: inventarul de limbaj al agentului de specificație (sesiune d7a9f70e) și auditul de securitate (sesiune 219406cb), citire statică a codului la commit f265d32. Fiecare punct are nevoie de un test care îl închide.

## STARE (actualizat după commit ba188dd)

- **R1 — REPARAT.** Verificat prin rulare: programul cu braț care reintră dă acum `exit=70`. Tipul operandului vine din rezolvarea corectă pe cale, nu din harta plată.
- **R2 — REPARAT (prin respingere).** `!exit` în braț dă acum diagnostic cu locație: `7:12: error: !exit inside a fork arm is not supported yet`. Implementarea reală a ieșirii pe braț rămâne feature de programat.
- **R3 — REPARAT.** Reproducere: regiune care nu se întoarce, neapelată, care nu leagă portul de rezultat → acum
  `ice2.argus:3:10: error: region 'idle' never returns (every path reenters), so its result port 'r' is never bound`.
  Diagnostic la regiune, nu ICE; generatorul nu mai emite întoarcere prin cădere pentru o regiune care nu cade prin.

**R4 — DESCHIS (critic, MMIO).** Valorile negative la `at`, `span` și `offset` de registru ocolesc toate verificările de încadrare. Reproducere: registru `-8:u64` într-un bloc la `0x10000000` compilează, iar codul mașină conține `movabs $0xffffff8,%rcx` + `mov %al,(%rcx)` — scriere cu 8 octeți **înaintea** blocului. Verificările din checker sunt doar relative (`span === 0`, `offset % width`, `offset + width > span`), deci trec toate pentru valori negative. Corect: valori negative respinse la parsare/verificare, cu linie și coloană; test negativ pentru `at`, `span` și `offset`.

## REPRODUS PRIN EXECUȚIE (nu mai e ipoteză)

**R1 — Overflow verificat, dezactivat tăcut (critic).** Program idiomatic (braț de buclă care reintră + braț care cade prin), `200:u8 + 100:u8`:
```
compiled ovf2.argus -> 400 bytes ELF
exit=44   ← TREBUIA 70 (trap de overflow)
```
Cauza: `checker.ts:155` scrie tipul fiecărui nume într-o hartă plată per regiune, „primul bind câștigă", iar joncțiunea de la `fork` (`checker.ts:322-351`) nu compară brațul care reintră. `codegen.ts:181-182` citește harta plată și alege testul de carry pe 64 de biți pentru un `add!` de u8. Garanția centrală a limbajului dispare fără diagnostic.

**R2 — `!exit` într-un braț de `fork` la nivel de graf, aruncat tăcut.**
```
compiled exit-arm.argus -> 277 bytes ELF
exit=1   ← sursa cere 7
```
Cauza: `parser.ts:654` aruncă `exit`-ul returnat de `parseBody`; brațul se compilează în nimic.

**R3 (nereprodus încă) — ICE pe o regiune care nu se întoarce** și nu leagă portul de rezultat: `codegen.ts:434-437` emite `load(rp)`, `slotDisp` aruncă, `compile.ts:36-38` îl transformă în `1:1: internal compiler error`. Forma exactă a viitoarei bucle de idle din kernel.

## P1 — corectitudine (se rezolvă înainte de orice feature nou)
1. **`!exit` într-un braț de `fork`, la nivel de graf, e aruncat tăcut.** `parseFork` ignoră ieșirea returnată de `parseBody`, deci brațul se compilează în nimic și execuția continuă la `!exit`-ul grafului. Fără diagnostic, fără cod. Încalcă bara: input valid → binar care nu face ce spune sursa. De decis: eroare clară sau implementare reală.
2. **Regula de joncțiune la `fork` e mai slabă decât promisiunea.** Se cere acord doar între brațele care cad prin, iar un nume legat într-un singur braț devine tăcut local și apare mai târziu ca `unknown name`. De decis: se aplică regula din propunere (ambele brațe leagă același nume, același tip) sau se documentează regula implementată.
3. **Cuvinte rezervate aplicate inconsistent**: `1:u64 >> bind >> fork` compilează. O singură regulă pentru toate țintele.

## P2 — suprafață confuză
4. `[[effects none]]` se parsează și nu poate compila niciodată (`!exit` cere `io`). Feature mort — scos sau lămurit.
5. ~~Mesajul `!exit expects a status value` contrazice regula reală (acceptă `status`, `u8`, `u64`).~~ REPARAT: mesajul numește regulile — `a 'status', or a u8 or u64 exit code`.
6. ~~Nume de tip (`u64`, `bool`, `status`) nu sunt rezervate: poți numi o valoare `u64`.~~ REPARAT: numele de tip nu pot numi valori, porturi, brațe sau regiuni.
7. Nume de braț: `start`/`end` nu pot fi nume de braț; spațierea `[[a ]]` e legală, `[[ a]]` nu.
8. Efecte duplicate (`io, io`) acceptate tăcut; `none, none` respins.

## P3 — documentație de corectat în arhitectură (§2)
9. §2 nu conține `lt`, deși compilatorul îl are și exemplul Variant A îl folosește.
10. Proza din §2 („nu are încă funcții, ramificații, bucle") e acum falsă.
11. Codul de ieșire e mascat la 8 biți pe Linux (`300 → 44`) — nedocumentat.
12. Overflow e **trap**, nu valoare returnată: prima operație care depășește termină programul cu 70, oriunde ar fi.
13. Apelurile recursive sunt interzise complet (ciclu de apel = diagnostic); `reenter` e singura buclă.

## Fără test azi
`status`/`bool` ca tipuri de port, efecte duplicate, spațierea `[[a ]]`, `!exit` cu valoare > 255, comportamentul `!exit` în braț (punctul 1).
