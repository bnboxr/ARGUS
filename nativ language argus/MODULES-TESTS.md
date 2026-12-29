# Etapa 4 — matricea de teste (de la verificare, raportul `a746f2b9`)

Pentru varianta 1 (`[[gives …]]` / `[[takes "cale"]]`). Locația negativelor urmează regula din `MODULES-OPTIONS.md`: locul folosirii pentru nume necunoscut / neexportat / apel greșit / efect lipsă / dispozitiv nelegat; linia de import pentru fișier lipsă, program ca modul, duplicat, ciclu, conflict, `.argusm` învechit. Mesajul exact e de fixat în specificație; locația și nota trebuie exacte.

## Pozitive (două fișiere; raw și Linux; raw == linux & 0xff; banda oracle > 1000)
- M-P1 modul pur: `arith.argus` (`[[gives inc]]`) + `main.argus` → 1025.
- M-P2 dovada cerută: `uart.argus` cu blocul dispozitivului și `send`/`wait_ready` neatinse; `main.argus` = `[[takes "uart.argus"]]` + `[[start (uart : uart)]]` + `[[effects io, device]]` → octet 65 la offset 4; la expirare offset 4 neatins; callee-saved ok; raw fără `0f 05`, se termină cu `c3`; ELF PT_LOAD nu e scrisbil. Rulează sub `test/device-harness.c`.
- M-P3 ajutor privat: `inc` cheamă `helper` care nu e în `[[gives]]` → compilează, 1025.
- M-P4 import în diamant: `a` și `b` iau `base` → un singur corp, 1200.
- M-P5 cale imbricată: `"drivers/uart.argus"` care ia `"../lib/x.argus"`, rezolvat relativ la fișierul importator → 1025.
- M-P6 tampon în modul: `[[buffer buf : u8, 16]]` folosit de o regiune a modulului → pe cadrul programului, 1025; offset constant peste 16 respins la compilare.
- M-P7 fereastră în modul: regiunea citește `w`; programul `[[start (w : win)]]` → în interior OK, în afară 74 cu zero octeți schimbați.
- M-P8 dispozitiv neatins nu cere legare: `[[device spi]]` fără registre atinse, `[[start]]` fără port → compilează, 1001.
- M-P9 compilare separată: `--module arith.argus -o arith.argusm`, apoi sursa ștearsă/redenumită și `main.argus` compilat doar față de `.argusm` → 1025.
- M-P10 fără `[[gives]]`: `[[takes "empty.argus"]]` fără nume folosite → compilează.
- M-P11 liniile `[[register …]]` identice caracter cu caracter cu `uart-driver-b.argus`.
- M-P12 reproductibilitate: același proiect compilat de două ori → imagini identice octet cu octet.
- M-P13 ambele profiluri pentru fiecare pozitiv.

## Negative — fișier / import
- M-N1 fișier lipsă → eroare la linia de import, cu numele fișierului; nu panică, nu `1:1`.
- M-N2 program importat ca modul → eroare la linia de import + notă la `[[start]]` din fișierul importat.
- M-N3 modul cu eroare de lex/parse → diagnostic la `mod.argus:<linie>:<coloană>`.
- M-N4 `[[takes …]]` după o declarație sau după `[[start]]` → eroare la linia de import.
- M-N5 cale absolută → eroare la linia de import.
- M-N6 import duplicat → eroare la a doua linie + notă la prima.
- M-N7 ciclu `a`↔`b` → eroare la linia care închide ciclul, mesajul listează fișierele ciclului.
- M-N8 auto-import → eroare (ciclu de lungime 1).
- M-N9 `[[gives]]` greșit: nume care nu e declarație de nivel superior, nume duplicat, două linii `[[gives]]`, `[[gives]]` după o declarație, `[[gives]]` care numește un `[[register]]`, `[[gives]]` într-un program.
- M-N10 literal de cale: neînchis, gol, newline sau NUL în cale → diagnostic cu locație, fără crash.

## Negative — nume peste graniță
- M-N11 nume necunoscut → eroare la locul folosirii.
- M-N12 nume neexportat → eroare la locul folosirii + notă `'helper' declared here (not in [[gives]])`.
- M-N13 conflict între două importuri → eroare la a doua linie `[[takes]]` + notă la prima.
- M-N14 conflict import vs declarație locală → eroare la import sau la declarația locală, notă la cealaltă.
- M-N15 conflict dispozitiv/fereastră/tampon între module → eroare la al doilea import + notă la declarație.
- M-N16 dispozitiv folosit ca regiune sau valoare → eroare la locul folosirii.
- M-N17 tip nominal peste graniță: `[[start (uart : u8)]]` sau întreg unde se cere tipul dispozitivului → eroare; un dispozitiv din alt modul e alt tip nominal chiar cu același nume.

