# ARGUS — reparații P0 obligatorii înainte de orice feature nou

Context: `KNOWN-ISSUES.md`, secțiunea „REPRODUS PRIN EXECUȚIE". R1 și R2 sunt confirmate prin rulare; R3 e trasat prin cod.

Regulă: fiecare reparație vine cu **testul care reproduce defectul** adăugat în suită, ca regresie. Un fix fără test nu se consideră terminat.

## R1 — overflow verificat, dezactivat tăcut (critic)
Reproducere: braț de buclă care reintră leagă `x` ca u64, brațul care cade prin leagă `x` ca u8, apoi `x, 100:u8 >> add!`. Rezultat: exit 44. Corect: trap, exit 70.

Cerință:
- Tipul unui nume trebuie să vină din **legarea care ajunge efectiv la utilizare**, nu dintr-o hartă plată „primul bind câștigă".
- Legările făcute într-un braț care `reenter`-ează **nu au voie** să influențeze tipul numelui după `fork`.
- Generatorul de cod alege testul de depășire după tipul real al operanzilor, nu după un tip rezidual.
- Dacă două căi care cad prin leagă același nume cu tipuri diferite: diagnostic la joncțiune, nu tăcere.
- Teste obligatorii: cazul de mai sus (trebuie 70), inversul (u8 apoi u64 — nu are voie să dea 70 fals), și `sub!` cu underflow pe u8 în aceeași formă.

## R2 — `!exit` într-un braț de `fork` e aruncat tăcut
Reproducere: braț cu `7:u64 >> !exit` → binarul iese cu 1.

Cerință: se alege una și se testează:
- **implementat** — brațul chiar termină programul cu valoarea lui; sau
- **respins** — diagnostic clar, cu linie și coloană, care spune că `!exit` în braț nu e suportat încă.
Ce nu e acceptabil: acceptat în tăcere și ignorat.

## R3 — ICE pe o regiune care nu se întoarce
Reproducere: regiune ale cărei căi toate `reenter`-ează și care nu leagă portul de rezultat → `1:1: internal compiler error`.

Cerință: diagnostic real, la linia regiunii, nu ICE. ICE rămâne permis doar ca plasă de siguranță, niciodată ca răspuns la sursă validă sintactic.

## Din auditul de securitate, de rezolvat în aceeași trecere dacă e ieftin
- Limită documentată de dimensiune a cadrului de stivă (bar §3): o sursă mare dar validă nu are voie să epuizeze stiva tăcut.
- Mesajul `!exit expects a status value` contrazice regula reală (acceptă status, u8, u64).
- Cuvinte rezervate aplicate uniform: `1:u64 >> bind >> fork` nu are voie să compileze.
- Aritmetica internă a compilatorului (offsets, aliniere, dimensiuni) verificată, nu trunchiată tăcut.