## Negative — semnături și efecte
- M-N18 aritate greșită → eroare la locul folosirii + notă `'send' declared here` (exemplul din doc: `main.argus:6:15: error: 'send' takes 1 port (byte:u8) -> (done:u8), the call passes 2 values`).
- M-N19 tip de port greșit → eroare + notă.
- M-N20 tip de rezultat greșit → eroare + notă.
- M-N21 efect lipsă, apelant regiune (`!none` cheamă `!device`) → eroare + notă.
- M-N22 efect lipsă, apelant graf (`[[effects io]]` cheamă `!device`) → eroare + notă.
- M-N23 `memory` lipsă peste graniță → eroare + notă.
- M-N24 includerea e unidirecțională: apelant cu `device` cheamă regiune `!none` → compilează.

## Negative — legarea la intrare
- M-N25 dispozitiv atins într-un modul dar nelegat → eroare la `[[start]]` + notă la regiunea din modul.
- M-N26 al doilea dispozitiv nelegat → eroare la `[[start]]` + notă la regiunea care îl atinge.
- M-N27 fereastră atinsă într-un modul dar nelegată → eroare la `[[start]]` + notă.
- M-N28 mai mult de o legare (două dispozitive sau două ferestre pe tot programul) → eroare la `[[start]]`.
- M-N29 diamant: o singură eroare la `[[start]]`, nu una per importator.

## Negative — `.argusm`
- M-N30 obiect învechit (`.argusm` mai vechi decât sursa) → eroare la linia de import; nu se folosește pe tăcute.
- M-N31 nepotrivire de interfață: regiune în sursă dar absentă din `.argusm` → eroare la locul folosirii.
- M-N32 `--module bad.argus` cu eroare în corp → diagnostic la `bad.argus:<linie>:<coloană>`, fără `.argusm` produs.
- M-N33 `--module` pe un modul curat → amprenta se potrivește cu sursa; recompilat → identic octet cu octet.

## Diagnostice
- M-D1 orice diagnostic are fișier: rădăcina cum a fost dată pe linia de comandă, importatele relativ la directorul rădăcinii; niciodată fără fișier, niciodată `1:1` inventat.
- M-D2 forma notei: `<fișier>:<linie>:<coloană>: note: <mesaj>` pe rândul următor; fișierul notei poate diferi de al erorii.
- M-D3 ordine deterministă: rădăcina, apoi importatele în ordinea primei apariții (DFS), apoi linia, apoi coloana.
- M-D4 determinism: de două ori → text identic.
- M-D5 fără scurgeri de `internal compiler error`; fiecare linie se potrivește cu `^<fișier>:\d+:\d+: (error|note): `.
- M-D6 aserțiunile existente pe un singur fișier rămân valide.

## Fuzz
- M-F1 `[[takes]]`/`[[gives]]` malformate → diagnostic cu locație sau compilează curat; niciodată crash, hang sau eroare fără locație.
- M-F2 graf de import: lanț de 1000 de module, diamant lat, cicluri de lungime 2..N, auto-import → se termină în timpul limită cu eroare localizată.
- M-F3 oracle de expresii peste granița de modul → aceeași valoare ca într-un fișier.
- M-F4 `.argusm` trunchiat / gunoi / amprentă greșită / regiune lipsă → diagnostic la linia de import, fără crash.

## Goluri de infrastructură de închis (blochează cele de sus)
1. `compile()` ia un singur șir în memorie; trebuie intrare de proiect (mai multe fișiere) și `--module` în `cli.ts`.
2. `Diag` n-are fișier și note; `format()` tipărește doar `<fișier>:<linie>:<coloană>: error:`. `runner.ts` verifică locația doar față de un fișier.
3. `NegativeCase` e pe un fișier și un diagnostic; trebuie `{files, error, notes}`.
4. Pozitivele cu dispozitiv/fereastră nu rulează în `conformance/runner.ts` (`raw-harness.c` nu pune nimic în `rdi`/`rsi`) — trec prin `test/device-harness.c`.
5. Banda oracle: rezultate > 1000, trap-uri doar 64..127.
6. Literalul de text e suprafață nouă în lexer; fuzz-ul nu generează forme de modul.
7. `.argusm` învechit cere mtime reale — se pot face în directorul temporar al oracle-ului.
